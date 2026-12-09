//! Non-interactive CLI commands for scripting and automation.

use std::path::PathBuf;
use std::sync::Arc;

use clap::{ArgAction, Parser, Subcommand};

use crate::config::Config;
use crate::core::errors::{CoreError, Result};
use crate::core::events::{control_channel, ControlSignal, EventKind, ProgressSender};
use crate::core::models::{DownloadRecord, DownloadRequest, DownloadState, FormatSelection};
use crate::providers::traits::DownloadProvider;
use crate::providers::ProviderRegistry;
use crate::storage::{JsonStore, Storage};
use crate::utils;

#[derive(Parser, Debug)]
#[command(name = "tui-downloader", version, about = "Multi-source TUI download manager")]
pub struct Cli {
    /// Path to a config file (default: XDG config location)
    #[arg(long, global = true)]
    pub config: Option<PathBuf>,
    /// Override the download directory
    #[arg(long, global = true)]
    pub download_dir: Option<String>,
    /// Override max concurrent downloads
    #[arg(long, global = true)]
    pub max_concurrent: Option<usize>,
    /// Force a specific provider (e.g. yt-dlp)
    #[arg(long, global = true)]
    pub provider: Option<String>,
    /// Increase log verbosity (-v debug, -vv trace)
    #[arg(short, long, global = true, action = ArgAction::Count)]
    pub verbose: u8,
    #[command(subcommand)]
    pub command: Option<Command>,
}

