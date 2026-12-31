use std::convert::Infallible;
use std::sync::{atomic::Ordering, Arc};
use std::time::Duration;

use axum::{
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use futures::stream;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tokio::sync::broadcast::error::RecvError;

use crate::{
    domain::{GatewaySettings, SkillRecord, DEFAULT_GATEWAY_INSTRUCTIONS},
    protocol::{McpClientSession, McpProtocol, McpTransportKind, SseOutboundFrame},
    service::{
        audit::{verify_api_token, VerifiedClientToken},
        mcp_gateway::{
            build_backend_passthrough_markdown, list_aggregated_prompts,
            list_aggregated_remote_skills, list_aggregated_resources, list_aggregated_tools,
            list_backends, record_tool_call_log, rewrite_backend_text_tool_refs,
            route_and_call_tool, route_and_get_downstream_prompt, route_and_get_downstream_skill,
            route_and_read_downstream_resource,
        },
        skills_center::{get_skill, list_skill_files, list_skills, read_skill_file_content},
    },
    state::AppState,
    storage::config_store::load_gateway_settings,
};

const SKILL_URI_SCHEME: &str = "skill://";
const DEFAULT_CACHE_TTL_MS: u64 = 60_000;

fn crop_text_inline(s: &str, max_chars: usize) -> String {
    let cleaned = s.trim().replace('\n', " ");
    if cleaned.chars().count() <= max_chars {
        cleaned
    } else {
        let head: String = cleaned.chars().take(max_chars).collect();
        format!("{head}…")
    }
}

pub async fn build_effective_gateway_instructions(
    state: &AppState,
    gw: &GatewaySettings,
    skill_token: Option<&VerifiedClientToken>,
) -> String {
    let base = if gw.gateway_instructions.trim().is_empty() {
        DEFAULT_GATEWAY_INSTRUCTIONS.trim()
    } else {
        gw.gateway_instructions.trim()
    };

    let mut out = base.replace("skill://", "skill-uri://");
    if !gw.auto_append_catalog_to_instructions {
        return out;
    }

    if let Ok(backends) = list_backends(state).await {
        let all_tools = list_aggregated_tools(state, false)
            .await
            .unwrap_or_default();
        let all_prompts = list_aggregated_prompts(state, false)
            .await
            .unwrap_or_default();
        let all_remote_skills = list_aggregated_remote_skills(state, false)
            .await
            .unwrap_or_default();

        let mut backend_blocks = Vec::new();
        for b in backends.into_iter().filter(|b| b.enabled) {
            let orig_tools: std::collections::HashSet<String> = all_tools
                .iter()
                .filter(|t| t.backend_id == b.backend_id)
                .map(|t| t.original_name.clone())
                .collect();
            let rewritten =
                rewrite_backend_text_tool_refs(&b.backend_id, &b.server_instructions, &orig_tools);
            let b_prompts: Vec<_> = all_prompts
                .iter()
                .filter(|p| p.backend_id == b.backend_id)
                .cloned()
                .collect();
            let b_skills: Vec<_> = all_remote_skills
                .iter()
                .filter(|s| s.backend_id == b.backend_id)
                .cloned()
                .collect();
            let block = build_backend_passthrough_markdown(&b, &rewritten, &b_prompts, &b_skills);
            if !block.is_empty() {
                backend_blocks.push(block);
            }
        }

        if !backend_blocks.is_empty() {
            out.push_str("\n\n### 已启用 MCP 后端原生指令、附带技能提示与路由规范\n");
            out.push_str(&backend_blocks.join("\n"));
        }
    }

    if let Ok(skills) = load_permitted_skills(state, skill_token).await {
        if !skills.is_empty() {
            out.push_str(
                "\n\n### 网关技能中心已维护技能（通过 `skills_read` 工具按 `skill_id` 读取完整 `SKILL.md` 及附属文件）\n",
            );
            for sk in skills {
                let sk_dir = state
                    .config
                    .skills_dir()
                    .join(&sk.skill_id)
                    .to_string_lossy()
                    .to_string();
                out.push_str(&format!(
                    "- `{}` (v{}, `{}`): {}\n",
                    sk.skill_id,
                    sk.version,
                    sk_dir,
                    crop_text_inline(&sk.description, 110)
                ));
            }
        }
    }

    out.trim().to_string()
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/mcp",
            post(handle_mcp_post)
                .get(handle_mcp_get)
                .delete(handle_mcp_delete),
        )
        .route("/sse", get(handle_classic_sse_get))
        .route("/mcp/sse", get(handle_classic_sse_get))
        .route("/mcp/messages", post(handle_classic_sse_post))
        .route("/messages", post(handle_classic_sse_post))
}

#[derive(Debug, Default, Deserialize)]
struct SessionQuery {
    #[serde(alias = "sessionId", alias = "session_id")]
    session_id: Option<String>,
    token: Option<String>,
}

struct SseSessionDropGuard {
    state: AppState,
    session_id: String,
}

impl Drop for SseSessionDropGuard {
    fn drop(&mut self) {
        self.state.mcp_sessions.remove(&self.session_id);
    }
}

struct AuthenticatedClient {
    client_name: String,
    skill_token: Option<VerifiedClientToken>,
}

async fn authenticate_and_rate_limit(
    state: &AppState,
    headers: &HeaderMap,
    query_token: Option<&str>,
    gw: &GatewaySettings,
    rpc_id: Value,
) -> Result<AuthenticatedClient, Response> {
    let bearer = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| query_token.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("");

    let mut client_name = headers
        .get("x-mcp-client-name")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("mcp-client")
        .to_string();

    let mut verified_skill_token: Option<VerifiedClientToken> = None;

    if gw.require_mcp_token {
        match verify_api_token(&state.storage, &state.config.admin_token, bearer, "mcp:call").await
        {
            Some(tok) => {
                client_name = format!("token:{}", tok.token_name);
                verified_skill_token = Some(tok);
            }
            None => {
                return Err((
                    StatusCode::UNAUTHORIZED,
                    Json(jsonrpc_error(
                        rpc_id,
                        -32001,
                        "未授权访问：请在 Authorization: Bearer <API_TOKEN> 中提供具备 `mcp:call` 权限的凭证",
                    )),
                )
                    .into_response());
            }
        }
    } else if !bearer.is_empty() {
        if let Some(tok) =
            verify_api_token(&state.storage, &state.config.admin_token, bearer, "mcp:call").await
        {
            client_name = format!("token:{}", tok.token_name);
            verified_skill_token = Some(tok);
        } else if let Some(tok) =
            verify_api_token(&state.storage, &state.config.admin_token, bearer, "skills:read").await
        {
            client_name = format!("token:{}", tok.token_name);
            verified_skill_token = Some(tok);
        }
    }

    if gw.global_rate_limit_rpm > 0 {
        let now_min = chrono::Utc::now().timestamp() as u64 / 60;
        let mut entry = state
            .rate_windows
            .entry(client_name.clone())
            .or_insert((now_min, 0));
        if entry.0 != now_min {
            *entry = (now_min, 1);
        } else {
            entry.1 += 1;
            if i64::from(entry.1) > gw.global_rate_limit_rpm {
                return Err((
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(jsonrpc_error(
                        rpc_id,
                        -32005,
                        "请求频率超过网关全局限流阈值 (RPM)",
                    )),
                )
                    .into_response());
            }
        }
    }

    Ok(AuthenticatedClient {
        client_name,
        skill_token: verified_skill_token,
    })
}

async fn handle_mcp_delete(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let gw = load_gateway_settings(&state.storage).await;
    if let Err(resp) = validate_origin_and_host(&headers, &gw.allowed_origins) {
        return resp;
    }
    if let Err(resp) = authenticate_and_rate_limit(&state, &headers, None, &gw, Value::Null).await {
        return resp;
    }

    let Some(sid) = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(jsonrpc_error(
                Value::Null,
                -32600,
                "终止会话请求缺少 `Mcp-Session-Id` 请求头",
            )),
        )
            .into_response();
    };

    if state.mcp_sessions.remove(sid).is_some() {
        StatusCode::NO_CONTENT.into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(jsonrpc_error(
                Value::Null,
                -32001,
                &format!("MCP 会话 `{sid}` 不存在或已过期"),
            )),
        )
            .into_response()
    }
}

