use axum::{
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    service::{
        audit::verify_api_token,
        mcp_gateway::{list_aggregated_tools, route_and_call_tool, SUPPORTED_MCP_VERSIONS},
    },
    state::AppState,
    storage::config_store::load_gateway_settings,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/mcp", post(handle_mcp_post).get(handle_mcp_get))
}

async fn handle_mcp_get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let gw = load_gateway_settings(&state.storage).await;
    if let Err(resp) = validate_origin_and_host(&headers, &gw.allowed_origins) {
        return resp;
    }

    //MCP 2026-07-28 Streamable HTTP uses stateless POST /mcp; GET returns server metadata or 405 per spec when SSE stream is not opened
    let accept = headers
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if accept.contains("text/event-stream") {
        // Keepalive SSE endpoint for legacy Streamable HTTP listeners
        let body = ": mcp-gateway streamable-http endpoint ready\n\n";
        let mut resp = (StatusCode::OK, body).into_response();
        resp.headers_mut().insert(
            "Content-Type",
            HeaderValue::from_static("text/event-stream"),
        );
        resp.headers_mut()
            .insert("Cache-Control", HeaderValue::from_static("no-cache"));
        return resp;
    }

    (
        StatusCode::OK,
        Json(json!({
            "endpoint": "/mcp",
            "transport": "streamable-http",
            "primaryProtocolVersion": "2026-07-28",
            "compatibleVersions": SUPPORTED_MCP_VERSIONS,
            "requireAuth": gw.require_mcp_token,
        })),
    )
        .into_response()
}

async fn handle_mcp_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let gw = load_gateway_settings(&state.storage).await;

    // 1. Origin & DNS Rebinding guard
    if let Err(resp) = validate_origin_and_host(&headers, &gw.allowed_origins) {
        return resp;
    }

    // 2. Client API Token guard (when enabled or token supplied)
    let bearer = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or("");

    let mut client_name = headers
        .get("x-mcp-client-name")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("mcp-client")
        .to_string();

    if gw.require_mcp_token {
        match verify_api_token(&state.storage, &state.config.admin_token, bearer, "mcp:call").await
        {
            Some(tok) => client_name = format!("token:{}", tok.token_name),
            None => {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(jsonrpc_error(
                        payload.get("id").cloned().unwrap_or(Value::Null),
                        -32001,
                        "未授权访问：请在 Authorization: Bearer <API_TOKEN> 中提供具备 `mcp:call` 权限的凭证",
                    )),
                )
                    .into_response();
            }
        }
    } else if !bearer.is_empty() {
        if let Some(tok) =
            verify_api_token(&state.storage, &state.config.admin_token, bearer, "mcp:call").await
        {
            client_name = format!("token:{}", tok.token_name);
        }
    }

    // 3. Simple per-client RPM rate limit check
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
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(jsonrpc_error(
                        payload.get("id").cloned().unwrap_or(Value::Null),
                        -32005,
                        "请求频率超过网关全局限流阈值 (RPM)",
                    )),
                )
                    .into_response();
            }
        }
    }

    // 4. Protocol version header check (`MCP-Protocol-Version`)
    let header_proto = headers
        .get("mcp-protocol-version")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());

    if let Some(ref hp) = header_proto {
        let is_supported = if hp == "2026-07-28" {
            true
        } else {
            gw.enable_legacy_mcp_compat && SUPPORTED_MCP_VERSIONS.contains(&hp.as_str())
        };
        if !is_supported {
            return (
                StatusCode::BAD_REQUEST,
                Json(jsonrpc_error(
                    payload.get("id").cloned().unwrap_or(Value::Null),
                    -32600,
                    &format!(
                        "不支持的 MCP-Protocol-Version `{hp}`。当前网关支持版本: {}",
                        SUPPORTED_MCP_VERSIONS.join(", ")
                    ),
                )),
            )
                .into_response();
        }
    }

    let effective_proto = header_proto.unwrap_or_else(|| gw.default_protocol_version.clone());

    // Handle batch or single JSON-RPC 2.0 message
    if let Some(arr) = payload.as_array() {
        let mut responses = Vec::new();
        for item in arr {
            if let Some(r) =
                dispatch_single_rpc(&state, item, &client_name, &effective_proto, gw.enable_legacy_mcp_compat)
                    .await
            {
                responses.push(r);
            }
        }
        if responses.is_empty() {
            return StatusCode::ACCEPTED.into_response();
        }
        let mut resp = (StatusCode::OK, Json(Value::Array(responses))).into_response();
        let _ = resp.headers_mut().insert(
            "MCP-Protocol-Version",
            HeaderValue::from_str(&effective_proto)
                .unwrap_or_else(|_| HeaderValue::from_static("2026-07-28")),
        );
        return resp;
    }

    match dispatch_single_rpc(
        &state,
        &payload,
        &client_name,
        &effective_proto,
        gw.enable_legacy_mcp_compat,
    )
    .await
    {
        Some(res_json) => {
            let is_legacy_init = payload.get("method").and_then(|m| m.as_str()) == Some("initialize")
                && res_json
                    .pointer("/result/protocolVersion")
                    .and_then(|v| v.as_str())
                    .map(|v| v != "2026-07-28")
                    .unwrap_or(false);

            let negotiated = res_json
                .pointer("/result/protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or(&effective_proto)
                .to_string();

            let mut resp = (StatusCode::OK, Json(res_json)).into_response();
            if let Ok(hv) = HeaderValue::from_str(&negotiated) {
                resp.headers_mut().insert("MCP-Protocol-Version", hv);
            }
            if is_legacy_init {
                // Legacy 2025-03-26 compatibility session header
                let sid = format!("legacy_{}", Uuid::new_v4().simple());
                if let Ok(hv) = HeaderValue::from_str(&sid) {
                    resp.headers_mut().insert("Mcp-Session-Id", hv);
                }
            }
            resp
        }
        None => StatusCode::ACCEPTED.into_response(),
    }
}

