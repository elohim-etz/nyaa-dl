//! Parsing of yt-dlp's structured JSON output. No human-readable scraping.

use std::collections::HashMap;

use serde::Deserialize;

use crate::core::errors::Result;
use crate::core::models::{MediaFormat, MediaMetadata, PlaylistEntry, ProgressInfo};

use super::args::{FILEPATH_PREFIX, POSTPROCESS_PREFIX, PROGRESS_PREFIX};

#[derive(Debug, Default, Deserialize)]
struct RawInfo {
    #[serde(rename = "_type")]
    kind: Option<String>,
    id: Option<String>,
    title: Option<String>,
    uploader: Option<String>,
    channel: Option<String>,
    duration: Option<f64>,
    upload_date: Option<String>,
    description: Option<String>,
    webpage_url: Option<String>,
    thumbnail: Option<String>,
    extractor_key: Option<String>,
    formats: Option<Vec<RawFormat>>,
    entries: Option<Vec<RawEntry>>,
    subtitles: Option<HashMap<String, serde_json::Value>>,
    automatic_captions: Option<HashMap<String, serde_json::Value>>,
}

#[derive(Debug, Default, Deserialize)]
struct RawFormat {
    format_id: Option<String>,
    ext: Option<String>,
    vcodec: Option<String>,
    acodec: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    tbr: Option<f64>,
    abr: Option<f64>,
    vbr: Option<f64>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
    protocol: Option<String>,
    dynamic_range: Option<String>,
    language: Option<String>,
    format_note: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawEntry {
    id: Option<String>,
    title: Option<String>,
    duration: Option<f64>,
}

fn format_date(d: Option<String>) -> Option<String> {
    let d = d?;
    if d.len() == 8 && d.chars().all(|c| c.is_ascii_digit()) {
        Some(format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8]))
    } else {
        Some(d)
    }
}

pub fn parse_metadata(json: &str) -> Result<MediaMetadata> {
    let raw: RawInfo = serde_json::from_str(json)?;
    let is_playlist = raw.kind.as_deref() == Some("playlist") || raw.entries.is_some();
    let entries = raw
        .entries
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, e)| PlaylistEntry {
            index: i + 1,
            id: e.id.clone().unwrap_or_default(),
            title: e.title.or(e.id).unwrap_or_else(|| format!("item {}", i + 1)),
            duration: e.duration,
        })
        .collect();
    let formats = raw
        .formats
        .unwrap_or_default()
        .into_iter()
        .map(|f| MediaFormat {
            format_id: f.format_id.unwrap_or_default(),
            ext: f.ext,
            vcodec: f.vcodec,
            acodec: f.acodec,
            width: f.width,
            height: f.height,
            fps: f.fps,
            tbr: f.tbr,
            abr: f.abr,
            vbr: f.vbr,
            filesize: f.filesize.or(f.filesize_approx),
            size_is_approx: f.filesize.is_none() && f.filesize_approx.is_some(),
            protocol: f.protocol,
            dynamic_range: f.dynamic_range,
            language: f.language,
            note: f.format_note,
        })
        .collect();
    let mut subtitle_langs: Vec<String> = raw.subtitles.unwrap_or_default().into_keys().collect();
    subtitle_langs.sort();
    let mut auto_subtitle_langs: Vec<String> =
        raw.automatic_captions.unwrap_or_default().into_keys().collect();
    auto_subtitle_langs.sort();
    Ok(MediaMetadata {
        id: raw.id.unwrap_or_default(),
        title: raw.title.unwrap_or_else(|| "untitled".to_string()),
        uploader: raw.uploader.or(raw.channel),
        duration: raw.duration,
        upload_date: format_date(raw.upload_date),
        description: raw.description,
        webpage_url: raw.webpage_url,
        thumbnail: raw.thumbnail,
        extractor: raw.extractor_key,
        is_playlist,
        entries,
        formats,
        subtitle_langs,
        auto_subtitle_langs,
    })
}

#[derive(Debug, Default, Deserialize)]
struct RawProgress {
    status: Option<String>,
    downloaded_bytes: Option<f64>,
    total_bytes: Option<f64>,
    total_bytes_estimate: Option<f64>,
    speed: Option<f64>,
    eta: Option<f64>,
    fragment_index: Option<f64>,
    fragment_count: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPostprocess {
    status: Option<String>,
    postprocessor: Option<String>,
}

/// A classified stdout line from a running download.
#[derive(Debug)]
pub enum OutputLine {
    Progress(ProgressInfo),
    Stage(String),
    Filepath(String),
    Log(String),
}

pub fn classify_line(line: &str) -> OutputLine {
    // NOTE: most specific prefix first — "TD:P" is a prefix of "TD:PP",
    // so checking progress first would swallow postprocess lines.
    if let Some(rest) = line.strip_prefix(POSTPROCESS_PREFIX) {
        if let Ok(p) = serde_json::from_str::<RawPostprocess>(rest) {
            let name = p.postprocessor.unwrap_or_else(|| "postprocessing".to_string());
            let status = p.status.unwrap_or_else(|| "running".to_string());
            return OutputLine::Stage(format!("{name} ({status})"));
        }
    }
    if let Some(rest) = line.strip_prefix(PROGRESS_PREFIX) {
        if let Ok(p) = serde_json::from_str::<RawProgress>(rest) {
            let total = p.total_bytes.or(p.total_bytes_estimate);
            let mut downloaded = p.downloaded_bytes.unwrap_or(0.0).max(0.0) as u64;
            let total = total.map(|t| t.max(0.0) as u64);
            if p.status.as_deref() == Some("finished") {
                if let Some(t) = total {
                    downloaded = t;
                }
            }
            return OutputLine::Progress(ProgressInfo {
                downloaded_bytes: downloaded,
                total_bytes: total,
                total_is_estimate: p.total_bytes.is_none() && p.total_bytes_estimate.is_some(),
                speed_bps: p.speed,
                eta_secs: p.eta.map(|e| e.max(0.0) as u64),
                fragment_index: p.fragment_index.map(|v| v as u64),
                fragment_count: p.fragment_count.map(|v| v as u64),
            });
        }
    }
    if let Some(rest) = line.strip_prefix(FILEPATH_PREFIX) {
        return OutputLine::Filepath(rest.to_string());
    }
    OutputLine::Log(line.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_reformat() {
        assert_eq!(format_date(Some("20240115".into())).as_deref(), Some("2024-01-15"));
        assert_eq!(format_date(Some("2024".into())).as_deref(), Some("2024"));
        assert_eq!(format_date(None), None);
    }

    #[test]
    fn progress_estimate_fallback() {
        let line = format!(
            "{PROGRESS_PREFIX}{{\"status\":\"downloading\",\"downloaded_bytes\":10,\
             \"total_bytes\":null,\"total_bytes_estimate\":100}}"
        );
        match classify_line(&line) {
            OutputLine::Progress(p) => {
                assert_eq!(p.total_bytes, Some(100));
                assert!(p.total_is_estimate);
                assert_eq!(p.percent(), Some(0.1));
            }
            other => panic!("expected progress, got {other:?}"),
        }
    }
}
