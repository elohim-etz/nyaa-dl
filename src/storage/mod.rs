//! Persistence abstraction. The JSON backend is intentionally simple;
//! a SQLite backend can implement the same trait without touching the manager.

use std::path::PathBuf;

use async_trait::async_trait;

use crate::core::errors::{CoreError, Result};
use crate::core::models::{DownloadPreferences, DownloadRecord};
use crate::utils;

#[async_trait]
pub trait Storage: Send + Sync {
    async fn load(&self) -> Result<Vec<DownloadRecord>>;
    async fn save(&self, records: &[DownloadRecord]) -> Result<()>;

    async fn load_preferences(&self) -> Result<Option<DownloadPreferences>> {
        Ok(None)
    }

    async fn save_preferences(&self, _prefs: &DownloadPreferences) -> Result<()> {
        Ok(())
    }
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

    fn preferences_path(&self) -> PathBuf {
        self.path.parent().unwrap_or_else(|| std::path::Path::new(".")).join("preferences.json")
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

    async fn load_preferences(&self) -> Result<Option<DownloadPreferences>> {
        let path = self.preferences_path();
        if !path.exists() {
            return Ok(None);
        }

        let text = tokio::fs::read_to_string(&path).await?;
        match serde_json::from_str::<DownloadPreferences>(&text) {
            Ok(prefs) => Ok(Some(prefs)),
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    path = %path.display(),
                    "corrupt preferences file; ignoring it"
                );
                let backup = path.with_extension("json.corrupt");
                let _ = tokio::fs::rename(&path, &backup).await;
                Ok(None)
            }
        }
    }

    async fn save_preferences(&self, prefs: &DownloadPreferences) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let path = self.preferences_path();
        let data = serde_json::to_vec_pretty(prefs)?;
        let tmp = path.with_extension("json.tmp");

        tokio::fs::write(&tmp, data).await?;
        tokio::fs::rename(&tmp, &path)
            .await
            .map_err(|e| CoreError::Storage(format!("preferences atomic rename failed: {e}")))?;

        Ok(())
    }
}
