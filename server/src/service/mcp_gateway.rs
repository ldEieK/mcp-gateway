use std::collections::HashMap;
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use uuid::Uuid;

use crate::{
    common::{
        crypto::redact_sensitive_json,
        error::{
            build_gateway_tool_name, split_gateway_tool_name, validate_backend_id, AppError,
            AppResult,
        },
    },
    domain::{AggregatedTool, McpBackend, ToolCallLog},
    service::tasks,
    state::AppState,
};

pub const SUPPORTED_MCP_VERSIONS: &[&str] = &[
    "2026-07-28",
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertBackendInput {
    pub backend_id: String,
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// "http" | "stdio"
    pub transport_type: String,
    #[serde(default)]
    pub endpoint_url: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Optional header value (e.g. "Bearer xxx"); empty keeps existing on update unless clear_auth=true
    #[serde(default)]
    pub auth_header: String,
    #[serde(default)]
    pub clear_auth: bool,
    #[serde(default)]
    pub custom_headers: HashMap<String, String>,
    #[serde(default)]
    pub clear_custom_headers: bool,
    #[serde(default)]
    pub env_vars: HashMap<String, String>,
    #[serde(default)]
    pub clear_env: bool,
    #[serde(default = "default_proto_ver")]
    pub protocol_version: String,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: i64,
    #[serde(default = "default_retries")]
    pub max_retries: i64,
    #[serde(default = "default_concurrency")]
    pub concurrency_limit: i64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_proto_ver() -> String {
    "2026-07-28".to_string()
}
fn default_timeout_ms() -> i64 {
    30_000
}
fn default_retries() -> i64 {
    1
}
fn default_concurrency() -> i64 {
    16
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredRawTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackendImpactPreview {
    pub backend_id: String,
    pub display_name: String,
    pub affected_tool_count: usize,
    pub affected_gateway_tools: Vec<String>,
    pub active_aliases: Vec<String>,
    pub renamed_preview: Vec<RenamedToolMapping>,
    pub warning: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenamedToolMapping {
    pub old_gateway_name: String,
    pub new_gateway_name: String,
}

pub async fn list_backends(state: &AppState) -> Result<Vec<McpBackend>> {
    let rows = sqlx::query(
        "SELECT b.*,
                (SELECT COUNT(*) FROM mcp_tools t WHERE t.backend_id = b.backend_id) AS tool_count
         FROM mcp_backends b
         ORDER BY b.created_at ASC",
    )
    .fetch_all(&state.storage.pool)
    .await?;

    let alias_rows = sqlx::query("SELECT old_backend_id, target_backend_id FROM backend_aliases")
        .fetch_all(&state.storage.pool)
        .await?;
    let mut alias_map: HashMap<String, Vec<String>> = HashMap::new();
    for ar in alias_rows {
        let old_id: String = ar.try_get("old_backend_id")?;
        let target: String = ar.try_get("target_backend_id")?;
        alias_map.entry(target).or_default().push(old_id);
    }

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let backend_id: String = r.try_get("backend_id")?;
        let tags_str: String = r.try_get("tags_json")?;
        let args_str: String = r.try_get("args_json")?;
        let auth_enc: String = r.try_get("auth_header_encrypted")?;
        let headers_enc: String = r
            .try_get::<String, _>("custom_headers_encrypted")
            .unwrap_or_default();
        let env_enc: String = r.try_get("env_encrypted")?;

        let mut custom_header_keys: Vec<String> = if headers_enc.is_empty() {
            Vec::new()
        } else {
            let plain = state
                .storage
                .crypto
                .decrypt_str(&headers_enc)
                .unwrap_or_default();
            serde_json::from_str::<HashMap<String, String>>(&plain)
                .map(|m| m.into_keys().collect())
                .unwrap_or_default()
        };
        if !auth_enc.is_empty()
            && !custom_header_keys
                .iter()
                .any(|k| k.eq_ignore_ascii_case("authorization"))
        {
            custom_header_keys.push("Authorization".to_string());
        }
        custom_header_keys.sort();

        out.push(McpBackend {
            display_name: r.try_get("display_name")?,
            description: r.try_get("description")?,
            tags: serde_json::from_str(&tags_str).unwrap_or_default(),
            transport_type: r.try_get("transport_type")?,
            endpoint_url: r.try_get("endpoint_url")?,
            command: r.try_get("command")?,
            args: serde_json::from_str(&args_str).unwrap_or_default(),
            has_auth_header: !auth_enc.is_empty()
                || custom_header_keys
                    .iter()
                    .any(|k| k.eq_ignore_ascii_case("authorization")),
            has_env_secrets: !env_enc.is_empty(),
            custom_header_keys,
            protocol_version: r.try_get("protocol_version")?,
            timeout_ms: r.try_get("timeout_ms")?,
            max_retries: r.try_get("max_retries")?,
            concurrency_limit: r.try_get("concurrency_limit")?,
            enabled: r.try_get::<i64, _>("enabled")? != 0,
            health_status: r.try_get("health_status")?,
            last_connected_at: r.try_get("last_connected_at")?,
            last_synced_at: r.try_get("last_synced_at")?,
            last_error: r.try_get("last_error")?,
            tool_count: r.try_get("tool_count")?,
            alias_from: alias_map.remove(&backend_id).unwrap_or_default(),
            created_at: r.try_get("created_at")?,
            updated_at: r.try_get("updated_at")?,
            backend_id,
        });
    }
    Ok(out)
}

pub async fn upsert_backend(
    state: &AppState,
    input: UpsertBackendInput,
    is_create: bool,
) -> AppResult<McpBackend> {
    let backend_id = validate_backend_id(&input.backend_id)?;
    if input.display_name.trim().is_empty() {
        return Err(AppError::BadRequest("请填写后端显示名称".to_string()));
    }
    let transport = input.transport_type.trim().to_ascii_lowercase();
    if transport != "http" && transport != "stdio" {
        return Err(AppError::BadRequest(
            "连接方式仅支持 http（远程 Streamable HTTP MCP）或 stdio（本地进程 MCP）".to_string(),
        ));
    }
    if transport == "http" && input.endpoint_url.trim().is_empty() {
        return Err(AppError::BadRequest(
            "HTTP MCP 后端必须填写 Endpoint URL（例如 http://127.0.0.1:3001/mcp）".to_string(),
        ));
    }
    if transport == "stdio" && input.command.trim().is_empty() {
        return Err(AppError::BadRequest(
            "stdio MCP 后端必须填写启动命令（例如 npx 或 python3）".to_string(),
        ));
    }

    let existing = sqlx::query(
        "SELECT auth_header_encrypted, custom_headers_encrypted, env_encrypted FROM mcp_backends WHERE backend_id = ?",
    )
    .bind(&backend_id)
    .fetch_optional(&state.storage.pool)
    .await?;

    if is_create && existing.is_some() {
        return Err(AppError::Conflict(format!(
            "后端 ID `{backend_id}` 已存在，请更换唯一标识"
        )));
    }
    if !is_create && existing.is_none() {
        return Err(AppError::NotFound(format!("后端 `{backend_id}` 不存在")));
    }

    // Check collision against active alias names
    let alias_hit: Option<(String,)> =
        sqlx::query_as("SELECT target_backend_id FROM backend_aliases WHERE old_backend_id = ?")
            .bind(&backend_id)
            .fetch_optional(&state.storage.pool)
            .await?;
    if let Some((target,)) = alias_hit {
        if target != backend_id {
            return Err(AppError::Conflict(format!(
                "`{backend_id}` 当前正作为后端 `{target}` 的兼容迁移别名使用"
            )));
        }
    }

    let (prev_auth, prev_headers, prev_env) = match existing {
        Some(r) => (
            r.try_get::<String, _>("auth_header_encrypted")
                .unwrap_or_default(),
            r.try_get::<String, _>("custom_headers_encrypted")
                .unwrap_or_default(),
            r.try_get::<String, _>("env_encrypted").unwrap_or_default(),
        ),
        None => (String::new(), String::new(), String::new()),
    };

    let auth_enc = if input.clear_auth {
        String::new()
    } else if !input.auth_header.trim().is_empty() {
        state
            .storage
            .crypto
            .encrypt_str(input.auth_header.trim())
            .map_err(AppError::Internal)?
    } else {
        prev_auth
    };

    let cleaned_headers: HashMap<String, String> = input
        .custom_headers
        .iter()
        .filter_map(|(k, v)| {
            let kt = k.trim();
            let vt = v.trim();
            if kt.is_empty() || vt.is_empty() {
                None
            } else {
                Some((kt.to_string(), vt.to_string()))
            }
        })
        .collect();

    let headers_enc = if input.clear_custom_headers {
        String::new()
    } else if !cleaned_headers.is_empty() {
        let s = serde_json::to_string(&cleaned_headers).unwrap_or_else(|_| "{}".to_string());
        state
            .storage
            .crypto
            .encrypt_str(&s)
            .map_err(AppError::Internal)?
    } else {
        prev_headers
    };

    let env_enc = if input.clear_env {
        String::new()
    } else if !input.env_vars.is_empty() {
        let s = serde_json::to_string(&input.env_vars).unwrap_or_else(|_| "{}".to_string());
        state
            .storage
            .crypto
            .encrypt_str(&s)
            .map_err(AppError::Internal)?
    } else {
        prev_env
    };

    let now = Utc::now().to_rfc3339();
    let timeout_ms = input.timeout_ms.clamp(1000, 300_000);
    let max_retries = input.max_retries.clamp(0, 5);
    let concurrency = input.concurrency_limit.clamp(1, 256);

    sqlx::query(
        "INSERT INTO mcp_backends (
            backend_id, display_name, description, tags_json, transport_type,
            endpoint_url, command, args_json, env_encrypted, auth_header_encrypted, custom_headers_encrypted,
            protocol_version, timeout_ms, max_retries, concurrency_limit,
            enabled, health_status, last_error, created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'unknown', '', ?, ?)
         ON CONFLICT(backend_id) DO UPDATE SET
            display_name = excluded.display_name,
            description = excluded.description,
            tags_json = excluded.tags_json,
            transport_type = excluded.transport_type,
            endpoint_url = excluded.endpoint_url,
            command = excluded.command,
            args_json = excluded.args_json,
            env_encrypted = excluded.env_encrypted,
            auth_header_encrypted = excluded.auth_header_encrypted,
            custom_headers_encrypted = excluded.custom_headers_encrypted,
            protocol_version = excluded.protocol_version,
            timeout_ms = excluded.timeout_ms,
            max_retries = excluded.max_retries,
            concurrency_limit = excluded.concurrency_limit,
            enabled = excluded.enabled,
            updated_at = excluded.updated_at",
    )
    .bind(&backend_id)
    .bind(input.display_name.trim())
    .bind(input.description.trim())
    .bind(serde_json::to_string(&input.tags).unwrap_or_else(|_| "[]".to_string()))
    .bind(&transport)
    .bind(input.endpoint_url.trim())
    .bind(input.command.trim())
    .bind(serde_json::to_string(&input.args).unwrap_or_else(|_| "[]".to_string()))
    .bind(&env_enc)
    .bind(&auth_enc)
    .bind(&headers_enc)
    .bind(input.protocol_version.trim())
    .bind(timeout_ms)
    .bind(max_retries)
    .bind(concurrency)
    .bind(i64::from(input.enabled))
    .bind(&now)
    .bind(&now)
    .execute(&state.storage.pool)
    .await?;

    state.refresh_backend_semaphore(&backend_id, concurrency as usize);

    let all = list_backends(state).await.map_err(AppError::Internal)?;
    all.into_iter()
        .find(|b| b.backend_id == backend_id)
        .ok_or_else(|| AppError::NotFound(backend_id))
}

pub async fn preview_backend_impact(
    state: &AppState,
    backend_id: &str,
    new_backend_id: Option<&str>,
) -> AppResult<BackendImpactPreview> {
    let backend_row =
        sqlx::query("SELECT display_name FROM mcp_backends WHERE backend_id = ?")
            .bind(backend_id)
            .fetch_optional(&state.storage.pool)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("后端 `{backend_id}` 不存在")))?;
    let display_name: String = backend_row.try_get("display_name")?;

    let tool_rows = sqlx::query(
        "SELECT original_name, gateway_name FROM mcp_tools WHERE backend_id = ? ORDER BY gateway_name ASC",
    )
    .bind(backend_id)
    .fetch_all(&state.storage.pool)
    .await?;

    let alias_rows =
        sqlx::query("SELECT old_backend_id FROM backend_aliases WHERE target_backend_id = ?")
            .bind(backend_id)
            .fetch_all(&state.storage.pool)
            .await?;
    let active_aliases: Vec<String> = alias_rows
        .into_iter()
        .filter_map(|r| r.try_get::<String, _>("old_backend_id").ok())
        .collect();

    let mut affected_gateway_tools = Vec::with_capacity(tool_rows.len());
    let mut renamed_preview = Vec::new();
    let validated_new = match new_backend_id.filter(|s| !s.trim().is_empty()) {
        Some(raw_new) => Some(validate_backend_id(raw_new)?),
        None => None,
    };

    for r in tool_rows {
        let orig: String = r.try_get("original_name")?;
        let gw: String = r.try_get("gateway_name")?;
        if let Some(ref nid) = validated_new {
            renamed_preview.push(RenamedToolMapping {
                old_gateway_name: gw.clone(),
                new_gateway_name: build_gateway_tool_name(nid, &orig),
            });
        }
        affected_gateway_tools.push(gw);
    }

    let warning = if let Some(nid) = validated_new {
        format!(
            "将后端 ID 从 `{backend_id}` 变更为 `{nid}` 会影响 {} 个对外 MCP 工具前缀。建议勾选保留旧前缀兼容别名，避免现有客户端配置突然失效。",
            affected_gateway_tools.len()
        )
    } else {
        format!(
            "删除后端 `{backend_id}`（{}）将移除 {} 个聚合工具（及 {} 个兼容别名），所有绑定该前缀的客户端调用将立即返回工具不存在。",
            display_name,
            affected_gateway_tools.len(),
            active_aliases.len()
        )
    };

    Ok(BackendImpactPreview {
        backend_id: backend_id.to_string(),
        display_name,
        affected_tool_count: affected_gateway_tools.len(),
        affected_gateway_tools,
        active_aliases,
        renamed_preview,
        warning,
    })
}

