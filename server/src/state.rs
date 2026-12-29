use std::sync::{atomic::AtomicBool, Arc};
use std::time::Duration;

use dashmap::DashMap;
use tokio::sync::{broadcast, Semaphore};

use crate::{common::AppConfig, storage::Storage};

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub storage: Storage,
    pub http_client: reqwest::Client,
    pub backend_semaphores: Arc<DashMap<String, Arc<Semaphore>>>,
    pub task_cancel_flags: Arc<DashMap<String, Arc<AtomicBool>>>,
    pub task_events_tx: broadcast::Sender<String>,
    pub rate_windows: Arc<DashMap<String, (u64, u32)>>,
    pub revoked_sessions: Arc<DashMap<String, i64>>,
}

impl AppState {
    pub fn new(config: AppConfig, storage: Storage) -> Self {
        let http_client = reqwest::Client::builder()
            .user_agent("mcp-gateway-server/0.1.0")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .expect("reqwest client build");

        let (task_events_tx, _) = broadcast::channel(256);

        Self {
            config,
            storage,
            http_client,
            backend_semaphores: Arc::new(DashMap::new()),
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
}
