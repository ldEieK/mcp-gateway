use std::convert::Infallible;

use axum::{
    body::Body,
    extract::{Multipart, Path, Query, State},
    http::{header, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, patch, post, put},
    Json, Router,
};
use chrono::Utc;
use futures::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use tokio_stream::wrappers::BroadcastStream;
use uuid::Uuid;

use crate::{
    common::{
        error::{ApiResponse, AppError, AppResult},
        CryptoService,
    },
    domain::{GatewaySettings, PythonRuntimeSettings, DEFAULT_GATEWAY_INSTRUCTIONS},
    protocol::McpProtocol,
    service::{
        audit::{list_api_tokens, list_audit_logs, record_audit},
        backup::{
            build_backup_bundle, preview_backup_bundle, restore_backup_bundle, BackupExportRequest,
        },
        mcp_gateway::{
            delete_backend, get_backend_detail, list_aggregated_tools, list_backends,
            list_recent_tool_calls, migrate_backend_id, preview_backend_impact,
            preview_backend_prompt_admin, preview_backend_resource_admin, route_and_call_tool,
            spawn_backend_sync_task, test_backend_connection, upsert_backend, UpsertBackendInput,
        },
        python_env::{
            cleanup_orphan_venvs, execute_skill_script, probe_python_overview,
            spawn_skill_deps_install_task,
        },
        skills_center::{
            check_github_skill_diff, delete_skill, export_skill_zip, get_skill,
            import_server_local_dir, import_uploaded_files, import_zip_archive, list_skill_files,
            list_skill_versions, list_skills, read_skill_file_content, revalidate_skill,
            spawn_github_import_task, write_skill_file_content, GitHubImportRequest,
        },
        tasks::{archive_completed_tasks, archive_task, cancel_task, get_task, list_tasks},
    },
    state::AppState,
    storage::config_store::{
        load_gateway_settings, load_or_init_admin_auth, load_python_settings, save_admin_auth,
        save_json_config, AdminAuthRecord, KEY_ADMIN_AUTH, KEY_GATEWAY_SETTINGS,
        KEY_PYTHON_SETTINGS,
    },
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/admin/dashboard", get(get_dashboard))
        // MCP Backends
        .route("/api/admin/backends", get(api_list_backends).post(api_create_backend))
        .route("/api/admin/backends/test", post(api_test_backend_connection))
        .route(
            "/api/admin/backends/:backend_id",
            put(api_update_backend).delete(api_delete_backend),
        )
        .route(
            "/api/admin/backends/:backend_id/detail",
            get(api_get_backend_detail),
        )
        .route(
            "/api/admin/backends/:backend_id/passthrough",
            patch(api_toggle_backend_passthrough),
        )
        .route(
            "/api/admin/backends/:backend_id/prompts/:prompt_id/toggle",
            patch(api_toggle_backend_prompt),
        )
        .route(
            "/api/admin/backends/:backend_id/prompts/get",
            post(api_preview_backend_prompt),
        )
        .route(
            "/api/admin/backends/:backend_id/resources/read",
            post(api_preview_backend_resource),
        )
        .route(
            "/api/admin/backends/:backend_id/toggle",
            patch(api_toggle_backend),
        )
        .route(
            "/api/admin/backends/:backend_id/impact",
            get(api_preview_backend_impact),
        )
        .route(
            "/api/admin/backends/:backend_id/migrate-id",
            post(api_migrate_backend_id),
        )
        .route(
            "/api/admin/backends/:backend_id/sync",
            post(api_sync_backend_tools),
        )
        // Aggregated Tools
        .route("/api/admin/tools", get(api_list_tools))
        .route("/api/admin/tools/:tool_id/toggle", patch(api_toggle_tool))
        .route(
            "/api/admin/tools/:tool_id/description",
            patch(api_update_tool_description),
        )
        .route("/api/admin/tools/call", post(api_test_call_tool))
        .route("/api/admin/tool-calls", get(api_list_tool_calls))
        // Skills Center
        .route("/api/admin/skills", get(api_list_skills))
        .route(
            "/api/admin/skills/import/upload",
            post(api_import_skill_upload),
        )
        .route(
            "/api/admin/skills/import/local-dir",
            post(api_import_skill_local_dir),
        )
        .route(
            "/api/admin/skills/import/github",
            post(api_import_skill_github),
        )
        .route(
            "/api/admin/skills/:skill_id",
            get(api_get_skill)
                .patch(api_update_skill_meta)
                .delete(api_delete_skill),
        )
        .route("/api/admin/skills/:skill_id/files", get(api_list_skill_files))
        .route(
            "/api/admin/skills/:skill_id/file-content",
            get(api_read_skill_file).put(api_write_skill_file),
        )
        .route(
            "/api/admin/skills/:skill_id/versions",
            get(api_list_skill_versions),
        )
        .route(
            "/api/admin/skills/:skill_id/revalidate",
            post(api_revalidate_skill),
        )
        .route(
            "/api/admin/skills/:skill_id/github-diff",
            post(api_check_github_diff),
        )
        .route(
            "/api/admin/skills/:skill_id/github-update",
            post(api_apply_github_update),
        )
        .route(
            "/api/admin/skills/:skill_id/export",
            get(api_export_skill_zip),
        )
        // Python 3 Runtime & Environments
        .route("/api/admin/python/overview", get(api_python_overview))
        .route(
            "/api/admin/python/skills/:skill_id/install",
            post(api_install_skill_deps),
        )
        .route(
            "/api/admin/python/skills/:skill_id/execute",
            post(api_execute_skill_script),
        )
        .route("/api/admin/python/cleanup", post(api_cleanup_python_venvs))
        // Unified Persistent Tasks
        .route("/api/admin/tasks", get(api_list_tasks))
        .route("/api/admin/tasks/stream", get(api_tasks_sse))
        .route("/api/admin/tasks/:task_id", get(api_get_task))
        .route(
            "/api/admin/tasks/archive-completed",
            post(api_archive_completed_tasks),
        )
        .route("/api/admin/tasks/:task_id/cancel", post(api_cancel_task))
        .route("/api/admin/tasks/:task_id/retry", post(api_retry_task))
        .route("/api/admin/tasks/:task_id/archive", post(api_archive_task))
        // Access Control & Audit
        .route("/api/admin/tokens", get(api_list_tokens).post(api_create_token))
        .route(
            "/api/admin/tokens/:token_id",
            patch(api_toggle_token).delete(api_delete_token),
        )
        .route("/api/admin/audit-logs", get(api_list_audit_logs))
        // System Settings & Migration Backup/Restore
        .route("/api/admin/auth/password", put(api_change_admin_password))
        .route("/api/admin/settings", get(api_get_settings))
        .route(
            "/api/admin/settings/instructions-preview",
            get(api_get_instructions_preview),
        )
        .route("/api/admin/settings/gateway", put(api_save_gateway_settings))
        .route("/api/admin/settings/python", put(api_save_python_settings))
        .route("/api/admin/system/restart", post(api_restart_server))
        .route("/api/admin/backup/export", post(api_export_backup))
        .route("/api/admin/backup/preview", post(api_preview_backup))
        .route("/api/admin/backup/restore", post(api_restore_backup))
}

