use anyhow::Result;
use chrono::Utc;
use serde_json::Value;
use sqlx::Row;
use uuid::Uuid;

use crate::{
    common::{crypto::redact_sensitive_json, error::constant_time_eq, CryptoService},
    domain::{ApiTokenView, AuditLogEntry},
    storage::Storage,
};

pub async fn record_audit(
    storage: &Storage,
    actor: &str,
    action: &str,
    target_type: &str,
    target_id: &str,
    detail: &Value,
) {
    let redacted = redact_sensitive_json(detail);
    let now = Utc::now().to_rfc3339();
    let _ = sqlx::query(
        "INSERT INTO audit_logs (id, actor, action, target_type, target_id, detail_json, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(actor)
    .bind(action)
    .bind(target_type)
    .bind(target_id)
    .bind(serde_json::to_string(&redacted).unwrap_or_else(|_| "{}".to_string()))
    .bind(now)
    .execute(&storage.pool)
    .await;
}

pub async fn list_audit_logs(storage: &Storage, limit: i64) -> Result<Vec<AuditLogEntry>> {
    let rows = sqlx::query(
        "SELECT id, actor, action, target_type, target_id, detail_json, created_at
         FROM audit_logs ORDER BY created_at DESC LIMIT ?",
    )
    .bind(limit.clamp(1, 500))
    .fetch_all(&storage.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let raw_json: String = r.try_get("detail_json")?;
        out.push(AuditLogEntry {
            id: r.try_get("id")?,
            actor: r.try_get("actor")?,
            action: r.try_get("action")?,
            target_type: r.try_get("target_type")?,
            target_id: r.try_get("target_id")?,
            detail: serde_json::from_str(&raw_json).unwrap_or(Value::Null),
            created_at: r.try_get("created_at")?,
        });
    }
    Ok(out)
}

pub async fn list_api_tokens(storage: &Storage) -> Result<Vec<ApiTokenView>> {
    let rows = sqlx::query(
        "SELECT id, name, token_prefix, scopes_json, allowed_skills_json, note, enabled, last_used_at, expires_at, created_at
         FROM api_tokens ORDER BY created_at DESC",
    )
    .fetch_all(&storage.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let scopes_str: String = r.try_get("scopes_json")?;
        let skills_str: String = r.try_get("allowed_skills_json")?;
        out.push(ApiTokenView {
            id: r.try_get("id")?,
            name: r.try_get("name")?,
            token_prefix: r.try_get("token_prefix")?,
            scopes: serde_json::from_str(&scopes_str).unwrap_or_default(),
            allowed_skills: serde_json::from_str(&skills_str).unwrap_or_default(),
            note: r.try_get("note")?,
            enabled: r.try_get::<i64, _>("enabled")? != 0,
            last_used_at: r.try_get("last_used_at")?,
            expires_at: r.try_get("expires_at")?,
            created_at: r.try_get("created_at")?,
        });
    }
    Ok(out)
}

#[allow(dead_code)]
pub struct VerifiedClientToken {
    pub token_name: String,
    pub scopes: Vec<String>,
    pub allowed_skills: Vec<String>,
}

pub async fn verify_api_token(
    storage: &Storage,
    admin_token: &str,
    raw_token: &str,
    required_scope: &str,
) -> Option<VerifiedClientToken> {
    let trimmed = raw_token.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Owner ADMIN_TOKEN has full scopes when configured
    if !admin_token.is_empty() && constant_time_eq(trimmed.as_bytes(), admin_token.as_bytes()) {
        return Some(VerifiedClientToken {
            token_name: "admin-owner".to_string(),
            scopes: vec![
                "mcp:call".to_string(),
                "skills:read".to_string(),
                "admin:*".to_string(),
            ],
            allowed_skills: vec!["*".to_string()],
        });
    }

    let hash = CryptoService::sha256_hex(trimmed.as_bytes());
    let row = sqlx::query(
        "SELECT id, name, scopes_json, allowed_skills_json, enabled, expires_at
         FROM api_tokens WHERE token_hash = ?",
    )
    .bind(&hash)
    .fetch_optional(&storage.pool)
    .await
    .ok()??;

    let enabled: i64 = row.try_get("enabled").ok()?;
    if enabled == 0 {
        return None;
    }

    if let Ok(Some(exp)) = row.try_get::<Option<String>, _>("expires_at") {
        if !exp.is_empty() {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&exp) {
                if dt < Utc::now() {
                    return None;
                }
            }
        }
    }

    let scopes_str: String = row.try_get("scopes_json").ok()?;
    let scopes: Vec<String> = serde_json::from_str(&scopes_str).unwrap_or_default();
    let has_scope = scopes
        .iter()
        .any(|s| s == "*" || s == "admin:*" || s == required_scope);
    if !has_scope {
        return None;
    }

    let id: String = row.try_get("id").ok()?;
    let name: String = row.try_get("name").ok()?;
    let allowed_str: String = row.try_get("allowed_skills_json").unwrap_or_default();
    let allowed_skills: Vec<String> =
        serde_json::from_str(&allowed_str).unwrap_or_else(|_| vec!["*".to_string()]);

    let now = Utc::now().to_rfc3339();
    let _ = sqlx::query("UPDATE api_tokens SET last_used_at = ? WHERE id = ?")
        .bind(now)
        .bind(id)
        .execute(&storage.pool)
        .await;

    Some(VerifiedClientToken {
        token_name: name,
        scopes,
        allowed_skills,
    })
}
