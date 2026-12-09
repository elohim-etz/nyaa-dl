use tui_downloader::core::models::ProgressInfo;
use tui_downloader::providers::yt_dlp::parser::{classify_line, parse_metadata, OutputLine};

#[test]
fn single_video_metadata() {
    let m = parse_metadata(include_str!("fixtures/single_video.json")).unwrap();
    assert_eq!(m.title, "Example Video");
    assert_eq!(m.uploader.as_deref(), Some("Example Channel"));
    assert_eq!(m.upload_date.as_deref(), Some("2024-01-15"));
    assert_eq!(m.duration, Some(754.0));
    assert!(!m.is_playlist);
    assert_eq!(m.formats.len(), 5);
    let f399 = m.formats.iter().find(|f| f.format_id == "399").unwrap();
    assert!(f399.has_video());
    assert!(!f399.has_audio());
    assert!(f399.size_is_approx);
    assert_eq!(f399.resolution(), "1920x1080");
    let f18 = m.formats.iter().find(|f| f.format_id == "18").unwrap();
    assert_eq!(f18.kind(), "av");
    assert!(!f18.size_is_approx);
    assert_eq!(m.subtitle_langs, vec!["en"]);
    assert_eq!(m.auto_subtitle_langs, vec!["de", "en"]);
}

#[test]
fn playlist_metadata() {
    let m = parse_metadata(include_str!("fixtures/playlist.json")).unwrap();
    assert!(m.is_playlist);
    assert_eq!(m.entries.len(), 3);
    assert_eq!(m.entries[0].index, 1);
    assert_eq!(m.entries[2].title, "Third");
    assert!(m.formats.is_empty());
}

#[test]
fn progress_line_parsing() {
    let line = "TD:P{\"status\":\"downloading\",\"downloaded_bytes\":5242880,\
                \"total_bytes\":10485760,\"speed\":1048576.0,\"eta\":5}";
    match classify_line(line) {
        OutputLine::Progress(p) => {
            assert_eq!(p.downloaded_bytes, 5_242_880);
            assert_eq!(p.percent(), Some(0.5));
            assert_eq!(p.speed_bps, Some(1_048_576.0));
            assert_eq!(p.eta_secs, Some(5));
            assert!(!p.total_is_estimate);
        }
        other => panic!("expected progress, got {other:?}"),
    }
}

#[test]
fn finished_progress_fills_total() {
    let line = "TD:P{\"status\":\"finished\",\"downloaded_bytes\":90,\"total_bytes\":100}";
    match classify_line(line) {
        OutputLine::Progress(p) => assert_eq!(p.percent(), Some(1.0)),
        other => panic!("expected progress, got {other:?}"),
    }
}

#[test]
fn postprocess_and_filepath_lines() {
    match classify_line("TD:PP{\"status\":\"started\",\"postprocessor\":\"Merger\"}") {
        OutputLine::Stage(s) => assert!(s.contains("Merger")),
        other => panic!("expected stage, got {other:?}"),
    }
    match classify_line("TD:F/home/naveen/Downloads/video.mkv") {
        OutputLine::Filepath(p) => assert_eq!(p, "/home/naveen/Downloads/video.mkv"),
        other => panic!("expected filepath, got {other:?}"),
    }
}

#[test]
fn malformed_and_plain_lines_are_logs() {
    assert!(matches!(classify_line("TD:P{not json"), OutputLine::Log(_)));
    assert!(matches!(classify_line("[download] Destination: x"), OutputLine::Log(_)));
}

#[test]
fn progress_defaults() {
    let p = ProgressInfo::default();
    assert_eq!(p.downloaded_bytes, 0);
    assert!(p.percent().is_none());
}