impl Cli {
    pub fn apply_overrides(&self, cfg: &mut Config) {
        if let Some(d) = &self.download_dir {
            cfg.general.download_directory = d.clone();
        }
        if let Some(n) = self.max_concurrent {
            cfg.general.max_concurrent_downloads = n;
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Download a URL without launching the TUI
    Download {
        url: String,
        /// Format selection expression (yt-dlp syntax), e.g. "399+251" or "bv*+ba/b"
        #[arg(short = 'f', long)]
        format: Option<String>,
        /// Extract audio only
        #[arg(long)]
        audio_only: bool,
        /// Audio format when extracting (mp3, opus, m4a, …)
        #[arg(long)]
        audio_format: Option<String>,
        /// Output directory
        #[arg(short = 'o', long)]
        output_dir: Option<String>,
        /// Download the whole playlist
        #[arg(long, conflicts_with = "no_playlist")]
        playlist: bool,
        /// Treat URL as a single video
        #[arg(long)]
        no_playlist: bool,
        /// Playlist item selection, e.g. "1-5,8"
        #[arg(long)]
        items: Option<String>,
        /// Extra raw provider arguments (repeatable)
        #[arg(long = "extra")]
        extra: Vec<String>,
    },
    /// List available formats (like yt-dlp -F, but structured)
    Formats {
        url: String,
        #[arg(long)]
        json: bool,
    },
    /// Show extracted metadata
    Info {
        url: String,
        #[arg(long)]
        json: bool,
    },
    /// Inspect or initialize configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Show download history
    History {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum ConfigAction {
    /// Print the config file path
    Path,
    /// Write the example config (refuses to overwrite without --force)
    Init {
        #[arg(long)]
        force: bool,
    },
    /// Print the effective configuration
    Show,
}

async fn resolve(
    cfg: &Config,
    explicit: Option<&str>,
    url: &str,
) -> Result<Arc<dyn DownloadProvider>> {
    let registry = ProviderRegistry::new(cfg);
    let p = match explicit {
        Some(name) => registry
            .by_name(name)
            .ok_or_else(|| CoreError::NoProvider(format!("provider '{name}'")))?,
        None => registry.detect(url).await?,
    };
    p.availability()?;
    Ok(p)
}

pub async fn run_command(
    cmd: Command,
    cfg: Config,
    cfg_path: PathBuf,
    _raw: Option<toml::Value>,
    provider_override: Option<String>,
) -> Result<()> {
    match cmd {
        Command::Download {
            url,
            format,
            audio_only,
            audio_format,
            output_dir,
            playlist,
            no_playlist,
            items,
            extra,
        } => {
            let p = resolve(&cfg, provider_override.as_deref(), &url).await?;
            let mut req = DownloadRequest {
                url: url.clone(),
                provider: Some(p.name().to_string()),
                title_hint: None,
                selection: p.preferred_selection(),
                output_dir: output_dir.unwrap_or_else(|| cfg.general.download_directory.clone()),
                filename_template: p.default_filename_template(),
                options: p.default_options(),
            };
            if let Some(expr) = format {
                req.selection = FormatSelection::Custom(expr);
            }
            if audio_only {
                req.selection = FormatSelection::BestAudio;
                req.options.extract_audio = Some(
                    audio_format.unwrap_or_else(|| cfg.providers.yt_dlp.audio.audio_format.clone()),
                );
            } else if let Some(f) = audio_format {
                req.options.extract_audio = Some(f);
            }
            if playlist {
                req.options.download_playlist = true;
            }
            if no_playlist {
                req.options.download_playlist = false;
            }
            if items.is_some() {
                req.options.download_playlist = true;
                req.options.playlist_items = items;
            }
            req.options.extra_args.extend(extra);
            headless_download(p, req, &cfg).await
        }
        Command::Formats { url, json } => {
            let p = resolve(&cfg, provider_override.as_deref(), &url).await?;
            let formats = p.get_formats(&url).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&formats)?);
            } else {
                println!(
                    "{:<12} {:<5} {:<4} {:<10} {:<5} {:<14} {:<12} {:>9} {:>12} NOTE",
                    "ID", "EXT", "KIND", "RES", "FPS", "VCODEC", "ACODEC", "TBR", "SIZE"
                );
                for f in &formats {
                    println!(
                        "{:<12} {:<5} {:<4} {:<10} {:<5} {:<14} {:<12} {:>9} {:>12} {}",
                        f.format_id,
                        f.ext.as_deref().unwrap_or("-"),
                        f.kind(),
                        f.resolution(),
                        f.fps.map(|v| format!("{v:.0}")).unwrap_or_else(|| "-".into()),
                        f.vcodec.as_deref().unwrap_or("-"),
                        f.acodec.as_deref().unwrap_or("-"),
                        f.tbr.map(|v| format!("{v:.0}k")).unwrap_or_else(|| "-".into()),
                        f.filesize.map(utils::fmt_bytes).unwrap_or_else(|| "-".into()),
                        f.note.as_deref().unwrap_or(""),
                    );
                }
            }
            Ok(())
        }
        Command::Info { url, json } => {
            let p = resolve(&cfg, provider_override.as_deref(), &url).await?;
            let m = p.extract_metadata(&url).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&m)?);
            } else {
                println!("title:    {}", m.title);
                println!("uploader: {}", m.uploader.as_deref().unwrap_or("?"));
                println!(
                    "duration: {}",
                    m.duration.map(utils::fmt_duration).unwrap_or_else(|| "?".into())
                );
                println!("date:     {}", m.upload_date.as_deref().unwrap_or("?"));
                println!("playlist: {} ({} items)", m.is_playlist, m.entries.len());
                println!("formats:  {}", m.formats.len());
                println!("subs:     {}", m.subtitle_langs.join(","));
                if let Some(d) = &m.description {
                    println!("---\n{d}");
                }
            }
            Ok(())
        }
        Command::Config { action } => match action {
            ConfigAction::Path => {
                println!("{}", cfg_path.display());
                Ok(())
            }
            ConfigAction::Init { force } => {
                if cfg_path.exists() && !force {
                    return Err(CoreError::Config(format!(
                        "{} already exists (use --force to overwrite)",
                        cfg_path.display()
                    )));
                }
                if let Some(parent) = cfg_path.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                tokio::fs::write(&cfg_path, Config::example()).await?;
                println!("wrote {}", cfg_path.display());
                Ok(())
            }
            ConfigAction::Show => {
                print!("{}", toml::to_string_pretty(&cfg)?);
                Ok(())
            }
        },
        Command::History { json } => {
            let store = JsonStore::new(JsonStore::default_path());
            let mut records: Vec<DownloadRecord> =
                store.load().await?.into_iter().filter(|r| r.state.is_terminal()).collect();
            records.sort_by_key(|r| std::cmp::Reverse(r.finished_at.unwrap_or(0)));
            if json {
                println!("{}", serde_json::to_string_pretty(&records)?);
            } else if records.is_empty() {
                println!("no history yet");
            } else {
                for r in &records {
                    println!(
                        "{:>4}  {:<10}  {}  {}  {}",
                        r.id,
                        r.state.label(),
                        r.finished_at.map(utils::fmt_epoch).unwrap_or_default(),
                        r.title(),
                        r.output_path.as_deref().unwrap_or(r.error.as_deref().unwrap_or("")),
                    );
                }
            }
            Ok(())
        }
    }
}

