use anyhow::Result;
use chrono::Utc;
use rand::RngCore;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sqlx::Row;

use crate::{
    common::{error::constant_time_eq, AppConfig, CryptoService},
    domain::{GatewaySettings, PythonRuntimeSettings},
};

use super::Storage;

pub const KEY_GATEWAY_SETTINGS: &str = "gateway_settings";
pub const KEY_PYTHON_SETTINGS: &str = "python_settings";
pub const KEY_ADMIN_AUTH: &str = "admin_auth_config";
pub const DEFAULT_INITIAL_ADMIN_PASSWORD: &str = "admin123456";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AdminAuthRecord {
    pub salt: String,
    pub password_hash: String,
    pub is_default_password: bool,
    pub updated_at: String,
}

impl AdminAuthRecord {
    pub fn new_with_password(password: &str, is_default_password: bool) -> Self {
        let mut salt_bytes = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut salt_bytes);
        let salt = hex::encode(salt_bytes);
        let password_hash = hash_admin_password(&salt, password);
        Self {
            salt,
            password_hash,
            is_default_password,
            updated_at: Utc::now().to_rfc3339(),
        }
    }

    pub fn verify_password(&self, candidate: &str) -> bool {
        if self.salt.is_empty() || self.password_hash.is_empty() {
            return false;
        }
        let expected = hash_admin_password(&self.salt, candidate);
        constant_time_eq(expected.as_bytes(), self.password_hash.as_bytes())
    }
}

pub fn hash_admin_password(salt: &str, password: &str) -> String {
    CryptoService::sha256_hex(format!("mcpgw-admin-pw:v1:{salt}:{password}").as_bytes())
}

pub async fn get_json_config<T: DeserializeOwned + Default>(
    storage: &Storage,
    key: &str,
) -> Result<T> {
    let row = sqlx::query("SELECT value_encrypted FROM system_configs WHERE key = ?")
        .bind(key)
        .fetch_optional(&storage.pool)
        .await?;

    if let Some(r) = row {
        let enc: String = r.try_get("value_encrypted")?;
        let plain = storage.crypto.decrypt_str(&enc)?;
        if let Ok(parsed) = serde_json::from_str::<T>(&plain) {
            return Ok(parsed);
        }
    }
    Ok(T::default())
}

pub async fn save_json_config<T: Serialize>(
    storage: &Storage,
    key: &str,
    description: &str,
    val: &T,
) -> Result<()> {
    let json_str = serde_json::to_string(val)?;
    let enc = storage.crypto.encrypt_str(&json_str)?;
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO system_configs (key, value_encrypted, description, updated_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(key) DO UPDATE SET
           value_encrypted = excluded.value_encrypted,
           description = excluded.description,
           updated_at = excluded.updated_at",
    )
    .bind(key)
    .bind(enc)
    .bind(description)
    .bind(now)
    .execute(&storage.pool)
    .await?;
    Ok(())
}

pub async fn load_gateway_settings(storage: &Storage) -> GatewaySettings {
    get_json_config::<GatewaySettings>(storage, KEY_GATEWAY_SETTINGS)
        .await
        .unwrap_or_default()
}

pub async fn load_python_settings(storage: &Storage) -> PythonRuntimeSettings {
    get_json_config::<PythonRuntimeSettings>(storage, KEY_PYTHON_SETTINGS)
        .await
        .unwrap_or_default()
}

pub async fn save_admin_auth(storage: &Storage, rec: &AdminAuthRecord) -> Result<()> {
    save_json_config(
        storage,
        KEY_ADMIN_AUTH,
        "管理后台管理员登录密码哈希凭证",
        rec,
    )
    .await
}

pub async fn load_or_init_admin_auth(storage: &Storage, cfg: &AppConfig) -> Result<AdminAuthRecord> {
    let existing = get_json_config::<AdminAuthRecord>(storage, KEY_ADMIN_AUTH).await?;
    let has_valid_existing = !existing.salt.is_empty() && !existing.password_hash.is_empty();

    if let Some(env_pw) = cfg.effective_env_admin_password() {
        // If no DB record exists yet, or DB still holds the auto-generated default while `.env` sets a custom password, sync to `.env`.
        if !has_valid_existing || (existing.is_default_password && !existing.verify_password(env_pw)) {
            let rec = AdminAuthRecord::new_with_password(env_pw, false);
            save_admin_auth(storage, &rec).await?;
            return Ok(rec);
        }
    }

    if has_valid_existing {
        return Ok(existing);
    }

    let rec = AdminAuthRecord::new_with_password(DEFAULT_INITIAL_ADMIN_PASSWORD, true);
    save_admin_auth(storage, &rec).await?;
    Ok(rec)
}
