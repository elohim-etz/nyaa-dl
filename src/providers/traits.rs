//! The provider contract. The core/manager/UI depend only on this trait.

use async_trait::async_trait;

use crate::core::errors::Result;
use crate::core::events::{DownloadControl, ProgressSender};
use crate::core::models::{
    DownloadOptions, DownloadRequest, DownloadResult, FormatSelection, MediaFormat, MediaMetadata,
};

#[derive(Clone, Debug, Default)]
pub struct ProviderCapabilities {
    pub playlists: bool,
    pub format_selection: bool,
    pub subtitles: bool,
    pub live_progress: bool,
    /// Whether running downloads can be paused (process-level on unix).
    pub pause: bool,
    /// Whether separate audio/video streams can be merged.
    pub merge: bool,
}

#[async_trait]
pub trait DownloadProvider: Send + Sync {
    fn name(&self) -> &str;

    fn capabilities(&self) -> ProviderCapabilities;

    /// Check runtime dependencies; return a friendly error if unavailable.
    fn availability(&self) -> Result<()>;

    async fn supports_url(&self, url: &str) -> Result<bool>;

    async fn extract_metadata(&self, url: &str) -> Result<MediaMetadata>;

    async fn get_formats(&self, url: &str) -> Result<Vec<MediaFormat>> {
        Ok(self.extract_metadata(url).await?.formats)
    }

    async fn download(
        &self,
        request: DownloadRequest,
        progress: ProgressSender,
        control: DownloadControl,
    ) -> Result<DownloadResult>;

    /// Selection derived from the user's configured preferences.
    fn preferred_selection(&self) -> FormatSelection {
        FormatSelection::Best
    }

    fn default_filename_template(&self) -> String {
        "{title}.{ext}".to_string()
    }

    fn default_options(&self) -> DownloadOptions {
        DownloadOptions::default()
    }

    async fn version(&self) -> Option<String> {
        None
    }
}
