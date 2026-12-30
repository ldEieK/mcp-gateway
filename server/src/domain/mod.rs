use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::protocol::McpProtocol;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpBackend {
    pub backend_id: String,
    pub display_name: String,
    pub description: String,
    pub tags: Vec<String>,
    /// "http" | "sse" | "stdio"
    pub transport_type: String,
    pub endpoint_url: String,
    pub command: String,
    pub args: Vec<String>,
    pub has_auth_header: bool,
    pub has_env_secrets: bool,
    #[serde(default)]
    pub custom_header_keys: Vec<String>,
    /// Configured protocol mode: "auto" or an explicit revision ("2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05")
    pub protocol_version: String,
    /// Actual protocol revision negotiated during downstream handshake
    #[serde(default)]
    pub negotiated_protocol: String,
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
    pub severity: String,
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
    pub category: String,
    pub source: String,
    pub conflict_detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PythonDependencyReport {
    pub has_python_scripts: bool,
    pub script_files: Vec<String>,
    pub declaration_files: Vec<String>,
    pub requires_python: Option<String>,
    pub target_env: String,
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
    pub source_type: String,
    pub source_uri: String,
    pub source_branch: String,
    pub source_subdir: String,
    pub upstream_commit: String,
    pub latest_upstream_commit: String,
    pub has_upstream_update: bool,
    pub visibility: String,
    pub validation_status: String,
    pub validation_report: SkillValidationReport,
    pub enabled: bool,
    pub file_count: i64,
    pub total_bytes: i64,
    pub content_sha256: String,
    pub has_python_scripts: bool,
    pub env_strategy: String,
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

fn default_allow_http() -> bool {
    true
}
fn default_enabled_protocols() -> Vec<String> {
    McpProtocol::ALL_STRS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}
fn default_session_ttl_secs() -> u64 {
    3600
}
fn default_backend_timeout_ms() -> i64 {
    30_000
}
fn default_rate_limit_rpm() -> i64 {
    600
}
fn default_public_base_url() -> String {
    "http://127.0.0.1:8080".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewaySettings {
    #[serde(default)]
    pub require_mcp_token: bool,
    #[serde(default = "default_allow_http")]
    pub allow_http: bool,
    #[serde(default)]
    pub allowed_origins: Vec<String>,
    #[serde(default = "default_enabled_protocols")]
    pub enabled_protocols: Vec<String>,
    #[serde(default = "default_session_ttl_secs")]
    pub session_ttl_secs: u64,
    #[serde(default = "default_backend_timeout_ms")]
    pub default_backend_timeout_ms: i64,
    #[serde(default = "default_rate_limit_rpm")]
    pub global_rate_limit_rpm: i64,
    #[serde(default = "default_public_base_url")]
    pub public_base_url: String,
}

impl Default for GatewaySettings {
    fn default() -> Self {
        Self {
            require_mcp_token: false,
            allow_http: true,
            allowed_origins: Vec::new(),
            enabled_protocols: default_enabled_protocols(),
            session_ttl_secs: default_session_ttl_secs(),
            default_backend_timeout_ms: default_backend_timeout_ms(),
            global_rate_limit_rpm: default_rate_limit_rpm(),
            public_base_url: default_public_base_url(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PythonRuntimeSettings {
    pub python_bin: String,
    pub default_env_strategy: String,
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
    pub export_mode: String,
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
