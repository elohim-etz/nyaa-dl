//! Application state and the async event loop. Rendering lives in `ui`,
//! key dispatch in `keys`, form logic in `forms`.

pub mod forms;
pub mod input;
pub mod keys;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyEventKind};
use ratatui::widgets::TableState;
use tokio::sync::mpsc;

use crate::config::Config;
use crate::core::errors::{CoreError, Result};
use crate::core::events::ManagerEvent;
use crate::core::models::{
    DownloadId, DownloadPreferences, DownloadRecord, DownloadRequest, DownloadState,
    FormatSelection, MediaMetadata,
};
use crate::downloads::manager::{spawn_manager, ManagerCommand, ManagerHandle};
use crate::providers::ProviderRegistry;
use crate::storage::JsonStore;
use crate::ui::theme::Theme;
use crate::utils;
use forms::Form;
use input::TextInput;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Dashboard,
    Add,
    Info,
    Formats,
    Options,
    Queue,
    History,
    Settings,
}

impl Screen {
    pub fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Add => "Add URL",
            Self::Info => "Media info",
            Self::Formats => "Formats",
            Self::Options => "Download options",
            Self::Queue => "Queue",
            Self::History => "History",
            Self::Settings => "Settings",
        }
    }

    pub fn tab_index(self) -> Option<usize> {
        match self {
            Self::Dashboard => Some(0),
            Self::Add => Some(1),
            Self::Queue => Some(2),
            Self::History => Some(3),
            Self::Settings => Some(4),
            _ => None,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Dashboard => "a add URL · j/k select · Enter queue · ? help · q quit",
            Self::Add => "type/paste URL · Enter fetch · Esc back · Ctrl+U clear",
            Self::Info => "j/k items · f formats · Enter download · Esc back",
            Self::Formats => "v/a/b select · B/A/V presets · m custom · / filter · s sort · r rev · Enter next",
            Self::Options => "j/k fields · Enter/Space edit · d download · f formats · Esc back",
            Self::Queue => "p pause · c cancel · r retry · x remove · o open dir · Enter details · C clear done",
            Self::History => "r retry · x delete · o open dir · Enter details",
            Self::Settings => "j/k fields · Enter/Space edit · s save · r reload",
        }
    }
}

pub const MAIN_SCREENS: [Screen; 5] =
    [Screen::Dashboard, Screen::Add, Screen::Queue, Screen::History, Screen::Settings];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Id,
    Resolution,
    Size,
    Fps,
    Bitrate,
    Ext,
}

impl SortKey {
    pub fn next(self) -> Self {
        match self {
            Self::Id => Self::Resolution,
            Self::Resolution => Self::Size,
            Self::Size => Self::Fps,
            Self::Fps => Self::Bitrate,
            Self::Bitrate => Self::Ext,
            Self::Ext => Self::Id,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Resolution => "resolution",
            Self::Size => "size",
            Self::Fps => "fps",
            Self::Bitrate => "bitrate",
            Self::Ext => "container",
        }
    }
}

#[derive(Clone, Debug)]
pub enum EditTarget {
    FormatFilter,
    CustomExpr,
    OptionField(usize),
    SettingsField(usize),
}

#[derive(Clone, Debug)]
pub struct Editor {
    pub label: String,
    pub input: TextInput,
    pub target: EditTarget,
}

#[derive(Clone, Debug)]
pub enum ConfirmAction {
    Quit,
    Start(Box<DownloadRequest>),
    Cancel(DownloadId),
    RemoveFromQueue(DownloadId),
    DeleteRecord(DownloadId),
    ClearCompleted,
}

#[derive(Clone, Debug)]
pub struct Confirm {
    pub message: String,
    pub action: ConfirmAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warn,
    Error,
}

#[derive(Clone, Debug)]
pub struct Notification {
    pub level: Level,
    pub msg: String,
    pub at: Instant,
}

pub enum AppEvent {
    Term(Event),
    Metadata {
        url: String,
        provider: String,
        result: std::result::Result<Box<MediaMetadata>, String>,
    },
    ProviderVersion(String, Option<String>),
    QuitRequest,
}