pub async fn migrate_backend_id(
    state: &AppState,
    old_id: &str,
    new_id_raw: &str,
    keep_compat_alias: bool,
) -> AppResult<McpBackend> {
    let new_id = validate_backend_id(new_id_raw)?;
    if old_id == new_id {
        return Err(AppError::BadRequest("新旧 backend_id 相同".to_string()));
    }

    let exists_new: Option<(String,)> =
        sqlx::query_as("SELECT backend_id FROM mcp_backends WHERE backend_id = ?")
            .bind(&new_id)
            .fetch_optional(&state.storage.pool)
            .await?;
    if exists_new.is_some() {
        return Err(AppError::Conflict(format!("目标 ID `{new_id}` 已存在")));
    }

    let row = sqlx::query("SELECT * FROM mcp_backends WHERE backend_id = ?")
        .bind(old_id)
        .fetch_optional(&state.storage.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("后端 `{old_id}` 不存在")))?;

    let now = Utc::now().to_rfc3339();
    let mut tx = state.storage.pool.begin().await?;

    sqlx::query(
        "INSERT INTO mcp_backends (
            backend_id, display_name, description, tags_json, transport_type,
            endpoint_url, command, args_json, env_encrypted, auth_header_encrypted, custom_headers_encrypted,
            protocol_version, timeout_ms, max_retries, concurrency_limit,
            enabled, health_status, last_connected_at, last_synced_at, last_error,
            created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&new_id)
    .bind(row.try_get::<String, _>("display_name")?)
    .bind(row.try_get::<String, _>("description")?)
    .bind(row.try_get::<String, _>("tags_json")?)
    .bind(row.try_get::<String, _>("transport_type")?)
    .bind(row.try_get::<String, _>("endpoint_url")?)
    .bind(row.try_get::<String, _>("command")?)
    .bind(row.try_get::<String, _>("args_json")?)
    .bind(row.try_get::<String, _>("env_encrypted")?)
    .bind(row.try_get::<String, _>("auth_header_encrypted")?)
    .bind(row.try_get::<String, _>("custom_headers_encrypted").unwrap_or_default())
    .bind(row.try_get::<String, _>("protocol_version")?)
    .bind(row.try_get::<i64, _>("timeout_ms")?)
    .bind(row.try_get::<i64, _>("max_retries")?)
    .bind(row.try_get::<i64, _>("concurrency_limit")?)
    .bind(row.try_get::<i64, _>("enabled")?)
    .bind(row.try_get::<String, _>("health_status")?)
    .bind(row.try_get::<Option<String>, _>("last_connected_at")?)
    .bind(row.try_get::<Option<String>, _>("last_synced_at")?)
    .bind(row.try_get::<String, _>("last_error")?)
    .bind(row.try_get::<String, _>("created_at")?)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let tools = sqlx::query("SELECT id, original_name, description, input_schema_json, enabled, synced_at FROM mcp_tools WHERE backend_id = ?")
        .bind(old_id)
        .fetch_all(&mut *tx)
        .await?;

    for t in tools {
        let orig: String = t.try_get("original_name")?;
        let new_gw = build_gateway_tool_name(&new_id, &orig);
        sqlx::query(
            "INSERT INTO mcp_tools (id, backend_id, original_name, gateway_name, description, input_schema_json, enabled, synced_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&new_id)
        .bind(&orig)
        .bind(&new_gw)
        .bind(t.try_get::<String, _>("description")?)
        .bind(t.try_get::<String, _>("input_schema_json")?)
        .bind(t.try_get::<i64, _>("enabled")?)
        .bind(t.try_get::<String, _>("synced_at")?)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE backend_aliases SET target_backend_id = ? WHERE target_backend_id = ?")
        .bind(&new_id)
        .bind(old_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM backend_aliases WHERE old_backend_id = ?")
        .bind(&new_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM mcp_backends WHERE backend_id = ?")
        .bind(old_id)
        .execute(&mut *tx)
        .await?;

    if keep_compat_alias {
        sqlx::query(
            "INSERT OR REPLACE INTO backend_aliases (old_backend_id, target_backend_id, expires_at, created_at)
             VALUES (?, ?, NULL, ?)",
        )
        .bind(old_id)
        .bind(&new_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query("DELETE FROM backend_aliases WHERE target_backend_id = ? OR old_backend_id = ?")
            .bind(&new_id)
            .bind(old_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;

    let all = list_backends(state).await.map_err(AppError::Internal)?;
    all.into_iter()
        .find(|b| b.backend_id == new_id)
        .ok_or_else(|| AppError::NotFound(new_id))
}

pub async fn delete_backend(state: &AppState, backend_id: &str) -> AppResult<()> {
    let res = sqlx::query("DELETE FROM mcp_backends WHERE backend_id = ?")
        .bind(backend_id)
        .execute(&state.storage.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("后端 `{backend_id}` 不存在")));
    }
    state.backend_semaphores.remove(backend_id);
    Ok(())
}

pub async fn list_aggregated_tools(
    state: &AppState,
    only_enabled_backends: bool,
) -> Result<Vec<AggregatedTool>> {
    let sql = if only_enabled_backends {
        "SELECT t.*, b.display_name AS backend_display_name, b.health_status AS backend_health
         FROM mcp_tools t
         JOIN mcp_backends b ON b.backend_id = t.backend_id
         WHERE b.enabled = 1 AND t.enabled = 1
         ORDER BY t.gateway_name ASC"
    } else {
        "SELECT t.*, b.display_name AS backend_display_name, b.health_status AS backend_health
         FROM mcp_tools t
         JOIN mcp_backends b ON b.backend_id = t.backend_id
         ORDER BY t.gateway_name ASC"
    };

    let rows = sqlx::query(sql).fetch_all(&state.storage.pool).await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let schema_str: String = r.try_get("input_schema_json")?;
        out.push(AggregatedTool {
            id: r.try_get("id")?,
            backend_id: r.try_get("backend_id")?,
            backend_display_name: r.try_get("backend_display_name")?,
            backend_health: r.try_get("backend_health")?,
            original_name: r.try_get("original_name")?,
            gateway_name: r.try_get("gateway_name")?,
            description: r.try_get("description")?,
            input_schema: serde_json::from_str(&schema_str)
                .unwrap_or_else(|_| json!({"type":"object","properties":{}})),
            enabled: r.try_get::<i64, _>("enabled")? != 0,
            synced_at: r.try_get("synced_at")?,
        });
    }
    Ok(out)
}

/// Spawns a persistent background task that tests connection to a backend and syncs its tool list,
/// verifying normalized tool-name collisions before committing.
pub async fn spawn_backend_sync_task(
    state: &AppState,
    backend_id: &str,
) -> AppResult<crate::domain::BackgroundTask> {
    let row = sqlx::query("SELECT display_name FROM mcp_backends WHERE backend_id = ?")
        .bind(backend_id)
        .fetch_optional(&state.storage.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("后端 `{backend_id}` 不存在")))?;
    let display_name: String = row.try_get("display_name")?;

    let task = tasks::create_task(
        state,
        "backend_sync",
        backend_id,
        &format!("MCP 后端 · {display_name}"),
        "准备探测后端连接并同步工具清单",
        true,
        true,
        &json!({ "backend_id": backend_id }),
    )
    .await
    .map_err(AppError::Internal)?;

    let st = state.clone();
    let bid = backend_id.to_string();
    let tid = task.id.clone();

    tokio::spawn(async move {
        let _ = run_backend_sync(&st, &bid, &tid).await;
    });

    Ok(task)
}

pub async fn run_backend_sync(state: &AppState, backend_id: &str, task_id: &str) -> Result<()> {
    tasks::update_task_stage(
        state,
        task_id,
        "running",
        "connecting",
        "正在协商 MCP 协议并测试后端连通性...",
        None,
        0,
        0,
        backend_id,
        Some("开始发起 MCP initialize 与 tools/list 请求"),
    )
    .await?;

    match discover_backend_tools_live(state, backend_id).await {
        Ok((server_info, raw_tools)) => {
            if tasks::is_task_cancelled(state, task_id) {
                return Ok(());
            }

            tasks::update_task_stage(
                state,
                task_id,
                "running",
                "validating_namespace",
                &format!("已发现 {} 个原始工具，正在校验命名空间冲突...", raw_tools.len()),
                None,
                0,
                raw_tools.len() as i64,
                backend_id,
                Some(&format!("远端服务标识：{server_info}")),
            )
            .await?;

            // Detect normalized tool name collision within this backend!
            let mut seen_gateway_names: HashMap<String, String> = HashMap::new();
            for tool in &raw_tools {
                let gw_name = build_gateway_tool_name(backend_id, &tool.name);
                if let Some(prev_orig) = seen_gateway_names.insert(gw_name.clone(), tool.name.clone())
                {
                    let err_msg = format!(
                        "规范化命名冲突：后端 `{backend_id}` 的原始工具 `{prev_orig}` 与 `{}` 规范化后均映射为 `{gw_name}`，已拒绝静默覆盖",
                        tool.name
                    );
                    mark_backend_health(state, backend_id, "degraded", &err_msg).await?;
                    tasks::finish_task_failed(state, task_id, "工具命名空间冲突检测未通过", &err_msg)
                        .await?;
                    return Err(anyhow!(err_msg));
                }
            }

            let _ = tasks::update_task_stage(
                state,
                task_id,
                "running",
                "indexing",
                &format!("正在批量写入 {} 个网关工具路由...", raw_tools.len()),
                Some(70),
                0,
                raw_tools.len() as i64,
                "",
                None,
            )
            .await;

            let now = Utc::now().to_rfc3339();
            let mut tx = state.storage.pool.begin().await?;
            sqlx::query("DELETE FROM mcp_tools WHERE backend_id = ?")
                .bind(backend_id)
                .execute(&mut *tx)
                .await?;

            for tool in &raw_tools {
                let gw_name = build_gateway_tool_name(backend_id, &tool.name);
                sqlx::query(
                    "INSERT INTO mcp_tools (id, backend_id, original_name, gateway_name, description, input_schema_json, enabled, synced_at)
                     VALUES (?, ?, ?, ?, ?, ?, 1, ?)",
                )
                .bind(Uuid::new_v4().to_string())
                .bind(backend_id)
                .bind(&tool.name)
                .bind(&gw_name)
                .bind(&tool.description)
                .bind(serde_json::to_string(&tool.input_schema).unwrap_or_else(|_| "{}".to_string()))
                .bind(&now)
                .execute(&mut *tx)
                .await?;
            }

            sqlx::query(
                "UPDATE mcp_backends
                 SET health_status = 'healthy',
                     last_connected_at = ?,
                     last_synced_at = ?,
                     last_error = '',
                     updated_at = ?
                 WHERE backend_id = ?",
            )
            .bind(&now)
            .bind(&now)
            .bind(&now)
            .bind(backend_id)
            .execute(&mut *tx)
            .await?;

            tx.commit().await?;

            tasks::finish_task_succeeded(
                state,
                task_id,
                &format!(
                    "连接正常（{}），成功同步 {} 个工具至前缀 `{}_*`",
                    server_info,
                    raw_tools.len(),
                    backend_id
                ),
            )
            .await?;
            Ok(())
        }
        Err(e) => {
            let err_str = e.to_string();
            mark_backend_health(state, backend_id, "offline", &err_str).await?;
            tasks::finish_task_failed(state, task_id, "后端连接或工具发现失败", &err_str).await?;
            Err(e)
        }
    }
}

async fn mark_backend_health(
    state: &AppState,
    backend_id: &str,
    health: &str,
    err_msg: &str,
) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "UPDATE mcp_backends SET health_status = ?, last_error = ?, updated_at = ? WHERE backend_id = ?",
    )
    .bind(health)
    .bind(err_msg)
    .bind(&now)
    .bind(backend_id)
    .execute(&state.storage.pool)
    .await?;
    Ok(())
}

