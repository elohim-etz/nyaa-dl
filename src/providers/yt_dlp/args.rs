//! Pure yt-dlp argv construction. Fully unit-testable, no subprocesses.

use std::collections::BTreeMap;
use std::path::Path;

use crate::config::{YtDlpConfig, AUDIO_FORMATS, CONTAINERS};
use crate::core::errors::{CoreError, Result};
use crate::core::models::{DownloadOptions, DownloadRequest, FormatSelection};
use crate::utils;

/// Marker prefixes for machine-readable lines (see parser.rs).
pub const PROGRESS_PREFIX: &str = "TD:P";
pub const POSTPROCESS_PREFIX: &str = "TD:PP";
pub const FILEPATH_PREFIX: &str = "TD:F";

fn push2(a: &mut Vec<String>, flag: &str, value: impl Into<String>) {
    a.push(flag.to_string());
    a.push(value.into());
}

fn codec_prefix(codec: &str) -> &str {
    match codec {
        "av1" => "av01",
        "h264" | "avc" => "avc1",
        "h265" | "hevc" => "hev1",
        "aac" => "mp4a",
        other => other,
    }
}

/// Default selection honoring configured codec/quality preferences,
/// with graceful fallback chains.
pub fn default_selection(cfg: &YtDlpConfig) -> FormatSelection {
    let video = match cfg.video.preferred_codec.as_deref().filter(|c| !c.is_empty()) {
        Some(c) => format!("bestvideo[vcodec^={}]/bestvideo", codec_prefix(c)),
        None => cfg.video.default_quality.clone(),
    };
    let audio = match cfg.audio.preferred_codec.as_deref().filter(|c| !c.is_empty()) {
        Some(c) => format!("bestaudio[acodec^={}]/bestaudio", codec_prefix(c)),
        None => cfg.audio.default_quality.clone(),
    };
    if cfg.audio.extract_audio {
        return FormatSelection::Custom(format!("{audio}/best"));
    }
    if cfg.video.preferred_codec.is_none()
        && cfg.audio.preferred_codec.is_none()
        && cfg.video.default_quality == "bestvideo"
        && cfg.audio.default_quality == "bestaudio"
    {
        return FormatSelection::Best;
    }
    FormatSelection::Custom(format!("{video}+{audio}/best"))
}

pub fn default_options(cfg: &YtDlpConfig) -> DownloadOptions {
    let d = &cfg.download;
    let mut extras = BTreeMap::new();
    if !d.sponsorblock_remove.is_empty() {
        extras.insert("sponsorblock_remove".to_string(), d.sponsorblock_remove.join(","));
    }
    if let Some(b) = &d.cookies_from_browser {
        extras.insert("cookies_from_browser".to_string(), b.clone());
    }
    DownloadOptions {
        merge_container: Some(cfg.video.preferred_container.clone())
            .filter(|c| !c.is_empty() && c != "auto"),
        extract_audio: cfg.audio.extract_audio.then(|| cfg.audio.audio_format.clone()),
        audio_quality: cfg.audio.audio_quality.clone(),
        write_subtitles: d.write_subtitles,
        write_auto_subtitles: d.write_auto_subtitles,
        subtitle_langs: d.subtitles_languages.clone(),
        embed_subtitles: d.embed_subtitles,
        embed_metadata: d.embed_metadata,
        embed_thumbnail: d.embed_thumbnail,
        embed_chapters: d.embed_chapters,
        write_thumbnail: false,
        rate_limit: d.rate_limit.clone(),
        retries: d.retries,
        fragment_retries: d.fragment_retries,
        concurrent_fragments: d.concurrent_fragments,
        download_playlist: d.download_playlist,
        playlist_items: None,
        cookies_file: d.cookies_file.clone(),
        proxy: d.proxy.clone(),
        extra_args: Vec::new(),
        provider_extras: extras,
    }
}

