use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpBackend {
    pub backend_id: String,
    pub display_name: String,
    pub description: String,
    pub tags: Vec<String>,
    /// "http" | "stdio"
    pub transport_type: String,
    pub endpoint_url: String,
    pub command: String,
    pub args: Vec<String>,
    pub has_auth_header: bool,
    pub has_env_secrets: bool,
    #[serde(default)]
    pub custom_header_keys: Vec<String>,
    pub protocol_version: String,
    pub timeout_ms: i64,
    pub max_retries: i64,
    pub concurrency_limit: i64,
    pub enabled: bool,
    /// "healthy" | "degraded" | "offline" | "unknown"
    pub health_status: String,
    pub last_connected_at: Option<String>,
    pub last_synced_at: Option<String>,
    pub last_error: String,
    pub tool_count: i64,
    pub alias_from: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AggregatedTool {
    pub id: String,
    pub backend_id: String,
    pub backend_display_name: String,
    pub backend_health: String,
    pub original_name: String,
    pub gateway_name: String,
    pub description: String,
    pub input_schema: Value,
    pub enabled: bool,
    pub synced_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallLog {
    pub id: String,
    pub request_id: String,
    pub client_name: String,
    pub protocol_version: String,
    pub gateway_tool_name: String,
    pub backend_id: String,
    pub original_tool_name: String,
    pub status: String,
    pub latency_ms: i64,
    pub params_redacted: Value,
    pub error_message: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillValidationIssue {
    pub severity: String, // "error" | "warning" | "info"
    pub code: String,
    pub message: String,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillValidationReport {
    pub valid: bool,
    pub spec_version: String,
    pub frontmatter_name: String,
    pub frontmatter_description: String,
    pub license: Option<String>,
    pub compatibility: Option<String>,
    pub has_scripts_dir: bool,
    pub has_references_dir: bool,
    pub has_assets_dir: bool,
    pub python_scripts: Vec<String>,
    pub issues: Vec<SkillValidationIssue>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PythonDependencyItem {
    pub import_name: String,
    pub package_name: String,
    pub version_spec: String,
    pub installed_version: Option<String>,
    /// "stdlib" | "satisfied" | "missing" | "conflict"
    pub category: String,
    pub source: String, // "requirements.txt" | "pyproject.toml" | "ast_scan"
    pub conflict_detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PythonDependencyReport {
    pub has_python_scripts: bool,
    pub script_files: Vec<String>,
    pub declaration_files: Vec<String>,
    pub requires_python: Option<String>,
    pub target_env: String, // "none" | "shared" | "isolated"
    pub target_env_path: String,
    pub stdlib_modules: Vec<String>,
    pub items: Vec<PythonDependencyItem>,
    pub missing_count: usize,
    pub conflict_count: usize,
    pub satisfied_count: usize,
    pub dynamic_import_warnings: Vec<String>,
    pub recommend_isolated: bool,
    pub recommendation_reason: String,
    pub analyzed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRecord {
    pub skill_id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    /// "local_dir" | "local_file" | "github" | "builtin"
    pub source_type: String,
    pub source_uri: String,
    pub source_branch: String,
    pub source_subdir: String,
    pub upstream_commit: String,
    pub latest_upstream_commit: String,
    pub has_upstream_update: bool,
    /// "public" | "authorized" | "private"
    pub visibility: String,
    /// "valid" | "warning" | "invalid"
    pub validation_status: String,
    pub validation_report: SkillValidationReport,
    pub enabled: bool,
    pub file_count: i64,
    pub total_bytes: i64,
    pub content_sha256: String,
    pub has_python_scripts: bool,
    /// "inherit" | "shared" | "isolated"
    pub env_strategy: String,
    /// "not_applicable" | "satisfied" | "missing" | "conflict" | "installing" | "failed"
    pub deps_status: String,
    pub deps_report: PythonDependencyReport,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillVersionEntry {
    pub id: String,
    pub skill_id: String,
    pub version: String,
    pub source_type: String,
    pub upstream_commit: String,
    pub content_sha256: String,
    pub summary: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillFileEntry {
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundTask {
    pub id: String,
    pub task_type: String,
    pub target_id: String,
    pub target_name: String,
    /// "queued" | "running" | "waiting_confirm" | "succeeded" | "failed" | "cancelled" | "unknown"
    pub status: String,
    pub stage: String,
    pub stage_message: String,
    pub progress_percent: Option<i64>,
    pub completed_items: i64,
    pub total_items: i64,
    pub current_item: String,
    pub logs_text: String,
    pub error_detail: String,
    pub cancellable: bool,
    pub retryable: bool,
    pub payload: Value,
    pub started_at: String,
    pub updated_at: String,
    pub finished_at: Option<String>,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiTokenView {
    pub id: String,
    pub name: String,
    pub token_prefix: String,
    pub scopes: Vec<String>,
    pub allowed_skills: Vec<String>,
    pub note: String,
    pub enabled: bool,
    pub last_used_at: Option<String>,
    pub expires_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub id: String,
    pub actor: String,
    pub action: String,
    pub target_type: String,
    pub target_id: String,
    pub detail: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewaySettings {
    pub require_mcp_token: bool,
    pub allow_http: bool,
    pub allowed_origins: Vec<String>,
    pub default_protocol_version: String,
    pub enable_legacy_mcp_compat: bool,
    pub default_backend_timeout_ms: i64,
    pub global_rate_limit_rpm: i64,
    pub public_base_url: String,
}

impl Default for GatewaySettings {
    fn default() -> Self {
        Self {
            require_mcp_token: false,
            allow_http: true,
            allowed_origins: Vec::new(),
            default_protocol_version: "2026-07-28".to_string(),
            enable_legacy_mcp_compat: true,
            default_backend_timeout_ms: 30_000,
            global_rate_limit_rpm: 600,
            public_base_url: "http://127.0.0.1:8080".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PythonRuntimeSettings {
    pub python_bin: String,
    pub default_env_strategy: String, // "shared" | "isolated"
    pub pypi_index_url: String,
    pub auto_install_on_import: bool,
    pub script_timeout_sec: u64,
    pub max_output_bytes: usize,
    pub allow_script_network: bool,
}

impl Default for PythonRuntimeSettings {
    fn default() -> Self {
        Self {
            python_bin: "python3".to_string(),
            default_env_strategy: "shared".to_string(),
            pypi_index_url: String::new(),
            auto_install_on_import: false,
            script_timeout_sec: 60,
            max_output_bytes: 262_144,
            allow_script_network: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub format_version: String,
    pub exported_at: String,
    pub export_mode: String, // "full" | "config_only" | "skills_only" | "selective"
    pub gateway_version: String,
    pub includes_configs: bool,
    pub backend_ids: Vec<String>,
    pub skill_ids: Vec<String>,
    pub unbound_secret_refs: Vec<String>,
    pub python_env_locks: Vec<SkillPythonLockEntry>,
    pub files: Vec<BackupFileDigest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPythonLockEntry {
    pub skill_id: String,
    pub version: String,
    pub env_strategy: String,
    pub requirements: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupFileDigest {
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupPreviewReport {
    pub manifest: BackupManifest,
    pub checksum_verified: bool,
    pub conflicting_backends: Vec<String>,
    pub conflicting_skills: Vec<String>,
    pub warnings: Vec<String>,
}
