use anyhow::{Context, Result};
use clap::Parser;
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::EnvFilter;

use tui_downloader::cli::Cli;
use tui_downloader::config::Config;
use tui_downloader::utils;

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    let runtime =
        match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("Error: could not start async runtime: {e}");
                return std::process::ExitCode::FAILURE;
            }
        };
    match runtime.block_on(run(cli)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    let (mut cfg, cfg_path, raw) =
        Config::load(cli.config.as_deref()).context("loading configuration")?;
    cfg.apply_env();
    cli.apply_overrides(&mut cfg);
    cfg.validate().context("validating configuration")?;
    let tui_mode = cli.command.is_none();
    init_logging(&cfg, tui_mode, cli.verbose)?;
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting tui-downloader");
    let provider_override = cli.provider.clone();
    match cli.command {
        Some(cmd) => tui_downloader::cli::run_command(cmd, cfg, cfg_path, raw, provider_override)
            .await
            .map_err(anyhow::Error::from),
        None => tui_downloader::app::run(cfg, cfg_path, raw, provider_override)
            .await
            .map_err(anyhow::Error::from),
    }
}

fn init_logging(cfg: &Config, tui_mode: bool, verbose: u8) -> Result<()> {
    let level = match verbose {
        0 => cfg.general.log_level.clone(),
        1 => "debug".to_string(),
        _ => "trace".to_string(),
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    let writer = if tui_mode {
        let path = utils::log_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).context("creating log directory")?;
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("opening log file {}", path.display()))?;
        BoxMakeWriter::new(std::sync::Mutex::new(file))
    } else {
        BoxMakeWriter::new(std::io::stderr)
    };
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(!tui_mode)
        .with_writer(writer)
        .init();
    Ok(())
}
