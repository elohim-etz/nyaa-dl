//! Generic form engine used by the Download Options and Settings screens.

use crate::config::{Config, CONTAINERS, LOG_LEVELS, THEMES};
use crate::core::errors::{CoreError, Result};
use crate::core::models::{DownloadOptions, DownloadRequest};
use crate::utils;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldKind {
    Text,
    Bool,
    Cycle(&'static [&'static str]),
    ReadOnly,
    Action,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub value: String,
}

#[derive(Clone, Debug, Default)]
pub struct Form {
    pub fields: Vec<Field>,
    pub sel: usize,
}

fn b(v: bool) -> String {
    if v {
        "on".into()
    } else {
        "off".into()
    }
}

fn parse_bool(v: &str) -> bool {
    v == "on" || v == "true"
}

fn opt(v: &str) -> Option<String> {
    let t = v.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

impl Form {
    pub fn value(&self, key: &str) -> &str {
        self.fields.iter().find(|f| f.key == key).map(|f| f.value.as_str()).unwrap_or("")
    }

    pub fn set_value(&mut self, key: &str, value: String) {
        if let Some(f) = self.fields.iter_mut().find(|f| f.key == key) {
            f.value = value;
        }
    }

    pub fn selected(&self) -> Option<&Field> {
        self.fields.get(self.sel)
    }

    /// Space/Enter behavior for the selected field. Returns true if the
    /// field was toggled/cycled in place.
    pub fn toggle(&mut self) -> bool {
        let Some(f) = self.fields.get_mut(self.sel) else { return false };
        match f.kind {
            FieldKind::Bool => {
                f.value = b(!parse_bool(&f.value));
                true
            }
            FieldKind::Cycle(values) => {
                let idx = values.iter().position(|v| *v == f.value).unwrap_or(0);
                f.value = values[(idx + 1) % values.len()].to_string();
                true
            }
            _ => false,
        }
    }

    pub fn down(&mut self) {
        self.sel = (self.sel + 1).min(self.fields.len().saturating_sub(1));
    }

    pub fn up(&mut self) {
        self.sel = self.sel.saturating_sub(1);
    }
}

fn text(key: &'static str, label: &'static str, value: String) -> Field {
    Field { key, label, kind: FieldKind::Text, value }
}

fn bool_field(key: &'static str, label: &'static str, value: bool) -> Field {
    Field { key, label, kind: FieldKind::Bool, value: b(value) }
}

pub fn build_options(req: &DownloadRequest) -> Form {
    let o = &req.options;
    let extra = |k: &str| o.provider_extras.get(k).cloned().unwrap_or_default();
    let fields = vec![
        Field {
            key: "selection",
            label: "Selection",
            kind: FieldKind::ReadOnly,
            value: req.selection.summary(),
        },
        text("output_dir", "Output directory", req.output_dir.clone()),
        text("filename_template", "Filename template", req.filename_template.clone()),
        Field {
            key: "merge_container",
            label: "Merge container",
            kind: FieldKind::Cycle(CONTAINERS),
            value: o.merge_container.clone().unwrap_or_else(|| "auto".into()),
        },
        Field {
            key: "extract_audio",
            label: "Extract audio as",
            kind: FieldKind::Cycle(AUDIO_EXTRACT),
            value: o.extract_audio.clone().unwrap_or_else(|| "off".into()),
        },
        text("audio_quality", "Audio quality", o.audio_quality.clone()),
        bool_field("write_subtitles", "Write subtitles", o.write_subtitles),
        bool_field("write_auto_subtitles", "Write auto subtitles", o.write_auto_subtitles),
        bool_field("embed_subtitles", "Embed subtitles", o.embed_subtitles),
        text("subtitle_langs", "Subtitle languages", o.subtitle_langs.join(",")),
        bool_field("embed_metadata", "Embed metadata", o.embed_metadata),
        bool_field("embed_thumbnail", "Embed thumbnail", o.embed_thumbnail),
        bool_field("embed_chapters", "Embed chapters", o.embed_chapters),
        bool_field("write_thumbnail", "Write thumbnail file", o.write_thumbnail),
        bool_field("download_playlist", "Download playlist", o.download_playlist),
        text(
            "playlist_items",
            "Playlist items (e.g. 1-5,8)",
            o.playlist_items.clone().unwrap_or_default(),
        ),
        text("rate_limit", "Rate limit (e.g. 5M)", o.rate_limit.clone().unwrap_or_default()),
        text("retries", "Retries", o.retries.to_string()),
        text("fragment_retries", "Fragment retries", o.fragment_retries.to_string()),
        text("concurrent_fragments", "Concurrent fragments", o.concurrent_fragments.to_string()),
        text("cookies_file", "Cookies file", o.cookies_file.clone().unwrap_or_default()),
        text("cookies_from_browser", "Cookies from browser", extra("cookies_from_browser")),
        text("proxy", "Proxy", o.proxy.clone().unwrap_or_default()),
        text("sponsorblock_remove", "SponsorBlock remove", extra("sponsorblock_remove")),
        text("format_sort", "Format sort (e.g. res:1080)", extra("format_sort")),
        text("extra_args", "Advanced yt-dlp args", o.extra_args.join(" ")),
        Field {
            key: "start",
            label: "▶ Start download",
            kind: FieldKind::Action,
            value: String::new(),
        },
    ];
    Form { fields, sel: 0 }
}

pub const AUDIO_EXTRACT: &[&str] = &["off", "mp3", "opus", "m4a", "flac", "wav", "vorbis", "aac"];

fn num(v: &str, label: &str, max: u32) -> Result<u32> {
    let n: u32 =
        v.trim().parse().map_err(|_| CoreError::Config(format!("{label} must be a number")))?;
    if n > max {
        return Err(CoreError::Config(format!("{label} must be <= {max}")));
    }
    Ok(n)
}

pub fn parse_options(form: &Form, base: &DownloadRequest) -> Result<DownloadRequest> {
    let mut req = base.clone();
    req.output_dir = form.value("output_dir").trim().to_string();
    req.filename_template = form.value("filename_template").trim().to_string();
    if req.output_dir.is_empty() {
        return Err(CoreError::Config("output directory must not be empty".into()));
    }
    if req.filename_template.is_empty()
        || req.filename_template.starts_with('/')
        || req.filename_template.contains("..")
    {
        return Err(CoreError::Config(
            "filename template must be relative and without '..'".into(),
        ));
    }
    let mut o = DownloadOptions {
        merge_container: opt(form.value("merge_container")).filter(|c| c != "auto"),
        extract_audio: opt(form.value("extract_audio")).filter(|c| c != "off"),
        audio_quality: form.value("audio_quality").trim().to_string(),
        write_subtitles: parse_bool(form.value("write_subtitles")),
        write_auto_subtitles: parse_bool(form.value("write_auto_subtitles")),
        embed_subtitles: parse_bool(form.value("embed_subtitles")),
        subtitle_langs: form
            .value("subtitle_langs")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
        embed_metadata: parse_bool(form.value("embed_metadata")),
        embed_thumbnail: parse_bool(form.value("embed_thumbnail")),
        embed_chapters: parse_bool(form.value("embed_chapters")),
        write_thumbnail: parse_bool(form.value("write_thumbnail")),
        download_playlist: parse_bool(form.value("download_playlist")),
        playlist_items: opt(form.value("playlist_items")),
        rate_limit: opt(form.value("rate_limit")),
        retries: num(form.value("retries"), "retries", 100)?,
        fragment_retries: num(form.value("fragment_retries"), "fragment retries", 100)?,
        concurrent_fragments: num(form.value("concurrent_fragments"), "concurrent fragments", 32)?,
        cookies_file: opt(form.value("cookies_file")),
        proxy: opt(form.value("proxy")),
        extra_args: utils::split_args(form.value("extra_args"))?,
        provider_extras: Default::default(),
    };
    if o.concurrent_fragments == 0 {
        return Err(CoreError::Config("concurrent fragments must be >= 1".into()));
    }
    for key in ["cookies_from_browser", "sponsorblock_remove", "format_sort"] {
        if let Some(v) = opt(form.value(key)) {
            o.provider_extras.insert(key.to_string(), v);
        }
    }
    req.options = o;
    Ok(req)
}

pub fn build_settings(
    cfg: &Config,
    last_prefs: Option<&crate::core::models::DownloadPreferences>,
) -> Form {
    let g = &cfg.general;
    let fields = vec![
        text(
            "download_directory",
            "Download directory",
            last_prefs
                .map(|p| p.output_dir.clone())
                .unwrap_or_else(|| g.download_directory.clone()),
        ),
        text("max_concurrent", "Max concurrent downloads", g.max_concurrent_downloads.to_string()),
        Field {
            key: "theme",
            label: "Theme",
            kind: FieldKind::Cycle(THEMES),
            value: g.theme.clone(),
        },
        bool_field("show_notifications", "Show notifications", g.show_notifications),
        bool_field("resume_queue", "Resume queue on start", g.resume_queue_on_start),
        text("history_limit", "History limit", g.history_limit.to_string()),
        Field {
            key: "log_level",
            label: "Log level",
            kind: FieldKind::Cycle(LOG_LEVELS),
            value: g.log_level.clone(),
        },
        bool_field("confirm", "Confirm before download", cfg.ui.confirm_before_download),
        text("yt_dlp_executable", "yt-dlp executable", cfg.providers.yt_dlp.executable.clone()),
        text(
            "ffmpeg_executable",
            "ffmpeg executable",
            cfg.providers.yt_dlp.ffmpeg_executable.clone(),
        ),
        Field {
            key: "save",
            label: "💾 Save && apply",
            kind: FieldKind::Action,
            value: String::new(),
        },
        Field {
            key: "reload",
            label: "↻ Reload from disk",
            kind: FieldKind::Action,
            value: String::new(),
        },
    ];
    Form { fields, sel: 0 }
}

pub fn parse_settings(form: &Form, base: &Config) -> Result<Config> {
    let mut cfg = base.clone();
    cfg.general.download_directory = form.value("download_directory").trim().to_string();
    cfg.general.max_concurrent_downloads =
        num(form.value("max_concurrent"), "max concurrent", 32)? as usize;
    cfg.general.theme = form.value("theme").to_string();
    cfg.general.show_notifications = parse_bool(form.value("show_notifications"));
    cfg.general.resume_queue_on_start = parse_bool(form.value("resume_queue"));
    cfg.general.history_limit =
        num(form.value("history_limit"), "history limit", 100_000)? as usize;
    cfg.general.log_level = form.value("log_level").to_string();
    cfg.ui.confirm_before_download = parse_bool(form.value("confirm"));
    cfg.providers.yt_dlp.executable = form.value("yt_dlp_executable").trim().to_string();
    cfg.providers.yt_dlp.ffmpeg_executable = form.value("ffmpeg_executable").trim().to_string();
    cfg.validate()?;
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::FormatSelection;

    fn base_req() -> DownloadRequest {
        DownloadRequest {
            url: "https://x.y/v".into(),
            provider: Some("yt-dlp".into()),
            title_hint: Some("t".into()),
            selection: FormatSelection::Best,
            output_dir: "~/Downloads".into(),
            filename_template: "%(title)s.%(ext)s".into(),
            options: DownloadOptions::default(),
        }
    }

    #[test]
    fn options_roundtrip() {
        let req = base_req();
        let mut form = build_options(&req);
        form.set_value("retries", "5".into());
        form.set_value("extra_args", "--geo-bypass \"--add-header=X-Test: a b\"".into());
        form.set_value("sponsorblock_remove", "sponsor,intro".into());
        let parsed = parse_options(&form, &req).unwrap();
        assert_eq!(parsed.options.retries, 5);
        assert_eq!(parsed.options.extra_args, vec!["--geo-bypass", "--add-header=X-Test: a b"]);
        assert_eq!(
            parsed.options.provider_extras.get("sponsorblock_remove").unwrap(),
            "sponsor,intro"
        );
    }

    #[test]
    fn options_invalid_number() {
        let req = base_req();
        let mut form = build_options(&req);
        form.set_value("retries", "abc".into());
        assert!(parse_options(&form, &req).is_err());
    }

    #[test]
    fn settings_roundtrip() {
        let cfg = Config::default();
        let mut form = build_settings(&cfg, None);
        form.set_value("max_concurrent", "6".into());
        form.set_value("theme", "mocha".into());
        let parsed = parse_settings(&form, &cfg).unwrap();
        assert_eq!(parsed.general.max_concurrent_downloads, 6);
        assert_eq!(parsed.general.theme, "mocha");
    }

    #[test]
    fn toggle_cycles() {
        let req = base_req();
        let mut form = build_options(&req);
        form.sel = form.fields.iter().position(|f| f.key == "merge_container").unwrap();
        assert!(form.toggle());
        assert_eq!(form.value("merge_container"), "mkv");
    }
}
