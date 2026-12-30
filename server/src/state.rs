use std::sync::{atomic::AtomicBool, Arc};
use std::time::Duration;

use chrono::Utc;
use dashmap::DashMap;
use serde_json::{json, Value};
use tokio::sync::{broadcast, Semaphore};

use crate::{
    common::AppConfig,
    protocol::{DownstreamSession, McpClientSession},
    storage::Storage,
};

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub storage: Storage,
    pub http_client: reqwest::Client,
    pub backend_semaphores: Arc<DashMap<String, Arc<Semaphore>>>,
    pub mcp_sessions: Arc<DashMap<String, Arc<McpClientSession>>>,
    pub downstream_sessions: Arc<DashMap<String, DownstreamSession>>,
    pub mcp_notifications_tx: broadcast::Sender<Value>,
    pub task_cancel_flags: Arc<DashMap<String, Arc<AtomicBool>>>,
    pub task_events_tx: broadcast::Sender<String>,
    pub rate_windows: Arc<DashMap<String, (u64, u32)>>,
    pub revoked_sessions: Arc<DashMap<String, i64>>,
}

impl AppState {
    pub fn new(config: AppConfig, storage: Storage) -> Self {
        let http_client = reqwest::Client::builder()
            .user_agent("mcp-gateway-server/0.2.0")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .expect("reqwest client build");

        let (task_events_tx, _) = broadcast::channel(256);
        let (mcp_notifications_tx, _) = broadcast::channel(256);

        Self {
            config,
            storage,
            http_client,
            backend_semaphores: Arc::new(DashMap::new()),
            mcp_sessions: Arc::new(DashMap::new()),
            downstream_sessions: Arc::new(DashMap::new()),
            mcp_notifications_tx,
            task_cancel_flags: Arc::new(DashMap::new()),
            task_events_tx,
            rate_windows: Arc::new(DashMap::new()),
            revoked_sessions: Arc::new(DashMap::new()),
        }
    }

    pub fn backend_semaphore(&self, backend_id: &str, limit: usize) -> Arc<Semaphore> {
        let capped = limit.clamp(1, 256);
        self.backend_semaphores
            .entry(backend_id.to_string())
            .or_insert_with(|| Arc::new(Semaphore::new(capped)))
            .clone()
    }

    pub fn refresh_backend_semaphore(&self, backend_id: &str, limit: usize) {
        let capped = limit.clamp(1, 256);
        self.backend_semaphores
            .insert(backend_id.to_string(), Arc::new(Semaphore::new(capped)));
    }

    pub fn invalidate_downstream_session(&self, backend_id: &str) {
        self.downstream_sessions.remove(backend_id);
    }

    pub fn evict_expired_mcp_sessions(&self, ttl_secs: u64) {
        let now = Utc::now().timestamp();
        self.mcp_sessions
            .retain(|_, sess| !sess.is_expired(now, ttl_secs));
    }

    pub fn broadcast_mcp_notification(&self, method: &str) {
        let notif = json!({
            "jsonrpc": "2.0",
            "method": method
        });
        let _ = self.mcp_notifications_tx.send(notif);
    }
}