async fn handle_mcp_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SessionQuery>,
) -> Response {
    let gw = load_gateway_settings(&state.storage).await;
    if let Err(resp) = validate_origin_and_host(&headers, &gw.allowed_origins) {
        return resp;
    }
    state.evict_expired_mcp_sessions(gw.session_ttl_secs);

    let accept = headers
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if accept.contains("text/event-stream") {
        if let Err(resp) = authenticate_and_rate_limit(
            &state,
            &headers,
            query.token.as_deref(),
            &gw,
            Value::Null,
        )
        .await
        {
            return resp;
        }

        let sid_opt = headers
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or(query.session_id);

        if let Some(sid) = sid_opt {
            let Some(sess_ref) = state.mcp_sessions.get(&sid) else {
                return (
                    StatusCode::NOT_FOUND,
                    Json(jsonrpc_error(
                        Value::Null,
                        -32001,
                        &format!("MCP 会话 `{sid}` 不存在或已过期，请重新执行 initialize 握手"),
                    )),
                )
                    .into_response();
            };
            let session = sess_ref.value().clone();
            drop(sess_ref);
            session.touch();
            let proto = session.protocol();

            let sess_rx = session.sse_tx.subscribe();
            let notif_rx = state.mcp_notifications_tx.subscribe();

            let sse_stream = stream::unfold(
                (sess_rx, notif_rx),
                |(mut s_rx, mut n_rx)| async move {
                    loop {
                        tokio::select! {
                            msg = s_rx.recv() => {
                                match msg {
                                    Ok(frame) => {
                                        let ev = Event::default().event(frame.event).data(frame.data);
                                        return Some((Ok::<Event, Infallible>(ev), (s_rx, n_rx)));
                                    }
                                    Err(RecvError::Lagged(_)) => continue,
                                    Err(RecvError::Closed) => return None,
                                }
                            }
                            notif = n_rx.recv() => {
                                match notif {
                                    Ok(val) => {
                                        if let Ok(text) = serde_json::to_string(&val) {
                                            let ev = Event::default().event("message").data(text);
                                            return Some((Ok::<Event, Infallible>(ev), (s_rx, n_rx)));
                                        }
                                    }
                                    Err(RecvError::Lagged(_)) => continue,
                                    Err(RecvError::Closed) => return None,
                                }
                            }
                        }
                    }
                },
            );

            let mut resp = Sse::new(sse_stream)
                .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping"))
                .into_response();
            if let Ok(hv) = HeaderValue::from_str(&session.session_id) {
                resp.headers_mut().insert("Mcp-Session-Id", hv);
            }
            if proto.uses_protocol_version_header() {
                if let Ok(hv) = HeaderValue::from_str(proto.as_str()) {
                    resp.headers_mut().insert("MCP-Protocol-Version", hv);
                }
            }
            return resp;
        }

        // Stateless notification stream on GET /mcp (when no session ID is provided)
        let notif_rx = state.mcp_notifications_tx.subscribe();
        let sse_stream = stream::unfold(notif_rx, |mut n_rx| async move {
            loop {
                match n_rx.recv().await {
                    Ok(val) => {
                        if let Ok(text) = serde_json::to_string(&val) {
                            let ev = Event::default().event("message").data(text);
                            return Some((Ok::<Event, Infallible>(ev), n_rx));
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return None,
                }
            }
        });

        return Sse::new(sse_stream)
            .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping"))
            .into_response();
    }

    let enabled_protocols: Vec<&str> = McpProtocol::parse_enabled_list(&gw.enabled_protocols)
        .into_iter()
        .map(|p| p.as_str())
        .collect();

    (
        StatusCode::OK,
        Json(json!({
            "service": "mcp-gateway",
            "version": env!("CARGO_PKG_VERSION"),
            "transports": {
                "streamableHttp": "/mcp",
                "classicHttpSse": {
                    "sseEndpoint": "/sse",
                    "messageEndpoint": "/mcp/messages"
                }
            },
            "enabledProtocols": enabled_protocols,
            "activeSessions": state.mcp_sessions.len(),
            "extensions": ["io.modelcontextprotocol/skills"],
            "requireAuth": gw.require_mcp_token,
        })),
    )
        .into_response()
}

/// MCP 2024-11-05 Classic HTTP+SSE Transport (`GET /sse` -> emits `event: endpoint` with session POST URI)
async fn handle_classic_sse_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SessionQuery>,
) -> Response {
    let gw = load_gateway_settings(&state.storage).await;
    if let Err(resp) = validate_origin_and_host(&headers, &gw.allowed_origins) {
        return resp;
    }
    state.evict_expired_mcp_sessions(gw.session_ttl_secs);

    let auth = match authenticate_and_rate_limit(
        &state,
        &headers,
        query.token.as_deref(),
        &gw,
        Value::Null,
    )
    .await
    {
        Ok(a) => a,
        Err(resp) => return resp,
    };

    let enabled_protocols = McpProtocol::parse_enabled_list(&gw.enabled_protocols);
    let default_sse_proto = if enabled_protocols.contains(&McpProtocol::V2024_11_05) {
        McpProtocol::V2024_11_05
    } else {
        *enabled_protocols.last().unwrap_or(&McpProtocol::V2024_11_05)
    };

    let session = Arc::new(McpClientSession::new(
        default_sse_proto,
        McpTransportKind::ClassicHttpSse,
        auth.client_name,
        false,
    ));
    let sid = session.session_id.clone();
    state.mcp_sessions.insert(sid.clone(), session.clone());

    let endpoint_uri = match query.token.as_deref().filter(|t| !t.trim().is_empty()) {
        Some(tok) => format!(
            "/mcp/messages?sessionId={}&token={}",
            sid,
            urlencoding::encode(tok.trim())
        ),
        None => format!("/mcp/messages?sessionId={sid}"),
    };

    let initial_event = Event::default().event("endpoint").data(endpoint_uri);
    let sess_rx = session.sse_tx.subscribe();
    let notif_rx = state.mcp_notifications_tx.subscribe();
    let guard = SseSessionDropGuard {
        state: state.clone(),
        session_id: sid.clone(),
    };

    let sse_stream = stream::unfold(
        (Some(initial_event), sess_rx, notif_rx, session.clone(), guard),
        |(first_ev, mut s_rx, mut n_rx, sess, guard)| async move {
            if let Some(ev) = first_ev {
                return Some((Ok::<Event, Infallible>(ev), (None, s_rx, n_rx, sess, guard)));
            }
            loop {
                tokio::select! {
                    msg = s_rx.recv() => {
                        match msg {
                            Ok(SseOutboundFrame { event, data }) => {
                                let ev = Event::default().event(event).data(data);
                                return Some((Ok::<Event, Infallible>(ev), (None, s_rx, n_rx, sess, guard)));
                            }
                            Err(RecvError::Lagged(_)) => continue,
                            Err(RecvError::Closed) => return None,
                        }
                    }
                    notif = n_rx.recv() => {
                        match notif {
                            Ok(val) => {
                                if sess.handshake_completed.load(Ordering::Acquire) {
                                    if let Ok(text) = serde_json::to_string(&val) {
                                        let ev = Event::default().event("message").data(text);
                                        return Some((Ok::<Event, Infallible>(ev), (None, s_rx, n_rx, sess, guard)));
                                    }
                                }
                            }
                            Err(RecvError::Lagged(_)) => continue,
                            Err(RecvError::Closed) => return None,
                        }
                    }
                }
            }
        },
    );

    let mut resp = Sse::new(sse_stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping"))
        .into_response();
    if let Ok(hv) = HeaderValue::from_str(&sid) {
        resp.headers_mut().insert("Mcp-Session-Id", hv);
    }
    resp
}

/// MCP 2024-11-05 Classic HTTP+SSE Message POST Endpoint (`POST /mcp/messages?sessionId=...`)
async fn handle_classic_sse_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SessionQuery>,
    Json(payload): Json<Value>,
) -> Response {
    let gw = load_gateway_settings(&state.storage).await;
    if let Err(resp) = validate_origin_and_host(&headers, &gw.allowed_origins) {
        return resp;
    }
    state.evict_expired_mcp_sessions(gw.session_ttl_secs);

    let auth = match authenticate_and_rate_limit(
        &state,
        &headers,
        query.token.as_deref(),
        &gw,
        payload.get("id").cloned().unwrap_or(Value::Null),
    )
    .await
    {
        Ok(a) => a,
        Err(resp) => return resp,
    };

    let Some(sid) = query
        .session_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            headers
                .get("mcp-session-id")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(jsonrpc_error(
                payload.get("id").cloned().unwrap_or(Value::Null),
                -32600,
                "HTTP+SSE 消息请求缺少 `sessionId` 查询参数",
            )),
        )
            .into_response();
    };

    let Some(sess_ref) = state.mcp_sessions.get(sid) else {
        return (
            StatusCode::NOT_FOUND,
            Json(jsonrpc_error(
                payload.get("id").cloned().unwrap_or(Value::Null),
                -32001,
                &format!("HTTP+SSE 会话 `{sid}` 不存在或已断开"),
            )),
        )
            .into_response();
    };
    let session = sess_ref.value().clone();
    drop(sess_ref);
    session.touch();

    let enabled_protocols = McpProtocol::parse_enabled_list(&gw.enabled_protocols);

    if let Some(arr) = payload.as_array() {
        if session.handshake_completed.load(Ordering::Acquire)
            && !session.protocol().allows_jsonrpc_batch()
        {
            let err = jsonrpc_error(
                Value::Null,
                -32600,
                &format!(
                    "MCP 协议版本 `{}` 不支持 JSON-RPC 批量数组请求",
                    session.protocol().as_str()
                ),
            );
            session.push_jsonrpc(&err);
            return StatusCode::ACCEPTED.into_response();
        }
        let mut responses = Vec::new();
        for item in arr {
            if let Some(r) = process_session_message(
                &state,
                &session,
                item,
                &auth.client_name,
                &enabled_protocols,
                &gw,
                auth.skill_token.as_ref(),
            )
            .await
            {
                responses.push(r);
            }
        }
        if !responses.is_empty() {
            session.push_jsonrpc(&Value::Array(responses));
        }
        return StatusCode::ACCEPTED.into_response();
    }

    if let Some(res_json) = process_session_message(
        &state,
        &session,
        &payload,
        &auth.client_name,
        &enabled_protocols,
        &gw,
        auth.skill_token.as_ref(),
    )
    .await
    {
        session.push_jsonrpc(&res_json);
    }

    StatusCode::ACCEPTED.into_response()
}

