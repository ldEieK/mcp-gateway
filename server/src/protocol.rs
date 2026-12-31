use std::sync::{
    atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering},
    RwLock,
};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::broadcast;
use uuid::Uuid;

/// First-class MCP protocol revisions supported by the gateway.
/// Every revision has its own strict handshake negotiation, transport rules, and wire schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpProtocol {
    #[serde(rename = "2026-07-28")]
    V2026_07_28,
    #[serde(rename = "2025-11-25")]
    V2025_11_25,
    #[serde(rename = "2025-06-18")]
    V2025_06_18,
    #[serde(rename = "2025-03-26")]
    V2025_03_26,
    #[serde(rename = "2024-11-05")]
    V2024_11_05,
}

impl McpProtocol {
    pub const ALL: &'static [McpProtocol] = &[
        McpProtocol::V2026_07_28,
        McpProtocol::V2025_11_25,
        McpProtocol::V2025_06_18,
        McpProtocol::V2025_03_26,
        McpProtocol::V2024_11_05,
    ];

    pub const ALL_STRS: &'static [&'static str] = &[
        "2026-07-28",
        "2025-11-25",
        "2025-06-18",
        "2025-03-26",
        "2024-11-05",
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            McpProtocol::V2026_07_28 => "2026-07-28",
            McpProtocol::V2025_11_25 => "2025-11-25",
            McpProtocol::V2025_06_18 => "2025-06-18",
            McpProtocol::V2025_03_26 => "2025-03-26",
            McpProtocol::V2024_11_05 => "2024-11-05",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "2026-07-28" => Some(McpProtocol::V2026_07_28),
            "2025-11-25" => Some(McpProtocol::V2025_11_25),
            "2025-06-18" => Some(McpProtocol::V2025_06_18),
            "2025-03-26" => Some(McpProtocol::V2025_03_26),
            "2024-11-05" => Some(McpProtocol::V2024_11_05),
            _ => None,
        }
    }

    pub fn to_code(&self) -> u8 {
        match self {
            McpProtocol::V2026_07_28 => 5,
            McpProtocol::V2025_11_25 => 4,
            McpProtocol::V2025_06_18 => 3,
            McpProtocol::V2025_03_26 => 2,
            McpProtocol::V2024_11_05 => 1,
        }
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            5 => McpProtocol::V2026_07_28,
            4 => McpProtocol::V2025_11_25,
            3 => McpProtocol::V2025_06_18,
            2 => McpProtocol::V2025_03_26,
            _ => McpProtocol::V2024_11_05,
        }
    }

    pub fn parse_enabled_list(configured: &[String]) -> Vec<Self> {
        let mut enabled = Vec::new();
        for candidate in Self::ALL {
            if configured.iter().any(|s| s.trim() == candidate.as_str()) {
                enabled.push(*candidate);
            }
        }
        if enabled.is_empty() {
            Self::ALL.to_vec()
        } else {
            enabled
        }
    }

    /// MCP specification version negotiation:
    /// 1. If the client's requested version is enabled on the gateway, echo that exact version.
    /// 2. Otherwise, respond with the closest enabled version (`<= requested`, or earliest enabled)
    ///    so the client can inspect `result.protocolVersion` and decide whether it supports it.
    pub fn negotiate(requested: &str, enabled: &[Self]) -> Option<Self> {
        if enabled.is_empty() {
            return None;
        }
        let req = requested.trim();
        if let Some(exact) = Self::parse(req) {
            if enabled.contains(&exact) {
                return Some(exact);
            }
        }

        let mut ordered = enabled.to_vec();
        ordered.sort_by(|a, b| b.as_str().cmp(a.as_str()));

        for ver in &ordered {
            if ver.as_str() <= req {
                return Some(*ver);
            }
        }
        ordered.last().copied()
    }

    /// JSON-RPC 2.0 array batching was supported prior to 2025-06-18 and explicitly removed in 2025-06-18+.
    pub fn allows_jsonrpc_batch(&self) -> bool {
        matches!(self, McpProtocol::V2024_11_05 | McpProtocol::V2025_03_26)
    }

    /// Capability `extensions` (`io.modelcontextprotocol/skills`, `skills/list`, `skills/get`, `resources/directory/read`).
    pub fn supports_extensions(&self) -> bool {
        matches!(self, McpProtocol::V2026_07_28 | McpProtocol::V2025_11_25)
    }

    /// `title` and `_meta` fields on `Implementation`, `Tool`, `Prompt`, and `Resource` were introduced in 2025-06-18.
    pub fn supports_entity_title_and_meta(&self) -> bool {
        matches!(
            self,
            McpProtocol::V2026_07_28 | McpProtocol::V2025_11_25 | McpProtocol::V2025_06_18
        )
    }

    /// Stateless caching envelope (`resultType`, `ttlMs`, `cacheScope`) belongs exclusively to 2026-07-28.
    pub fn supports_cache_envelope(&self) -> bool {
        matches!(self, McpProtocol::V2026_07_28)
    }

    /// `MCP-Protocol-Version` HTTP header was introduced in 2025-06-18+.
    pub fn uses_protocol_version_header(&self) -> bool {
        matches!(
            self,
            McpProtocol::V2026_07_28 | McpProtocol::V2025_11_25 | McpProtocol::V2025_06_18
        )
    }

    pub fn build_server_info(&self) -> Value {
        if self.supports_entity_title_and_meta() {
            json!({
                "name": "mcp-gateway",
                "title": "MCP Gateway & Agent Skills Center",
                "version": env!("CARGO_PKG_VERSION")
            })
        } else {
            json!({
                "name": "mcp-gateway",
                "version": env!("CARGO_PKG_VERSION")
            })
        }
    }

    pub fn build_server_capabilities(&self) -> Value {
        let mut caps = json!({
            "tools": {
                "listChanged": true
            },
            "prompts": {
                "listChanged": true
            },
            "resources": {
                "subscribe": false,
                "listChanged": true
            }
        });
        if self.supports_extensions() {
            if let Some(obj) = caps.as_object_mut() {
                obj.insert(
                    "extensions".to_string(),
                    json!({
                        "io.modelcontextprotocol/skills": {
                            "directoryRead": true
                        }
                    }),
                );
            }
        }
        caps
    }

    pub fn wrap_list_result(
        &self,
        collection_key: &str,
        items: Vec<Value>,
        cache_scope: &str,
        ttl_ms: u64,
    ) -> Value {
        let mut map = serde_json::Map::new();
        if self.supports_cache_envelope() {
            map.insert("resultType".to_string(), json!("complete"));
            map.insert("ttlMs".to_string(), json!(ttl_ms));
            map.insert("cacheScope".to_string(), json!(cache_scope));
        }
        map.insert(collection_key.to_string(), Value::Array(items));
        Value::Object(map)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpTransportKind {
    #[serde(rename = "streamable-http")]
    StreamableHttp,
    #[serde(rename = "http-sse")]
    ClassicHttpSse,
}

#[derive(Debug, Clone)]
pub struct SseOutboundFrame {
    pub event: &'static str,
    pub data: String,
}

pub struct McpClientSession {
    pub session_id: String,
    protocol_code: AtomicU8,
    pub transport: McpTransportKind,
    client_name: RwLock<String>,
    pub handshake_completed: AtomicBool,
    pub initialized: AtomicBool,
    pub created_at: i64,
    pub last_active_at: AtomicI64,
    pub sse_tx: broadcast::Sender<SseOutboundFrame>,
}

impl McpClientSession {
    pub fn new(
        initial_protocol: McpProtocol,
        transport: McpTransportKind,
        client_name: String,
        handshake_completed: bool,
    ) -> Self {
        let now = Utc::now().timestamp();
        let (sse_tx, _) = broadcast::channel(256);
        Self {
            session_id: format!("mcps_{}", Uuid::new_v4().simple()),
            protocol_code: AtomicU8::new(initial_protocol.to_code()),
            transport,
            client_name: RwLock::new(client_name),
            handshake_completed: AtomicBool::new(handshake_completed),
            initialized: AtomicBool::new(false),
            created_at: now,
            last_active_at: AtomicI64::new(now),
            sse_tx,
        }
    }

    pub fn protocol(&self) -> McpProtocol {
        McpProtocol::from_code(self.protocol_code.load(Ordering::Acquire))
    }

    pub fn set_protocol(&self, proto: McpProtocol) {
        self.protocol_code.store(proto.to_code(), Ordering::Release);
    }

    pub fn client_name(&self) -> String {
        self.client_name
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "mcp-client".to_string())
    }

    pub fn set_client_name(&self, name: String) {
        if let Ok(mut g) = self.client_name.write() {
            *g = name;
        }
    }

    pub fn touch(&self) {
        self.last_active_at
            .store(Utc::now().timestamp(), Ordering::Release);
    }

    pub fn is_expired(&self, now_ts: i64, ttl_secs: u64) -> bool {
        let ttl = (ttl_secs.max(60)) as i64;
        now_ts - self.last_active_at.load(Ordering::Acquire) > ttl
    }

    pub fn push_jsonrpc(&self, payload: &Value) {
        if let Ok(serialized) = serde_json::to_string(payload) {
            let _ = self.sse_tx.send(SseOutboundFrame {
                event: "message",
                data: serialized,
            });
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownstreamTransportMode {
    StreamableHttp,
    ClassicHttpSse,
}

#[derive(Debug, Clone)]
pub struct DownstreamSession {
    pub backend_id: String,
    pub transport_mode: DownstreamTransportMode,
    pub negotiated_protocol: McpProtocol,
    pub session_id: Option<String>,
    pub stateless: bool,
    pub server_info: String,
    pub server_instructions: String,
    pub capabilities: Value,
    pub established_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_protocol_negotiation_matches_exact_and_closest_versions() {
        let all = McpProtocol::ALL;
        for ver in all {
            assert_eq!(McpProtocol::negotiate(ver.as_str(), all), Some(*ver));
        }
        assert_eq!(
            McpProtocol::negotiate("2027-05-01", all),
            Some(McpProtocol::V2026_07_28)
        );
        assert_eq!(
            McpProtocol::negotiate("2025-05-01", all),
            Some(McpProtocol::V2025_03_26)
        );
        assert_eq!(
            McpProtocol::negotiate("2024-01-01", all),
            Some(McpProtocol::V2024_11_05)
        );
    }

    #[test]
    fn dialect_envelopes_do_not_leak_2026_fields_into_older_protocols() {
        let items = vec![json!({"name": "demo_tool"})];

        let v2024 = McpProtocol::V2024_11_05.wrap_list_result("tools", items.clone(), "private", 60000);
        assert!(v2024.get("resultType").is_none());
        assert!(v2024.get("ttlMs").is_none());
        assert!(v2024.get("cacheScope").is_none());

        let v2025 = McpProtocol::V2025_06_18.wrap_list_result("tools", items.clone(), "private", 60000);
        assert!(v2025.get("resultType").is_none());

        let v2026 = McpProtocol::V2026_07_28.wrap_list_result("tools", items, "private", 60000);
        assert_eq!(v2026["resultType"], "complete");
        assert_eq!(v2026["ttlMs"], 60000);
    }
}
