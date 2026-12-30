mod api;
mod common;
mod domain;
mod protocol;
mod service;
mod state;
mod storage;

use anyhow::Result;
use tracing_subscriber::EnvFilter;

use crate::{
    common::{AppConfig, CryptoService},
    state::AppState,
    storage::Storage,
};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,mcp_gateway_server=debug")),
        )
        .init();

    let cfg = AppConfig::load();
    let crypto = CryptoService::new(&cfg.master_key);
    let storage = Storage::connect_and_init(&cfg, crypto).await?;

    let state = AppState::new(cfg.clone(), storage);
    let app = api::build_router(state);

    let listen_addr = format!("{}:{}", cfg.server_host, cfg.server_port);
    let listener = tokio::net::TcpListener::bind(&listen_addr).await?;

    tracing::info!(
        "MCP Gateway & Agent Skills Center 启动于 http://{listen_addr} | Streamable HTTP: /mcp | HTTP+SSE: /sse | 技能索引: /api/public/skills | 数据目录: {:?}",
        cfg.data_dir
    );
    if cfg.is_plain_http_public() {
        tracing::warn!(
            "当前运行于纯 HTTP 模式 ({})。内网开发可直接使用；若暴露公网，建议在前端反向代理终止 TLS 并开启访问凭证。",
            cfg.public_base_url
        );
    }

    axum::serve(listener, app).await?;
    Ok(())
}
