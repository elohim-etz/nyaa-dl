use std::path::Path;

use tui_downloader::config::{AudioPrefs, VideoPrefs, YtDlpConfig};
use tui_downloader::core::models::{DownloadOptions, DownloadRequest, FormatSelection};
use tui_downloader::providers::yt_dlp::args::{build_download_args, default_selection};

fn req() -> DownloadRequest {
    DownloadRequest {
        url: "https://example.com/v".into(),
        provider: Some("yt-dlp".into()),
        title_hint: Some("t".into()),
        selection: FormatSelection::Best,
        output_dir: "~/Downloads".into(),
        filename_template: "%(title)s.%(ext)s".into(),
        options: DownloadOptions::default(),
    }
}

fn has_pair(a: &[String], flag: &str, value: &str) -> bool {
    a.windows(2).any(|w| w[0] == flag && w[1] == value)
}

#[test]
fn basic_shape_and_url_last() {
    let a = build_download_args(&req(), &YtDlpConfig::default(), None).unwrap();
    assert_eq!(a.last().unwrap(), "https://example.com/v");
    assert!(has_pair(&a, "-f", "bestvideo+bestaudio/best"));
    assert!(a.contains(&"--newline".to_string()));
    assert!(a.contains(&"--no-simulate".to_string()));
    assert!(a.iter().any(|x| x.starts_with("--paths")));
    assert!(a.iter().any(|x| x.contains("TD:P%(progress)j")));
    assert!(a.iter().any(|x| x.contains("after_move:TD:F%(filepath)s")));
    assert!(a.contains(&"--progress".to_string()));
}

#[test]
fn combined_and_exact_selection() {
    let mut r = req();
    r.selection = FormatSelection::Combined { video: "399".into(), audio: "251".into() };
    let a = build_download_args(&r, &YtDlpConfig::default(), None).unwrap();
    assert!(has_pair(&a, "-f", "399+251"));
    r.selection = FormatSelection::Exact("18".into());
    let a = build_download_args(&r, &YtDlpConfig::default(), None).unwrap();
    assert!(has_pair(&a, "-f", "18"));
}

#[test]
fn audio_extraction_args() {
    let mut r = req();
    r.selection = FormatSelection::BestAudio;
    r.options.extract_audio = Some("opus".into());
    r.options.audio_quality = "0".into();
    let a = build_download_args(&r, &YtDlpConfig::default(), None).unwrap();
    assert!(a.contains(&"-x".to_string()));
    assert!(has_pair(&a, "--audio-format", "opus"));
    assert!(has_pair(&a, "--audio-quality", "0"));
}

#[test]
fn subtitle_args() {
    let mut r = req();
    r.options.write_subtitles = true;
    r.options.subtitle_langs = vec!["en".into(), "de".into()];
    r.options.embed_subtitles = true;
    let a = build_download_args(&r, &YtDlpConfig::default(), None).unwrap();
    assert!(a.contains(&"--write-subs".to_string()));
    assert!(has_pair(&a, "--sub-langs", "en,de"));
    assert!(a.contains(&"--embed-subs".to_string()));
    r.options.subtitle_langs.clear();
    assert!(build_download_args(&r, &YtDlpConfig::default(), None).is_err());
}

#[test]
fn playlist_modes() {
    let mut r = req();
    r.options.download_playlist = false;
    let a = build_download_args(&r, &YtDlpConfig::default(), None).unwrap();
    assert!(a.contains(&"--no-playlist".to_string()));
    r.options.download_playlist = true;
    r.options.playlist_items = Some("1-5,8".into());
    let a = build_download_args(&r, &YtDlpConfig::default(), None).unwrap();
    assert!(has_pair(&a, "--playlist-items", "1-5,8"));
    assert!(!a.contains(&"--no-playlist".to_string()));
}

#[test]
fn extras_and_advanced_args() {
    let mut r = req();
    r.options.provider_extras.insert("sponsorblock_remove".into(), "sponsor,intro".into());
    r.options.extra_args = vec!["--geo-bypass".into()];
    let ffmpeg = Path::new("/nix/store/xyz-ffmpeg/bin/ffmpeg");
    let a = build_download_args(&r, &YtDlpConfig::default(), Some(ffmpeg)).unwrap();
    assert!(has_pair(&a, "--sponsorblock-remove", "sponsor,intro"));
    assert!(has_pair(&a, "--ffmpeg-location", "/nix/store/xyz-ffmpeg/bin/ffmpeg"));
    let url_pos = a.iter().position(|x| x == "https://example.com/v").unwrap();
    let extra_pos = a.iter().position(|x| x == "--geo-bypass").unwrap();
    assert!(extra_pos < url_pos);
    assert_eq!(url_pos, a.len() - 1);
}

#[test]
fn rate_limit_and_retries() {
    let mut r = req();
    r.options.rate_limit = Some("5M".into());
    r.options.retries = 7;
    r.options.concurrent_fragments = 4;
    let a = build_download_args(&r, &YtDlpConfig::default(), None).unwrap();
    assert!(has_pair(&a, "--limit-rate", "5M"));
    assert!(has_pair(&a, "--retries", "7"));
    assert!(has_pair(&a, "--concurrent-fragments", "4"));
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
fn audio_only_default_selection() {
    let cfg = YtDlpConfig {
        audio: AudioPrefs {
            extract_audio: true,
            preferred_codec: Some("opus".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    let sel = default_selection(&cfg);
    assert!(sel.expression().starts_with("bestaudio[acodec^=opus]"));
}
