use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub fn clean_canonicalize<P: AsRef<Path>>(path: P) -> std::io::Result<PathBuf> {
    let abs = std::fs::canonicalize(path)?;
    #[cfg(target_os = "windows")]
    {
        let s = abs.to_string_lossy();
        if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{unc}")));
        }
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(stripped));
        }
    }
    Ok(abs)
}

#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    server: Option<ServerSection>,
    auth: Option<AuthSection>,
    storage: Option<StorageSection>,
    python: Option<PythonSection>,
    public: Option<PublicSection>,
}

#[derive(Debug, Default, Deserialize)]
struct ServerSection {
    host: Option<String>,
    port: Option<u16>,
    allow_http: Option<bool>,
    allowed_origins: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
struct AuthSection {
    admin_password: Option<String>,
    admin_token: Option<String>,
    require_mcp_token: Option<bool>,
    master_key: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct StorageSection {
    data_dir: Option<String>,
    database_url: Option<String>,
    max_connections: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
struct PythonSection {
    python_bin: Option<String>,
    default_env_strategy: Option<String>,
    pypi_index_url: Option<String>,
    auto_install_on_import: Option<bool>,
    script_timeout_sec: Option<u64>,
    max_output_bytes: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
struct PublicSection {
    public_base_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub server_host: String,
    pub server_port: u16,
    pub allow_http: bool,
    pub allowed_origins: Vec<String>,
    pub admin_password: String,
    pub admin_token: String,
    pub require_mcp_token: bool,
    pub master_key: String,
    pub data_dir: PathBuf,
    pub database_url: Option<String>,
    pub max_db_connections: u32,
    pub python_bin: String,
    pub default_env_strategy: String,
    pub pypi_index_url: String,
    pub auto_install_on_import: bool,
    pub script_timeout_sec: u64,
    pub max_output_bytes: usize,
    pub public_base_url: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server_host: "0.0.0.0".to_string(),
            server_port: 8080,
            allow_http: true,
            allowed_origins: Vec::new(),
            admin_password: String::new(),
            admin_token: String::new(),
            require_mcp_token: false,
            master_key: "dev-master-key-change-me-in-production-32bytes".to_string(),
            data_dir: PathBuf::from("./data"),
            database_url: None,
            max_db_connections: 12,
            python_bin: "python3".to_string(),
            default_env_strategy: "shared".to_string(),
            pypi_index_url: String::new(),
            auto_install_on_import: false,
            script_timeout_sec: 60,
            max_output_bytes: 262_144,
            public_base_url: "http://127.0.0.1:8080".to_string(),
        }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let _ = dotenvy::dotenv();
        let mut cfg = Self::default();

        let primary_path = std::env::var("APP_CONFIG")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "config.toml".to_string());

        cfg.merge_toml_file(Path::new(&primary_path));
        cfg.merge_toml_file(Path::new("config.local.toml"));
        cfg.merge_env();

        cfg.public_base_url = cfg.public_base_url.trim_end_matches('/').to_string();
        cfg
    }

    pub fn effective_env_admin_password(&self) -> Option<&str> {
        if !self.admin_password.is_empty() {
            Some(self.admin_password.as_str())
        } else if !self.admin_token.is_empty() {
            Some(self.admin_token.as_str())
        } else {
            None
        }
    }