async fn get_dashboard(State(state): State<AppState>) -> AppResult<Json<ApiResponse<Value>>> {
    let backends = list_backends(&state).await.map_err(AppError::Internal)?;
    let tools = list_aggregated_tools(&state, false)
        .await
        .map_err(AppError::Internal)?;
    let skills = list_skills(&state).await.map_err(AppError::Internal)?;
    let recent_calls = list_recent_tool_calls(&state, 20)
        .await
        .map_err(AppError::Internal)?;
    let recent_tasks = list_tasks(&state, None, Some("active"), 12)
        .await
        .map_err(AppError::Internal)?;
    let gw = load_gateway_settings(&state.storage).await;

    let since_24h = (Utc::now() - chrono::Duration::hours(24)).to_rfc3339();
    let call_stats = sqlx::query(
        "SELECT COUNT(*) AS total,
                SUM(CASE WHEN status = 'ok' THEN 1 ELSE 0 END) AS ok_cnt,
                AVG(latency_ms) AS avg_lat
         FROM tool_call_logs WHERE created_at >= ?",
    )
    .bind(&since_24h)
    .fetch_one(&state.storage.pool)
    .await?;

    let total_24h: i64 = call_stats.try_get("total").unwrap_or(0);
    let ok_24h: i64 = call_stats.try_get::<Option<i64>, _>("ok_cnt")?.unwrap_or(0);
    let avg_latency_ms = call_stats
        .try_get::<Option<f64>, _>("avg_lat")?
        .unwrap_or(0.0)
        .round() as i64;

    let healthy_backends = backends.iter().filter(|b| b.health_status == "healthy").count();
    let enabled_backends = backends.iter().filter(|b| b.enabled).count();
    let active_tasks = recent_tasks
        .iter()
        .filter(|t| matches!(t.status.as_str(), "queued" | "running"))
        .count();

    state.evict_expired_mcp_sessions(gw.session_ttl_secs);
    let active_mcp_sessions = state.mcp_sessions.len();

    Ok(ApiResponse::ok(json!({
        "gateway": {
            "mcp_endpoint": format!("{}/mcp", gw.public_base_url),
            "mcp_sse_endpoint": format!("{}/sse", gw.public_base_url),
            "skills_discovery_endpoint": format!("{}/api/public/skills", gw.public_base_url),
            "well_known_skills_endpoint": format!("{}/.well-known/agent-skills/index.json", gw.public_base_url),
            "enabled_protocols": McpProtocol::parse_enabled_list(&gw.enabled_protocols)
                .into_iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>(),
            "active_mcp_sessions": active_mcp_sessions,
            "is_plain_http": gw.public_base_url.starts_with("http://"),
            "require_mcp_token": gw.require_mcp_token,
            "admin_auth_enabled": true,
            "allowed_origins": gw.allowed_origins,
        },
        "stats": {
            "total_backends": backends.len(),
            "enabled_backends": enabled_backends,
            "healthy_backends": healthy_backends,
            "total_tools": tools.len(),
            "total_skills": skills.len(),
            "public_skills": skills.iter().filter(|s| s.enabled && s.visibility == "public").count(),
            "python_skills": skills.iter().filter(|s| s.has_python_scripts).count(),
            "total_24h_calls": total_24h,
            "ok_24h_calls": ok_24h,
            "avg_latency_ms": avg_latency_ms,
            "active_tasks": active_tasks,
        },
        "backends": backends,
        "recent_calls": recent_calls,
        "recent_tasks": recent_tasks,
    })))
}

async fn api_list_backends(State(state): State<AppState>) -> AppResult<Json<ApiResponse<Value>>> {
    let items = list_backends(&state).await.map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!(items)))
}

async fn api_create_backend(
    State(state): State<AppState>,
    Json(input): Json<UpsertBackendInput>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let created = upsert_backend(&state, input, true).await?;
    record_audit(
        &state.storage,
        "admin",
        "backend.create",
        "mcp_backend",
        &created.backend_id,
        &json!({ "display_name": created.display_name, "transport": created.transport_type }),
    )
    .await;
    Ok(ApiResponse::ok(json!(created)))
}

