use axum::{
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::{
    domain::SkillRecord,
    service::{
        audit::{verify_api_token, VerifiedClientToken},
        mcp_gateway::{list_aggregated_tools, route_and_call_tool, SUPPORTED_MCP_VERSIONS},
        skills_center::{get_skill, list_skill_files, list_skills, read_skill_file_content},
    },
    state::AppState,
    storage::config_store::load_gateway_settings,
};

const SKILL_URI_SCHEME: &str = "skill://";
const DEFAULT_CACHE_TTL_MS: u64 = 60_000;

const LEGACY_MCP_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const DEFAULT_LEGACY_VERSION: &str = "2025-11-25";

pub fn router() -> Router<AppState> {
    Router::new().route(
        "/mcp",
        post(handle_mcp_post)
            .get(handle_mcp_get)
            .delete(handle_mcp_delete),
    )
}

async fn handle_mcp_delete(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let gw = load_gateway_settings(&state.storage).await;
    if let Err(resp) = validate_origin_and_host(&headers, &gw.allowed_origins) {
        return resp;
    }
    StatusCode::NO_CONTENT.into_response()
}

fn infer_proto_from_session_id(headers: &HeaderMap) -> Option<String> {
    let sid = headers.get("mcp-session-id")?.to_str().ok()?.trim();
    if let Some(rest) = sid.strip_prefix("legacy_") {
        for ver in LEGACY_MCP_VERSIONS {
            if rest.starts_with(ver) {
                return Some((*ver).to_string());
            }
        }
        return Some(DEFAULT_LEGACY_VERSION.to_string());
    }
    None
}

async fn handle_mcp_get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let gw = load_gateway_settings(&state.storage).await;
    if let Err(resp) = validate_origin_and_host(&headers, &gw.allowed_origins) {
        return resp;
    }

    let accept = headers
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if accept.contains("text/event-stream") {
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
            "extensions": ["io.modelcontextprotocol/skills"],
            "legacySkillsVia": ["prompts/list", "prompts/get", "resources/list", "resources/read"],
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

    let mut verified_skill_token: Option<VerifiedClientToken> = None;

    if gw.require_mcp_token {
        match verify_api_token(&state.storage, &state.config.admin_token, bearer, "mcp:call").await
        {
            Some(tok) => {
                client_name = format!("token:{}", tok.token_name);
                verified_skill_token = Some(tok);
            }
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
            verified_skill_token = Some(tok);
        } else if let Some(tok) =
            verify_api_token(&state.storage, &state.config.admin_token, bearer, "skills:read")
                .await
        {
            client_name = format!("token:{}", tok.token_name);
            verified_skill_token = Some(tok);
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

    // 4. Protocol version header check (`MCP-Protocol-Version` or 2026-07-28 `_meta`)
    let header_proto = headers
        .get("mcp-protocol-version")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .or_else(|| {
            payload
                .pointer("/params/_meta/modelcontextprotocol~1protocolVersion")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
        });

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

    let session_proto = infer_proto_from_session_id(&headers);
    let effective_proto = header_proto
        .or(session_proto)
        .unwrap_or_else(|| gw.default_protocol_version.clone());

    // Handle batch or single JSON-RPC 2.0 message
    if let Some(arr) = payload.as_array() {
        let mut responses = Vec::new();
        for item in arr {
            if let Some(r) = dispatch_single_rpc(
                &state,
                item,
                &client_name,
                &effective_proto,
                gw.enable_legacy_mcp_compat,
                gw.require_mcp_token,
                verified_skill_token.as_ref(),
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
        gw.require_mcp_token,
        verified_skill_token.as_ref(),
    )
    .await
    {
        Some(res_json) => {
            let method = payload.get("method").and_then(|m| m.as_str()).unwrap_or("");
            let is_legacy_init = method == "initialize" && res_json.get("result").is_some();

            let negotiated = if method == "server/discover" {
                "2026-07-28".to_string()
            } else {
                res_json
                    .pointer("/result/protocolVersion")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&effective_proto)
                    .to_string()
            };

            let mut resp = (StatusCode::OK, Json(res_json)).into_response();
            if let Ok(hv) = HeaderValue::from_str(&negotiated) {
                resp.headers_mut().insert("MCP-Protocol-Version", hv);
            }
            if !method.is_empty() {
                if let Ok(hv) = HeaderValue::from_str(method) {
                    resp.headers_mut().insert("Mcp-Method", hv);
                }
            }
            if is_legacy_init {
                let sid = format!("legacy_{}_{}", negotiated, Uuid::new_v4().simple());
                if let Ok(hv) = HeaderValue::from_str(&sid) {
                    resp.headers_mut().insert("Mcp-Session-Id", hv);
                }
            }
            resp
        }
        None => StatusCode::ACCEPTED.into_response(),
    }
}

fn build_server_capabilities(include_extensions: bool) -> Value {
    let mut caps = json!({
        "tools": {
            "listChanged": true
        },
        "prompts": {
            "listChanged": true
        },
        "resources": {
            "subscribe": false,
            "listChanged": true
        }
    });
    if include_extensions {
        if let Some(obj) = caps.as_object_mut() {
            obj.insert(
                "extensions".to_string(),
                json!({
                    "io.modelcontextprotocol/skills": {
                        "directoryRead": true
                    }
                }),
            );
        }
    }
    caps
}

fn build_server_info() -> Value {
    json!({
        "name": "mcp-gateway",
        "version": env!("CARGO_PKG_VERSION")
    })
}

const GATEWAY_INSTRUCTIONS: &str = "Unified MCP Gateway aggregating downstream MCP servers (`{backend_id}_{tool_name}`) and Agent Skills. Supports both MCP 2026-07-28 Skills extension (`io.modelcontextprotocol/skills`: `skills/list`, `skills/get`, `resources/read`, `resources/directory/read`) and legacy Prompts/Resources (`prompts/list`, `prompts/get`, `resources/list`, `resources/read`).";

async fn dispatch_single_rpc(
    state: &AppState,
    msg: &Value,
    client_name: &str,
    effective_proto: &str,
    allow_legacy: bool,
    require_mcp_token: bool,
    skill_token: Option<&VerifiedClientToken>,
) -> Option<Value> {
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id_opt = msg.get("id").cloned();

    // JSON-RPC notifications (no `id`) return 202 Accepted (None)
    if id_opt.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id_opt.unwrap_or(Value::Null);

    match method {
        // MCP 2026-07-28 stateless capability discovery (spec-compliant DiscoverResult)
        "server/discover" => {
            let supported_versions: Vec<&str> = if allow_legacy {
                SUPPORTED_MCP_VERSIONS.to_vec()
            } else {
                vec!["2026-07-28"]
            };
            let cache_scope = if require_mcp_token { "private" } else { "public" };

            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "resultType": "complete",
                    "supportedVersions": supported_versions,
                    "capabilities": build_server_capabilities(true),
                    "instructions": GATEWAY_INSTRUCTIONS,
                    "ttlMs": DEFAULT_CACHE_TTL_MS,
                    "cacheScope": cache_scope,
                    "_meta": {
                        "io.modelcontextprotocol/serverInfo": build_server_info()
                    }
                }
            }))
        }

        // Legacy MCP initialize handshake (2025-11-25 / 2025-06-18 / 2025-03-26 / 2024-11-05)
        "initialize" => {
            if !allow_legacy {
                return Some(jsonrpc_error(
                    id,
                    -32601,
                    "当前网关已禁用旧版 initialize 握手，请使用 MCP 2026-07-28 server/discover",
                ));
            }

            let requested_ver = msg
                .pointer("/params/protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or(DEFAULT_LEGACY_VERSION);

            // Per MCP spec: echo exact supported legacy version, or fall back to highest supported
            // legacy initialize version (2025-11-25) so clients can decide compatibility cleanly.
            let negotiated = if LEGACY_MCP_VERSIONS.contains(&requested_ver) {
                requested_ver
            } else {
                DEFAULT_LEGACY_VERSION
            };

            let include_extensions = negotiated >= "2025-11-25";

            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": negotiated,
                    "capabilities": build_server_capabilities(include_extensions),
                    "serverInfo": build_server_info(),
                    "instructions": GATEWAY_INSTRUCTIONS
                }
            }))
        }

        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        })),

        // ---------------------------------------------------------------
        // Tools (Downstream aggregated MCP tools)
        // ---------------------------------------------------------------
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
                        "resultType": "complete",
                        "ttlMs": DEFAULT_CACHE_TTL_MS,
                        "cacheScope": "private",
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

        // ---------------------------------------------------------------
        // New MCP 2026-07-28 Skills Extension (SEP-2640: io.modelcontextprotocol/skills)
        // ---------------------------------------------------------------
        "skills/list" => match handle_skills_list(state, skill_token).await {
            Ok(skills) => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "resultType": "complete",
                    "ttlMs": DEFAULT_CACHE_TTL_MS,
                    "cacheScope": "private",
                    "skills": skills
                }
            })),
            Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
        },

        "skills/get" => {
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
                Ok(skill_entry) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "resultType": "complete",
                        "ttlMs": DEFAULT_CACHE_TTL_MS,
                        "cacheScope": "private",
                        "skill": skill_entry
                    }
                })),
                Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
            }
        }

        // ---------------------------------------------------------------
        // Legacy + Standard MCP Prompts (prompts/list & prompts/get)
        // ---------------------------------------------------------------
        "prompts/list" => match handle_prompts_list(state, skill_token).await {
            Ok(prompts) => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "resultType": "complete",
                    "ttlMs": DEFAULT_CACHE_TTL_MS,
                    "cacheScope": "private",
                    "prompts": prompts
                }
            })),
            Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
        },

        "prompts/get" => {
            let Some(prompt_name) = msg.pointer("/params/name").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(id, -32602, "prompts/get 缺少 `params.name`"));
            };
            let task_arg = msg
                .pointer("/params/arguments/task")
                .and_then(|v| v.as_str())
                .or_else(|| msg.pointer("/params/arguments/context").and_then(|v| v.as_str()))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            match handle_prompts_get(state, prompt_name, task_arg.as_deref(), skill_token).await {
                Ok(res) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": res
                })),
                Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
            }
        }

        // ---------------------------------------------------------------
        // Shared MCP Resources (resources/list, resources/templates/list, resources/read, resources/directory/read)
        // ---------------------------------------------------------------
        "resources/list" => match handle_resources_list(state, skill_token).await {
            Ok(resources) => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "resultType": "complete",
                    "ttlMs": DEFAULT_CACHE_TTL_MS,
                    "cacheScope": "private",
                    "resources": resources
                }
            })),
            Err((code, err_msg)) => Some(jsonrpc_error(id, code, &err_msg)),
        },

        "resources/templates/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "resourceTemplates": [
                    {
                        "uriTemplate": "skill://{skill_id}/{path}",
                        "name": "Agent Skill Resource",
                        "description": "按技能标识与相对路径读取 SKILL.md、参考文档或脚本文件",
                        "mimeType": "text/markdown"
                    }
                ]
            }
        })),

        "resources/read" => {
            let Some(uri) = msg.pointer("/params/uri").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(id, -32602, "resources/read 缺少 `params.uri`"));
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
            &format!("未知或暂未启用的 MCP 方法 `{other}`"),
        )),
    }
}