/// Unified Streamable HTTP Endpoint (`POST /mcp`) supporting full per-client protocol negotiation.
async fn handle_mcp_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let gw = load_gateway_settings(&state.storage).await;
    if let Err(resp) = validate_origin_and_host(&headers, &gw.allowed_origins) {
        return resp;
    }
    state.evict_expired_mcp_sessions(gw.session_ttl_secs);

    let auth = match authenticate_and_rate_limit(
        &state,
        &headers,
        None,
        &gw,
        payload.get("id").cloned().unwrap_or(Value::Null),
    )
    .await
    {
        Ok(a) => a,
        Err(resp) => return resp,
    };

    let enabled_protocols = McpProtocol::parse_enabled_list(&gw.enabled_protocols);
    let enabled_strs: Vec<&str> = enabled_protocols.iter().map(|p| p.as_str()).collect();

    // Extract explicit protocol header or 2026-07-28 `_meta` protocol declaration if present
    let declared_header_proto_raw = headers
        .get("mcp-protocol-version")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            payload
                .pointer("/params/_meta/modelcontextprotocol~1protocolVersion")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        });

    // Look up session if client passed `Mcp-Session-Id`
    let header_session_id = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let existing_session = if let Some(ref sid) = header_session_id {
        match state.mcp_sessions.get(sid) {
            Some(s) => {
                let cloned = s.value().clone();
                cloned.touch();
                Some(cloned)
            }
            None => {
                // Per MCP Streamable HTTP spec: HTTP 404 Not Found signals invalid/expired session ID
                return (
                    StatusCode::NOT_FOUND,
                    Json(jsonrpc_error(
                        payload.get("id").cloned().unwrap_or(Value::Null),
                        -32001,
                        &format!(
                            "MCP 会话 `{sid}` 不存在或已过期，请重新发送 `initialize` 握手建立新会话"
                        ),
                    )),
                )
                    .into_response();
            }
        }
    } else {
        None
    };

    // Case A: Single JSON-RPC object
    if payload.is_object() {
        let method = payload.get("method").and_then(|m| m.as_str()).unwrap_or("");

        // 1. Standard MCP `initialize` Handshake (negotiates exact protocol per client!)
        if method == "initialize" {
            let id = payload.get("id").cloned().unwrap_or(Value::Null);
            let Some(requested_ver) = payload
                .pointer("/params/protocolVersion")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(jsonrpc_error(
                        id,
                        -32602,
                        "MCP `initialize` 握手请求缺少必填参数 `params.protocolVersion`",
                    )),
                )
                    .into_response();
            };

            let Some(negotiated) = McpProtocol::negotiate(requested_ver, &enabled_protocols) else {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(jsonrpc_error(
                        id,
                        -32602,
                        &format!(
                            "网关未启用任何可与 `{requested_ver}` 协商的 MCP 协议版本（已启用: {}）",
                            enabled_strs.join(", ")
                        ),
                    )),
                )
                    .into_response();
            };

            let peer_client_name = extract_client_info_name(&payload, &auth.client_name);
            let session = match existing_session {
                Some(sess) => {
                    sess.set_protocol(negotiated);
                    sess.set_client_name(peer_client_name);
                    sess.handshake_completed.store(true, Ordering::Release);
                    sess
                }
                None => {
                    let sess = Arc::new(McpClientSession::new(
                        negotiated,
                        McpTransportKind::StreamableHttp,
                        peer_client_name,
                        true,
                    ));
                    state
                        .mcp_sessions
                        .insert(sess.session_id.clone(), sess.clone());
                    sess
                }
            };

            let instructions =
                build_effective_gateway_instructions(&state, &gw, auth.skill_token.as_ref()).await;
            let res_body = build_initialize_response(id, negotiated, &instructions);
            let mut resp = (StatusCode::OK, Json(res_body)).into_response();
            if let Ok(hv) = HeaderValue::from_str(&session.session_id) {
                resp.headers_mut().insert("Mcp-Session-Id", hv);
            }
            if negotiated.uses_protocol_version_header() {
                if let Ok(hv) = HeaderValue::from_str(negotiated.as_str()) {
                    resp.headers_mut().insert("MCP-Protocol-Version", hv);
                }
            }
            resp.headers_mut()
                .insert("Mcp-Method", HeaderValue::from_static("initialize"));
            return resp;
        }

        // 2. MCP 2026-07-28 Stateless Discovery (`server/discover`)
        if method == "server/discover" {
            let id = payload.get("id").cloned().unwrap_or(Value::Null);
            if !enabled_protocols.contains(&McpProtocol::V2026_07_28) {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(jsonrpc_error(
                        id,
                        -32601,
                        &format!(
                            "当前网关未启用 MCP `2026-07-28` 无状态 `server/discover` 协议，请使用 `initialize` 握手（已启用版本: {}）",
                            enabled_strs.join(", ")
                        ),
                    )),
                )
                    .into_response();
            }

            let cache_scope = if gw.require_mcp_token {
                "private"
            } else {
                "public"
            };
            let instructions =
                build_effective_gateway_instructions(&state, &gw, auth.skill_token.as_ref()).await;
            let res_body = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "resultType": "complete",
                    "supportedVersions": enabled_strs,
                    "capabilities": McpProtocol::V2026_07_28.build_server_capabilities(),
                    "instructions": instructions,
                    "ttlMs": DEFAULT_CACHE_TTL_MS,
                    "cacheScope": cache_scope,
                    "_meta": {
                        "io.modelcontextprotocol/serverInfo": McpProtocol::V2026_07_28.build_server_info()
                    }
                }
            });

            let mut resp = (StatusCode::OK, Json(res_body)).into_response();
            resp.headers_mut().insert(
                "MCP-Protocol-Version",
                HeaderValue::from_static("2026-07-28"),
            );
            resp.headers_mut()
                .insert("Mcp-Method", HeaderValue::from_static("server/discover"));
            return resp;
        }
    }

    // 3. Resolve negotiated protocol strictly from active session OR explicit 2026-07-28 stateless declaration
    let (active_proto, effective_client_name, active_session_id) =
        match resolve_request_protocol(
            existing_session.as_ref(),
            declared_header_proto_raw.as_deref(),
            &enabled_protocols,
            &auth.client_name,
            payload.get("id").cloned().unwrap_or(Value::Null),
        ) {
            Ok(resolved) => resolved,
            Err(err_resp) => return err_resp,
        };

    // 4. Batch JSON-RPC 2.0 enforcement per negotiated protocol revision
    if let Some(arr) = payload.as_array() {
        if !active_proto.allows_jsonrpc_batch() {
            return (
                StatusCode::BAD_REQUEST,
                Json(jsonrpc_error(
                    Value::Null,
                    -32600,
                    &format!(
                        "当前会话协商的 MCP 协议版本 `{}` 已废除 JSON-RPC 数组批处理请求（仅 2024-11-05 / 2025-03-26 支持批处理）",
                        active_proto.as_str()
                    ),
                )),
            )
                .into_response();
        }
        if arr.is_empty() {
            return (
                StatusCode::BAD_REQUEST,
                Json(jsonrpc_error(Value::Null, -32600, "JSON-RPC 批量请求数组不能为空")),
            )
                .into_response();
        }

        let mut responses = Vec::new();
        for item in arr {
            if let Some(ref sess) = existing_session {
                if let Some(r) = process_session_message(
                    &state,
                    sess,
                    item,
                    &effective_client_name,
                    &enabled_protocols,
                    &gw,
                    auth.skill_token.as_ref(),
                )
                .await
                {
                    responses.push(r);
                }
            } else if let Some(r) = dispatch_rpc_for_protocol(
                &state,
                item,
                &effective_client_name,
                active_proto,
                &gw,
                auth.skill_token.as_ref(),
            )
            .await
            {
                responses.push(r);
            }
        }

        if responses.is_empty() {
            return StatusCode::ACCEPTED.into_response();
        }
        let mut resp = (StatusCode::OK, Json(Value::Array(responses))).into_response();
        attach_protocol_headers(&mut resp, active_proto, active_session_id.as_deref(), None);
        return resp;
    }

    // 5. Single post-handshake or stateless 2026-07-28 RPC dispatch
    let method = payload.get("method").and_then(|m| m.as_str()).unwrap_or("");
    if method == "notifications/initialized" {
        if let Some(ref sess) = existing_session {
            sess.initialized.store(true, Ordering::Release);
        }
        return StatusCode::ACCEPTED.into_response();
    }

    match dispatch_rpc_for_protocol(
        &state,
        &payload,
        &effective_client_name,
        active_proto,
        &gw,
        auth.skill_token.as_ref(),
    )
    .await
    {
        Some(res_json) => {
            let mut resp = (StatusCode::OK, Json(res_json)).into_response();
            attach_protocol_headers(
                &mut resp,
                active_proto,
                active_session_id.as_deref(),
                Some(method),
            );
            resp
        }
        None => StatusCode::ACCEPTED.into_response(),
    }
}

fn attach_protocol_headers(
    resp: &mut Response,
    proto: McpProtocol,
    session_id: Option<&str>,
    method: Option<&str>,
) {
    if let Some(sid) = session_id {
        if let Ok(hv) = HeaderValue::from_str(sid) {
            resp.headers_mut().insert("Mcp-Session-Id", hv);
        }
    }
    if proto.uses_protocol_version_header() {
        if let Ok(hv) = HeaderValue::from_str(proto.as_str()) {
            resp.headers_mut().insert("MCP-Protocol-Version", hv);
        }
    }
    if let Some(m) = method.filter(|s| !s.is_empty()) {
        if let Ok(hv) = HeaderValue::from_str(m) {
            resp.headers_mut().insert("Mcp-Method", hv);
        }
    }
}