async fn api_update_backend(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
    Json(mut input): Json<UpsertBackendInput>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let requested_id = input.backend_id.trim().to_string();
    let mut renamed_from: Option<String> = None;
    if !requested_id.is_empty() && requested_id != backend_id {
        let migrated = migrate_backend_id(&state, &backend_id, &requested_id).await?;
        renamed_from = Some(backend_id);
        input.backend_id = migrated.backend_id;
    } else {
        input.backend_id = backend_id;
    }
    let updated = upsert_backend(&state, input, false).await?;
    record_audit(
        &state.storage,
        "admin",
        "backend.update",
        "mcp_backend",
        &updated.backend_id,
        &json!({ "display_name": updated.display_name, "renamed_from": renamed_from }),
    )
    .await;
    Ok(ApiResponse::ok(json!(updated)))
}

#[derive(Deserialize)]
struct ToggleBody {
    enabled: bool,
}

#[derive(Deserialize)]
struct TogglePassthroughBody {
    passthrough_instructions: bool,
}

#[derive(Deserialize)]
struct PreviewBackendPromptBody {
    name: String,
    #[serde(default)]
    arguments: Value,
}

#[derive(Deserialize)]
struct PreviewBackendResourceBody {
    uri: String,
}

async fn api_get_backend_detail(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let detail = get_backend_detail(&state, &backend_id).await?;
    Ok(ApiResponse::ok(json!(detail)))
}

async fn api_toggle_backend_passthrough(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
    Json(body): Json<TogglePassthroughBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let res = sqlx::query(
        "UPDATE mcp_backends SET passthrough_instructions = ?, updated_at = ? WHERE backend_id = ?",
    )
    .bind(i64::from(body.passthrough_instructions))
    .bind(Utc::now().to_rfc3339())
    .bind(&backend_id)
    .execute(&state.storage.pool)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("后端 `{backend_id}` 不存在")));
    }
    state.broadcast_mcp_notification("notifications/prompts/list_changed");
    state.broadcast_mcp_notification("notifications/resources/list_changed");
    record_audit(
        &state.storage,
        "admin",
        "backend.passthrough_toggle",
        "mcp_backend",
        &backend_id,
        &json!({ "passthrough_instructions": body.passthrough_instructions }),
    )
    .await;
    Ok(ApiResponse::ok(json!({
        "backend_id": backend_id,
        "passthrough_instructions": body.passthrough_instructions,
    })))
}

async fn api_toggle_backend_prompt(
    State(state): State<AppState>,
    Path((backend_id, prompt_id)): Path<(String, String)>,
    Json(body): Json<ToggleBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let res = sqlx::query(
        "UPDATE mcp_backend_prompts SET enabled = ? WHERE id = ? AND backend_id = ?",
    )
    .bind(i64::from(body.enabled))
    .bind(&prompt_id)
    .bind(&backend_id)
    .execute(&state.storage.pool)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("提示模板 `{prompt_id}` 不存在")));
    }
    state.broadcast_mcp_notification("notifications/prompts/list_changed");
    Ok(ApiResponse::ok(json!({
        "id": prompt_id,
        "backend_id": backend_id,
        "enabled": body.enabled,
    })))
}

async fn api_preview_backend_prompt(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
    Json(body): Json<PreviewBackendPromptBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let rendered =
        preview_backend_prompt_admin(&state, &backend_id, &body.name, &body.arguments).await?;
    Ok(ApiResponse::ok(rendered))
}

async fn api_preview_backend_resource(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
    Json(body): Json<PreviewBackendResourceBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let res = preview_backend_resource_admin(&state, &backend_id, &body.uri).await?;
    Ok(ApiResponse::ok(res))
}

async fn api_toggle_backend(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
    Json(body): Json<ToggleBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    sqlx::query("UPDATE mcp_backends SET enabled = ?, updated_at = ? WHERE backend_id = ?")
        .bind(i64::from(body.enabled))
        .bind(Utc::now().to_rfc3339())
        .bind(&backend_id)
        .execute(&state.storage.pool)
        .await?;
    state.broadcast_mcp_notification("notifications/tools/list_changed");
    state.broadcast_mcp_notification("notifications/prompts/list_changed");
    state.broadcast_mcp_notification("notifications/resources/list_changed");
    record_audit(
        &state.storage,
        "admin",
        "backend.toggle",
        "mcp_backend",
        &backend_id,
        &json!({ "enabled": body.enabled }),
    )
    .await;
    Ok(ApiResponse::ok(json!({ "backend_id": backend_id, "enabled": body.enabled })))
}

#[derive(Deserialize)]
struct ImpactQuery {
    new_backend_id: Option<String>,
}

async fn api_preview_backend_impact(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
    Query(q): Query<ImpactQuery>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let preview = preview_backend_impact(&state, &backend_id, q.new_backend_id.as_deref()).await?;
    Ok(ApiResponse::ok(json!(preview)))
}

#[derive(Deserialize)]
struct MigrateIdBody {
    new_backend_id: String,
}

async fn api_migrate_backend_id(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
    Json(body): Json<MigrateIdBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let updated = migrate_backend_id(&state, &backend_id, &body.new_backend_id).await?;
    record_audit(
        &state.storage,
        "admin",
        "backend.migrate_id",
        "mcp_backend",
        &updated.backend_id,
        &json!({ "from": backend_id, "to": updated.backend_id }),
    )
    .await;
    Ok(ApiResponse::ok(json!(updated)))
}

async fn api_delete_backend(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    delete_backend(&state, &backend_id).await?;
    record_audit(
        &state.storage,
        "admin",
        "backend.delete",
        "mcp_backend",
        &backend_id,
        &json!({}),
    )
    .await;
    Ok(ApiResponse::ok(json!({ "deleted": backend_id })))
}