#[allow(dead_code)]
struct BackendConnConfig {
    backend_id: String,
    transport_type: String,
    endpoint_url: String,
    command: String,
    args: Vec<String>,
    auth_header: String,
    custom_headers: HashMap<String, String>,
    env_vars: HashMap<String, String>,
    protocol_version: String,
    timeout_ms: u64,
    concurrency_limit: usize,
    enabled: bool,
}

async fn load_backend_conn_config(state: &AppState, backend_id: &str) -> Result<BackendConnConfig> {
    let row = sqlx::query("SELECT * FROM mcp_backends WHERE backend_id = ?")
        .bind(backend_id)
        .fetch_optional(&state.storage.pool)
        .await?
        .ok_or_else(|| anyhow!("后端 `{backend_id}` 不存在"))?;

    let auth_enc: String = row.try_get("auth_header_encrypted")?;
    let headers_enc: String = row
        .try_get::<String, _>("custom_headers_encrypted")
        .unwrap_or_default();
    let env_enc: String = row.try_get("env_encrypted")?;
    let args_str: String = row.try_get("args_json")?;

    let auth_header = state.storage.crypto.decrypt_str(&auth_enc).unwrap_or_default();
    let custom_headers: HashMap<String, String> = if headers_enc.is_empty() {
        HashMap::new()
    } else {
        let plain = state.storage.crypto.decrypt_str(&headers_enc).unwrap_or_default();
        serde_json::from_str(&plain).unwrap_or_default()
    };
    let env_vars: HashMap<String, String> = if env_enc.is_empty() {
        HashMap::new()
    } else {
        let plain = state.storage.crypto.decrypt_str(&env_enc).unwrap_or_default();
        serde_json::from_str(&plain).unwrap_or_default()
    };

    Ok(BackendConnConfig {
        backend_id: row.try_get("backend_id")?,
        transport_type: row.try_get("transport_type")?,
        endpoint_url: row.try_get("endpoint_url")?,
        command: row.try_get("command")?,
        args: serde_json::from_str(&args_str).unwrap_or_default(),
        auth_header,
        custom_headers,
        env_vars,
        protocol_version: row.try_get("protocol_version")?,
        timeout_ms: (row.try_get::<i64, _>("timeout_ms")?.max(1000)) as u64,
        concurrency_limit: (row.try_get::<i64, _>("concurrency_limit")?.max(1)) as usize,
        enabled: row.try_get::<i64, _>("enabled")? != 0,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct TestBackendResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub protocol_version: String,
    pub server_info: String,
    pub tool_count: usize,
    pub sample_tools: Vec<String>,
    pub error: Option<String>,
}

pub async fn test_backend_connection(
    state: &AppState,
    input: UpsertBackendInput,
) -> AppResult<TestBackendResult> {
    let transport = input.transport_type.trim().to_ascii_lowercase();
    if transport != "http" && transport != "stdio" {
        return Err(AppError::BadRequest(
            "连接方式仅支持 http 或 stdio".to_string(),
        ));
    }
    if transport == "http" && input.endpoint_url.trim().is_empty() {
        return Err(AppError::BadRequest("请先填写 HTTP MCP Endpoint URL".to_string()));
    }
    if transport == "stdio" && input.command.trim().is_empty() {
        return Err(AppError::BadRequest("请先填写 stdio 启动命令".to_string()));
    }

    // If editing an existing backend and secrets were left blank, reuse stored encrypted headers/env
    let mut auth_header = input.auth_header.trim().to_string();
    let mut custom_headers: HashMap<String, String> = input
        .custom_headers
        .iter()
        .filter_map(|(k, v)| {
            let kt = k.trim();
            let vt = v.trim();
            if kt.is_empty() || vt.is_empty() {
                None
            } else {
                Some((kt.to_string(), vt.to_string()))
            }
        })
        .collect();
    let mut env_vars = input.env_vars.clone();

    let bid = input.backend_id.trim();
    if !bid.is_empty() && !input.clear_custom_headers && custom_headers.is_empty() && auth_header.is_empty() {
        if let Ok(existing) = load_backend_conn_config(state, bid).await {
            if !input.clear_auth {
                auth_header = existing.auth_header;
            }
            custom_headers = existing.custom_headers;
            if env_vars.is_empty() && !input.clear_env {
                env_vars = existing.env_vars;
            }
        }
    }

    let cfg = BackendConnConfig {
        backend_id: if bid.is_empty() { "preview".to_string() } else { bid.to_string() },
        transport_type: transport,
        endpoint_url: input.endpoint_url.trim().to_string(),
        command: input.command.trim().to_string(),
        args: input.args.clone(),
        auth_header,
        custom_headers,
        env_vars,
        protocol_version: input.protocol_version.trim().to_string(),
        timeout_ms: input.timeout_ms.clamp(1000, 60_000) as u64,
        concurrency_limit: input.concurrency_limit.clamp(1, 256) as usize,
        enabled: true,
    };

    let started = Instant::now();
    let outcome = if cfg.transport_type == "stdio" {
        discover_stdio_backend(&cfg).await
    } else {
        discover_http_backend(state, &cfg).await
    };
    let latency_ms = started.elapsed().as_millis() as u64;

    match outcome {
        Ok((server_info, tools)) => Ok(TestBackendResult {
            ok: true,
            latency_ms,
            protocol_version: cfg.protocol_version,
            server_info,
            tool_count: tools.len(),
            sample_tools: tools.iter().take(8).map(|t| t.name.clone()).collect(),
            error: None,
        }),
        Err(err) => Ok(TestBackendResult {
            ok: false,
            latency_ms,
            protocol_version: cfg.protocol_version,
            server_info: String::new(),
            tool_count: 0,
            sample_tools: Vec::new(),
            error: Some(err.to_string()),
        }),
    }
}

pub async fn discover_backend_tools_live(
    state: &AppState,
    backend_id: &str,
) -> Result<(String, Vec<DiscoveredRawTool>)> {
    let cfg = load_backend_conn_config(state, backend_id).await?;
    if cfg.transport_type == "stdio" {
        discover_stdio_backend(&cfg).await
    } else {
        discover_http_backend(state, &cfg).await
    }
}

async fn discover_http_backend(
    state: &AppState,
    cfg: &BackendConnConfig,
) -> Result<(String, Vec<DiscoveredRawTool>)> {
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": cfg.protocol_version,
            "capabilities": {},
            "clientInfo": {
                "name": "mcp-gateway",
                "version": "0.1.0"
            }
        }
    });

    let (init_val, session_id) = send_http_jsonrpc(state, cfg, &init_req, None).await?;
    if let Some(err) = init_val.get("error") {
        return Err(anyhow!("后端 initialize 返回错误: {}", err));
    }

    let server_info = init_val
        .pointer("/result/serverInfo/name")
        .and_then(|v| v.as_str())
        .map(|name| {
            let ver = init_val
                .pointer("/result/serverInfo/version")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            format!("{name}@{ver}")
        })
        .unwrap_or_else(|| "http-mcp-server".to_string());

    // Best-effort initialized notification for legacy stateful servers
    let notif = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let _ = send_http_jsonrpc(state, cfg, &notif, session_id.as_deref()).await;

    let mut all_tools = Vec::new();
    let mut cursor: Option<String> = None;

    for page in 0..20 {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let list_req = json!({
            "jsonrpc": "2.0",
            "id": 2 + page,
            "method": "tools/list",
            "params": params
        });
        let (list_val, _) = send_http_jsonrpc(state, cfg, &list_req, session_id.as_deref()).await?;
        if let Some(err) = list_val.get("error") {
            return Err(anyhow!("后端 tools/list 返回错误: {}", err));
        }
        if let Some(arr) = list_val.pointer("/result/tools").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(name) = item.get("name").and_then(|n| n.as_str()) {
                    all_tools.push(DiscoveredRawTool {
                        name: name.to_string(),
                        description: item
                            .get("description")
                            .and_then(|d| d.as_str())
                            .unwrap_or("")
                            .to_string(),
                        input_schema: item
                            .get("inputSchema")
                            .cloned()
                            .unwrap_or_else(|| json!({"type":"object","properties":{}})),
                    });
                }
            }
        }
        cursor = list_val
            .pointer("/result/nextCursor")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        if cursor.is_none() {
            break;
        }
    }

    Ok((server_info, all_tools))
}

