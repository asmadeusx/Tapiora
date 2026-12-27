use anyhow::{Context, Result};

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub public_base_url: String,
    pub attachments_dir: String,
    pub backups_dir: String,
    pub backup_stale_hours: i64,
    pub sentry_dsn: Option<String>,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let database_url = std::env::var("DATABASE_URL")
            .context("DATABASE_URL environment variable must be set")?;

        let bind_addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string());

        let public_base_url = std::env::var("PUBLIC_BASE_URL")
            .unwrap_or_else(|_| "http://localhost:8080".to_string())
            .trim_end_matches('/')
            .to_string();

        let attachments_dir =
            std::env::var("ATTACHMENTS_DIR").unwrap_or_else(|_| "data/attachments".to_string());
        let backups_dir =
            std::env::var("BACKUPS_DIR").unwrap_or_else(|_| "data/backups".to_string());
        let backup_stale_hours = std::env::var("BACKUP_STALE_HOURS")
            .ok()
            .and_then(|value| value.parse::<i64>().ok())
            .filter(|value| (1..=720).contains(value))
            .unwrap_or(26);
        let sentry_dsn = std::env::var("SENTRY_DSN")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());

        Ok(Self {
            database_url,
            bind_addr,
            public_base_url,
            attachments_dir,
            backups_dir,
            backup_stale_hours,
            sentry_dsn,
        })
    }

    pub fn cookie_secure(&self) -> bool {
        self.public_base_url.starts_with("https://")
    }
}