fn resolve_request_protocol(
    existing_session: Option<&Arc<McpClientSession>>,
    declared_header_proto: Option<&str>,
    enabled_protocols: &[McpProtocol],
    fallback_client_name: &str,
    rpc_id: Value,
) -> Result<(McpProtocol, String, Option<String>), Response> {
    let enabled_strs: Vec<&str> = enabled_protocols.iter().map(|p| p.as_str()).collect();

    if let Some(raw_hdr) = declared_header_proto {
        let Some(parsed_hdr) = McpProtocol::parse(raw_hdr) else {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(jsonrpc_error(
                    rpc_id,
                    -32600,
                    &format!(
                        "不支持的 MCP-Protocol-Version `{raw_hdr}`。当前网关已启用版本: {}",
                        enabled_strs.join(", ")
                    ),
                )),
            )
                .into_response());
        };
        if !enabled_protocols.contains(&parsed_hdr) {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(jsonrpc_error(
                    rpc_id,
                    -32600,
                    &format!(
                        "协议版本 `{raw_hdr}` 当前已在网关系统设置中停用（已启用版本: {}）",
                        enabled_strs.join(", ")
                    ),
                )),
            )
                .into_response());
        }

        if let Some(sess) = existing_session {
            if !sess.handshake_completed.load(Ordering::Acquire) {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(jsonrpc_error(
                        rpc_id,
                        -32002,
                        "当前会话尚未完成 `initialize` 协议握手",
                    )),
                )
                    .into_response());
            }
            let sess_proto = sess.protocol();
            if sess_proto != parsed_hdr {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(jsonrpc_error(
                        rpc_id,
                        -32600,
                        &format!(
                            "请求头 MCP-Protocol-Version `{}` 与当前会话握手协商版本 `{}` 不一致",
                            parsed_hdr.as_str(),
                            sess_proto.as_str()
                        ),
                    )),
                )
                    .into_response());
            }
            return Ok((
                sess_proto,
                sess.client_name(),
                Some(sess.session_id.clone()),
            ));
        }

        // No `Mcp-Session-Id` header supplied: only MCP 2026-07-28 defines stateless session-free calls!
        if parsed_hdr == McpProtocol::V2026_07_28 {
            return Ok((
                McpProtocol::V2026_07_28,
                fallback_client_name.to_string(),
                None,
            ));
        }

        return Err((
            StatusCode::BAD_REQUEST,
            Json(jsonrpc_error(
                rpc_id,
                -32002,
                &format!(
                    "MCP `{}` 为有状态会话协议：请先发送 `initialize` 握手并在后续请求携带 `Mcp-Session-Id` 请求头",
                    parsed_hdr.as_str()
                ),
            )),
        )
            .into_response());
    }

    // No `MCP-Protocol-Version` header supplied -> MUST belong to an initialized `Mcp-Session-Id`!
    if let Some(sess) = existing_session {
        if !sess.handshake_completed.load(Ordering::Acquire) {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(jsonrpc_error(
                    rpc_id,
                    -32002,
                    "当前会话尚未完成 `initialize` 协议握手",
                )),
            )
                .into_response());
        }
        let sess_proto = sess.protocol();
        if !enabled_protocols.contains(&sess_proto) {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(jsonrpc_error(
                    rpc_id,
                    -32600,
                    &format!("会话协议 `{}` 已被管理员停用，请重新握手", sess_proto.as_str()),
                )),
            )
                .into_response());
        }
        return Ok((
            sess_proto,
            sess.client_name(),
            Some(sess.session_id.clone()),
        ));
    }

    Err((
        StatusCode::BAD_REQUEST,
        Json(jsonrpc_error(
            rpc_id,
            -32002,
            "未检测到已握手的 MCP 会话：请先发送 `initialize` 请求完成协议版本协商（或为 MCP 2026-07-28 无状态请求显式携带 `MCP-Protocol-Version: 2026-07-28`）",
        )),
    )
        .into_response())
}

async fn process_session_message(
    state: &AppState,
    session: &Arc<McpClientSession>,
    msg: &Value,
    fallback_client_name: &str,
    enabled_protocols: &[McpProtocol],
    gw: &GatewaySettings,
    skill_token: Option<&VerifiedClientToken>,
) -> Option<Value> {
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id_opt = msg.get("id").cloned();

    if method == "initialize" {
        let id = id_opt.unwrap_or(Value::Null);
        let Some(requested_ver) = msg
            .pointer("/params/protocolVersion")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return Some(jsonrpc_error(
                id,
                -32602,
                "MCP `initialize` 握手缺少 `params.protocolVersion`",
            ));
        };

        let Some(negotiated) = McpProtocol::negotiate(requested_ver, enabled_protocols) else {
            return Some(jsonrpc_error(
                id,
                -32602,
                &format!("无法与客户端请求版本 `{requested_ver}` 协商出可用协议"),
            ));
        };

        let peer_name = extract_client_info_name(msg, fallback_client_name);
        session.set_protocol(negotiated);
        session.set_client_name(peer_name);
        session.handshake_completed.store(true, Ordering::Release);
        let instructions = build_effective_gateway_instructions(state, gw, skill_token).await;
        return Some(build_initialize_response(id, negotiated, &instructions));
    }

    if method == "notifications/initialized" {
        session.initialized.store(true, Ordering::Release);
        return None;
    }

    if !session.handshake_completed.load(Ordering::Acquire) {
        return id_opt.map(|id| {
            jsonrpc_error(
                id,
                -32002,
                "请先在当前会话上执行 `initialize` 协议握手后再调用业务方法",
            )
        });
    }

    dispatch_rpc_for_protocol(
        state,
        msg,
        &session.client_name(),
        session.protocol(),
        gw,
        skill_token,
    )
    .await
}

fn extract_client_info_name(msg: &Value, fallback: &str) -> String {
    if let Some(name) = msg
        .pointer("/params/clientInfo/name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(ver) = msg
            .pointer("/params/clientInfo/version")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return format!("{name}@{ver}");
        }
        return name.to_string();
    }
    fallback.to_string()
}

fn build_initialize_response(id: Value, negotiated: McpProtocol, instructions: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "protocolVersion": negotiated.as_str(),
            "capabilities": negotiated.build_server_capabilities(),
            "serverInfo": negotiated.build_server_info(),
            "instructions": instructions
        }
    })
}

fn build_builtin_skill_tools(include_meta: bool) -> Vec<Value> {
    let mut list_tool = Map::new();
    list_tool.insert("name".to_string(), json!("skills_list"));
    if include_meta {
        list_tool.insert(
            "title".to_string(),
            json!("Agent Skills Center · 列出网关技能与后端附带指令"),
        );
    }
    list_tool.insert(
        "description".to_string(),
        json!(
            "[skills] 列出网关 Agent Skills 技能中心维护的所有可用技能（如 `ssh-skill`、`har-analysis`、`cloudharness`）以及各下游 MCP 后端附带的原生指令、Prompt 模板与远端技能概览。"
        ),
    );
    list_tool.insert(
        "inputSchema".to_string(),
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        }),
    );

    let mut read_tool = Map::new();
    read_tool.insert("name".to_string(), json!("skills_read"));
    if include_meta {
        read_tool.insert(
            "title".to_string(),
            json!("Agent Skills Center · 读取技能规范或后端原生详情"),
        );
    }
    read_tool.insert(
        "description".to_string(),
        json!(
            "[skills] 读取网关技能中心指定技能的 `SKILL.md` 完整操作提示词或附属参考文档/脚本（例如连接远程服务器前先读取 `skill_id=\"ssh-skill\"`；分析 HAR 抓包前可读取 `skill_id=\"har-analysis\"`；传入 `skill_id=\"backend:<backend_id>\"` 可读取指定下游 MCP 后端完整原生指令与附带提示清单）。"
        ),
    );
    read_tool.insert(
        "inputSchema".to_string(),
        json!({
            "type": "object",
            "properties": {
                "skill_id": {
                    "type": "string",
                    "description": "技能唯一标识（如 \"ssh-skill\"、\"har-analysis\"、\"cloudharness\"，或 \"backend:cloud-harness\" 读取后端附带原生指令）"
                },
                "path": {
                    "type": "string",
                    "description": "技能目录内的相对文件路径，留空默认读取 \"SKILL.md\""
                }
            },
            "required": ["skill_id"],
            "additionalProperties": false
        }),
    );

    let mut prompts_list_tool = Map::new();
    prompts_list_tool.insert("name".to_string(), json!("prompts_list"));
    if include_meta {
        prompts_list_tool.insert(
            "title".to_string(),
            json!("MCP Prompts · 列出全部附带提示模板"),
        );
    }
    prompts_list_tool.insert(
        "description".to_string(),
        json!(
            "[prompts] 列出所有已透传的下游 MCP 后端附带 Prompt 技能模板（如 `cloud-harness_fix-issue`、`cloud-harness_review-pr`、`cloud-harness_ship-feature` 等）与网关技能模板及其参数定义。"
        ),
    );
    prompts_list_tool.insert(
        "inputSchema".to_string(),
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        }),
    );

    let mut prompts_get_tool = Map::new();
    prompts_get_tool.insert("name".to_string(), json!("prompts_get"));
    if include_meta {
        prompts_get_tool.insert(
            "title".to_string(),
            json!("MCP Prompts · 渲染获取指定附带提示词"),
        );
    }
    prompts_get_tool.insert(
        "description".to_string(),
        json!(
            "[prompts] 按名称与参数实时获取并渲染下游 MCP 后端或网关附带的 Prompt 工作流提示词全文（例如 `name=\"cloud-harness_fix-issue\"` 并传入 `arguments`）。"
        ),
    );
    prompts_get_tool.insert(
        "inputSchema".to_string(),
        json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "提示模板名称（如 \"cloud-harness_fix-issue\"、\"cloud-harness_review-pr\" 或技能名）"
                },
                "arguments": {
                    "type": "object",
                    "description": "传递给该提示模板的参数键值对（参考 prompts_list 返回的 arguments 定义）",
                    "additionalProperties": true
                }
            },
            "required": ["name"],
            "additionalProperties": false
        }),
    );

    vec![
        Value::Object(list_tool),
        Value::Object(read_tool),
        Value::Object(prompts_list_tool),
        Value::Object(prompts_get_tool),
    ]
}