async fn headless_download(
    provider: Arc<dyn DownloadProvider>,
    req: DownloadRequest,
    cfg: &Config,
) -> Result<()> {
    utils::validate_url(&req.url)?;
    let store = JsonStore::new(JsonStore::default_path());
    let mut records = store.load().await?;
    let id = records.iter().map(|r| r.id).max().unwrap_or(0) + 1;
    let mut record = DownloadRecord {
        id,
        request: req.clone(),
        state: DownloadState::Downloading,
        progress: None,
        stage: None,
        error: None,
        output_path: None,
        created_at: utils::now_secs(),
        finished_at: None,
        loaded_from_disk: false,
        in_queue: false,
    };

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let ps = ProgressSender::new(id, tx);
    let printer = tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            match ev.kind {
                EventKind::Progress(p) => {
                    let pct = p
                        .percent()
                        .map(|v| format!("{:.1}%", v * 100.0))
                        .unwrap_or_else(|| utils::fmt_bytes(p.downloaded_bytes));
                    let speed = p.speed_bps.map(utils::fmt_speed).unwrap_or_else(|| "?".into());
                    let eta = p.eta_secs.map(utils::fmt_eta).unwrap_or_else(|| "?".into());
                    eprint!("\r{pct:>8}  {speed:>12}  ETA {eta:>8}   ");
                }
                EventKind::Stage(s) => eprintln!("\nstage: {s}"),
                EventKind::Failed(e) => eprintln!("\nerror: {e}"),
                _ => {}
            }
        }
        eprintln!();
    });

    let (ctrl_tx, ctrl_rx) = control_channel();
    let mut task = tokio::spawn(async move { provider.download(req, ps, ctrl_rx).await });
    let result = tokio::select! {
        join = &mut task => join.map_err(|e| CoreError::Download(format!("task failed: {e}")))?,
        _ = tokio::signal::ctrl_c() => {
            eprintln!("\ncancelling…");
            ctrl_tx.send(ControlSignal::Cancel).await;
            task.await.map_err(|e| CoreError::Download(format!("task failed: {e}")))?
        }
    };
    let _ = printer.await;

    match &result {
        Ok(res) => {
            record.state = DownloadState::Completed;
            record.output_path = res.output_path.clone();
            if let Some(path) = &res.output_path {
                println!("{path}");
            }
        }
        Err(CoreError::Cancelled) => record.state = DownloadState::Cancelled,
        Err(e) => {
            record.state = DownloadState::Failed;
            record.error = Some(e.to_string());
        }
    }
    record.finished_at = Some(utils::now_secs());
    records.push(record);
    if records.len() > cfg.general.history_limit {
        let excess = records.len() - cfg.general.history_limit;
        records.drain(0..excess);
    }
    store.save(&records).await?;
    result.map(|_| ())
}
