//! yt-dlp provider: subprocess invocation via Tokio process APIs with
//! structured (JSON) metadata and progress output.

pub mod args;
pub mod parser;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::config::YtDlpConfig;
use crate::core::errors::{CoreError, Result};
use crate::core::events::{ControlSignal, DownloadControl, EventKind, ProgressSender};
use crate::core::models::{
    DownloadOptions, DownloadRequest, DownloadResult, FormatSelection, MediaMetadata,
};
use crate::providers::traits::{DownloadProvider, ProviderCapabilities};
use crate::utils;

pub struct YtDlpProvider {
    cfg: YtDlpConfig,
    executable: Option<PathBuf>,
    ffmpeg: Option<PathBuf>,
}

impl YtDlpProvider {
    pub fn new(cfg: &YtDlpConfig) -> Self {
        Self {
            executable: utils::which(&cfg.executable),
            ffmpeg: utils::which(&cfg.ffmpeg_executable),
            cfg: cfg.clone(),
        }
    }

    fn exe(&self) -> Result<&PathBuf> {
        self.executable.as_ref().ok_or_else(|| CoreError::DependencyMissing {
            program: "yt-dlp".into(),
            hint: "Install it (e.g. `nix profile install nixpkgs#yt-dlp`) or set providers.yt_dlp.executable.".into(),
        })
    }

    /// Whether FFmpeg is available for merging / audio extraction.
    pub fn ffmpeg_available(&self) -> bool {
        self.ffmpeg.is_some()
    }
}

#[cfg(unix)]
fn signal_group(pid: Option<u32>, sig: libc::c_int) {
    if let Some(pid) = pid {
        // SAFETY: kill with a negative pid targets the process group we
        // created via process_group(0); no memory is involved.
        unsafe {
            libc::kill(-(pid as libc::pid_t), sig);
        }
    }
}

#[cfg(not(unix))]
fn signal_group(_pid: Option<u32>, _sig: i32) {}

