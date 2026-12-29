use anyhow::Result;
use chrono::Utc;
use serde::{de::DeserializeOwned, Serialize};
use sqlx::Row;

use crate::domain::{GatewaySettings, PythonRuntimeSettings};

use super::Storage;

pub const KEY_GATEWAY_SETTINGS: &str = "gateway_settings";
pub const KEY_PYTHON_SETTINGS: &str = "python_settings";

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
