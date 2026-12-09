//! Persistence abstraction. The JSON backend is intentionally simple;
//! a SQLite backend can implement the same trait without touching the manager.

use std::path::PathBuf;

use async_trait::async_trait;

use crate::core::errors::{CoreError, Result};
use crate::core::models::DownloadRecord;
use crate::utils;

#[async_trait]
pub trait Storage: Send + Sync {
    async fn load(&self) -> Result<Vec<DownloadRecord>>;
    async fn save(&self, records: &[DownloadRecord]) -> Result<()>;
}

pub struct JsonStore {
    path: PathBuf,
}

impl JsonStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn default_path() -> PathBuf {
        utils::state_path()
    }
}

#[async_trait]
impl Storage for JsonStore {
    async fn load(&self) -> Result<Vec<DownloadRecord>> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let text = tokio::fs::read_to_string(&self.path).await?;
        match serde_json::from_str::<Vec<DownloadRecord>>(&text) {
            Ok(records) => Ok(records),
            Err(e) => {
                // Corrupt state must not prevent startup. Keep a backup for
                // inspection and surface the problem in the log.
                tracing::warn!(error = %e, path = %self.path.display(), "corrupt state file; starting empty");
                let backup = self.path.with_extension("json.corrupt");
                let _ = tokio::fs::rename(&self.path, &backup).await;
                Ok(Vec::new())
            }
        }
    }

    async fn save(&self, records: &[DownloadRecord]) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let data = serde_json::to_vec_pretty(records)?;
        let tmp = self.path.with_extension("json.tmp");
        tokio::fs::write(&tmp, data).await?;
        tokio::fs::rename(&tmp, &self.path)
            .await
            .map_err(|e| CoreError::Storage(format!("atomic rename failed: {e}")))?;
        Ok(())
    }
}