async fn api_sync_backend_tools(
    State(state): State<AppState>,
    Path(backend_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let task = spawn_backend_sync_task(&state, &backend_id).await?;
    Ok(ApiResponse::ok(json!(task)))
}

async fn api_list_tools(State(state): State<AppState>) -> AppResult<Json<ApiResponse<Value>>> {
    let tools = list_aggregated_tools(&state, false)
        .await
        .map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!(tools)))
}

async fn api_toggle_tool(
    State(state): State<AppState>,
    Path(tool_id): Path<String>,
    Json(body): Json<ToggleBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    sqlx::query("UPDATE mcp_tools SET enabled = ? WHERE id = ?")
        .bind(i64::from(body.enabled))
        .bind(&tool_id)
        .execute(&state.storage.pool)
        .await?;
    state.broadcast_mcp_notification("notifications/tools/list_changed");
    Ok(ApiResponse::ok(json!({ "id": tool_id, "enabled": body.enabled })))
}

#[derive(Deserialize)]
struct UpdateToolDescBody {
    #[serde(default)]
    custom_description: String,
}

async fn api_update_tool_description(
    State(state): State<AppState>,
    Path(tool_id): Path<String>,
    Json(body): Json<UpdateToolDescBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let trimmed = body.custom_description.trim().to_string();
    let res = sqlx::query("UPDATE mcp_tools SET custom_description = ? WHERE id = ?")
        .bind(&trimmed)
        .bind(&tool_id)
        .execute(&state.storage.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("工具 `{tool_id}` 不存在")));
    }
    record_audit(
        &state.storage,
        "admin",
        "tool.update_description",
        "mcp_tool",
        &tool_id,
        &json!({ "has_custom_description": !trimmed.is_empty() }),
    )
    .await;
    state.broadcast_mcp_notification("notifications/tools/list_changed");
    Ok(ApiResponse::ok(json!({
        "id": tool_id,
        "custom_description": trimmed,
    })))
}

#[derive(Deserialize)]
struct TestToolCallBody {
    gateway_tool_name: String,
    #[serde(default)]
    arguments: Value,
}

async fn api_test_call_tool(
    State(state): State<AppState>,
    Json(body): Json<TestToolCallBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let req_id = format!("admin_test_{}", Uuid::new_v4().simple());
    match route_and_call_tool(
        &state,
        &body.gateway_tool_name,
        &body.arguments,
        &req_id,
        "admin-console-debugger",
        "2026-07-28",
    )
    .await
    {
        Ok(res) => Ok(ApiResponse::ok(json!({
            "request_id": req_id,
            "result": res
        }))),
        Err((code, msg)) => Err(AppError::BadRequest(format!("[JSON-RPC {code}] {msg}"))),
    }
}

async fn api_list_tool_calls(State(state): State<AppState>) -> AppResult<Json<ApiResponse<Value>>> {
    let logs = list_recent_tool_calls(&state, 100)
        .await
        .map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!(logs)))
}

async fn api_list_skills(State(state): State<AppState>) -> AppResult<Json<ApiResponse<Value>>> {
    let list = list_skills(&state).await.map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!(list)))
}

async fn api_get_skill(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let item = get_skill(&state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("技能 `{skill_id}` 不存在")))?;
    Ok(ApiResponse::ok(json!(item)))
}

async fn api_import_skill_upload(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> AppResult<Json<ApiResponse<Value>>> {
    let mut source_type = "local_file".to_string();
    let mut conflict_policy = "reject".to_string();
    let mut visibility = "public".to_string();
    let mut zip_payload: Option<(String, Vec<u8>)> = None;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut pending_rel_paths: Vec<String> = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("解析上传表单失败: {e}")))?
    {
        let field_name = field.name().unwrap_or("").to_string();
        match field_name.as_str() {
            "source_type" => {
                source_type = field.text().await.unwrap_or_else(|_| "local_file".to_string());
            }
            "conflict_policy" => {
                conflict_policy = field.text().await.unwrap_or_else(|_| "reject".to_string());
            }
            "visibility" => {
                visibility = field.text().await.unwrap_or_else(|_| "public".to_string());
            }
            "relative_path" => {
                if let Ok(p) = field.text().await {
                    pending_rel_paths.push(p);
                }
            }
            "archive" => {
                let fname = field.file_name().unwrap_or("skill.zip").to_string();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("读取归档失败: {e}")))?;
                zip_payload = Some((fname, bytes.to_vec()));
            }
            "files" | "file" => {
                let fallback_name = field.file_name().unwrap_or("SKILL.md").to_string();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("读取文件失败: {e}")))?;
                let idx = files.len();
                let rel = pending_rel_paths
                    .get(idx)
                    .cloned()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(fallback_name);
                if rel.to_ascii_lowercase().ends_with(".zip") && files.is_empty() && source_type == "local_file" {
                    zip_payload = Some((rel, bytes.to_vec()));
                } else {
                    files.push((rel, bytes.to_vec()));
                }
            }
            _ => {}
        }
    }

    let imported = if let Some((archive_name, zip_bytes)) = zip_payload {
        import_zip_archive(&state, &zip_bytes, &archive_name, &conflict_policy, &visibility).await?
    } else {
        import_uploaded_files(
            &state,
            files,
            &source_type,
            "browser-upload",
            &conflict_policy,
            &visibility,
        )
        .await?
    };

    for sk in &imported {
        record_audit(
            &state.storage,
            "admin",
            "skill.import",
            "skill",
            &sk.skill_id,
            &json!({ "source_type": sk.source_type, "version": sk.version }),
        )
        .await;
    }

    Ok(ApiResponse::ok(json!({
        "imported_count": imported.len(),
        "skills": imported,
    })))
}