// -------------------------------------------------------------------------
// Skills Permission & Protocol Helpers (SEP-2640 + Legacy Prompts/Resources)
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

    let Some(sk) = get_skill(state, &skill_id)
        .await
        .map_err(|e| (-32603, format!("查询技能失败: {e}")))?
    else {
        return Err((-32602, format!("未找到技能 `{uri_or_id}`")));
    };

    if !is_skill_permitted(&sk, token) {
        return Err((-32602, format!("技能 `{skill_id}` 不存在或无访问权限")));
    }

    build_sep2640_skill_entry(state, &sk).await
}

async fn handle_prompts_list(
    state: &AppState,
    token: Option<&VerifiedClientToken>,
) -> Result<Vec<Value>, (i32, String)> {
    let permitted = load_permitted_skills(state, token).await?;
    Ok(permitted
        .into_iter()
        .map(|sk| {
            json!({
                "name": sk.skill_id,
                "title": sk.name,
                "description": sk.description,
                "arguments": [
                    {
                        "name": "task",
                        "description": "可选：希望使用该技能处理的具体任务或补充上下文",
                        "required": false
                    }
                ],
                "_meta": {
                    "skillUri": format!("{SKILL_URI_SCHEME}{}/SKILL.md", sk.skill_id),
                    "version": sk.version
                }
            })
        })
        .collect())
}