async fn dispatch_single_rpc(
    state: &AppState,
    msg: &Value,
    client_name: &str,
    effective_proto: &str,
    allow_legacy: bool,
) -> Option<Value> {
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id_opt = msg.get("id").cloned();

    // JSON-RPC notifications (no `id`) return 202 Accepted (None)
    if id_opt.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id_opt.unwrap_or(Value::Null);

    match method {
        "initialize" => {
            let requested_ver = msg
                .pointer("/params/protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2026-07-28");

            let negotiated = if requested_ver == "2026-07-28" {
                "2026-07-28"
            } else if allow_legacy && SUPPORTED_MCP_VERSIONS.contains(&requested_ver) {
                requested_ver
            } else if requested_ver > "2026-07-28" {
                // Per MCP spec version negotiation: offer server's latest supported version
                "2026-07-28"
            } else {
                return Some(jsonrpc_error(
                    id,
                    -32602,
                    &format!(
                        "不支持的客户端 MCP 协议版本 `{requested_ver}`（网关支持版本: {}）",
                        SUPPORTED_MCP_VERSIONS.join(", ")
                    ),
                ));
            };

            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": {
                            "listChanged": true
                        }
                    },
                    "serverInfo": {
                        "name": "mcp-gateway",
                        "version": env!("CARGO_PKG_VERSION")
                    },
                    "instructions": "Unified MCP Gateway aggregating multiple downstream MCP servers with `{backend_id}__{tool_name}` namespaces."
                }
            }))
        }
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        })),
        "tools/list" => match list_aggregated_tools(state, true).await {
            Ok(tools) => {
                let items: Vec<Value> = tools
                    .into_iter()
                    .map(|t| {
                        json!({
                            "name": t.gateway_name,
                            "description": format!("[{}] {}", t.backend_id, t.description),
                            "inputSchema": t.input_schema,
                            "_meta": {
                                "sourceBackendId": t.backend_id,
                                "sourceBackendName": t.backend_display_name,
                                "originalToolName": t.original_name
                            }
                        })
                    })
                    .collect();
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "tools": items
                    }
                }))
            }
            Err(e) => Some(jsonrpc_error(id, -32603, &format!("加载聚合工具列表失败: {e}"))),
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

            match route_and_call_tool(
                state,
                tool_name,
                &args,
                &req_id,
                client_name,
                effective_proto,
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
        other => Some(jsonrpc_error(
            id,
            -32601,
            &format!("未知或暂未启用的 MCP 方法 `{other}`"),
        )),
    }
}

fn validate_origin_and_host(headers: &HeaderMap, allowed_origins: &[String]) -> Result<(), Response> {
    // Host header DNS Rebinding protection when bound to loopback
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
