//! Typed TOML configuration: XDG paths, defaults, validation, env overrides,
//! and save-with-unknown-key-preservation.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::errors::{CoreError, Result};
use crate::utils;

pub const THEMES: &[&str] = &["default", "mocha"];
pub const CONTAINERS: &[&str] = &["auto", "mkv", "mp4", "webm"];
pub const AUDIO_FORMATS: &[&str] = &["mp3", "opus", "m4a", "flac", "wav", "vorbis", "aac"];
pub const LOG_LEVELS: &[&str] = &["error", "warn", "info", "debug", "trace"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub download_directory: String,
    pub temporary_directory: String,
    pub max_concurrent_downloads: usize,
    pub theme: String,
    pub show_notifications: bool,
    pub resume_queue_on_start: bool,
    pub history_limit: usize,
    pub log_level: String,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            download_directory: "~/Downloads".into(),
            temporary_directory: "~/.cache/tui-downloader".into(),
            max_concurrent_downloads: 3,
            theme: "default".into(),
            show_notifications: true,
            resume_queue_on_start: true,
            history_limit: 500,
            log_level: "info".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoPrefs {
    pub default_quality: String,
    pub preferred_codec: Option<String>,
    pub preferred_container: String,
}

impl Default for VideoPrefs {
    fn default() -> Self {
        Self {
            default_quality: "bestvideo".into(),
            preferred_codec: None,
            preferred_container: "mkv".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioPrefs {
    pub default_quality: String,
    pub preferred_codec: Option<String>,
    pub extract_audio: bool,
    pub audio_format: String,
    pub audio_quality: String,
}

impl Default for AudioPrefs {
    fn default() -> Self {
        Self {
            default_quality: "bestaudio".into(),
            preferred_codec: None,
            extract_audio: false,
            audio_format: "opus".into(),
            audio_quality: "0".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadPrefs {
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub embed_chapters: bool,
    pub embed_subtitles: bool,
    pub write_subtitles: bool,
    pub write_auto_subtitles: bool,
    pub subtitles_languages: Vec<String>,
    pub download_playlist: bool,
    pub retries: u32,
    pub fragment_retries: u32,
    pub concurrent_fragments: u32,
    pub rate_limit: Option<String>,
    pub cookies_file: Option<String>,
    pub cookies_from_browser: Option<String>,
    pub proxy: Option<String>,
    pub sponsorblock_remove: Vec<String>,
}

impl Default for DownloadPrefs {
    fn default() -> Self {
        Self {
            embed_metadata: true,
            embed_thumbnail: true,
            embed_chapters: true,
            embed_subtitles: false,
            write_subtitles: false,
            write_auto_subtitles: false,
            subtitles_languages: vec!["en".into()],
            download_playlist: true,
            retries: 10,
            fragment_retries: 10,
            concurrent_fragments: 1,
            rate_limit: None,
            cookies_file: None,
            cookies_from_browser: None,
            proxy: None,
            sponsorblock_remove: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputPrefs {
    pub filename_template: String,
}

impl Default for OutputPrefs {
    fn default() -> Self {
        Self { filename_template: "%(title)s.%(ext)s".into() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct YtDlpConfig {
    pub enabled: bool,
    pub executable: String,
    pub ffmpeg_executable: String,
    pub ignore_config: bool,
    pub video: VideoPrefs,
    pub audio: AudioPrefs,
    pub download: DownloadPrefs,
    pub output: OutputPrefs,
}

impl Default for YtDlpConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            executable: "yt-dlp".into(),
            ffmpeg_executable: "ffmpeg".into(),
            ignore_config: true,
            video: VideoPrefs::default(),
            audio: AudioPrefs::default(),
            download: DownloadPrefs::default(),
            output: OutputPrefs::default(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProvidersConfig {
    pub yt_dlp: YtDlpConfig,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub confirm_before_download: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self { confirm_before_download: true }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: GeneralConfig,
    pub providers: ProvidersConfig,
    pub ui: UiConfig,
}

impl Config {
    pub fn example() -> &'static str {
        include_str!("../../config/config.example.toml")
    }

    /// Load config. A missing *default* file is fine (defaults are used);
    /// a missing explicitly-requested file is an error.
    /// Returns (config, resolved path, raw TOML for unknown-key preservation).
    pub fn load(explicit: Option<&Path>) -> Result<(Config, PathBuf, Option<toml::Value>)> {
        let path = explicit.map(PathBuf::from).unwrap_or_else(utils::config_path);
        if !path.exists() {
            if explicit.is_some() {
                return Err(CoreError::Config(format!(
                    "config file not found: {}",
                    path.display()
                )));
            }
            let cfg = Config::default();
            cfg.validate()?;
            return Ok((cfg, path, None));
        }
        let text = std::fs::read_to_string(&path)?;
        let raw: toml::Value = toml::from_str(&text)?;
        let cfg: Config = toml::from_str(&text)?;
        cfg.validate()?;
        Ok((cfg, path, Some(raw)))
    }

    pub fn validate(&self) -> Result<()> {
        let mut errors: Vec<String> = Vec::new();
        let g = &self.general;
        if !(1..=32).contains(&g.max_concurrent_downloads) {
            errors.push("general.max_concurrent_downloads must be 1..=32".into());
        }
        if g.history_limit > 100_000 {
            errors.push("general.history_limit must be <= 100000".into());
        }
        if g.download_directory.trim().is_empty() {
            errors.push("general.download_directory must not be empty".into());
        }
        if !LOG_LEVELS.contains(&g.log_level.as_str()) {
            errors.push(format!("general.log_level must be one of {LOG_LEVELS:?}"));
        }
        if !THEMES.contains(&g.theme.as_str()) {
            tracing::warn!(theme = %g.theme, "unknown theme; falling back to 'default'");
        }
        let y = &self.providers.yt_dlp;
        if !CONTAINERS.contains(&y.video.preferred_container.as_str()) {
            errors.push(format!(
                "providers.yt_dlp.video.preferred_container must be one of {CONTAINERS:?}"
            ));
        }
        if !AUDIO_FORMATS.contains(&y.audio.audio_format.as_str()) {
            errors.push(format!(
                "providers.yt_dlp.audio.audio_format must be one of {AUDIO_FORMATS:?}"
            ));
        }
        if y.download.retries > 100 || y.download.fragment_retries > 100 {
            errors.push("retries and fragment_retries must be <= 100".into());
        }
        if !(1..=32).contains(&y.download.concurrent_fragments) {
            errors.push("concurrent_fragments must be 1..=32".into());
        }
        let t = &y.output.filename_template;
        if t.trim().is_empty() || t.starts_with('/') || t.contains("..") {
            errors.push(
                "output.filename_template must be relative, non-empty, and without '..'".into(),
            );
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(CoreError::Config(errors.join("; ")))
        }
    }

    pub fn apply_env(&mut self) {
        self.apply_env_pairs(std::env::vars());
    }

    /// Testable env override application.
    pub fn apply_env_pairs(&mut self, vars: impl IntoIterator<Item = (String, String)>) {
        for (k, v) in vars {
            match k.as_str() {
                "TUI_DOWNLOADER_DOWNLOAD_DIR" => self.general.download_directory = v,
                "TUI_DOWNLOADER_MAX_CONCURRENT" => {
                    if let Ok(n) = v.parse() {
                        self.general.max_concurrent_downloads = n;
                    }
                }
                "TUI_DOWNLOADER_THEME" => self.general.theme = v,
                "TUI_DOWNLOADER_LOG_LEVEL" => self.general.log_level = v,
                "TUI_DOWNLOADER_YT_DLP" => self.providers.yt_dlp.executable = v,
                "TUI_DOWNLOADER_FFMPEG" => self.providers.yt_dlp.ffmpeg_executable = v,
                _ => {}
            }
        }
    }

    /// Save, merging typed values over the previously-loaded raw TOML so
    /// unknown keys (future providers, comments-as-keys, etc.) survive.
    /// Returns the merged value (callers should keep it as the new raw).
    pub async fn save(&self, path: &Path, raw: Option<&toml::Value>) -> Result<toml::Value> {
        self.validate()?;
        let typed: toml::Value = toml::from_str(&toml::to_string(self)?)?;
        let merged = match raw {
            Some(r) => {
                let mut m = r.clone();
                merge_values(&mut m, typed);
                m
            }
            None => typed,
        };
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(path, toml::to_string_pretty(&merged)?).await?;
        Ok(merged)
    }
}

/// Deep-merge `overlay` into `base`; overlay wins on conflicts.
pub fn merge_values(base: &mut toml::Value, overlay: toml::Value) {
    match (base, overlay) {
        (toml::Value::Table(b), toml::Value::Table(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(existing) => merge_values(existing, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        Config::default().validate().unwrap();
    }

    #[test]
    fn example_file_parses_and_validates() {
        let cfg: Config = toml::from_str(Config::example()).unwrap();
        cfg.validate().unwrap();
        assert_eq!(cfg.providers.yt_dlp.video.preferred_codec.as_deref(), Some("av1"));
    }

    #[test]
    fn invalid_values_rejected() {
        let cfg = Config {
            general: GeneralConfig { max_concurrent_downloads: 0, ..Default::default() },
            ..Default::default()
        };
        assert!(cfg.validate().is_err());
        let cfg = Config {
            providers: ProvidersConfig {
                yt_dlp: YtDlpConfig {
                    output: OutputPrefs { filename_template: "/abs/%(title)s".into() },
                    ..Default::default()
                },
            },
            ..Default::default()
        };
        assert!(cfg.validate().is_err());
        let cfg = Config {
            providers: ProvidersConfig {
                yt_dlp: YtDlpConfig {
                    audio: AudioPrefs { audio_format: "wma".into(), ..Default::default() },
                    ..Default::default()
                },
            },
            ..Default::default()
        };
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn partial_file_uses_defaults() {
        let cfg: Config = toml::from_str("[general]\ntheme = \"mocha\"\n").unwrap();
        assert_eq!(cfg.general.theme, "mocha");
        assert_eq!(cfg.general.max_concurrent_downloads, 3);
        assert!(cfg.providers.yt_dlp.enabled);
    }

    #[test]
    fn merge_preserves_unknown_keys() {
        let mut raw: toml::Value =
            toml::from_str("[general]\nfuture_key = \"keep\"\n[providers.future]\nx = 1\n")
                .unwrap();
        let typed: toml::Value =
            toml::from_str(&toml::to_string(&Config::default()).unwrap()).unwrap();
        merge_values(&mut raw, typed);
        assert_eq!(raw["general"]["future_key"].as_str(), Some("keep"));
        assert_eq!(raw["providers"]["future"]["x"].as_integer(), Some(1));
        assert_eq!(raw["general"]["max_concurrent_downloads"].as_integer(), Some(3));
    }

    #[test]
    fn env_overrides() {
        let mut cfg = Config::default();
        cfg.apply_env_pairs(vec![
            ("TUI_DOWNLOADER_DOWNLOAD_DIR".into(), "/tmp/dl".into()),
            ("TUI_DOWNLOADER_MAX_CONCURRENT".into(), "7".into()),
            ("TUI_DOWNLOADER_YT_DLP".into(), "/nix/store/x/bin/yt-dlp".into()),
            ("UNRELATED".into(), "x".into()),
        ]);
        assert_eq!(cfg.general.download_directory, "/tmp/dl");
        assert_eq!(cfg.general.max_concurrent_downloads, 7);
        assert_eq!(cfg.providers.yt_dlp.executable, "/nix/store/x/bin/yt-dlp");
    }
}