pub struct App {
    pub cfg: Config,
    pub cfg_path: PathBuf,
    pub cfg_raw: Option<toml::Value>,
    pub theme: Theme,
    pub providers: Arc<ProviderRegistry>,
    pub provider_override: Option<String>,
    pub provider_versions: HashMap<String, String>,
    pub provider_warnings: Vec<String>,
    pub manager: ManagerHandle,
    pub records: BTreeMap<DownloadId, DownloadRecord>,
    pub screen: Screen,
    pub url_input: TextInput,
    pub extracting: Option<String>,
    pub metadata: Option<MediaMetadata>,
    pub metadata_url: String,
    pub metadata_provider: String,
    pub info_sel: usize,
    pub pending_request: Option<DownloadRequest>,
    pub format_view: Vec<usize>,
    pub format_filter: String,
    pub format_sort: SortKey,
    pub format_reverse: bool,
    pub format_table: TableState,
    pub sel_video: Option<String>,
    pub sel_audio: Option<String>,
    pub custom_expr: Option<String>,
    pub options_form: Option<Form>,
    pub settings_form: Option<Form>,
    pub queue_sel: usize,
    pub history_sel: usize,
    pub dash_sel: usize,
    pub editor: Option<Editor>,
    pub confirm: Option<Confirm>,
    pub help: bool,
    pub details: Option<DownloadId>,
    pub details_scroll: u16,
    pub notifications: VecDeque<Notification>,
    pub spinner: u8,
    pub should_quit: bool,
    pub quitting: bool,
    pub quit_at: Option<Instant>,
    pub app_tx: mpsc::UnboundedSender<AppEvent>,
    pub pending_open: Option<DownloadId>,
    pub last_download_prefs: Option<DownloadPreferences>,
}

impl App {
    pub fn notify(&mut self, level: Level, msg: impl Into<String>) {
        let msg = msg.into();
        match level {
            Level::Error => tracing::error!("{msg}"),
            Level::Warn => tracing::warn!("{msg}"),
            _ => tracing::info!("{msg}"),
        }
        if self.cfg.general.show_notifications || level == Level::Error {
            self.notifications.push_back(Notification { level, msg, at: Instant::now() });
            while self.notifications.len() > 4 {
                self.notifications.pop_front();
            }
        }
    }

    pub fn expire_notifications(&mut self) {
        self.notifications.retain(|n| n.at.elapsed() < Duration::from_secs(5));
    }