#[derive(Deserialize)]
struct LocalDirImportBody {
    path: String,
    #[serde(default = "default_reject")]
    conflict_policy: String,
    #[serde(default = "default_public")]
    visibility: String,
}
fn default_reject() -> String {
    "reject".to_string()
}
fn default_public() -> String {
    "public".to_string()
}

async fn api_import_skill_local_dir(
    State(state): State<AppState>,
    Json(body): Json<LocalDirImportBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let imported = import_server_local_dir(
        &state,
        &body.path,
        &body.conflict_policy,
        &body.visibility,
    )
    .await?;
    Ok(ApiResponse::ok(json!({
        "imported_count": imported.len(),
        "skills": imported,
    })))
}

async fn api_import_skill_github(
    State(state): State<AppState>,
    Json(req): Json<GitHubImportRequest>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let task = spawn_github_import_task(&state, req).await?;
    Ok(ApiResponse::ok(json!(task)))
}

#[derive(Deserialize)]
struct UpdateSkillMetaBody {
    pub description: Option<String>,
    pub version: Option<String>,
    pub visibility: Option<String>,
    pub enabled: Option<bool>,
    pub env_strategy: Option<String>,
}

async fn api_update_skill_meta(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
    Json(body): Json<UpdateSkillMetaBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let cur = get_skill(&state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("技能 `{skill_id}` 不存在")))?;

    let desc = body.description.unwrap_or(cur.description);
    let ver = body.version.unwrap_or(cur.version);
    let vis = body.visibility.unwrap_or(cur.visibility);
    let en = body.enabled.unwrap_or(cur.enabled);
    let strat = body.env_strategy.unwrap_or(cur.env_strategy);

    sqlx::query(
        "UPDATE skills SET description = ?, version = ?, visibility = ?, enabled = ?, env_strategy = ?, updated_at = ? WHERE skill_id = ?",
    )
    .bind(desc.trim())
    .bind(ver.trim())
    .bind(vis.trim())
    .bind(i64::from(en))
    .bind(strat.trim())
    .bind(Utc::now().to_rfc3339())
    .bind(&skill_id)
    .execute(&state.storage.pool)
    .await?;

    let refreshed = revalidate_skill(&state, &skill_id).await?;
    Ok(ApiResponse::ok(json!(refreshed)))
}

#[derive(Deserialize)]
struct DeleteSkillQuery {
    #[serde(default)]
    delete_venv: bool,
}

async fn api_delete_skill(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
    Query(q): Query<DeleteSkillQuery>,
) -> AppResult<Json<ApiResponse<Value>>> {
    delete_skill(&state, &skill_id, q.delete_venv).await?;
    record_audit(
        &state.storage,
        "admin",
        "skill.delete",
        "skill",
        &skill_id,
        &json!({ "delete_venv": q.delete_venv }),
    )
    .await;
    Ok(ApiResponse::ok(json!({ "deleted": skill_id })))
}

async fn api_list_skill_files(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let files = list_skill_files(&state, &skill_id).await?;
    Ok(ApiResponse::ok(json!(files)))
}

#[derive(Deserialize)]
struct FileContentQuery {
    path: String,
}

async fn api_read_skill_file(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
    Query(q): Query<FileContentQuery>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let bytes = read_skill_file_content(&state, &skill_id, &q.path).await?;
    let content = String::from_utf8_lossy(&bytes).to_string();
    Ok(ApiResponse::ok(json!({
        "path": q.path,
        "size_bytes": bytes.len(),
        "content": content,
    })))
}

#[derive(Deserialize)]
struct WriteSkillFileBody {
    path: String,
    content: String,
}

async fn api_write_skill_file(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
    Json(body): Json<WriteSkillFileBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let updated = write_skill_file_content(&state, &skill_id, &body.path, &body.content).await?;
    record_audit(
        &state.storage,
        "admin",
        "skill.file_update",
        "skill",
        &skill_id,
        &json!({ "path": body.path, "bytes": body.content.len() }),
    )
    .await;
    Ok(ApiResponse::ok(json!(updated)))
}

async fn api_list_skill_versions(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let versions = list_skill_versions(&state, &skill_id)
        .await
        .map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!(versions)))
}

async fn api_revalidate_skill(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let updated = revalidate_skill(&state, &skill_id).await?;
    Ok(ApiResponse::ok(json!(updated)))
}

async fn api_check_github_diff(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let diff = check_github_skill_diff(&state, &skill_id).await?;
    Ok(ApiResponse::ok(json!(diff)))
}

async fn api_apply_github_update(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let cur = get_skill(&state, &skill_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("技能 `{skill_id}` 不存在")))?;
    if cur.source_type != "github" {
        return Err(AppError::BadRequest("仅支持更新 GitHub 来源技能".to_string()));
    }

    let req = GitHubImportRequest {
        repo_url: cur.source_uri,
        git_ref: cur.source_branch,
        subdir: cur.source_subdir,
        github_token: String::new(),
        conflict_policy: "overwrite".to_string(),
        visibility: Some(cur.visibility),
    };
    let task = spawn_github_import_task(&state, req).await?;
    Ok(ApiResponse::ok(json!(task)))
}

async fn api_export_skill_zip(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> AppResult<Response> {
    let zip_bytes = export_skill_zip(&state, &skill_id).await?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{skill_id}.zip\""),
            ),
        ],
        Body::from(zip_bytes),
    )
        .into_response())
}

async fn api_python_overview(State(state): State<AppState>) -> AppResult<Json<ApiResponse<Value>>> {
    let overview = probe_python_overview(&state)
        .await
        .map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!(overview)))
}

#[derive(Deserialize)]
struct InstallDepsBody {
    pub env_strategy: Option<String>,
}