async fn send_http_jsonrpc(
    state: &AppState,
    cfg: &BackendConnConfig,
    payload: &Value,
    session_id: Option<&str>,
) -> Result<(Value, Option<String>)> {
    let mut req = state
        .http_client
        .post(&cfg.endpoint_url)
        .timeout(Duration::from_millis(cfg.timeout_ms))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", &cfg.protocol_version);

    if let Some(sid) = session_id {
        req = req.header("Mcp-Session-Id", sid);
    }
    let mut has_custom_auth = false;
    for (k, v) in &cfg.custom_headers {
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() || val.is_empty() {
            continue;
        }
        let lower = key.to_ascii_lowercase();
        if matches!(lower.as_str(), "host" | "content-length" | "transfer-encoding") {
            continue;
        }
        if lower == "authorization" {
            has_custom_auth = true;
        }
        req = req.header(key, val);
    }
    if !has_custom_auth && !cfg.auth_header.is_empty() {
        let header_val = if cfg.auth_header.contains(' ') {
            cfg.auth_header.clone()
        } else {
            format!("Bearer {}", cfg.auth_header)
        };
        req = req.header("Authorization", header_val);
    }

    let resp = req.json(payload).send().await?;
    let status = resp.status();
    let returned_session = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .or_else(|| session_id.map(|s| s.to_string()));

    if status == reqwest::StatusCode::ACCEPTED {
        return Ok((json!({"jsonrpc":"2.0","result":{}}), returned_session));
    }

    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let body_text = resp.text().await?;

    if !status.is_success() {
        return Err(anyhow!(
            "HTTP {} from {}: {}",
            status.as_u16(),
            cfg.endpoint_url,
            body_text.chars().take(400).collect::<String>()
        ));
    }

    if content_type.contains("text/event-stream") {
        // Parse JSON-RPC message from SSE `data:` lines
        for line in body_text.lines().rev() {
            if let Some(data) = line.strip_prefix("data:") {
                let trimmed = data.trim();
                if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                    if val.get("result").is_some() || val.get("error").is_some() {
                        return Ok((val, returned_session));
                    }
                }
            }
        }
        return Err(anyhow!("SSE 流未包含有效的 JSON-RPC 响应"));
    }

    let parsed: Value = serde_json::from_str(&body_text)
        .map_err(|e| anyhow!("解析后端 JSON-RPC 响应失败: {e}"))?;
    Ok((parsed, returned_session))
}