async fn handle_prompts_get(
    state: &AppState,
    prompt_name: &str,
    task_arg: Option<&str>,
    token: Option<&VerifiedClientToken>,
) -> Result<Value, (i32, String)> {
    let permitted = load_permitted_skills(state, token).await?;
    let Some(sk) = permitted
        .into_iter()
        .find(|s| s.skill_id == prompt_name || s.name == prompt_name)
    else {
        return Err((-32602, format!("未找到名为 `{prompt_name}` 的技能 Prompt")));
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
        full_text.push_str("\n\n---\n\n## Available Supporting Skill Resources (via `resources/read`)\n");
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
    token: Option<&VerifiedClientToken>,
) -> Result<Vec<Value>, (i32, String)> {
    let permitted = load_permitted_skills(state, token).await?;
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
            if let Some(sha) = f.sha256 {
                item.insert(
                    "_meta".to_string(),
                    json!({
                        "io.modelcontextprotocol.skills/skillId": sk.skill_id,
                        "io.modelcontextprotocol.skills/sha256": sha
                    }),
                );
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
    let Some((skill_id, rel_path)) = parse_skill_uri(uri) else {
        return Err((-32602, format!("无效的技能资源 URI: `{uri}`")));
    };
    let rel = if rel_path.is_empty() {
        "SKILL.md".to_string()
    } else {
        rel_path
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

    Ok(vec![content_item])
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
    fn guess_mime_type_maps_common_skill_files() {
        assert_eq!(guess_mime_type("SKILL.md"), "text/markdown");
        assert_eq!(guess_mime_type("scripts/deploy.py"), "text/x-python");
        assert_eq!(guess_mime_type("config.json"), "application/json");
    }
}