async fn api_install_skill_deps(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
    Json(body): Json<InstallDepsBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let task = spawn_skill_deps_install_task(&state, &skill_id, body.env_strategy).await?;
    Ok(ApiResponse::ok(json!(task)))
}

#[derive(Deserialize)]
struct ExecuteScriptBody {
    pub script_path: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub stdin_text: Option<String>,
}

async fn api_execute_skill_script(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
    Json(body): Json<ExecuteScriptBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let outcome = execute_skill_script(
        &state,
        &skill_id,
        &body.script_path,
        &body.args,
        body.stdin_text.as_deref(),
    )
    .await?;
    record_audit(
        &state.storage,
        "admin",
        "skill.script_execute",
        "skill",
        &skill_id,
        &json!({
            "script": outcome.script_path,
            "exit_code": outcome.exit_code,
            "duration_ms": outcome.duration_ms,
            "timed_out": outcome.timed_out
        }),
    )
    .await;
    Ok(ApiResponse::ok(json!(outcome)))
}

#[derive(Deserialize)]
struct CleanupBody {
    #[serde(default = "default_dry_run")]
    pub dry_run: bool,
}
fn default_dry_run() -> bool {
    true
}

async fn api_cleanup_python_venvs(
    State(state): State<AppState>,
    Json(body): Json<CleanupBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let res = cleanup_orphan_venvs(&state, body.dry_run)
        .await
        .map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(res))
}

#[derive(Deserialize)]
struct TasksQuery {
    pub status: Option<String>,
    pub archived: Option<String>,
    pub limit: Option<i64>,
}

async fn api_list_tasks(
    State(state): State<AppState>,
    Query(q): Query<TasksQuery>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let list = list_tasks(
        &state,
        q.status.as_deref(),
        q.archived.as_deref(),
        q.limit.unwrap_or(100),
    )
    .await
    .map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!(list)))
}

#[derive(Deserialize)]
struct ArchiveTaskBody {
    #[serde(default = "default_archive_true")]
    pub archived: bool,
}
fn default_archive_true() -> bool {
    true
}

async fn api_archive_task(
    State(state): State<AppState>,
    Path(task_id): Path<String>,
    Json(body): Json<ArchiveTaskBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let existing = get_task(&state, &task_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("任务 `{task_id}` 不存在")))?;
    if body.archived && matches!(existing.status.as_str(), "queued" | "running") {
        return Err(AppError::BadRequest(
            "运行中或排队中的任务无法归档，请等待完成或先取消".to_string(),
        ));
    }
    let updated = archive_task(&state, &task_id, body.archived)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("任务 `{task_id}` 不存在")))?;
    Ok(ApiResponse::ok(json!(updated)))
}

async fn api_archive_completed_tasks(
    State(state): State<AppState>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let count = archive_completed_tasks(&state)
        .await
        .map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!({ "archived_count": count })))
}

async fn api_get_task(
    State(state): State<AppState>,
    Path(task_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let t = get_task(&state, &task_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("任务 `{task_id}` 不存在")))?;
    Ok(ApiResponse::ok(json!(t)))
}

async fn api_cancel_task(
    State(state): State<AppState>,
    Path(task_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let t = cancel_task(&state, &task_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("任务 `{task_id}` 不存在")))?;
    Ok(ApiResponse::ok(json!(t)))
}

async fn api_retry_task(
    State(state): State<AppState>,
    Path(task_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let prev = get_task(&state, &task_id)
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound(format!("任务 `{task_id}` 不存在")))?;

    if matches!(prev.status.as_str(), "queued" | "running") {
        return Err(AppError::Conflict("任务仍在运行中，请勿重复提交".to_string()));
    }
    if prev.status == "succeeded" {
        return Err(AppError::BadRequest("该任务已成功执行完成，无需重复运行".to_string()));
    }

    let new_task = match prev.task_type.as_str() {
        "backend_sync" => {
            let bid = prev
                .payload
                .get("backend_id")
                .and_then(|v| v.as_str())
                .unwrap_or(&prev.target_id);
            spawn_backend_sync_task(&state, bid).await?
        }
        "python_deps_install" => {
            let sid = prev
                .payload
                .get("skill_id")
                .and_then(|v| v.as_str())
                .unwrap_or(&prev.target_id);
            let strat = prev
                .payload
                .get("env_strategy")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            spawn_skill_deps_install_task(&state, sid, strat).await?
        }
        "github_skill_import" => {
            let req = GitHubImportRequest {
                repo_url: prev
                    .payload
                    .get("repo_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                git_ref: prev
                    .payload
                    .get("git_ref")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                subdir: prev
                    .payload
                    .get("subdir")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                github_token: String::new(),
                conflict_policy: prev
                    .payload
                    .get("conflict_policy")
                    .and_then(|v| v.as_str())
                    .unwrap_or("overwrite")
                    .to_string(),
                visibility: prev
                    .payload
                    .get("visibility")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            };
            spawn_github_import_task(&state, req).await?
        }
        other => {
            return Err(AppError::BadRequest(format!(
                "任务类型 `{other}` 不支持自动重试"
            )));
        }
    };

    Ok(ApiResponse::ok(json!(new_task)))
}

async fn api_tasks_sse(
    State(state): State<AppState>,
) -> Sse<impl futures::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.task_events_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| async move {
        match msg {
            Ok(data) => Some(Ok(Event::default().event("task_update").data(data))),
            Err(_) => None,
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn api_list_tokens(State(state): State<AppState>) -> AppResult<Json<ApiResponse<Value>>> {
    let tokens = list_api_tokens(&state.storage)
        .await
        .map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!(tokens)))
}

#[derive(Deserialize)]
struct CreateTokenBody {
    pub name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub allowed_skills: Vec<String>,
    #[serde(default)]
    pub note: String,
    pub expires_at: Option<String>,
}

async fn api_create_token(
    State(state): State<AppState>,
    Json(body): Json<CreateTokenBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    if body.name.trim().is_empty() {
        return Err(AppError::BadRequest("请填写客户端凭证名称".to_string()));
    }
    let scopes = if body.scopes.is_empty() {
        vec!["mcp:call".to_string(), "skills:read".to_string()]
    } else {
        body.scopes
    };
    let allowed_skills = if body.allowed_skills.is_empty() {
        vec!["*".to_string()]
    } else {
        body.allowed_skills
    };

    let (raw_token, prefix, hash) = CryptoService::generate_api_token();
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO api_tokens (id, name, token_prefix, token_hash, scopes_json, allowed_skills_json, note, enabled, expires_at, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?, ?)",
    )
    .bind(&id)
    .bind(body.name.trim())
    .bind(&prefix)
    .bind(&hash)
    .bind(serde_json::to_string(&scopes).unwrap_or_else(|_| "[]".to_string()))
    .bind(serde_json::to_string(&allowed_skills).unwrap_or_else(|_| "[\"*\"]".to_string()))
    .bind(body.note.trim())
    .bind(body.expires_at.filter(|s| !s.trim().is_empty()))
    .bind(&now)
    .execute(&state.storage.pool)
    .await?;

    record_audit(
        &state.storage,
        "admin",
        "token.create",
        "api_token",
        &id,
        &json!({ "name": body.name, "scopes": scopes }),
    )
    .await;

    Ok(ApiResponse::ok(json!({
        "id": id,
        "name": body.name,
        "token_prefix": prefix,
        "raw_token": raw_token,
        "scopes": scopes,
        "allowed_skills": allowed_skills,
        "created_at": now,
    })))
}