async fn execute_builtin_skill_tool(
    state: &AppState,
    tool_name: &str,
    args: &Value,
    req_id: &str,
    client_name: &str,
    proto_str: &str,
    skill_token: Option<&VerifiedClientToken>,
) -> Result<Value, (i32, String)> {
    let started = std::time::Instant::now();
    let shared_py = state
        .config
        .shared_env_dir()
        .join("bin")
        .join("python")
        .to_string_lossy()
        .to_string();

    let outcome: Result<Value, (i32, String)> = match tool_name {
        "skills_list" => {
            let permitted = load_permitted_skills(state, skill_token).await?;
            let mut items = Vec::with_capacity(permitted.len());
            for sk in permitted {
                let sk_root = state
                    .config
                    .skills_dir()
                    .join(&sk.skill_id)
                    .to_string_lossy()
                    .to_string();
                items.push(json!({
                    "skill_id": sk.skill_id,
                    "name": sk.name,
                    "version": sk.version,
                    "description": sk.description,
                    "skill_dir": sk_root,
                    "has_python_scripts": sk.has_python_scripts,
                    "python_executable": shared_py,
                    "file_count": sk.file_count
                }));
            }

            let backends = list_backends(state).await.unwrap_or_default();
            let all_tools = list_aggregated_tools(state, false).await.unwrap_or_default();
            let all_prompts = list_aggregated_prompts(state, true).await.unwrap_or_default();
            let all_remote_skills =
                list_aggregated_remote_skills(state, true).await.unwrap_or_default();

            let mut backend_attached = Vec::new();
            for b in backends.into_iter().filter(|b| b.enabled && b.passthrough_instructions) {
                let orig_tools: std::collections::HashSet<String> = all_tools
                    .iter()
                    .filter(|t| t.backend_id == b.backend_id)
                    .map(|t| t.original_name.clone())
                    .collect();
                let rewritten = rewrite_backend_text_tool_refs(
                    &b.backend_id,
                    &b.server_instructions,
                    &orig_tools,
                );
                let b_prompts: Vec<Value> = all_prompts
                    .iter()
                    .filter(|p| p.backend_id == b.backend_id)
                    .map(|p| {
                        json!({
                            "name": p.gateway_name,
                            "title": p.title,
                            "description": p.description,
                            "arguments": p.arguments,
                        })
                    })
                    .collect();
                let b_rskills: Vec<Value> = all_remote_skills
                    .iter()
                    .filter(|s| s.backend_id == b.backend_id)
                    .map(|s| {
                        json!({
                            "name": s.name,
                            "version": s.version,
                            "description": s.description,
                            "uri": s.uri.replace("skill://", "skill-uri://"),
                        })
                    })
                    .collect();
                if !rewritten.is_empty()
                    || !b.usage_hint.trim().is_empty()
                    || !b_prompts.is_empty()
                    || !b_rskills.is_empty()
                {
                    backend_attached.push(json!({
                        "backend_id": b.backend_id,
                        "display_name": b.display_name,
                        "tool_prefix": format!("{}_*", b.backend_id),
                        "tool_count": b.tool_count,
                        "native_instructions": rewritten.replace("skill://", "skill-uri://"),
                        "routing_hint": b.usage_hint,
                        "attached_prompts": b_prompts,
                        "attached_remote_skills": b_rskills,
                    }));
                }
            }

            let payload = json!({
                "count": items.len(),
                "shared_python_executable": shared_py,
                "skills": items,
                "backends_with_instructions_and_prompts": backend_attached,
            });
            Ok(json!({
                "content": [{
                    "type": "text",
                    "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                }],
                "isError": false
            }))
        }
        "skills_read" => {
            let raw_skill_id = args
                .get("skill_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| (-32602, "`skills_read` 缺少必填参数 `skill_id`".to_string()))?;

            if let Some(bid) = raw_skill_id.strip_prefix("backend:") {
                let backends = list_backends(state)
                    .await
                    .map_err(|e| (-32603, format!("读取后端列表失败: {e}")))?;
                let b = backends
                    .into_iter()
                    .find(|x| x.backend_id == bid.trim())
                    .ok_or_else(|| (-32602, format!("未找到后端 `{bid}`")))?;
                let all_tools = list_aggregated_tools(state, false).await.unwrap_or_default();
                let orig_tools: std::collections::HashSet<String> = all_tools
                    .iter()
                    .filter(|t| t.backend_id == b.backend_id)
                    .map(|t| t.original_name.clone())
                    .collect();
                let rewritten = rewrite_backend_text_tool_refs(
                    &b.backend_id,
                    &b.server_instructions,
                    &orig_tools,
                );
                let prompts: Vec<_> = list_aggregated_prompts(state, false)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|p| p.backend_id == b.backend_id && p.enabled)
                    .collect();
                let summary = json!({
                    "backend_id": b.backend_id,
                    "display_name": b.display_name,
                    "server_info": b.server_info,
                    "negotiated_protocol": b.negotiated_protocol,
                    "tool_count": b.tool_count,
                    "native_instructions_rewritten": rewritten.replace("skill://", "skill-uri://"),
                    "native_instructions_raw": b.server_instructions.replace("skill://", "skill-uri://"),
                    "routing_hint": b.usage_hint,
                    "attached_prompts": prompts,
                });
                return Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string_pretty(&summary).unwrap_or_default()
                    }],
                    "isError": false
                }));
            }

            let rel_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("SKILL.md");

            let sk = get_skill(state, raw_skill_id)
                .await
                .map_err(|e| (-32603, format!("查询技能失败: {e}")))?
                .ok_or_else(|| (-32602, format!("未找到技能 `{raw_skill_id}`")))?;
            if !is_skill_permitted(&sk, skill_token) {
                return Err((-32602, format!("技能 `{raw_skill_id}` 未启用或无访问权限")));
            }

            let bytes = read_skill_file_content(state, raw_skill_id, rel_path)
                .await
                .map_err(|e| {
                    (-32602, format!("读取技能文件 `{raw_skill_id}/{rel_path}` 失败: {e}"))
                })?;
            let content_text = String::from_utf8_lossy(&bytes).to_string();
            let sk_root = state
                .config
                .skills_dir()
                .join(&sk.skill_id)
                .to_string_lossy()
                .to_string();
            let files = list_skill_files(state, &sk.skill_id)
                .await
                .unwrap_or_default();
            let supporting: Vec<String> = files
                .into_iter()
                .filter(|f| !f.is_dir && f.path != rel_path)
                .map(|f| f.path)
                .collect();

            let header = format!(
                "<!-- Skill: {} (v{}) | Path: {} | Skill Root: {} | Shared Python: {} -->\n\n",
                sk.skill_id, sk.version, rel_path, sk_root, shared_py
            );
            let mut full_out = format!("{header}{content_text}");
            if rel_path == "SKILL.md" && !supporting.is_empty() {
                full_out.push_str(
                    "\n\n---\nAvailable supporting files via `skills_read(skill_id, path)`:\n",
                );
                for p in supporting.iter().take(40) {
                    full_out.push_str(&format!("- `{p}`\n"));
                }
            }
            Ok(json!({
                "content": [{
                    "type": "text",
                    "text": full_out
                }],
                "isError": false
            }))
        }
        "prompts_list" => {
            let prompts = handle_prompts_list(state, McpProtocol::V2025_11_25, skill_token).await?;
            let sanitized_str = serde_json::to_string_pretty(&json!({
                "count": prompts.len(),
                "prompts": prompts
            }))
            .unwrap_or_default()
            .replace("skill://", "skill-uri://");
            Ok(json!({
                "content": [{
                    "type": "text",
                    "text": sanitized_str
                }],
                "isError": false
            }))
        }
        "prompts_get" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| (-32602, "`prompts_get` 缺少必填参数 `name`".to_string()))?;
            let prompt_args = args.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let res = handle_prompts_get(state, name, &prompt_args, skill_token).await?;

            let mut rendered_blocks = Vec::new();
            if let Some(desc) = res.get("description").and_then(|v| v.as_str()) {
                if !desc.trim().is_empty() {
                    rendered_blocks.push(format!("# Prompt: {name}\n> {}\n", desc.trim()));
                }
            }
            if let Some(msgs) = res.get("messages").and_then(|v| v.as_array()) {
                for m in msgs {
                    let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("user");
                    if let Some(txt) = m.pointer("/content/text").and_then(|v| v.as_str()) {
                        rendered_blocks.push(format!(
                            "### [{}]\n{}",
                            role,
                            txt.replace("skill://", "skill-uri://")
                        ));
                    } else {
                        rendered_blocks.push(format!("### [{role}]\n{}", m));
                    }
                }
            }
            let text_out = if rendered_blocks.is_empty() {
                serde_json::to_string_pretty(&res).unwrap_or_default()
            } else {
                rendered_blocks.join("\n\n")
            };
            Ok(json!({
                "content": [{
                    "type": "text",
                    "text": text_out
                }],
                "isError": false
            }))
        }
        _ => Err((-32601, format!("未知内置桥接工具 `{tool_name}`"))),
    };

    let latency = started.elapsed().as_millis() as i64;
    match &outcome {
        Ok(_) => {
            record_tool_call_log(
                state,
                req_id,
                client_name,
                proto_str,
                tool_name,
                "skills",
                tool_name,
                "ok",
                latency,
                args,
                "",
            )
            .await;
        }
        Err((_, err_msg)) => {
            record_tool_call_log(
                state,
                req_id,
                client_name,
                proto_str,
                tool_name,
                "skills",
                tool_name,
                "error",
                latency,
                args,
                err_msg,
            )
            .await;
        }
    }
    outcome
}