    pub fn active_count(&self) -> usize {
        self.records.values().filter(|r| r.state.is_active()).count()
    }

    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let mut c = (0, 0, 0, 0);
        for r in self.records.values() {
            match r.state {
                DownloadState::Downloading | DownloadState::Paused | DownloadState::Processing => {
                    c.0 += 1
                }
                DownloadState::Pending => c.1 += 1,
                DownloadState::Completed => c.2 += 1,
                DownloadState::Failed | DownloadState::Cancelled => c.3 += 1,
            }
        }
        c
    }

    /// Queue view: everything still shown in the queue (manager keeps
    /// history-only records with in_queue = false).
    pub fn visible_queue(&self) -> Vec<DownloadId> {
        let mut v: Vec<&DownloadRecord> = self.records.values().filter(|r| r.in_queue).collect();
        v.sort_by_key(|r| {
            let rank = if r.state.is_active() {
                0
            } else if r.state == DownloadState::Pending {
                1
            } else {
                2
            };
            (rank, r.id)
        });
        v.into_iter().map(|r| r.id).collect()
    }

    pub fn visible_history(&self) -> Vec<DownloadId> {
        let mut v: Vec<&DownloadRecord> =
            self.records.values().filter(|r| r.state.is_terminal()).collect();
        v.sort_by_key(|r| std::cmp::Reverse(r.finished_at.unwrap_or(r.created_at)));
        v.into_iter().map(|r| r.id).collect()
    }

    pub fn recompute_formats(&mut self) {
        let Some(m) = &self.metadata else { return };
        let filter = self.format_filter.to_lowercase();
        let mut view: Vec<usize> = m
            .formats
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                if filter.is_empty() {
                    return true;
                }
                let hay = format!(
                    "{} {} {} {} {} {} {} {}",
                    f.format_id,
                    f.ext.as_deref().unwrap_or(""),
                    f.vcodec.as_deref().unwrap_or(""),
                    f.acodec.as_deref().unwrap_or(""),
                    f.resolution(),
                    f.protocol.as_deref().unwrap_or(""),
                    f.language.as_deref().unwrap_or(""),
                    f.note.as_deref().unwrap_or("")
                )
                .to_lowercase();
                hay.contains(&filter)
            })
            .map(|(i, _)| i)
            .collect();
        let formats = &m.formats;
        view.sort_by(|&a, &b| {
            let fa = &formats[a];
            let fb = &formats[b];
            match self.format_sort {
                SortKey::Id => fa.format_id.cmp(&fb.format_id),
                SortKey::Resolution => fa.height.unwrap_or(0).cmp(&fb.height.unwrap_or(0)),
                SortKey::Size => fa.filesize.unwrap_or(0).cmp(&fb.filesize.unwrap_or(0)),
                SortKey::Fps => fa.fps.unwrap_or(0.0).total_cmp(&fb.fps.unwrap_or(0.0)),
                SortKey::Bitrate => fa.tbr.unwrap_or(0.0).total_cmp(&fb.tbr.unwrap_or(0.0)),
                SortKey::Ext => fa.ext.cmp(&fb.ext),
            }
        });
        if self.format_reverse {
            view.reverse();
        }
        self.format_view = view;
        let sel = self.format_table.selected().unwrap_or(0);
        if self.format_view.is_empty() {
            self.format_table.select(None);
        } else {
            self.format_table.select(Some(sel.min(self.format_view.len() - 1)));
        }
    }

    pub fn current_selection(&self) -> FormatSelection {
        if let Some(expr) = &self.custom_expr {
            return FormatSelection::Custom(expr.clone());
        }
        match (self.sel_video.clone(), self.sel_audio.clone()) {
            (Some(v), Some(a)) => FormatSelection::Combined { video: v, audio: a },
            (Some(v), None) => FormatSelection::Exact(v),
            (None, Some(a)) => FormatSelection::Exact(a),
            (None, None) => self
                .pending_request
                .as_ref()
                .map(|r| r.selection.clone())
                .unwrap_or(FormatSelection::Best),
        }
    }

    pub fn new_request(&self) -> Result<DownloadRequest> {
        let p = self
            .providers
            .by_name(&self.metadata_provider)
            .ok_or_else(|| CoreError::NoProvider(self.metadata_provider.clone()))?;
        let m = self
            .metadata
            .as_ref()
            .ok_or_else(|| CoreError::Extraction("no metadata loaded".into()))?;

        let mut req = DownloadRequest {
            url: self.metadata_url.clone(),
            provider: Some(p.name().to_string()),
            title_hint: Some(m.title.clone()),
            selection: p.preferred_selection(),
            output_dir: self.cfg.general.download_directory.clone(),
            filename_template: p.default_filename_template(),
            options: p.default_options(),
        };

        if let Some(prefs) = &self.last_download_prefs {
            prefs.apply_to_request(&mut req);
        }

        Ok(req)
    }

    pub fn submit_url(&mut self) {
        if self.extracting.is_some() {
            self.notify(Level::Warn, "already extracting metadata; please wait");
            return;
        }
        let url = self.url_input.value().trim().to_string();
        if let Err(e) = utils::validate_url(&url) {
            self.notify(Level::Error, e.to_string());
            return;
        }
        let providers = self.providers.clone();
        let explicit = self.provider_override.clone();
        let tx = self.app_tx.clone();
        let url2 = url.clone();
        self.extracting = Some(url.clone());
        self.notify(Level::Info, format!("extracting metadata for {url}"));
        self.url_input.clear();
        tokio::spawn(async move {
            let result = async {
                let p = match &explicit {
                    Some(name) => providers
                        .by_name(name)
                        .ok_or_else(|| CoreError::NoProvider(format!("provider '{name}'")))?,
                    None => providers.detect(&url2).await?,
                };
                let meta = p.extract_metadata(&url2).await?;
                Ok::<_, CoreError>((p.name().to_string(), meta))
            }
            .await;
            let (provider, result) = match result {
                Ok((name, meta)) => (name, Ok(Box::new(meta))),
                Err(e) => (String::new(), Err(e.to_string())),
            };
            let _ = tx.send(AppEvent::Metadata { url: url2, provider, result });
        });
    }

    pub fn on_metadata(
        &mut self,
        url: String,
        provider: String,
        result: std::result::Result<Box<MediaMetadata>, String>,
    ) {
        self.extracting = None;
        match result {
            Ok(m) => {
                self.metadata = Some(*m);
                self.metadata_url = url;
                self.metadata_provider = provider;
                self.info_sel = 0;
                self.sel_video = None;
                self.sel_audio = None;
                self.custom_expr = None;

                if let Some(prefs) = &self.last_download_prefs {
                    match &prefs.selection {
                        FormatSelection::Combined { video, audio } => {
                            self.sel_video = Some(video.clone());
                            self.sel_audio = Some(audio.clone());
                        }
                        FormatSelection::Exact(id) => {
                            if let Some(m) = &self.metadata {
                                if let Some(fmt) = m.formats.iter().find(|f| f.format_id == *id) {
                                    if fmt.has_video() {
                                        self.sel_video = Some(id.clone());
                                    } else if fmt.has_audio() {
                                        self.sel_audio = Some(id.clone());
                                    }
                                }
                            }
                        }
                        FormatSelection::Custom(expr) => {
                            self.custom_expr = Some(expr.clone());
                        }
                        FormatSelection::Best | FormatSelection::BestAudio => {}
                    }
                }
                self.format_filter.clear();
                self.options_form = None;
                match self.new_request() {
                    Ok(req) => self.pending_request = Some(req),
                    Err(e) => self.notify(Level::Error, e.to_string()),
                }
                self.recompute_formats();
                self.screen = Screen::Info;
            }
            Err(e) => self.notify(Level::Error, e),
        }
    }

    pub fn enter_formats(&mut self) {
        let single = self.metadata.as_ref().is_some_and(|m| !m.is_playlist);
        if !single {
            self.notify(Level::Warn, "formats vary per playlist item; press Enter on an item, or on the header for the whole playlist");
            return;
        }
        if self.metadata.as_ref().is_some_and(|m| m.formats.is_empty()) {
            self.notify(Level::Warn, "no format list available for this item");
            return;
        }
        self.recompute_formats();
        self.screen = Screen::Formats;
    }

    /// Enter the options screen. `entry` selects a playlist item (1-based).
    pub fn enter_options(&mut self, entry: Option<usize>) {
        let Ok(mut req) = self.new_request() else {
            self.notify(Level::Error, "no metadata loaded");
            return;
        };
        if let Some(m) = &self.metadata {
            if m.is_playlist {
                req.options.download_playlist = true;
                req.options.playlist_items = entry.map(|i| i.to_string());
                if let Some(i) = entry {
                    if let Some(e) = m.entries.get(i.saturating_sub(1)) {
                        req.title_hint = Some(e.title.clone());
                    }
                }
            } else {
                req.options.download_playlist = false;
            }
        }
        if self.screen == Screen::Formats {
            req.selection = self.current_selection();
        }
        if let Some(form) = &mut self.options_form {
            form.set_value("selection", req.selection.summary());
        } else {
            self.options_form = Some(forms::build_options(&req));
        }
        self.pending_request = Some(req);
        self.screen = Screen::Options;
    }

    pub fn start_download_flow(&mut self) {
        let (Some(form), Some(base)) = (&self.options_form, &self.pending_request) else {
            self.notify(Level::Error, "nothing to download");
            return;
        };
        let req = match forms::parse_options(form, base) {
            Ok(r) => r,
            Err(e) => {
                self.notify(Level::Error, e.to_string());
                return;
            }
        };
        let dir = utils::expand_tilde(&req.output_dir);
        if let Some(free) = utils::free_space(&dir) {
            if free < 200 * 1024 * 1024 {
                self.notify(
                    Level::Warn,
                    format!("low disk space: {} free", utils::fmt_bytes(free)),
                );
            }
        }
        if self.cfg.ui.confirm_before_download {
            self.confirm = Some(Confirm {
                message: format!(
                    "Start download?\n\n{}\n{}\n→ {}",
                    req.title_hint.as_deref().unwrap_or(&req.url),
                    req.selection.summary(),
                    dir.display()
                ),
                action: ConfirmAction::Start(Box::new(req)),
            });
        } else {
            self.do_start(req);
        }
    }

    pub fn do_start(&mut self, req: DownloadRequest) {
        let prefs = DownloadPreferences::from_request(&req);

        self.manager.send(ManagerCommand::RememberPreferences(Box::new(prefs.clone())));

        self.last_download_prefs = Some(prefs);

        self.manager.send(ManagerCommand::Enqueue(Box::new(req)));
        self.notify(Level::Success, "download queued");
        self.options_form = None;
        self.screen = Screen::Queue;
    }

    pub async fn open_dir_for(&mut self, id: DownloadId) {
        let Some(r) = self.records.get(&id) else { return };
        let path = r
            .output_path
            .as_ref()
            .map(|p| {
                std::path::Path::new(p)
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(p))
            })
            .unwrap_or_else(|| utils::expand_tilde(&r.request.output_dir));
        match utils::open_path(&path).await {
            Ok(()) => self.notify(Level::Info, format!("opened {}", path.display())),
            Err(e) => self.notify(Level::Error, e.to_string()),
        }
    }

    pub fn initiate_quit(&mut self, force: bool) {
        if self.quitting {
            return;
        }
        if !force && self.active_count() > 0 {
            self.confirm = Some(Confirm {
                message: "Downloads are active. Quitting stops them; they will resume next start.\nQuit anyway?".into(),
                action: ConfirmAction::Quit,
            });
            return;
        }
        self.quitting = true;
        self.quit_at = Some(Instant::now());
        self.manager.send(ManagerCommand::Shutdown);
        self.notify(Level::Info, "shutting down…");
    }

    pub fn goto(&mut self, screen: Screen) {
        self.screen = screen;
        if screen == Screen::Settings && self.settings_form.is_none() {
            self.settings_form =
                Some(forms::build_settings(&self.cfg, self.last_download_prefs.as_ref()));
        }
    }

    pub fn cycle_screen(&mut self, forward: bool) {
        let idx = self.screen.tab_index().unwrap_or(0);
        let next = if forward {
            (idx + 1) % MAIN_SCREENS.len()
        } else {
            (idx + MAIN_SCREENS.len() - 1) % MAIN_SCREENS.len()
        };
        self.goto(MAIN_SCREENS[next]);
    }

    pub async fn save_settings(&mut self) {
        let Some(form) = &self.settings_form else { return };
        let cfg = match forms::parse_settings(form, &self.cfg) {
            Ok(c) => c,
            Err(e) => {
                self.notify(Level::Error, e.to_string());
                return;
            }
        };
        let mut prefs = self.last_download_prefs.clone().unwrap_or_else(|| DownloadPreferences {
            selection: FormatSelection::Best,
            output_dir: cfg.general.download_directory.clone(),
            filename_template: self.cfg.providers.yt_dlp.output.filename_template.clone(),
            options: crate::core::models::DownloadOptions::default(),
        });

        prefs.output_dir = cfg.general.download_directory.clone();
        self.manager.send(ManagerCommand::RememberPreferences(Box::new(prefs.clone())));
        self.last_download_prefs = Some(prefs);
        match cfg.save(&self.cfg_path, self.cfg_raw.as_ref()).await {
            Ok(merged) => {
                self.apply_config(cfg, Some(merged));
                self.notify(Level::Success, format!("config saved to {}", self.cfg_path.display()));
            }
            Err(e) => self.notify(Level::Error, format!("save failed: {e}")),
        }
    }

    pub fn reload_settings(&mut self) {
        match Config::load(Some(&self.cfg_path)) {
            Ok((mut cfg, _, raw)) => {
                cfg.apply_env();
                if let Err(e) = cfg.validate() {
                    self.notify(Level::Error, e.to_string());
                    return;
                }
                self.apply_config(cfg, raw);
                self.notify(Level::Success, "config reloaded");
            }
            Err(e) => self.notify(Level::Error, format!("reload failed: {e}")),
        }
    }

    fn apply_config(&mut self, cfg: Config, raw: Option<toml::Value>) {
        self.theme = Theme::by_name(&cfg.general.theme);
        let registry = Arc::new(ProviderRegistry::new(&cfg));
        self.provider_warnings = registry
            .list()
            .iter()
            .filter_map(|p| p.availability().err().map(|e| e.to_string()))
            .collect();
        self.manager.send(ManagerCommand::SetProviders(registry.clone()));
        self.manager.send(ManagerCommand::SetConcurrency(cfg.general.max_concurrent_downloads));
        self.providers = registry;
        self.cfg = cfg;
        self.cfg_raw = raw;
        self.settings_form =
            Some(forms::build_settings(&self.cfg, self.last_download_prefs.as_ref()));
    }

    pub fn on_manager_event(&mut self, ev: ManagerEvent) {
        match ev {
            ManagerEvent::Updated(r) => {
                let prev = self.records.get(&r.id).map(|p| p.state);
                if prev != Some(r.state) {
                    let title = r.title().to_string();
                    match r.state {
                        DownloadState::Completed => {
                            self.notify(Level::Success, format!("✓ {title}"));
                        }
                        DownloadState::Failed => {
                            self.notify(
                                Level::Error,
                                format!(
                                    "✗ {title}: {}",
                                    r.error.as_deref().unwrap_or("unknown error")
                                ),
                            );
                        }
                        DownloadState::Cancelled => {
                            self.notify(Level::Info, format!("⊘ cancelled: {title}"));
                        }
                        _ => {}
                    }
                }
                self.records.insert(r.id, *r);
            }
            ManagerEvent::Removed(id) => {
                self.records.remove(&id);
                if self.details == Some(id) {
                    self.details = None;
                }
            }
            ManagerEvent::Warning(w) => self.notify(Level::Warn, w),
            ManagerEvent::PreferencesUpdated(prefs) => {
                self.last_download_prefs = Some(*prefs);
            }
            ManagerEvent::ShutdownComplete => self.should_quit = true,
        }
    }
}