async fn api_toggle_token(
    State(state): State<AppState>,
    Path(token_id): Path<String>,
    Json(body): Json<ToggleBody>,
) -> AppResult<Json<ApiResponse<Value>>> {
    sqlx::query("UPDATE api_tokens SET enabled = ? WHERE id = ?")
        .bind(i64::from(body.enabled))
        .bind(&token_id)
        .execute(&state.storage.pool)
        .await?;
    Ok(ApiResponse::ok(json!({ "id": token_id, "enabled": body.enabled })))
}

async fn api_delete_token(
    State(state): State<AppState>,
    Path(token_id): Path<String>,
) -> AppResult<Json<ApiResponse<Value>>> {
    sqlx::query("DELETE FROM api_tokens WHERE id = ?")
        .bind(&token_id)
        .execute(&state.storage.pool)
        .await?;
    record_audit(
        &state.storage,
        "admin",
        "token.delete",
        "api_token",
        &token_id,
        &json!({}),
    )
    .await;
    Ok(ApiResponse::ok(json!({ "deleted": token_id })))
}

async fn api_list_audit_logs(State(state): State<AppState>) -> AppResult<Json<ApiResponse<Value>>> {
    let logs = list_audit_logs(&state.storage, 120)
        .await
        .map_err(AppError::Internal)?;
    Ok(ApiResponse::ok(json!(logs)))
}

#[derive(Deserialize)]
struct ChangePasswordInput {
    current_password: String,
    new_password: String,
}

async fn api_change_admin_password(
    State(state): State<AppState>,
    Json(input): Json<ChangePasswordInput>,
) -> AppResult<Response> {
    let current = input.current_password.trim();
    let next_pw = input.new_password.trim();
    if current.is_empty() {
        return Err(AppError::BadRequest("请输入当前管理员密码".to_string()));
    }
    if next_pw.chars().count() < 6 {
        return Err(AppError::BadRequest("新管理员密码长度不能少于 6 位".to_string()));
    }

    let auth_rec = load_or_init_admin_auth(&state.storage, &state.config)
        .await
        .map_err(AppError::Internal)?;
    let valid_current = auth_rec.verify_password(current)
        || (!state.config.admin_token.is_empty()
            && crate::common::error::constant_time_eq(
                current.as_bytes(),
                state.config.admin_token.as_bytes(),
            ));
    if !valid_current {
        return Err(AppError::Unauthorized("当前管理员密码不正确".to_string()));
    }

    let updated_rec = AdminAuthRecord::new_with_password(next_pw, false);
    save_admin_auth(&state.storage, &updated_rec)
        .await
        .map_err(AppError::Internal)?;

    let session_token = super::issue_admin_session_token(
        &state.config.master_key,
        &updated_rec.password_hash,
        super::ADMIN_SESSION_TTL_SECS,
    );
    let cookie = super::build_session_cookie(&session_token, super::ADMIN_SESSION_TTL_SECS);

    record_audit(
        &state.storage,
        "admin",
        "admin.auth.password_change",
        "system_config",
        KEY_ADMIN_AUTH,
        &json!({ "rotated": true }),
    )
    .await;

    let mut resp = ApiResponse::ok(json!({
        "updated": true,
        "session_token": session_token,
        "is_default_password": false,
    }))
    .into_response();
    if let Ok(hv) = axum::http::HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    Ok(resp)
}

async fn api_get_settings(State(state): State<AppState>) -> AppResult<Json<ApiResponse<Value>>> {
    let gw = load_gateway_settings(&state.storage).await;
    let py = load_python_settings(&state.storage).await;
    let is_default_password = load_or_init_admin_auth(&state.storage, &state.config)
        .await
        .map(|r| r.is_default_password)
        .unwrap_or(false);
    Ok(ApiResponse::ok(json!({
        "gateway": gw,
        "python": py,
        "data_dir": state.config.data_dir.to_string_lossy(),
        "admin_auth_enabled": true,
        "is_default_password": is_default_password,
        "default_gateway_instructions": DEFAULT_GATEWAY_INSTRUCTIONS,
    })))
}