async fn dispatch_rpc_for_protocol(
    state: &AppState,
    msg: &Value,
    client_name: &str,
    proto: McpProtocol,
    gw: &GatewaySettings,
    skill_token: Option<&VerifiedClientToken>,
) -> Option<Value> {
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id_opt = msg.get("id").cloned();

    if id_opt.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id_opt.unwrap_or(Value::Null);
    let cache_scope = if gw.require_mcp_token { "private" } else { "public" };

    match method {
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        })),

        // ---------------------------------------------------------------
        // Aggregated Downstream Tools + Optional Built-in Skills Bridge Tools (`tools/list`, `tools/call`)
        // ---------------------------------------------------------------
        "tools/list" => match list_aggregated_tools(state, true).await {
            Ok(tools) => {
                let include_meta = proto.supports_entity_title_and_meta();
                let mut items: Vec<Value> = if gw.expose_skills_as_tools {
                    build_builtin_skill_tools(include_meta)
                } else {
                    Vec::new()
                };

                items.extend(tools.into_iter().map(|t| {
                    let mut obj = Map::new();
                    obj.insert("name".to_string(), json!(t.gateway_name));
                    if include_meta {
                        obj.insert(
                            "title".to_string(),
                            json!(format!("{} · {}", t.backend_display_name, t.original_name)),
                        );
                    }
                    let eff_desc = if !t.custom_description.trim().is_empty() {
                        t.custom_description.trim()
                    } else {
                        t.description.as_str()
                    };
                    obj.insert(
                        "description".to_string(),
                        json!(format!("[{}] {}", t.backend_id, eff_desc)),
                    );
                    obj.insert("inputSchema".to_string(), t.input_schema);
                    if include_meta {
                        obj.insert(
                            "_meta".to_string(),
                            json!({
                                "sourceBackendId": t.backend_id,
                                "sourceBackendName": t.backend_display_name,
                                "originalToolName": t.original_name
                            }),
                        );
                    }
                    Value::Object(obj)
                }));

                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": proto.wrap_list_result("tools", items, cache_scope, DEFAULT_CACHE_TTL_MS)
                }))
            }
            Err(e) => Some(jsonrpc_error(
                id,
                -32603,
                &format!("加载聚合工具列表失败: {e}"),
            )),
        },

        "tools/call" => {
            let Some(tool_name) = msg.pointer("/params/name").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(id, -32602, "tools/call 缺少 `params.name`"));
            };
            let args = msg
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let req_id = id.to_string();

            if gw.expose_skills_as_tools
                && matches!(
                    tool_name,
                    "skills_list" | "skills_read" | "prompts_list" | "prompts_get"
                )
            {
                return match execute_builtin_skill_tool(
                    state,
                    tool_name,
                    &args,
                    &req_id,
                    client_name,
                    proto.as_str(),
                    skill_token,
                )
                .await
                {
                    Ok(res) => Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": res
                    })),
                    Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
                };
            }

            match route_and_call_tool(
                state,
                tool_name,
                &args,
                &req_id,
                client_name,
                proto.as_str(),
            )
            .await
            {
                Ok(res) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": res
                })),
                Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
            }
        }

        // ---------------------------------------------------------------
        // MCP Skills Extension (`skills/list`, `skills/get`, `resources/directory/read`)
        // Strictly isolated to protocols supporting `extensions` (2025-11-25 & 2026-07-28)
        // ---------------------------------------------------------------
        "skills/list" => {
            if !proto.supports_extensions() {
                return Some(jsonrpc_error(
                    id,
                    -32601,
                    &format!(
                        "当前会话协议版本 `{}` 不包含 `skills/list` 扩展方法（请使用 `prompts/list` / `resources/list`，或以 2025-11-25 / 2026-07-28 握手）",
                        proto.as_str()
                    ),
                ));
            }
            match handle_skills_list(state, skill_token).await {
                Ok(skills) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": proto.wrap_list_result("skills", skills, "private", DEFAULT_CACHE_TTL_MS)
                })),
                Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
            }
        }

        "skills/get" => {
            if !proto.supports_extensions() {
                return Some(jsonrpc_error(
                    id,
                    -32601,
                    &format!(
                        "当前会话协议版本 `{}` 不包含 `skills/get` 扩展方法（请使用 `prompts/get` / `resources/read`，或以 2025-11-25 / 2026-07-28 握手）",
                        proto.as_str()
                    ),
                ));
            }
            let uri_or_id = msg
                .pointer("/params/uri")
                .and_then(|v| v.as_str())
                .or_else(|| msg.pointer("/params/name").and_then(|v| v.as_str()))
                .or_else(|| msg.pointer("/params/skill_id").and_then(|v| v.as_str()))
                .unwrap_or("");
            if uri_or_id.trim().is_empty() {
                return Some(jsonrpc_error(id, -32602, "skills/get 缺少 `params.uri`"));
            }
            match handle_skills_get(state, uri_or_id, skill_token).await {
                Ok(skill_entry) => {
                    let mut result_obj = Map::new();
                    if proto.supports_cache_envelope() {
                        result_obj.insert("resultType".to_string(), json!("complete"));
                        result_obj.insert("ttlMs".to_string(), json!(DEFAULT_CACHE_TTL_MS));
                        result_obj.insert("cacheScope".to_string(), json!("private"));
                    }
                    result_obj.insert("skill".to_string(), skill_entry);
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": Value::Object(result_obj)
                    }))
                }
                Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
            }
        }

        // ---------------------------------------------------------------
        // Standard MCP Prompts (`prompts/list`, `prompts/get`)
        // ---------------------------------------------------------------
        "prompts/list" => match handle_prompts_list(state, proto, skill_token).await {
            Ok(prompts) => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": proto.wrap_list_result("prompts", prompts, "private", DEFAULT_CACHE_TTL_MS)
            })),
            Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
        },

        "prompts/get" => {
            let Some(prompt_name) = msg.pointer("/params/name").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(id, -32602, "prompts/get 缺少 `params.name`"));
            };
            let args_val = msg
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            match handle_prompts_get(state, prompt_name, &args_val, skill_token).await {
                Ok(res) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": res
                })),
                Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
            }
        }

        // ---------------------------------------------------------------
        // Standard MCP Resources (`resources/list`, `resources/templates/list`, `resources/read`)
        // ---------------------------------------------------------------
        "resources/list" => match handle_resources_list(state, proto, skill_token).await {
            Ok(resources) => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": proto.wrap_list_result("resources", resources, "private", DEFAULT_CACHE_TTL_MS)
            })),
            Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
        },

        "resources/templates/list" => {
            let include_meta = proto.supports_entity_title_and_meta();
            let mut tpl = Map::new();
            tpl.insert(
                "uriTemplate".to_string(),
                json!("skill://{skill_id}/{path}"),
            );
            tpl.insert("name".to_string(), json!("Agent Skill Resource"));
            if include_meta {
                tpl.insert("title".to_string(), json!("Agent Skill 文件资源模板"));
            }
            tpl.insert(
                "description".to_string(),
                json!("按技能标识与相对路径读取 SKILL.md、参考文档或脚本文件"),
            );
            tpl.insert("mimeType".to_string(), json!("text/markdown"));

            let mut items = vec![Value::Object(tpl)];
            if let Ok(ds_res) = list_aggregated_resources(state, true).await {
                for r in ds_res.into_iter().filter(|r| r.kind == "template") {
                    let mut obj = Map::new();
                    obj.insert("uriTemplate".to_string(), json!(r.uri));
                    obj.insert(
                        "name".to_string(),
                        json!(if r.name.is_empty() {
                            r.uri.clone()
                        } else {
                            format!("{}_{}", r.backend_id, r.name)
                        }),
                    );
                    if include_meta && !r.title.is_empty() {
                        obj.insert(
                            "title".to_string(),
                            json!(format!("{} · {}", r.backend_display_name, r.title)),
                        );
                    }
                    if !r.description.is_empty() {
                        obj.insert(
                            "description".to_string(),
                            json!(format!("[{}] {}", r.backend_id, r.description)),
                        );
                    }
                    if !r.mime_type.is_empty() {
                        obj.insert("mimeType".to_string(), json!(r.mime_type));
                    }
                    if include_meta {
                        obj.insert(
                            "_meta".to_string(),
                            json!({
                                "sourceBackendId": r.backend_id,
                                "sourceBackendName": r.backend_display_name,
                            }),
                        );
                    }
                    items.push(Value::Object(obj));
                }
            }

            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": proto.wrap_list_result(
                    "resourceTemplates",
                    items,
                    "public",
                    DEFAULT_CACHE_TTL_MS
                )
            }))
        }

        "resources/read" => {
            let Some(uri) = msg.pointer("/params/uri").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(
                    id,
                    -32602,
                    "resources/read 缺少 `params.uri`",
                ));
            };
            match handle_resources_read(state, uri, skill_token).await {
                Ok(contents) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "contents": contents
                    }
                })),
                Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
            }
        }

        "resources/directory/read" => {
            if !proto.supports_extensions() {
                return Some(jsonrpc_error(
                    id,
                    -32601,
                    &format!(
                        "当前会话协议版本 `{}` 不支持 `resources/directory/read` 扩展方法",
                        proto.as_str()
                    ),
                ));
            }
            let Some(uri) = msg.pointer("/params/uri").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(
                    id,
                    -32602,
                    "resources/directory/read 缺少 `params.uri`",
                ));
            };
            match handle_resources_directory_read(state, uri, skill_token).await {
                Ok(resources) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "resources": resources
                    }
                })),
                Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
            }
        }

        other => Some(jsonrpc_error(
            id,
            -32601,
            &format!(
                "MCP 协议 `{}` 下未知或不支持的方法 `{other}`",
                proto.as_str()
            ),
        )),
    }
}

// -------------------------------------------------------------------------
// Skills Permission & Protocol Dialect Helpers
// -------------------------------------------------------------------------

fn is_skill_permitted(sk: &SkillRecord, token: Option<&VerifiedClientToken>) -> bool {
    if !sk.enabled || sk.validation_status == "invalid" {
        return false;
    }
    match sk.visibility.as_str() {
        "public" => true,
        "authorized" => token
            .map(|t| {
                t.allowed_skills
                    .iter()
                    .any(|a| a == "*" || a == &sk.skill_id)
            })
            .unwrap_or(false),
        _ => false,
    }
}

async fn load_permitted_skills(
    state: &AppState,
    token: Option<&VerifiedClientToken>,
) -> Result<Vec<SkillRecord>, (i32, String)> {
    let mut all = list_skills(state)
        .await
        .map_err(|e| (-32603, format!("加载技能列表失败: {e}")))?;
    all.retain(|sk| is_skill_permitted(sk, token));
    all.sort_by(|a, b| a.skill_id.cmp(&b.skill_id));
    Ok(all)
}