    fn merge_toml_file(&mut self, path: &Path) {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return;
        };
        let parsed = match toml::from_str::<FileConfig>(&raw) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("解析配置文件 {:?} 失败，已忽略: {}", path, e);
                return;
            }
        };

        if let Some(s) = parsed.server {
            if let Some(v) = s.host {
                self.server_host = v;
            }
            if let Some(v) = s.port {
                self.server_port = v;
            }
            if let Some(v) = s.allow_http {
                self.allow_http = v;
            }
            if let Some(v) = s.allowed_origins {
                self.allowed_origins = v
                    .into_iter()
                    .map(|o| o.trim().to_string())
                    .filter(|o| !o.is_empty())
                    .collect();
            }
        }
        if let Some(s) = parsed.auth {
            if let Some(v) = s.admin_password {
                self.admin_password = v.trim().to_string();
            }
            if let Some(v) = s.admin_token {
                self.admin_token = v.trim().to_string();
            }
            if let Some(v) = s.require_mcp_token {
                self.require_mcp_token = v;
            }
            if let Some(v) = s.master_key.filter(|k| !k.trim().is_empty()) {
                self.master_key = v;
            }
        }
        if let Some(s) = parsed.storage {
            if let Some(v) = s.data_dir.filter(|d| !d.trim().is_empty()) {
                self.data_dir = PathBuf::from(v);
            }
            if let Some(v) = s.database_url {
                let trimmed = v.trim();
                self.database_url = if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                };
            }
            if let Some(v) = s.max_connections {
                self.max_db_connections = v.clamp(1, 50);
            }
        }
        if let Some(s) = parsed.python {
            if let Some(v) = s.python_bin.filter(|b| !b.trim().is_empty()) {
                self.python_bin = v;
            }
            if let Some(v) = s.default_env_strategy.filter(|e| !e.trim().is_empty()) {
                self.default_env_strategy = v;
            }
            if let Some(v) = s.pypi_index_url {
                self.pypi_index_url = v.trim().to_string();
            }
            if let Some(v) = s.auto_install_on_import {
                self.auto_install_on_import = v;
            }
            if let Some(v) = s.script_timeout_sec {
                self.script_timeout_sec = v.clamp(5, 600);
            }
            if let Some(v) = s.max_output_bytes {
                self.max_output_bytes = v.clamp(4096, 4 * 1024 * 1024);
            }
        }
        if let Some(s) = parsed.public {
            if let Some(v) = s.public_base_url.filter(|u| !u.trim().is_empty()) {
                self.public_base_url = v;
            }
        }
    }

    fn merge_env(&mut self) {
        if let Ok(v) = std::env::var("SERVER_HOST") {
            if !v.trim().is_empty() {
                self.server_host = v;
            }
        }
        if let Some(v) = std::env::var("SERVER_PORT").ok().and_then(|s| s.parse().ok()) {
            self.server_port = v;
        }
        if let Ok(v) = std::env::var("ALLOW_HTTP") {
            self.allow_http = !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no");
        }
        if let Ok(v) = std::env::var("ALLOWED_ORIGINS") {
            let items: Vec<String> = v
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !items.is_empty() {
                self.allowed_origins = items;
            }
        }
        if let Ok(v) = std::env::var("ADMIN_PASSWORD") {
            if !v.trim().is_empty() {
                self.admin_password = v.trim().to_string();
            }
        }
        if let Ok(v) = std::env::var("ADMIN_TOKEN") {
            self.admin_token = v.trim().to_string();
        }
        if let Ok(v) = std::env::var("REQUIRE_MCP_TOKEN") {
            self.require_mcp_token = matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes");
        }
        if let Ok(v) = std::env::var("MASTER_KEY") {
            if !v.trim().is_empty() {
                self.master_key = v;
            }
        }
        if let Ok(v) = std::env::var("DATA_DIR") {
            if !v.trim().is_empty() {
                self.data_dir = PathBuf::from(v);
            }
        }
        if let Ok(v) = std::env::var("DATABASE_URL") {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                self.database_url = Some(trimmed.to_string());
            }
        }
        if let Ok(v) = std::env::var("PYTHON_BIN") {
            if !v.trim().is_empty() {
                self.python_bin = v;
            }
        }
        if let Ok(v) = std::env::var("DEFAULT_ENV_STRATEGY") {
            if !v.trim().is_empty() {
                self.default_env_strategy = v;
            }
        }
        if let Ok(v) = std::env::var("PYPI_INDEX_URL") {
            self.pypi_index_url = v.trim().to_string();
        }
        if let Ok(v) = std::env::var("PUBLIC_BASE_URL") {
            if !v.trim().is_empty() {
                self.public_base_url = v;
            }
        }
    }

    pub fn is_plain_http_public(&self) -> bool {
        self.public_base_url.starts_with("http://")
    }

    pub fn db_file_path(&self) -> PathBuf {
        self.data_dir.join("mcp_gateway.db")
    }

    pub fn skills_dir(&self) -> PathBuf {
        self.data_dir.join("skills")
    }

    pub fn envs_dir(&self) -> PathBuf {
        self.data_dir.join("envs")
    }

    pub fn shared_env_dir(&self) -> PathBuf {
        self.envs_dir().join("shared")
    }

    pub fn skill_envs_dir(&self) -> PathBuf {
        self.envs_dir().join("skills")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.data_dir.join("backups")
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.data_dir.join("tmp")
    }
}
