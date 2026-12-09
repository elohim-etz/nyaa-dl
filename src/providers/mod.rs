//! Provider registry: detection, explicit selection, capability discovery.

pub mod traits;
pub mod yt_dlp;

use std::sync::Arc;

use crate::config::Config;
use crate::core::errors::{CoreError, Result};
use traits::DownloadProvider;

pub struct ProviderRegistry {
    providers: Vec<Arc<dyn DownloadProvider>>,
}

impl ProviderRegistry {
    /// Build the registry from configuration. To add a future provider,
    /// construct it here (order = detection priority; first match wins).
    pub fn new(cfg: &Config) -> Self {
        let mut providers: Vec<Arc<dyn DownloadProvider>> = Vec::new();
        if cfg.providers.yt_dlp.enabled {
            providers.push(Arc::new(yt_dlp::YtDlpProvider::new(&cfg.providers.yt_dlp)));
        }
        Self { providers }
    }

    /// Construct from an explicit list (used by tests and embedders).
    pub fn from_providers(providers: Vec<Arc<dyn DownloadProvider>>) -> Self {
        Self { providers }
    }

    pub fn list(&self) -> &[Arc<dyn DownloadProvider>] {
        &self.providers
    }

    pub fn by_name(&self, name: &str) -> Option<Arc<dyn DownloadProvider>> {
        self.providers.iter().find(|p| p.name() == name).cloned()
    }

    pub async fn detect(&self, url: &str) -> Result<Arc<dyn DownloadProvider>> {
        for p in &self.providers {
            match p.supports_url(url).await {
                Ok(true) => return Ok(p.clone()),
                Ok(false) => {}
                Err(e) => tracing::debug!(provider = p.name(), error = %e, "supports_url failed"),
            }
        }
        Err(CoreError::NoProvider(url.to_string()))
    }
}