/// Restore the terminal even on panic.
fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = crossterm::terminal::disable_raw_mode();
        let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen);
        prev(info);
    }));
}

struct TermGuard;

impl Drop for TermGuard {
    fn drop(&mut self) {
        let _ = crossterm::terminal::disable_raw_mode();
        let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen);
    }
}

pub async fn run(
    cfg: Config,
    cfg_path: PathBuf,
    cfg_raw: Option<toml::Value>,
    provider_override: Option<String>,
) -> Result<()> {
    install_panic_hook();
    crossterm::terminal::enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    crossterm::execute!(stdout, crossterm::terminal::EnterAlternateScreen)?;
    let _guard = TermGuard;
    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    let mut terminal = ratatui::Terminal::new(backend)?;

    let providers = Arc::new(ProviderRegistry::new(&cfg));
    let provider_warnings: Vec<String> = providers
        .list()
        .iter()
        .filter_map(|p| p.availability().err().map(|e| e.to_string()))
        .collect();
    let storage: Arc<dyn crate::storage::Storage> =
        Arc::new(JsonStore::new(JsonStore::default_path()));
    let (manager, mut mgr_rx) = spawn_manager(
        providers.clone(),
        storage.clone(),
        cfg.general.max_concurrent_downloads,
        cfg.general.resume_queue_on_start,
        cfg.general.history_limit,
    );
    let (app_tx, mut app_rx) = mpsc::unbounded_channel::<AppEvent>();

    // Load sticky prefs ONCE, before constructing App.
    let initial_prefs = match storage.load_preferences().await {
        Ok(prefs) => prefs,
        Err(e) => {
            tracing::warn!(error = %e, "failed to load last download preferences");
            None
        }
    };

    // Terminal input thread (crossterm read() is blocking; keep it off the runtime).
    let term_tx = app_tx.clone();
    std::thread::spawn(move || {
        while let Ok(ev) = crossterm::event::read() {
            if term_tx.send(AppEvent::Term(ev)).is_err() {
                break;
            }
        }
    });

    // OS signal handling → graceful quit.
    let sig_tx = app_tx.clone();
    tokio::spawn(async move {
        #[cfg(unix)]
        {
            if let (Ok(mut term), Ok(mut int)) = (
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()),
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()),
            ) {
                tokio::select! {
                    _ = term.recv() => {},
                    _ = int.recv() => {},
                }
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
        let _ = sig_tx.send(AppEvent::QuitRequest);
    });

    // Provider versions (async, non-blocking).
    for p in providers.list() {
        let p = p.clone();
        let tx = app_tx.clone();
        tokio::spawn(async move {
            let v = p.version().await;
            let _ = tx.send(AppEvent::ProviderVersion(p.name().to_string(), v));
        });
    }

    let mut app = App {
        theme: Theme::by_name(&cfg.general.theme),
        cfg,
        cfg_path,
        cfg_raw,
        providers,
        provider_override,
        provider_versions: HashMap::new(),
        provider_warnings,
        manager,
        records: BTreeMap::new(),
        screen: Screen::Dashboard,
        url_input: TextInput::new(),
        extracting: None,
        metadata: None,
        metadata_url: String::new(),
        metadata_provider: String::new(),
        info_sel: 0,
        pending_request: None,
        format_view: Vec::new(),
        format_filter: String::new(),
        format_sort: SortKey::Resolution,
        format_reverse: true,
        format_table: TableState::default(),
        sel_video: None,
        sel_audio: None,
        custom_expr: None,
        options_form: None,
        settings_form: None,
        queue_sel: 0,
        history_sel: 0,
        dash_sel: 0,
        editor: None,
        confirm: None,
        help: false,
        details: None,
        details_scroll: 0,
        notifications: VecDeque::new(),
        spinner: 0,
        should_quit: false,
        quitting: false,
        quit_at: None,
        app_tx,
        pending_open: None,
        last_download_prefs: initial_prefs,
    };
    for w in app.provider_warnings.clone() {
        app.notify(Level::Warn, w);
    }

    let mut tick = tokio::time::interval(Duration::from_millis(200));
    loop {
        terminal.draw(|f| crate::ui::draw(f, &mut app))?;
        tokio::select! {
            ev = app_rx.recv() => match ev {
                Some(AppEvent::Term(Event::Key(k))) if k.kind == KeyEventKind::Press => {
                    keys::handle_key(&mut app, k).await;
                }
                Some(AppEvent::Term(_)) => {}
                Some(AppEvent::Metadata { url, provider, result }) => app.on_metadata(url, provider, result),
                Some(AppEvent::ProviderVersion(name, v)) => {
                    if let Some(v) = v { app.provider_versions.insert(name, v); }
                }
                Some(AppEvent::QuitRequest) => app.initiate_quit(true),
                None => break,
            },
            ev = mgr_rx.recv() => {
                if let Some(ev) = ev { app.on_manager_event(ev); }
            }
            _ = tick.tick() => {
                app.spinner = app.spinner.wrapping_add(1);
                app.expire_notifications();
                if app.quitting && app.quit_at.is_some_and(|t| t.elapsed() > Duration::from_secs(6)) {
                    app.should_quit = true;
                }
            }
        }
        if app.should_quit {
            break;
        }
    }
    Ok(())
}