async fn build_sep2640_skill_entry(
    state: &AppState,
    sk: &SkillRecord,
) -> Result<Value, (i32, String)> {
    let files = list_skill_files(state, &sk.skill_id)
        .await
        .map_err(|e| (-32603, format!("读取技能文件清单失败: {e}")))?;

    let skill_md_bytes = read_skill_file_content(state, &sk.skill_id, "SKILL.md")
        .await
        .unwrap_or_default();
    let skill_md_text = String::from_utf8_lossy(&skill_md_bytes);
    let frontmatter = parse_frontmatter_json(&skill_md_text, sk);

    let mut resources = Vec::new();
    for f in files.into_iter().filter(|f| !f.is_dir) {
        let rel = f.path.trim_start_matches('/');
        let uri = format!("{SKILL_URI_SCHEME}{}/{}", sk.skill_id, rel);
        let mime = guess_mime_type(rel);
        let sha = f.sha256.unwrap_or_default();
        let mut entry = Map::new();
        entry.insert("uri".to_string(), json!(uri));
        entry.insert(
            "name".to_string(),
            json!(if rel == "SKILL.md" {
                sk.name.as_str()
            } else {
                rel
            }),
        );
        if rel == "SKILL.md" {
            entry.insert("description".to_string(), json!(sk.description));
        }
        entry.insert("mimeType".to_string(), json!(mime));
        entry.insert("size".to_string(), json!(f.size_bytes));
        if !sha.is_empty() {
            entry.insert("sha256".to_string(), json!(sha));
            entry.insert("digest".to_string(), json!(format!("sha256:{sha}")));
        }
        resources.push(Value::Object(entry));
    }

    Ok(json!({
        "uri": format!("{SKILL_URI_SCHEME}{}/SKILL.md", sk.skill_id),
        "frontmatter": frontmatter,
        "resources": resources,
        "_meta": {
            "io.modelcontextprotocol.skills/skillId": sk.skill_id,
            "io.modelcontextprotocol.skills/version": sk.version,
            "io.modelcontextprotocol.skills/updatedAt": sk.updated_at,
            "io.modelcontextprotocol.skills/contentSha256": sk.content_sha256
        }
    }))
}

async fn handle_skills_list(
    state: &AppState,
    token: Option<&VerifiedClientToken>,
) -> Result<Vec<Value>, (i32, String)> {
    let permitted = load_permitted_skills(state, token).await?;
    let mut out = Vec::with_capacity(permitted.len());
    for sk in &permitted {
        out.push(build_sep2640_skill_entry(state, sk).await?);
    }

    if let Ok(remote_skills) = list_aggregated_remote_skills(state, true).await {
        for rs in remote_skills {
            let mut meta = rs.meta.as_object().cloned().unwrap_or_default();
            meta.insert("sourceBackendId".to_string(), json!(rs.backend_id));
            meta.insert("sourceBackendName".to_string(), json!(rs.backend_display_name));
            out.push(json!({
                "uri": rs.uri,
                "frontmatter": rs.frontmatter,
                "resources": rs.resources,
                "_meta": Value::Object(meta),
            }));
        }
    }

    Ok(out)
}

async fn handle_skills_get(
    state: &AppState,
    uri_or_id: &str,
    token: Option<&VerifiedClientToken>,
) -> Result<Value, (i32, String)> {
    let skill_id = if let Some((sid, _)) = parse_skill_uri(uri_or_id) {
        sid
    } else {
        uri_or_id.trim().to_string()
    };

    if let Some(sk) = get_skill(state, &skill_id)
        .await
        .map_err(|e| (-32603, format!("查询技能失败: {e}")))?
    {
        if !is_skill_permitted(&sk, token) {
            return Err((-32602, format!("技能 `{skill_id}` 不存在或无访问权限")));
        }
        return build_sep2640_skill_entry(state, &sk).await;
    }

    if let Some(remote_sk) = route_and_get_downstream_skill(state, uri_or_id).await? {
        return Ok(remote_sk);
    }

    Err((-32602, format!("未找到技能 `{uri_or_id}`")))
}

async fn handle_prompts_list(
    state: &AppState,
    proto: McpProtocol,
    token: Option<&VerifiedClientToken>,
) -> Result<Vec<Value>, (i32, String)> {
    let permitted = load_permitted_skills(state, token).await?;
    let include_meta = proto.supports_entity_title_and_meta();
    let mut out: Vec<Value> = permitted
        .into_iter()
        .map(|sk| {
            let mut obj = Map::new();
            obj.insert("name".to_string(), json!(sk.skill_id));
            if include_meta {
                obj.insert("title".to_string(), json!(sk.name));
            }
            obj.insert("description".to_string(), json!(sk.description));
            obj.insert(
                "arguments".to_string(),
                json!([
                    {
                        "name": "task",
                        "description": "可选：希望使用该技能处理的具体任务或补充上下文",
                        "required": false
                    }
                ]),
            );
            if include_meta {
                obj.insert(
                    "_meta".to_string(),
                    json!({
                        "source": "gateway-skill",
                        "skillUri": format!("{SKILL_URI_SCHEME}{}/SKILL.md", sk.skill_id),
                        "version": sk.version
                    }),
                );
            }
            Value::Object(obj)
        })
        .collect();

    if let Ok(ds_prompts) = list_aggregated_prompts(state, true).await {
        for p in ds_prompts {
            let mut obj = Map::new();
            obj.insert("name".to_string(), json!(p.gateway_name));
            if include_meta {
                let label = if !p.title.trim().is_empty() {
                    p.title.trim()
                } else {
                    p.original_name.as_str()
                };
                obj.insert(
                    "title".to_string(),
                    json!(format!("{} · {}", p.backend_display_name, label)),
                );
            }
            obj.insert(
                "description".to_string(),
                json!(format!("[{}] {}", p.backend_id, p.description)),
            );
            let args_json: Vec<Value> = p
                .arguments
                .into_iter()
                .map(|a| {
                    json!({
                        "name": a.name,
                        "description": a.description,
                        "required": a.required,
                    })
                })
                .collect();
            obj.insert("arguments".to_string(), Value::Array(args_json));
            if include_meta {
                obj.insert(
                    "_meta".to_string(),
                    json!({
                        "source": "downstream-mcp-backend",
                        "sourceBackendId": p.backend_id,
                        "sourceBackendName": p.backend_display_name,
                        "originalPromptName": p.original_name,
                    }),
                );
            }
            out.push(Value::Object(obj));
        }
    }

    Ok(out)
}

async fn handle_prompts_get(
    state: &AppState,
    prompt_name: &str,
    args_val: &Value,
    token: Option<&VerifiedClientToken>,
) -> Result<Value, (i32, String)> {
    // 1. Check downstream backend attached prompts first (`{backend_id}_{name}` or `{backend_id}/{name}`)
    if let Some(ds_res) = route_and_get_downstream_prompt(state, prompt_name, args_val).await? {
        return Ok(ds_res);
    }

    // 2. Fallback to Gateway Skills Center prompt
    let task_arg = args_val
        .get("task")
        .and_then(|v| v.as_str())
        .or_else(|| args_val.get("context").and_then(|v| v.as_str()))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let permitted = load_permitted_skills(state, token).await?;
    let Some(sk) = permitted
        .into_iter()
        .find(|s| s.skill_id == prompt_name || s.name == prompt_name)
    else {
        return Err((-32602, format!("未找到名为 `{prompt_name}` 的技能或下游后端 Prompt")));
    };

    let md_bytes = read_skill_file_content(state, &sk.skill_id, "SKILL.md")
        .await
        .map_err(|e| (-32603, format!("读取 SKILL.md 失败: {e}")))?;
    let md_text = String::from_utf8_lossy(&md_bytes).to_string();

    let files = list_skill_files(state, &sk.skill_id)
        .await
        .unwrap_or_default();
    let supporting: Vec<String> = files
        .into_iter()
        .filter(|f| !f.is_dir && f.path != "SKILL.md")
        .map(|f| format!("- `{SKILL_URI_SCHEME}{}/{}`", sk.skill_id, f.path))
        .collect();

    let mut full_text = md_text;
    if !supporting.is_empty() {
        full_text
            .push_str("\n\n---\n\n## Available Supporting Skill Resources (via `resources/read`)\n");
        full_text.push_str(&supporting.join("\n"));
    }

    let mut messages = vec![json!({
        "role": "user",
        "content": {
            "type": "text",
            "text": full_text
        }
    })];

    if let Some(task) = task_arg {
        messages.push(json!({
            "role": "user",
            "content": {
                "type": "text",
                "text": format!("请严格遵循上述 `{}` 技能指引完成以下任务：\n\n{}", sk.name, task)
            }
        }));
    }

    Ok(json!({
        "description": sk.description,
        "messages": messages
    }))
}

async fn handle_resources_list(
    state: &AppState,
    proto: McpProtocol,
    token: Option<&VerifiedClientToken>,
) -> Result<Vec<Value>, (i32, String)> {
    let permitted = load_permitted_skills(state, token).await?;
    let include_meta = proto.supports_entity_title_and_meta();
    let mut out = Vec::new();
    for sk in permitted {
        let files = list_skill_files(state, &sk.skill_id)
            .await
            .unwrap_or_default();
        for f in files.into_iter().filter(|f| !f.is_dir) {
            let rel = f.path.trim_start_matches('/');
            let uri = format!("{SKILL_URI_SCHEME}{}/{}", sk.skill_id, rel);
            let is_root_md = rel == "SKILL.md";
            let mut item = Map::new();
            item.insert("uri".to_string(), json!(uri));
            item.insert(
                "name".to_string(),
                json!(if is_root_md {
                    sk.name.clone()
                } else {
                    format!("{}/{}", sk.skill_id, rel)
                }),
            );
            item.insert(
                "description".to_string(),
                json!(if is_root_md {
                    sk.description.clone()
                } else {
                    format!("技能 `{}` 附属文件: {}", sk.skill_id, rel)
                }),
            );
            item.insert("mimeType".to_string(), json!(guess_mime_type(rel)));
            item.insert("size".to_string(), json!(f.size_bytes));
            if include_meta {
                if let Some(sha) = f.sha256 {
                    item.insert(
                        "_meta".to_string(),
                        json!({
                            "io.modelcontextprotocol.skills/skillId": sk.skill_id,
                            "io.modelcontextprotocol.skills/sha256": sha
                        }),
                    );
                }
            }
            out.push(Value::Object(item));
        }
    }

    if let Ok(ds_res) = list_aggregated_resources(state, true).await {
        for r in ds_res.into_iter().filter(|r| r.kind == "resource") {
            let mut item = Map::new();
            item.insert("uri".to_string(), json!(r.uri));
            item.insert(
                "name".to_string(),
                json!(if r.name.is_empty() {
                    r.uri.clone()
                } else {
                    format!("[{}] {}", r.backend_id, r.name)
                }),
            );
            if include_meta && !r.title.is_empty() {
                item.insert(
                    "title".to_string(),
                    json!(format!("{} · {}", r.backend_display_name, r.title)),
                );
            }
            if !r.description.is_empty() {
                item.insert(
                    "description".to_string(),
                    json!(format!("[{}] {}", r.backend_id, r.description)),
                );
            }
            if !r.mime_type.is_empty() {
                item.insert("mimeType".to_string(), json!(r.mime_type));
            }
            if include_meta {
                let mut meta = r.meta.as_object().cloned().unwrap_or_default();
                meta.insert("sourceBackendId".to_string(), json!(r.backend_id));
                meta.insert("sourceBackendName".to_string(), json!(r.backend_display_name));
                item.insert("_meta".to_string(), Value::Object(meta));
            }
            out.push(Value::Object(item));
        }
    }

    Ok(out)
}

