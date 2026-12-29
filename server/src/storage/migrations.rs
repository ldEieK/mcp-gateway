use anyhow::Result;
use chrono::Utc;
use sqlx::SqlitePool;

const V1_SCHEMA_SQL: &str = r#"
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    description TEXT NOT NULL,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS system_configs (
    key TEXT PRIMARY KEY,
    value_encrypted TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS mcp_backends (
    backend_id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    tags_json TEXT NOT NULL DEFAULT '[]',
    transport_type TEXT NOT NULL DEFAULT 'http',
    endpoint_url TEXT NOT NULL DEFAULT '',
    command TEXT NOT NULL DEFAULT '',
    args_json TEXT NOT NULL DEFAULT '[]',
    env_encrypted TEXT NOT NULL DEFAULT '',
    auth_header_encrypted TEXT NOT NULL DEFAULT '',
    custom_headers_encrypted TEXT NOT NULL DEFAULT '',
    protocol_version TEXT NOT NULL DEFAULT '2026-07-28',
    timeout_ms INTEGER NOT NULL DEFAULT 30000,
    max_retries INTEGER NOT NULL DEFAULT 1,
    concurrency_limit INTEGER NOT NULL DEFAULT 16,
    enabled INTEGER NOT NULL DEFAULT 1,
    health_status TEXT NOT NULL DEFAULT 'unknown',
    last_connected_at TEXT,
    last_synced_at TEXT,
    last_error TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS backend_aliases (
    old_backend_id TEXT PRIMARY KEY,
    target_backend_id TEXT NOT NULL,
    expires_at TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (target_backend_id) REFERENCES mcp_backends(backend_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mcp_tools (
    id TEXT PRIMARY KEY,
    backend_id TEXT NOT NULL,
    original_name TEXT NOT NULL,
    gateway_name TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL DEFAULT '',
    input_schema_json TEXT NOT NULL DEFAULT '{"type":"object","properties":{}}',
    enabled INTEGER NOT NULL DEFAULT 1,
    synced_at TEXT NOT NULL,
    FOREIGN KEY (backend_id) REFERENCES mcp_backends(backend_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_mcp_tools_backend ON mcp_tools(backend_id);

CREATE TABLE IF NOT EXISTS tool_call_logs (
    id TEXT PRIMARY KEY,
    request_id TEXT NOT NULL DEFAULT '',
    client_name TEXT NOT NULL DEFAULT 'mcp-client',
    protocol_version TEXT NOT NULL DEFAULT '2026-07-28',
    gateway_tool_name TEXT NOT NULL,
    backend_id TEXT NOT NULL,
    original_tool_name TEXT NOT NULL,
    status TEXT NOT NULL,
    latency_ms INTEGER NOT NULL DEFAULT 0,
    params_redacted_json TEXT NOT NULL DEFAULT '{}',
    error_message TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_tool_call_logs_created ON tool_call_logs(created_at DESC);

CREATE TABLE IF NOT EXISTS skills (
    skill_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    version TEXT NOT NULL DEFAULT '0.1.0',
    source_type TEXT NOT NULL DEFAULT 'local_dir',
    source_uri TEXT NOT NULL DEFAULT '',
    source_branch TEXT NOT NULL DEFAULT '',
    source_subdir TEXT NOT NULL DEFAULT '',
    git_token_encrypted TEXT NOT NULL DEFAULT '',
    upstream_commit TEXT NOT NULL DEFAULT '',
    latest_upstream_commit TEXT NOT NULL DEFAULT '',
    has_upstream_update INTEGER NOT NULL DEFAULT 0,
    visibility TEXT NOT NULL DEFAULT 'public',
    validation_status TEXT NOT NULL DEFAULT 'valid',
    validation_report_json TEXT NOT NULL DEFAULT '{}',
    enabled INTEGER NOT NULL DEFAULT 1,
    file_count INTEGER NOT NULL DEFAULT 0,
    total_bytes INTEGER NOT NULL DEFAULT 0,
    content_sha256 TEXT NOT NULL DEFAULT '',
    has_python_scripts INTEGER NOT NULL DEFAULT 0,
    env_strategy TEXT NOT NULL DEFAULT 'inherit',
    deps_status TEXT NOT NULL DEFAULT 'not_applicable',
    deps_report_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS skill_versions (
    id TEXT PRIMARY KEY,
    skill_id TEXT NOT NULL,
    version TEXT NOT NULL,
    source_type TEXT NOT NULL,
    upstream_commit TEXT NOT NULL DEFAULT '',
    content_sha256 TEXT NOT NULL,
    summary TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    FOREIGN KEY (skill_id) REFERENCES skills(skill_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS python_env_snapshots (
    id TEXT PRIMARY KEY,
    env_key TEXT NOT NULL,
    skill_id TEXT,
    action TEXT NOT NULL,
    packages_before_json TEXT NOT NULL DEFAULT '[]',
    packages_after_json TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS background_tasks (
    id TEXT PRIMARY KEY,
    task_type TEXT NOT NULL,
    target_id TEXT NOT NULL DEFAULT '',
    target_name TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'queued',
    stage TEXT NOT NULL DEFAULT 'queued',
    stage_message TEXT NOT NULL DEFAULT '',
    progress_percent INTEGER,
    completed_items INTEGER NOT NULL DEFAULT 0,
    total_items INTEGER NOT NULL DEFAULT 0,
    current_item TEXT NOT NULL DEFAULT '',
    logs_text TEXT NOT NULL DEFAULT '',
    error_detail TEXT NOT NULL DEFAULT '',
    cancellable INTEGER NOT NULL DEFAULT 1,
    retryable INTEGER NOT NULL DEFAULT 1,
    payload_json TEXT NOT NULL DEFAULT '{}',
    started_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    finished_at TEXT,
    archived INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_background_tasks_updated ON background_tasks(updated_at DESC);

CREATE TABLE IF NOT EXISTS api_tokens (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    token_prefix TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    scopes_json TEXT NOT NULL DEFAULT '["mcp:call","skills:read"]',
    allowed_skills_json TEXT NOT NULL DEFAULT '["*"]',
    note TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1,
    last_used_at TEXT,
    expires_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_logs (
    id TEXT PRIMARY KEY,
    actor TEXT NOT NULL DEFAULT 'admin',
    action TEXT NOT NULL,
    target_type TEXT NOT NULL,
    target_id TEXT NOT NULL DEFAULT '',
    detail_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_logs_created ON audit_logs(created_at DESC);
"#;

pub async fn run_auto_migrations(pool: &SqlitePool) -> Result<()> {
    sqlx::raw_sql(V1_SCHEMA_SQL).execute(pool).await?;

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT OR IGNORE INTO schema_migrations (version, description, applied_at) VALUES (1, 'initial_mcp_gateway_and_skills_schema', ?)",
    )
    .bind(&now)
    .execute(pool)
    .await?;

    // Idempotent column migrations for existing databases
    let backend_cols: Vec<(i64, String)> =
        sqlx::query_as("SELECT cid, name FROM pragma_table_info('mcp_backends')")
            .fetch_all(pool)
            .await?;
    if !backend_cols.iter().any(|(_, name)| name == "custom_headers_encrypted") {
        sqlx::query("ALTER TABLE mcp_backends ADD COLUMN custom_headers_encrypted TEXT NOT NULL DEFAULT ''")
            .execute(pool)
            .await?;
    }

    let task_cols: Vec<(i64, String)> =
        sqlx::query_as("SELECT cid, name FROM pragma_table_info('background_tasks')")
            .fetch_all(pool)
            .await?;
    if !task_cols.iter().any(|(_, name)| name == "archived") {
        sqlx::query("ALTER TABLE background_tasks ADD COLUMN archived INTEGER NOT NULL DEFAULT 0")
            .execute(pool)
            .await?;
    }

    sqlx::query(
        "INSERT OR IGNORE INTO schema_migrations (version, description, applied_at) VALUES (2, 'add_backend_custom_headers_and_task_archive', ?)",
    )
    .bind(&now)
    .execute(pool)
    .await?;

    // Migration v3: switch gateway tool namespace separator from `__` to `_` for existing cached tools
    sqlx::query(
        "UPDATE mcp_tools
         SET gateway_name = backend_id || '_' || SUBSTR(gateway_name, LENGTH(backend_id) + 3)
         WHERE SUBSTR(gateway_name, 1, LENGTH(backend_id) + 2) = backend_id || '__'",
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT OR IGNORE INTO schema_migrations (version, description, applied_at) VALUES (3, 'switch_tool_namespace_sep_to_single_underscore', ?)",
    )
    .bind(&now)
    .execute(pool)
    .await?;

    // Migration v4: remove legacy compat aliases created by earlier ID renames
    let has_v4: Option<(i64,)> =
        sqlx::query_as("SELECT version FROM schema_migrations WHERE version = 4")
            .fetch_optional(pool)
            .await?;
    if has_v4.is_none() {
        sqlx::query("DELETE FROM backend_aliases")
            .execute(pool)
            .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO schema_migrations (version, description, applied_at) VALUES (4, 'clear_legacy_backend_aliases', ?)",
        )
        .bind(&now)
        .execute(pool)
        .await?;
    }

    // Recover any tasks interrupted by an earlier server shutdown/crash so UI shows accurate 'unknown' status
    sqlx::query(
        "UPDATE background_tasks
         SET status = 'unknown',
             stage = 'interrupted',
             stage_message = '服务重启导致运行中任务中断，最终状态未知，可按需重试',
             error_detail = CASE WHEN error_detail = '' THEN '服务端进程在任务完成前重启' ELSE error_detail END,
             finished_at = ?,
             updated_at = ?
         WHERE status IN ('queued', 'running')",
    )
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;

    Ok(())
}