#[async_trait]
impl DownloadProvider for YtDlpProvider {
    fn name(&self) -> &str {
        "yt-dlp"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            playlists: true,
            format_selection: true,
            subtitles: true,
            live_progress: true,
            pause: cfg!(unix),
            merge: self.ffmpeg_available(),
        }
    }

    fn availability(&self) -> Result<()> {
        self.exe().map(|_| ())
    }

    async fn supports_url(&self, url: &str) -> Result<bool> {
        // yt-dlp's generic extractor handles the vast majority of http(s)
        // media URLs, so this provider claims all valid http(s) URLs.
        Ok(utils::validate_url(url).is_ok()
            && (url.starts_with("http://") || url.starts_with("https://")))
    }

    async fn extract_metadata(&self, url: &str) -> Result<MediaMetadata> {
        let exe = self.exe()?;
        let argv = args::build_extract_args(url, &self.cfg);
        let output = tokio::time::timeout(
            Duration::from_secs(120),
            tokio::process::Command::new(exe)
                .args(&argv)
                .stdin(std::process::Stdio::null())
                .output(),
        )
        .await
        .map_err(|_| CoreError::Extraction("yt-dlp timed out after 120s".into()))??;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let tail: Vec<&str> = stderr.lines().rev().take(4).collect();
            return Err(CoreError::Extraction(
                tail.into_iter().rev().collect::<Vec<_>>().join(" | "),
            ));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        parser::parse_metadata(&text)
    }

    async fn download(
        &self,
        request: DownloadRequest,
        progress: ProgressSender,
        mut control: DownloadControl,
    ) -> Result<DownloadResult> {
        let exe = self.exe()?;
        let argv = args::build_download_args(&request, &self.cfg, self.ffmpeg.as_deref())?;
        let mut cmd = tokio::process::Command::new(exe);
        cmd.args(&argv)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        // Own process group so pause/cancel also reach FFmpeg children.
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = cmd.spawn().map_err(|e| CoreError::Process {
            program: "yt-dlp".into(),
            code: None,
            stderr: e.to_string(),
        })?;
        let pid = child.id();
        let stdout = child.stdout.take().ok_or_else(|| CoreError::Process {
            program: "yt-dlp".into(),
            code: None,
            stderr: "no stdout pipe".into(),
        })?;
        let stderr = child.stderr.take().ok_or_else(|| CoreError::Process {
            program: "yt-dlp".into(),
            code: None,
            stderr: "no stderr pipe".into(),
        })?;
        let mut out = BufReader::new(stdout).lines();
        let mut err = BufReader::new(stderr).lines();
        let (mut out_done, mut err_done) = (false, false);
        let mut cancelled = false;
        let mut filepath: Option<String> = None;
        let mut last_progress = crate::core::models::ProgressInfo::default();
        let mut stderr_tail: VecDeque<String> = VecDeque::new();
        let mut last_emit = Instant::now() - Duration::from_secs(1);

        while !(out_done && err_done) {
            tokio::select! {
                line = out.next_line(), if !out_done => match line {
                    Ok(Some(l)) => match parser::classify_line(&l) {
                        parser::OutputLine::Progress(p) => {
                            last_progress = p.clone();
                            // Throttle UI chatter to ~4 updates/sec.
                            if last_emit.elapsed() >= Duration::from_millis(250) {
                                progress.progress(p);
                                last_emit = Instant::now();
                            }
                        }
                        parser::OutputLine::Stage(s) => progress.stage(s),
                        parser::OutputLine::Filepath(f) => filepath = Some(f),
                        parser::OutputLine::Log(s) => tracing::debug!(target: "yt_dlp", "{s}"),
                    },
                    Ok(None) => out_done = true,
                    Err(e) => { tracing::warn!(error = %e, "stdout read error"); out_done = true; }
                },
                line = err.next_line(), if !err_done => match line {
                    Ok(Some(l)) => {
                        tracing::warn!(target: "yt_dlp", "{l}");
                        if stderr_tail.len() >= 20 { stderr_tail.pop_front(); }
                        stderr_tail.push_back(l);
                    }
                    Ok(None) => err_done = true,
                    Err(e) => { tracing::warn!(error = %e, "stderr read error"); err_done = true; }
                },
                sig = control.rx.recv() => match sig {
                    Some(ControlSignal::Pause) => {
                        if cfg!(unix) {
                            signal_group(pid, libc::SIGSTOP);
                            progress.send(EventKind::Paused);
                        } else {
                            progress.log("pause is not supported on this platform");
                        }
                    }
                    Some(ControlSignal::Resume) => {
                        signal_group(pid, libc::SIGCONT);
                        progress.send(EventKind::Resumed);
                    }
                    Some(ControlSignal::Cancel) | None => {
                        signal_group(pid, libc::SIGKILL);
                        let _ = child.start_kill();
                        cancelled = true;
                        break;
                    }
                },
            }
        }

        let status = child.wait().await?;
        if cancelled {
            return Err(CoreError::Cancelled);
        }
        progress.progress(last_progress.clone());
        if !status.success() {
            let tail: Vec<String> = stderr_tail.iter().rev().take(5).rev().cloned().collect();
            return Err(CoreError::Download(format!(
                "yt-dlp exited with code {:?}: {}",
                status.code(),
                if tail.is_empty() { "no error output".to_string() } else { tail.join(" | ") }
            )));
        }
        Ok(DownloadResult {
            output_path: filepath,
            bytes_downloaded: Some(last_progress.downloaded_bytes),
        })
    }

    fn preferred_selection(&self) -> FormatSelection {
        args::default_selection(&self.cfg)
    }

    fn default_filename_template(&self) -> String {
        self.cfg.output.filename_template.clone()
    }

    fn default_options(&self) -> DownloadOptions {
        args::default_options(&self.cfg)
    }

    async fn version(&self) -> Option<String> {
        let exe = self.executable.as_ref()?;
        let out = tokio::time::timeout(
            Duration::from_secs(10),
            tokio::process::Command::new(exe).arg("--version").output(),
        )
        .await
        .ok()?
        .ok()?;
        if out.status.success() {
            Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            None
        }
    }
}