async fn discover_stdio_backend(
    cfg: &BackendConnConfig,
) -> Result<(String, Vec<DiscoveredRawTool>)> {
    let responses = run_stdio_exchange(
        cfg,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": cfg.protocol_version,
                    "capabilities": {},
                    "clientInfo": { "name": "mcp-gateway", "version": "0.1.0" }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/list",
                "params": {}
            }),
        ],
        2,
    )
    .await?;

    let init_val = responses
        .get(&1)
        .ok_or_else(|| anyhow!("stdio 后端未返回 initialize 响应"))?;
    let server_info = init_val
        .pointer("/result/serverInfo/name")
        .and_then(|v| v.as_str())
        .unwrap_or("stdio-mcp-server")
        .to_string();

    let list_val = responses
        .get(&2)
        .ok_or_else(|| anyhow!("stdio 后端未返回 tools/list 响应"))?;
    if let Some(err) = list_val.get("error") {
        return Err(anyhow!("stdio tools/list 错误: {err}"));
    }

    let mut tools = Vec::new();
    if let Some(arr) = list_val.pointer("/result/tools").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(name) = item.get("name").and_then(|n| n.as_str()) {
                tools.push(DiscoveredRawTool {
                    name: name.to_string(),
                    description: item
                        .get("description")
                        .and_then(|d| d.as_str())
                        .unwrap_or("")
                        .to_string(),
                    input_schema: item
                        .get("inputSchema")
                        .cloned()
                        .unwrap_or_else(|| json!({"type":"object","properties":{}})),
                });
            }
        }
    }

    Ok((server_info, tools))
}