pub fn build_extract_args(url: &str, cfg: &YtDlpConfig) -> Vec<String> {
    let mut a = vec!["--dump-single-json".to_string(), "--flat-playlist".to_string()];
    a.extend(["--no-warnings".into(), "--no-colors".into()]);
    if cfg.ignore_config {
        a.push("--ignore-config".into());
    }
    if let Some(c) = &cfg.download.cookies_file {
        push2(&mut a, "--cookies", utils::expand_tilde(c).to_string_lossy().into_owned());
    }
    if let Some(b) = &cfg.download.cookies_from_browser {
        push2(&mut a, "--cookies-from-browser", b);
    }
    if let Some(p) = &cfg.download.proxy {
        push2(&mut a, "--proxy", p);
    }
    a.push(url.to_string());
    a
}

pub fn build_download_args(
    req: &DownloadRequest,
    cfg: &YtDlpConfig,
    ffmpeg: Option<&Path>,
) -> Result<Vec<String>> {
    let o = &req.options;
    let mut a = vec![
        "--newline".to_string(),
        // --print implies --quiet, which hides progress output; force it back on.
        "--progress".to_string(),
        "--no-colors".to_string(),
        "--no-simulate".to_string(),
    ];
    if cfg.ignore_config {
        a.push("--ignore-config".into());
    }
    push2(&mut a, "--progress-template", format!("download:{PROGRESS_PREFIX}%(progress)j"));
    push2(&mut a, "--progress-template", format!("postprocess:{POSTPROCESS_PREFIX}%(progress)j"));
    push2(&mut a, "--print", format!("after_move:{FILEPATH_PREFIX}%(filepath)s"));
    push2(&mut a, "-f", req.selection.expression());
    push2(&mut a, "--paths", format!("home:{}", utils::expand_tilde(&req.output_dir).display()));
    push2(&mut a, "-o", &req.filename_template);

    if let Some(c) = &o.merge_container {
        if !CONTAINERS.contains(&c.as_str()) || c == "auto" {
            return Err(CoreError::Config(format!("invalid merge container '{c}'")));
        }
        push2(&mut a, "--merge-output-format", c);
    }
    if let Some(f) = &o.extract_audio {
        if !AUDIO_FORMATS.contains(&f.as_str()) {
            return Err(CoreError::Config(format!("invalid audio format '{f}'")));
        }
        a.push("-x".into());
        push2(&mut a, "--audio-format", f);
        push2(&mut a, "--audio-quality", &o.audio_quality);
    }
    if o.write_subtitles {
        if o.subtitle_langs.is_empty() {
            return Err(CoreError::Config("subtitles enabled but no languages selected".into()));
        }
        a.push("--write-subs".into());
        push2(&mut a, "--sub-langs", o.subtitle_langs.join(","));
    }
    if o.write_auto_subtitles {
        if o.subtitle_langs.is_empty() {
            return Err(CoreError::Config(
                "auto subtitles enabled but no languages selected".into(),
            ));
        }
        a.push("--write-auto-subs".into());
        if !o.write_subtitles {
            push2(&mut a, "--sub-langs", o.subtitle_langs.join(","));
        }
    }
    if o.embed_subtitles {
        a.push("--embed-subs".into());
    }
    if o.embed_metadata {
        a.push("--embed-metadata".into());
    }
    if o.embed_thumbnail {
        a.push("--embed-thumbnail".into());
    }
    if o.embed_chapters {
        a.push("--embed-chapters".into());
    }
    if o.write_thumbnail {
        a.push("--write-thumbnail".into());
    }
    if let Some(r) = &o.rate_limit {
        push2(&mut a, "--limit-rate", r);
    }
    push2(&mut a, "--retries", o.retries.to_string());
    push2(&mut a, "--fragment-retries", o.fragment_retries.to_string());
    if !(1..=32).contains(&o.concurrent_fragments) {
        return Err(CoreError::Config("concurrent_fragments must be 1..=32".into()));
    }
    push2(&mut a, "--concurrent-fragments", o.concurrent_fragments.to_string());

    if !o.download_playlist {
        a.push("--no-playlist".into());
    } else if let Some(items) = &o.playlist_items {
        push2(&mut a, "--playlist-items", items);
    }
    if let Some(c) = &o.cookies_file {
        push2(&mut a, "--cookies", utils::expand_tilde(c).to_string_lossy().into_owned());
    }
    if let Some(p) = &o.proxy {
        push2(&mut a, "--proxy", p);
    }

    for (k, v) in &o.provider_extras {
        match k.as_str() {
            "sponsorblock_remove" => push2(&mut a, "--sponsorblock-remove", v),
            "sponsorblock_mark" => push2(&mut a, "--sponsorblock-mark", v),
            "cookies_from_browser" => push2(&mut a, "--cookies-from-browser", v),
            "format_sort" => push2(&mut a, "--format-sort", v),
            other => {
                return Err(CoreError::Config(format!(
                    "unknown yt-dlp option '{other}' (supported: sponsorblock_remove, sponsorblock_mark, cookies_from_browser, format_sort)"
                )));
            }
        }
    }

    if let Some(p) = ffmpeg {
        push2(&mut a, "--ffmpeg-location", p.to_string_lossy().into_owned());
    }
    // Advanced mode: raw user args last so they can override everything.
    a.extend(o.extra_args.iter().cloned());
    a.push(req.url.clone());
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AudioPrefs, VideoPrefs};

    fn pair_present(a: &[String], flag: &str, value: &str) -> bool {
        a.windows(2).any(|w| w[0] == flag && w[1] == value)
    }

    #[test]
    fn preferred_codec_selection() {
        let cfg = YtDlpConfig {
            video: VideoPrefs { preferred_codec: Some("av1".into()), ..Default::default() },
            audio: AudioPrefs { preferred_codec: Some("opus".into()), ..Default::default() },
            ..Default::default()
        };
        let sel = default_selection(&cfg);
        assert!(sel.expression().contains("vcodec^=av01"));
        assert!(sel.expression().contains("acodec^=opus"));
        assert!(sel.expression().ends_with("/best"));
        assert_eq!(default_selection(&YtDlpConfig::default()), FormatSelection::Best);
    }

    #[test]
    fn extract_args_shape() {
        let cfg = YtDlpConfig::default();
        let a = build_extract_args("https://x.y/v", &cfg);
        assert!(a.contains(&"--dump-single-json".to_string()));
        assert!(a.contains(&"--ignore-config".to_string()));
        assert_eq!(a.last().unwrap(), "https://x.y/v");
    }

    #[test]
    fn rejects_unknown_extras() {
        let cfg = YtDlpConfig::default();
        let mut req = DownloadRequest {
            url: "https://x.y/v".into(),
            provider: None,
            title_hint: None,
            selection: FormatSelection::Best,
            output_dir: "~/Downloads".into(),
            filename_template: "%(title)s.%(ext)s".into(),
            options: DownloadOptions::default(),
        };
        req.options.provider_extras.insert("bogus".into(), "1".into());
        assert!(build_download_args(&req, &cfg, None).is_err());
    }

    #[test]
    fn rejects_bad_container() {
        let cfg = YtDlpConfig::default();
        let req = DownloadRequest {
            url: "https://x.y/v".into(),
            provider: None,
            title_hint: None,
            selection: FormatSelection::Best,
            output_dir: "~/Downloads".into(),
            filename_template: "%(title)s.%(ext)s".into(),
            options: DownloadOptions { merge_container: Some("avi".into()), ..Default::default() },
        };
        assert!(build_download_args(&req, &cfg, None).is_err());
    }

    #[test]
    fn pair_present_helper_works() {
        let a = vec!["-f".to_string(), "best".to_string()];
        assert!(pair_present(&a, "-f", "best"));
    }
}