async fn api_get_instructions_preview(
    State(state): State<AppState>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let gw = load_gateway_settings(&state.storage).await;
    let effective = super::mcp::build_effective_gateway_instructions(&state, &gw, None).await;
    Ok(ApiResponse::ok(json!({
        "effective_instructions": effective,
        "default_template": DEFAULT_GATEWAY_INSTRUCTIONS,
    })))
}

async fn api_save_gateway_settings(
    State(state): State<AppState>,
    Json(mut settings): Json<GatewaySettings>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let valid_protos: Vec<String> = McpProtocol::ALL
        .iter()
        .filter(|p| settings.enabled_protocols.iter().any(|s| s.trim() == p.as_str()))
        .map(|p| p.as_str().to_string())
        .collect();
    if valid_protos.is_empty() {
        return Err(AppError::BadRequest(
            "请至少启用一个对外支持的 MCP 协议版本".to_string(),
        ));
    }
    settings.enabled_protocols = valid_protos;
    settings.session_ttl_secs = settings.session_ttl_secs.clamp(60, 86_400 * 7);
    settings.public_base_url = settings.public_base_url.trim_end_matches('/').to_string();
    save_json_config(
        &state.storage,
        KEY_GATEWAY_SETTINGS,
        "MCP 网关多协议与安全配置",
        &settings,
    )
    .await
    .map_err(AppError::Internal)?;
    state.broadcast_mcp_notification("notifications/tools/list_changed");
    record_audit(
        &state.storage,
        "admin",
        "settings.gateway.save",
        "system_config",
        KEY_GATEWAY_SETTINGS,
        &json!({ "require_mcp_token": settings.require_mcp_token, "allow_http": settings.allow_http }),
    )
    .await;
    Ok(ApiResponse::ok(json!(settings)))
}

async fn api_save_python_settings(
    State(state): State<AppState>,
    Json(settings): Json<PythonRuntimeSettings>,
) -> AppResult<Json<ApiResponse<Value>>> {
    save_json_config(
        &state.storage,
        KEY_PYTHON_SETTINGS,
        "Python 3 技能运行环境策略",
        &settings,
    )
    .await
    .map_err(AppError::Internal)?;
    record_audit(
        &state.storage,
        "admin",
        "settings.python.save",
        "system_config",
        KEY_PYTHON_SETTINGS,
        &json!({ "default_env_strategy": settings.default_env_strategy }),
    )
    .await;
    Ok(ApiResponse::ok(json!(settings)))
}

async fn api_export_backup(
    State(state): State<AppState>,
    Json(req): Json<BackupExportRequest>,
) -> AppResult<Response> {
    let (filename, zip_bytes) = build_backup_bundle(&state, &req).await?;
    record_audit(
        &state.storage,
        "admin",
        "backup.export",
        "backup",
        &req.mode,
        &json!({ "filename": filename, "bytes": zip_bytes.len() }),
    )
    .await;

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        Body::from(zip_bytes),
    )
        .into_response())
}

async fn api_preview_backup(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> AppResult<Json<ApiResponse<Value>>> {
    let mut zip_bytes = Vec::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("解析表单失败: {e}")))?
    {
        if matches!(field.name(), Some("file") | Some("backup")) {
            zip_bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("读取文件失败: {e}")))?
                .to_vec();
        }
    }
    if zip_bytes.is_empty() {
        return Err(AppError::BadRequest("未接收到备份 ZIP 文件".to_string()));
    }
    let preview = preview_backup_bundle(&state, &zip_bytes).await?;
    Ok(ApiResponse::ok(json!(preview)))
}

async fn api_restore_backup(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> AppResult<Json<ApiResponse<Value>>> {
    let mut zip_bytes = Vec::new();
    let mut overwrite = false;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("解析表单失败: {e}")))?
    {
        match field.name() {
            Some("file") | Some("backup") => {
                zip_bytes = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("读取文件失败: {e}")))?
                    .to_vec();
            }
            Some("overwrite") => {
                let txt = field.text().await.unwrap_or_default();
                overwrite = matches!(txt.trim(), "true" | "1");
            }
            _ => {}
        }
    }
    if zip_bytes.is_empty() {
        return Err(AppError::BadRequest("未接收到备份 ZIP 文件".to_string()));
    }
    let result = restore_backup_bundle(&state, &zip_bytes, overwrite).await?;
    record_audit(
        &state.storage,
        "admin",
        "backup.restore",
        "backup",
        "bundle",
        &result,
    )
    .await;
    Ok(ApiResponse::ok(result))
}


async fn api_test_backend_connection(
    State(state): State<AppState>,
    Json(body): Json<UpsertBackendInput>,
) -> AppResult<Json<ApiResponse<Value>>> {
    let result = test_backend_connection(&state, body).await?;
    Ok(ApiResponse::ok(json!(result)))
}

async fn api_restart_server(
    State(state): State<AppState>,
) -> AppResult<Json<ApiResponse<Value>>> {
    record_audit(
        &state.storage,
        "admin",
        "system.restart",
        "system",
        "mcp-gateway-server",
        &json!({ "requested_at": Utc::now().to_rfc3339() }),
    )
    .await;

    let pool = state.storage.pool.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&pool)
            .await;
        pool.close().await;
        tracing::warn!("管理员触发网关服务重启，进程即将退出以由 systemd / 容器自动拉起");
        std::process::exit(0);
    });

    Ok(ApiResponse::ok(json!({
        "restarting": true,
        "message": "网关服务正在重启，预计 3~5 秒内恢复在线"
    })))
}