async fn handle_resources_read(
    state: &AppState,
    uri: &str,
    token: Option<&VerifiedClientToken>,
) -> Result<Vec<Value>, (i32, String)> {
    if let Some((skill_id, rel_path)) = parse_skill_uri(uri) {
        let rel = if rel_path.is_empty() {
            "SKILL.md".to_string()
        } else {
            rel_path
        };

        if let Some(sk) = get_skill(state, &skill_id)
            .await
            .map_err(|e| (-32603, format!("查询技能失败: {e}")))?
        {
            if !is_skill_permitted(&sk, token) {
                return Err((-32602, format!("技能 `{skill_id}` 不存在或无访问权限")));
            }

            let bytes = read_skill_file_content(state, &skill_id, &rel)
                .await
                .map_err(|e| (-32602, format!("读取资源 `{uri}` 失败: {e}")))?;

            let mime = guess_mime_type(&rel);
            let content_item = match String::from_utf8(bytes.clone()) {
                Ok(text) => json!({
                    "uri": uri,
                    "mimeType": mime,
                    "text": text
                }),
                Err(_) => json!({
                    "uri": uri,
                    "mimeType": mime,
                    "blob": BASE64_STANDARD.encode(&bytes)
                }),
            };

            return Ok(vec![content_item]);
        }
    }

    if let Some(ds_contents) = route_and_read_downstream_resource(state, uri).await? {
        return Ok(ds_contents);
    }

    Err((-32602, format!("未找到资源 URI: `{uri}`")))
}

async fn handle_resources_directory_read(
    state: &AppState,
    uri: &str,
    token: Option<&VerifiedClientToken>,
) -> Result<Vec<Value>, (i32, String)> {
    let trimmed = uri.trim().trim_end_matches('/');
    let Some((skill_id, rel_dir)) = parse_skill_uri(trimmed) else {
        return Err((-32602, format!("无效的目录 URI: `{uri}`")));
    };

    let Some(sk) = get_skill(state, &skill_id)
        .await
        .map_err(|e| (-32603, format!("查询技能失败: {e}")))?
    else {
        return Err((-32602, format!("未找到技能 `{skill_id}`")));
    };

    if !is_skill_permitted(&sk, token) {
        return Err((-32602, format!("技能 `{skill_id}` 不存在或无访问权限")));
    }

    let files = list_skill_files(state, &skill_id)
        .await
        .map_err(|e| (-32603, format!("读取技能目录失败: {e}")))?;

    let prefix = if rel_dir.is_empty() {
        String::new()
    } else {
        let dir_exists = files.iter().any(|f| f.is_dir && f.path == rel_dir);
        if !dir_exists {
            return Err((-32602, format!("目录 `{uri}` 不存在或不是目录资源")));
        }
        format!("{rel_dir}/")
    };

    let mut children = Vec::new();
    for f in files {
        let Some(rest) = f.path.strip_prefix(&prefix) else {
            continue;
        };
        if rest.is_empty() || rest.contains('/') {
            continue;
        }
        let child_uri = format!("{SKILL_URI_SCHEME}{}/{}", skill_id, f.path);
        if f.is_dir {
            children.push(json!({
                "uri": child_uri,
                "name": rest,
                "mimeType": "inode/directory"
            }));
        } else {
            let mut obj = Map::new();
            obj.insert("uri".to_string(), json!(child_uri));
            obj.insert("name".to_string(), json!(rest));
            obj.insert("mimeType".to_string(), json!(guess_mime_type(&f.path)));
            obj.insert("size".to_string(), json!(f.size_bytes));
            if let Some(sha) = f.sha256 {
                obj.insert("sha256".to_string(), json!(sha));
            }
            children.push(Value::Object(obj));
        }
    }

    Ok(children)
}

fn parse_skill_uri(uri: &str) -> Option<(String, String)> {
    let rest = uri.trim().strip_prefix(SKILL_URI_SCHEME)?;
    let rest = rest.trim_start_matches('/');
    if rest.is_empty() {
        return None;
    }
    match rest.split_once('/') {
        Some((skill_id, rel)) if !skill_id.is_empty() => {
            Some((skill_id.to_string(), rel.trim_start_matches('/').to_string()))
        }
        None => Some((rest.to_string(), String::new())),
        _ => None,
    }
}

fn parse_frontmatter_json(skill_md: &str, sk: &SkillRecord) -> Value {
    let normalized = skill_md.replace("\r\n", "\n");
    if let Some(rest) = normalized.strip_prefix("---\n") {
        if let Some(end_idx) = rest.find("\n---") {
            let yaml_str = &rest[..end_idx];
            if let Ok(mut parsed) = serde_yaml::from_str::<Value>(yaml_str) {
                if let Some(obj) = parsed.as_object_mut() {
                    obj.entry("name".to_string())
                        .or_insert_with(|| json!(sk.name));
                    obj.entry("description".to_string())
                        .or_insert_with(|| json!(sk.description));
                    return parsed;
                }
            }
        }
    }
    json!({
        "name": sk.name,
        "description": sk.description
    })
}

fn guess_mime_type(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".md") || lower.ends_with(".markdown") {
        "text/markdown"
    } else if lower.ends_with(".py") {
        "text/x-python"
    } else if lower.ends_with(".json") {
        "application/json"
    } else if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        "text/yaml"
    } else if lower.ends_with(".toml") {
        "application/toml"
    } else if lower.ends_with(".sh") {
        "text/x-shellscript"
    } else if lower.ends_with(".ts") || lower.ends_with(".tsx") {
        "text/typescript"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "text/javascript"
    } else if lower.ends_with(".txt") || lower.ends_with(".log") || lower.ends_with(".csv") {
        "text/plain"
    } else if lower.ends_with(".html") || lower.ends_with(".htm") {
        "text/html"
    } else if lower.ends_with(".xml") || lower.ends_with(".svg") {
        "application/xml"
    } else {
        "application/octet-stream"
    }
}

fn validate_origin_and_host(headers: &HeaderMap, allowed_origins: &[String]) -> Result<(), Response> {
    if let Some(host) = headers.get("host").and_then(|h| h.to_str().ok()) {
        let bare = host.split(':').next().unwrap_or("").to_ascii_lowercase();
        if bare.is_empty() || bare.contains('/') || bare.contains('@') {
            return Err((
                StatusCode::FORBIDDEN,
                Json(jsonrpc_error(
                    Value::Null,
                    -32003,
                    "DNS Rebinding 防护拦截：无效的 Host 请求头",
                )),
            )
                .into_response());
        }
    }

    if let Some(origin) = headers.get("origin").and_then(|o| o.to_str().ok()) {
        if !allowed_origins.is_empty() {
            let matched = allowed_origins
                .iter()
                .any(|allowed| allowed == "*" || allowed.eq_ignore_ascii_case(origin));
            if !matched {
                return Err((
                    StatusCode::FORBIDDEN,
                    Json(jsonrpc_error(
                        Value::Null,
                        -32003,
                        &format!("Origin 校验未通过：来源 `{origin}` 不在网关白名单中"),
                    )),
                )
                    .into_response());
            }
        }
    }
    Ok(())
}

fn jsonrpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_skill_uri_handles_root_and_nested_paths() {
        assert_eq!(
            parse_skill_uri("skill://ssh-skill/SKILL.md"),
            Some(("ssh-skill".to_string(), "SKILL.md".to_string()))
        );
        assert_eq!(
            parse_skill_uri("skill://ssh-skill/scripts/run.py"),
            Some(("ssh-skill".to_string(), "scripts/run.py".to_string()))
        );
        assert_eq!(
            parse_skill_uri("skill://ssh-skill"),
            Some(("ssh-skill".to_string(), String::new()))
        );
        assert_eq!(parse_skill_uri("http://example.com/SKILL.md"), None);
    }

    #[test]
    fn uninitialized_requests_are_rejected_instead_of_returning_latest_protocol() {
        let enabled = McpProtocol::ALL.to_vec();
        // No session and no explicit 2026-07-28 header -> must error
        let res = resolve_request_protocol(None, None, &enabled, "test-client", json!(1));
        assert!(res.is_err());

        // Older stateful protocol header without session -> must error
        let res_old =
            resolve_request_protocol(None, Some("2024-11-05"), &enabled, "test-client", json!(1));
        assert!(res_old.is_err());

        // Explicit 2026-07-28 stateless header -> resolves cleanly to 2026-07-28
        let res_2026 =
            resolve_request_protocol(None, Some("2026-07-28"), &enabled, "test-client", json!(1));
        assert_eq!(res_2026.unwrap().0, McpProtocol::V2026_07_28);
    }
}
