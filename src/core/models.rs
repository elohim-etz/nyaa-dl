//! Provider-agnostic data model shared by the manager, UI, and storage.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub type DownloadId = u64;

/// One selectable source stream (or a combined stream).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MediaFormat {
    pub format_id: String,
    pub ext: Option<String>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    /// Total bitrate in kbit/s.
    pub tbr: Option<f64>,
    pub abr: Option<f64>,
    pub vbr: Option<f64>,
    pub filesize: Option<u64>,
    pub size_is_approx: bool,
    pub protocol: Option<String>,
    pub dynamic_range: Option<String>,
    pub language: Option<String>,
    pub note: Option<String>,
}

impl MediaFormat {
    pub fn has_video(&self) -> bool {
        self.vcodec.as_deref().is_some_and(|c| !c.is_empty() && c != "none")
            || self.height.is_some()
    }

    pub fn has_audio(&self) -> bool {
        self.acodec.as_deref().is_some_and(|c| !c.is_empty() && c != "none")
    }

    pub fn kind(&self) -> &'static str {
        match (self.has_video(), self.has_audio()) {
            (true, true) => "av",
            (true, false) => "v",
            (false, true) => "a",
            (false, false) => "?",
        }
    }

    pub fn resolution(&self) -> String {
        match (self.width, self.height) {
            (Some(w), Some(h)) => format!("{w}x{h}"),
            (None, Some(h)) => format!("{h}p"),
            _ if self.has_video() => "video".to_string(),
            _ => "audio".to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaylistEntry {
    /// 1-based index within the playlist.
    pub index: usize,
    pub id: String,
    pub title: String,
    pub duration: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MediaMetadata {
    pub id: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub upload_date: Option<String>,
    pub description: Option<String>,
    pub webpage_url: Option<String>,
    pub thumbnail: Option<String>,
    pub extractor: Option<String>,
    pub is_playlist: bool,
    pub entries: Vec<PlaylistEntry>,
    pub formats: Vec<MediaFormat>,
    pub subtitle_langs: Vec<String>,
    pub auto_subtitle_langs: Vec<String>,
}

/// What to download. Providers translate this into their own selection syntax.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormatSelection {
    /// Best video + best audio, falling back to best combined.
    Best,
    BestAudio,
    /// A single exact format id (may be video-only, audio-only, or combined).
    Exact(String),
    /// Independently chosen video and audio format ids, merged by the provider.
    Combined {
        video: String,
        audio: String,
    },
    /// A raw provider-specific selection expression (advanced mode).
    Custom(String),
}

impl FormatSelection {
    pub fn expression(&self) -> String {
        match self {
            Self::Best => "bestvideo+bestaudio/best".to_string(),
            Self::BestAudio => "bestaudio/best".to_string(),
            Self::Exact(id) => id.clone(),
            Self::Combined { video, audio } => format!("{video}+{audio}"),
            Self::Custom(expr) => expr.clone(),
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Best => "best video + best audio".to_string(),
            Self::BestAudio => "best audio only".to_string(),
            Self::Exact(id) => format!("exact format {id}"),
            Self::Combined { video, audio } => format!("video {video} + audio {audio}"),
            Self::Custom(expr) => format!("custom: {expr}"),
        }
    }
}

/// Common download options understood at the core level. Provider-specific
/// extras go into `provider_extras` (providers must reject unknown keys).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadOptions {
    pub merge_container: Option<String>,
    pub extract_audio: Option<String>,
    pub audio_quality: String,
    pub write_subtitles: bool,
    pub write_auto_subtitles: bool,
    pub subtitle_langs: Vec<String>,
    pub embed_subtitles: bool,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub embed_chapters: bool,
    pub write_thumbnail: bool,
    pub rate_limit: Option<String>,
    pub retries: u32,
    pub fragment_retries: u32,
    pub concurrent_fragments: u32,
    pub download_playlist: bool,
    pub playlist_items: Option<String>,
    pub cookies_file: Option<String>,
    pub proxy: Option<String>,
    pub extra_args: Vec<String>,
    pub provider_extras: BTreeMap<String, String>,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            merge_container: None,
            extract_audio: None,
            audio_quality: "0".into(),
            write_subtitles: false,
            write_auto_subtitles: false,
            subtitle_langs: vec!["en".into()],
            embed_subtitles: false,
            embed_metadata: true,
            embed_thumbnail: false,
            embed_chapters: false,
            write_thumbnail: false,
            rate_limit: None,
            retries: 10,
            fragment_retries: 10,
            concurrent_fragments: 1,
            download_playlist: false,
            playlist_items: None,
            cookies_file: None,
            proxy: None,
            extra_args: Vec::new(),
            provider_extras: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadPreferences {
    pub selection: FormatSelection,
    pub output_dir: String,
    pub filename_template: String,
    pub options: DownloadOptions,
}

impl DownloadPreferences {
    pub fn from_request(req: &DownloadRequest) -> Self {
        Self {
            selection: req.selection.clone(),
            output_dir: req.output_dir.clone(),
            filename_template: req.filename_template.clone(),
            options: req.options.clone(),
        }
    }

    pub fn apply_to_request(&self, req: &mut DownloadRequest) {
        req.selection = self.selection.clone();
        req.output_dir = self.output_dir.clone();
        req.filename_template = self.filename_template.clone();

        let mut options = self.options.clone();

        // Playlist item selection is usually URL-specific.
        // Do not accidentally apply "1-5,8" from the previous playlist to every future URL.
        options.playlist_items = None;

        req.options = options;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadRequest {
    pub url: String,
    pub provider: Option<String>,
    pub title_hint: Option<String>,
    pub selection: FormatSelection,
    pub output_dir: String,
    pub filename_template: String,
    pub options: DownloadOptions,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProgressInfo {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub total_is_estimate: bool,
    pub speed_bps: Option<f64>,
    pub eta_secs: Option<u64>,
    pub fragment_index: Option<u64>,
    pub fragment_count: Option<u64>,
}

impl ProgressInfo {
    /// Fraction in `0.0..=1.0`, if a total size is known.
    pub fn percent(&self) -> Option<f64> {
        self.total_bytes
            .filter(|&t| t > 0)
            .map(|t| (self.downloaded_bytes as f64 / t as f64).clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadState {
    Pending,
    Downloading,
    Paused,
    Processing,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadState {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Downloading | Self::Paused | Self::Processing)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "queued",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Processing => "processing",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Pending => "…",
            Self::Downloading => "↓",
            Self::Paused => "‖",
            Self::Processing => "⚙",
            Self::Completed => "✓",
            Self::Failed => "✗",
            Self::Cancelled => "⊘",
        }
    }
}

/// A queue/history entry. The full request is persisted so retries are exact.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadRecord {
    pub id: DownloadId,
    pub request: DownloadRequest,
    pub state: DownloadState,
    pub progress: Option<ProgressInfo>,
    pub stage: Option<String>,
    pub error: Option<String>,
    pub output_path: Option<String>,
    pub created_at: u64,
    pub finished_at: Option<u64>,
    #[serde(default)]
    pub loaded_from_disk: bool,
    #[serde(default = "fn_true")]
    pub in_queue: bool,
}

fn fn_true() -> bool {
    true
}

impl DownloadRecord {
    pub fn title(&self) -> &str {
        self.request.title_hint.as_deref().unwrap_or(&self.request.url)
    }
}

#[derive(Clone, Debug, Default)]
pub struct DownloadResult {
    pub output_path: Option<String>,
    pub bytes_downloaded: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_expressions() {
        assert_eq!(FormatSelection::Best.expression(), "bestvideo+bestaudio/best");
        assert_eq!(FormatSelection::BestAudio.expression(), "bestaudio/best");
        assert_eq!(FormatSelection::Exact("251".into()).expression(), "251");
        assert_eq!(
            FormatSelection::Combined { video: "399".into(), audio: "251".into() }.expression(),
            "399+251"
        );
        assert_eq!(FormatSelection::Custom("bv*+ba/b".into()).expression(), "bv*+ba/b");
    }

    #[test]
    fn format_kind_detection() {
        let mut f = MediaFormat { format_id: "1".into(), ..Default::default() };
        assert_eq!(f.kind(), "?");
        f.vcodec = Some("none".into());
        f.acodec = Some("opus".into());
        assert_eq!(f.kind(), "a");
        f.vcodec = Some("av01.0.08M.08".into());
        assert_eq!(f.kind(), "av");
        f.acodec = Some("none".into());
        assert_eq!(f.kind(), "v");
    }

    #[test]
    fn percent_clamped_and_none() {
        let p = ProgressInfo::default();
        assert!(p.percent().is_none());
        let p =
            ProgressInfo { total_bytes: Some(100), downloaded_bytes: 150, ..Default::default() };
        assert_eq!(p.percent(), Some(1.0));
        let p = ProgressInfo { downloaded_bytes: 50, ..p };
        assert_eq!(p.percent(), Some(0.5));
    }

    #[test]
    fn state_predicates() {
        assert!(DownloadState::Completed.is_terminal());
        assert!(DownloadState::Downloading.is_active());
        assert!(!DownloadState::Pending.is_terminal());
        assert!(!DownloadState::Failed.is_active());
    }

    #[test]
    fn preferences_apply_but_clear_playlist_items() {
        let req = DownloadRequest {
            url: "https://example.com/old".into(),
            provider: Some("yt-dlp".into()),
            title_hint: Some("old".into()),
            selection: FormatSelection::Custom("bv[height<=1080]+ba/b".into()),
            output_dir: "~/Videos".into(),
            filename_template: "%(title)s [%(id)s].%(ext)s".into(),
            options: DownloadOptions {
                merge_container: Some("mp4".into()),
                playlist_items: Some("1-5".into()),
                ..Default::default()
            },
        };

        let prefs = DownloadPreferences::from_request(&req);

        let mut next = DownloadRequest {
            url: "https://example.com/new".into(),
            provider: Some("yt-dlp".into()),
            title_hint: Some("new".into()),
            selection: FormatSelection::Best,
            output_dir: "~/Downloads".into(),
            filename_template: "%(title)s.%(ext)s".into(),
            options: DownloadOptions::default(),
        };

        prefs.apply_to_request(&mut next);

        assert_eq!(next.output_dir, "~/Videos");
        assert_eq!(next.filename_template, "%(title)s [%(id)s].%(ext)s");
        assert_eq!(next.options.merge_container.as_deref(), Some("mp4"));
        assert_eq!(next.options.playlist_items, None);
        assert_eq!(next.selection.expression(), "bv[height<=1080]+ba/b");
    }
}