async fn run_stdio_exchange(
    cfg: &BackendConnConfig,
    messages: &[Value],
    expect_last_id: i64,
) -> Result<HashMap<i64, Value>> {
    let mut cmd = Command::new(&cfg.command);
    cmd.args(&cfg.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    for (k, v) in &cfg.env_vars {
        cmd.env(k, v);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| anyhow!("启动 stdio 进程 `{}` 失败: {e}", cfg.command))?;

    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("stdin missing"))?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow!("stdout missing"))?;
    let mut reader = BufReader::new(stdout).lines();

    let exchange = async {
        let mut results = HashMap::new();
        for msg in messages {
            let line = format!("{}\n", serde_json::to_string(msg)?);
            stdin.write_all(line.as_bytes()).await?;
            stdin.flush().await?;

            if let Some(expected_id) = msg.get("id").and_then(|v| v.as_i64()) {
                while let Some(out_line) = reader.next_line().await? {
                    let trimmed = out_line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                        if let Some(rid) = parsed.get("id").and_then(|v| v.as_i64()) {
                            results.insert(rid, parsed);
                            if rid == expected_id {
                                break;
                            }
                        }
                    }
                }
            }
        }
        let _ = child.kill().await;
        if !results.contains_key(&expect_last_id) {
            return Err(anyhow!("stdio 进程提前退出，未收到响应 id={expect_last_id}"));
        }
        Ok(results)
    };

    tokio::time::timeout(Duration::from_millis(cfg.timeout_ms), exchange)
        .await
        .map_err(|_| anyhow!("stdio MCP 交互超时 ({} ms)", cfg.timeout_ms))?
}

