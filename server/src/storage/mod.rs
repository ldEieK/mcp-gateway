pub mod bootstrap;
pub mod config_store;
pub mod migrations;

use std::str::FromStr;
use std::time::Duration;

use anyhow::Result;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

use crate::common::{AppConfig, CryptoService};

#[derive(Clone)]
pub struct Storage {
    pub pool: SqlitePool,
    pub crypto: CryptoService,
}

impl Storage {
    pub async fn connect_and_init(cfg: &AppConfig, crypto: CryptoService) -> Result<Self> {
        tokio::fs::create_dir_all(&cfg.data_dir).await?;
        tokio::fs::create_dir_all(cfg.skills_dir()).await?;
        tokio::fs::create_dir_all(cfg.envs_dir()).await?;
        tokio::fs::create_dir_all(cfg.skill_envs_dir()).await?;
        tokio::fs::create_dir_all(cfg.backups_dir()).await?;
        tokio::fs::create_dir_all(cfg.tmp_dir()).await?;

        let connect_opts = match &cfg.database_url {
            Some(url) if !url.trim().is_empty() => SqliteConnectOptions::from_str(url)?,
            _ => SqliteConnectOptions::new().filename(cfg.db_file_path()),
        }
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(Duration::from_secs(20));

        let pool = SqlitePoolOptions::new()
            .max_connections(cfg.max_db_connections)
            .connect_with(connect_opts)
            .await?;

        let storage = Self { pool, crypto };

        migrations::run_auto_migrations(&storage.pool).await?;
        bootstrap::ensure_default_records(&storage, cfg).await?;

        Ok(storage)
    }
}
