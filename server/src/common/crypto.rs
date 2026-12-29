use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use rand::RngCore;
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone)]
pub struct CryptoService {
    key: [u8; 32],
}

impl CryptoService {
    pub fn new(master_key: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(master_key.as_bytes());
        let digest = hasher.finalize();
        let mut key = [0u8; 32];
        key.copy_from_slice(&digest[..32]);
        Self { key }
    }

    pub fn encrypt_str(&self, plaintext: &str) -> Result<String> {
        if plaintext.is_empty() {
            return Ok(String::new());
        }
        if plaintext.starts_with("enc:v1:") {
            return Ok(plaintext.to_string());
        }
        let cipher = <Aes256Gcm as KeyInit>::new_from_slice(&self.key)
            .map_err(|e| anyhow!("cipher init: {e}"))?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_bytes())
            .map_err(|e| anyhow!("encrypt: {e}"))?;
        let mut combined = Vec::with_capacity(12 + ciphertext.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ciphertext);
        Ok(format!("enc:v1:{}", B64.encode(combined)))
    }

    pub fn decrypt_str(&self, encoded: &str) -> Result<String> {
        if encoded.is_empty() {
            return Ok(String::new());
        }
        if let Some(rest) = encoded.strip_prefix("enc:v1:") {
            let combined = B64.decode(rest)?;
            if combined.len() < 13 {
                return Err(anyhow!("invalid encrypted payload"));
            }
            let (nonce_bytes, ciphertext) = combined.split_at(12);
            let cipher = <Aes256Gcm as KeyInit>::new_from_slice(&self.key)
                .map_err(|e| anyhow!("cipher init: {e}"))?;
            let plaintext = cipher
                .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
                .map_err(|e| anyhow!("decrypt failed (check MASTER_KEY): {e}"))?;
            Ok(String::from_utf8(plaintext)?)
        } else {
            Ok(encoded.to_string())
        }
    }

    pub fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hex::encode(hasher.finalize())
    }

    pub fn generate_api_token() -> (String, String, String) {
        let mut bytes = [0u8; 24];
        rand::thread_rng().fill_bytes(&mut bytes);
        let raw = format!("mcpg_{}", hex::encode(bytes));
        let prefix = raw.chars().take(13).collect::<String>();
        let hash = Self::sha256_hex(raw.as_bytes());
        (raw, prefix, hash)
    }
}

pub fn redact_sensitive_json(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                let is_sensitive = lower.contains("token")
                    || lower.contains("secret")
                    || lower.contains("password")
                    || lower.contains("passwd")
                    || lower.contains("api_key")
                    || lower.contains("apikey")
                    || lower.contains("authorization")
                    || lower.contains("credential")
                    || lower.contains("private_key");
                if is_sensitive {
                    out.insert(k.clone(), Value::String("***REDACTED***".to_string()));
                } else {
                    out.insert(k.clone(), redact_sensitive_json(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(redact_sensitive_json).collect()),
        other => other.clone(),
    }
}