/// Resolves a gateway tool name (`{backend_id}_{tool_name}`, aliased `{old_id}_{tool_name}`, or legacy `__`)
/// and invokes the target backend with fault isolation, concurrency control, timeout, and redacted logging.
pub async fn route_and_call_tool(
    state: &AppState,
    gateway_tool_name: &str,
    arguments: &Value,
    request_id: &str,
    client_name: &str,
    protocol_version: &str,
) -> Result<Value, (i32, String)> {
    let started = Instant::now();

    // 1. Direct exact lookup in mcp_tools (unambiguous even when backend_id itself contains `_`)
    let direct_row = sqlx::query(
        "SELECT backend_id, original_name, enabled FROM mcp_tools WHERE gateway_name = ? LIMIT 1",
    )
    .bind(gateway_tool_name)
    .fetch_optional(&state.storage.pool)
    .await
    .map_err(|e| (-32603, format!("查询工具定义失败: {e}")))?;

    let (resolved_backend_id, original_tool_name) = if let Some(r) = direct_row {
        let en: i64 = r.try_get("enabled").unwrap_or(1);
        if en == 0 {
            return Err((-32602, format!("工具 `{gateway_tool_name}` 已被管理员停用")));
        }
        let bid: String = r.try_get("backend_id").map_err(|e| (-32603, e.to_string()))?;
        let orig: String = r.try_get("original_name").map_err(|e| (-32603, e.to_string()))?;
        (bid, orig)
    } else {
        // 2. Fallback: match migrated backend_aliases (longest old_backend_id first) or legacy `{backend_id}__{tool}`
        let mut matched: Option<(String, String)> = None;

        let aliases: Vec<(String, String)> = sqlx::query_as(
            "SELECT old_backend_id, target_backend_id FROM backend_aliases ORDER BY LENGTH(old_backend_id) DESC",
        )
        .fetch_all(&state.storage.pool)
        .await
        .map_err(|e| (-32603, format!("查询别名路由表失败: {e}")))?;

        for (old_id, target_id) in aliases {
            let suffix_opt = gateway_tool_name
                .strip_prefix(&format!("{old_id}__"))
                .or_else(|| gateway_tool_name.strip_prefix(&format!("{old_id}_")));
            if let Some(suffix) = suffix_opt {
                if !suffix.is_empty() {
                    let candidate = build_gateway_tool_name(&target_id, suffix);
                    if let Some(r) = sqlx::query(
                        "SELECT original_name, enabled FROM mcp_tools WHERE backend_id = ? AND gateway_name = ? LIMIT 1",
                    )
                    .bind(&target_id)
                    .bind(&candidate)
                    .fetch_optional(&state.storage.pool)
                    .await
                    .map_err(|e| (-32603, format!("查询工具定义失败: {e}")))?
                    {
                        let en: i64 = r.try_get("enabled").unwrap_or(1);
                        if en == 0 {
                            return Err((-32602, format!("工具 `{candidate}` 已被管理员停用")));
                        }
                        let orig: String = r.try_get("original_name").unwrap_or_else(|_| suffix.to_string());
                        matched = Some((target_id, orig));
                        break;
                    }
                }
            }
        }

        if matched.is_none() {
            if let Some((legacy_bid, legacy_suffix)) = gateway_tool_name.split_once("__") {
                let candidate = build_gateway_tool_name(legacy_bid, legacy_suffix);
                if let Some(r) = sqlx::query(
                    "SELECT backend_id, original_name, enabled FROM mcp_tools WHERE backend_id = ? AND gateway_name = ? LIMIT 1",
                )
                .bind(legacy_bid)
                .bind(&candidate)
                .fetch_optional(&state.storage.pool)
                .await
                .map_err(|e| (-32603, format!("查询工具定义失败: {e}")))?
                {
                    let en: i64 = r.try_get("enabled").unwrap_or(1);
                    if en == 0 {
                        return Err((-32602, format!("工具 `{candidate}` 已被管理员停用")));
                    }
                    let bid: String = r.try_get("backend_id").map_err(|e| (-32603, e.to_string()))?;
                    let orig: String = r.try_get("original_name").unwrap_or_else(|_| legacy_suffix.to_string());
                    matched = Some((bid, orig));
                }
            }
        }

        match matched {
            Some(pair) => pair,
            None => {
                if split_gateway_tool_name(gateway_tool_name).is_none() {
                    return Err((
                        -32602,
                        format!(
                            "无效的工具名 `{gateway_tool_name}`：缺少命名空间前缀（格式应为 `{{backend_id}}_{{tool_name}}`）"
                        ),
                    ));
                }
                return Err((
                    -32602,
                    format!("工具 `{gateway_tool_name}` 不存在或对应后端未注册/未同步（请先刷新后端工具清单）"),
                ));
            }
        }
    };

    let cfg = load_backend_conn_config(state, &resolved_backend_id)
        .await
        .map_err(|e| (-32603, e.to_string()))?;

    if !cfg.enabled {
        return Err((
            -32001,
            format!("后端 `{resolved_backend_id}` 当前处于停用状态"),
        ));
    }

    let sem = state.backend_semaphore(&resolved_backend_id, cfg.concurrency_limit);
    let Ok(_permit) = tokio::time::timeout(Duration::from_secs(5), sem.acquire()).await else {
        record_tool_call_log(
            state,
            request_id,
            client_name,
            protocol_version,
            gateway_tool_name,
            &resolved_backend_id,
            &original_tool_name,
            "rate_limited",
            started.elapsed().as_millis() as i64,
            arguments,
            "后端并发队列已满，触发网关故障隔离保护",
        )
        .await;
        return Err((
            -32002,
            format!("后端 `{resolved_backend_id}` 并发已达上限 ({})", cfg.concurrency_limit),
        ));
    };

    let call_res = invoke_downstream_tool(state, &cfg, &original_tool_name, arguments).await;
    let latency = started.elapsed().as_millis() as i64;

    match call_res {
        Ok(result_val) => {
            record_tool_call_log(
                state,
                request_id,
                client_name,
                protocol_version,
                gateway_tool_name,
                &resolved_backend_id,
                &original_tool_name,
                "ok",
                latency,
                arguments,
                "",
            )
            .await;
            Ok(result_val)
        }
        Err(e) => {
            let err_str = e.to_string();
            let _ = mark_backend_health(state, &resolved_backend_id, "degraded", &err_str).await;
            record_tool_call_log(
                state,
                request_id,
                client_name,
                protocol_version,
                gateway_tool_name,
                &resolved_backend_id,
                &original_tool_name,
                "error",
                latency,
                arguments,
                &err_str,
            )
            .await;
            Err((
                -32000,
                format!(
                    "调用后端 `{resolved_backend_id}` 工具 `{original_tool_name}` 失败: {err_str}"
                ),
            ))
        }
    }
}

async fn invoke_downstream_tool(
    state: &AppState,
    cfg: &BackendConnConfig,
    original_tool_name: &str,
    arguments: &Value,
) -> Result<Value> {
    if cfg.transport_type == "stdio" {
        let responses = run_stdio_exchange(
            cfg,
            &[
                json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": cfg.protocol_version,
                        "capabilities": {},
                        "clientInfo": { "name": "mcp-gateway", "version": "0.1.0" }
                    }
                }),
                json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/initialized"
                }),
                json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": {
                        "name": original_tool_name,
                        "arguments": arguments
                    }
                }),
            ],
            2,
        )
        .await?;

        let resp = responses
            .get(&2)
            .ok_or_else(|| anyhow!("stdio 后端未返回 tools/call 响应"))?;
        if let Some(err) = resp.get("error") {
            return Err(anyhow!("远端工具报错: {err}"));
        }
        Ok(resp.get("result").cloned().unwrap_or_else(|| json!({})))
    } else {
        // Stateless 2026-07-28 direct POST first; fallback to initialize handshake if legacy server demands session
        let call_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": original_tool_name,
                "arguments": arguments
            }
        });

        match send_http_jsonrpc(state, cfg, &call_req, None).await {
            Ok((val, _)) if val.get("error").is_none() => {
                Ok(val.get("result").cloned().unwrap_or_else(|| json!({})))
            }
            _ => {
                let init_req = json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": cfg.protocol_version,
                        "capabilities": {},
                        "clientInfo": { "name": "mcp-gateway", "version": "0.1.0" }
                    }
                });
                let (_, sid) = send_http_jsonrpc(state, cfg, &init_req, None).await?;
                let (val, _) =
                    send_http_jsonrpc(state, cfg, &call_req, sid.as_deref()).await?;
                if let Some(err) = val.get("error") {
                    return Err(anyhow!("远端工具返回错误: {err}"));
                }
                Ok(val.get("result").cloned().unwrap_or_else(|| json!({})))
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn record_tool_call_log(
    state: &AppState,
    request_id: &str,
    client_name: &str,
    protocol_version: &str,
    gateway_tool_name: &str,
    backend_id: &str,
    original_tool_name: &str,
    status: &str,
    latency_ms: i64,
    params: &Value,
    error_message: &str,
) {
    let redacted = redact_sensitive_json(params);
    let now = Utc::now().to_rfc3339();
    let _ = sqlx::query(
        "INSERT INTO tool_call_logs (
            id, request_id, client_name, protocol_version, gateway_tool_name,
            backend_id, original_tool_name, status, latency_ms, params_redacted_json,
            error_message, created_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(request_id)
    .bind(client_name)
    .bind(protocol_version)
    .bind(gateway_tool_name)
    .bind(backend_id)
    .bind(original_tool_name)
    .bind(status)
    .bind(latency_ms)
    .bind(serde_json::to_string(&redacted).unwrap_or_else(|_| "{}".to_string()))
    .bind(error_message)
    .bind(now)
    .execute(&state.storage.pool)
    .await;
}

pub async fn list_recent_tool_calls(state: &AppState, limit: i64) -> Result<Vec<ToolCallLog>> {
    let rows = sqlx::query(
        "SELECT * FROM tool_call_logs ORDER BY created_at DESC LIMIT ?",
    )
    .bind(limit.clamp(1, 500))
    .fetch_all(&state.storage.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let p_str: String = r.try_get("params_redacted_json")?;
        out.push(ToolCallLog {
            id: r.try_get("id")?,
            request_id: r.try_get("request_id")?,
            client_name: r.try_get("client_name")?,
            protocol_version: r.try_get("protocol_version")?,
            gateway_tool_name: r.try_get("gateway_tool_name")?,
            backend_id: r.try_get("backend_id")?,
            original_tool_name: r.try_get("original_tool_name")?,
            status: r.try_get("status")?,
            latency_ms: r.try_get("latency_ms")?,
            params_redacted: serde_json::from_str(&p_str).unwrap_or_else(|_| json!({})),
            error_message: r.try_get("error_message")?,
            created_at: r.try_get("created_at")?,
        });
    }
    Ok(out)
}
