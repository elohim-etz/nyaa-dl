//! The download manager: queue, semaphore-based scheduler, pause/cancel,
//! retries, history trimming, and persistence. Runs as an independent
//! Tokio task; the UI never blocks it and it never blocks the UI.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinHandle;

use crate::core::errors::{CoreError, Result};
use crate::core::events::{
    control_channel, ControlHandle, ControlSignal, DownloadControl, DownloadEvent, EventKind,
    ManagerEvent, ProgressSender,
};
use crate::core::models::{
    DownloadId, DownloadPreferences, DownloadRecord, DownloadRequest, DownloadState,
};
use crate::providers::traits::DownloadProvider;
use crate::providers::ProviderRegistry;
use crate::storage::Storage;
use crate::utils;

pub enum ManagerCommand {
    Enqueue(Box<DownloadRequest>),
    RememberPreferences(Box<DownloadPreferences>),
    Cancel(DownloadId),
    Pause(DownloadId),
    Resume(DownloadId),
    Retry(DownloadId),
    /// Remove from the queue view; keep in history. Cancels if active.
    Remove(DownloadId),
    /// Delete the record entirely (queue + history). Cancels if active.
    Delete(DownloadId),
    ClearCompleted,
    SetConcurrency(usize),
    SetProviders(Arc<ProviderRegistry>),
    Shutdown,
}

#[derive(Clone)]
pub struct ManagerHandle {
    cmd: mpsc::UnboundedSender<ManagerCommand>,
}

impl ManagerHandle {
    pub fn send(&self, cmd: ManagerCommand) {
        if self.cmd.send(cmd).is_err() {
            tracing::warn!("manager command channel closed; command dropped");
        }
    }
}

struct TaskHandle {
    control: ControlHandle,
    join: JoinHandle<()>,
}

#[derive(Clone, Copy, PartialEq)]
enum FinishAction {
    RemoveFromQueue,
    Delete,
}

struct Manager {
    providers: Arc<ProviderRegistry>,
    storage: Arc<dyn Storage>,
    app_tx: mpsc::UnboundedSender<ManagerEvent>,
    task_tx: mpsc::UnboundedSender<DownloadEvent>,
    records: BTreeMap<DownloadId, DownloadRecord>,
    pending: VecDeque<DownloadId>,
    tasks: HashMap<DownloadId, TaskHandle>,
    finish_actions: HashMap<DownloadId, FinishAction>,
    sem: Arc<Semaphore>,
    concurrency: usize,
    next_id: DownloadId,
    history_limit: usize,
    resume_queue: bool,
}

pub fn spawn_manager(
    providers: Arc<ProviderRegistry>,
    storage: Arc<dyn Storage>,
    concurrency: usize,
    resume_queue: bool,
    history_limit: usize,
) -> (ManagerHandle, mpsc::UnboundedReceiver<ManagerEvent>) {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (app_tx, app_rx) = mpsc::unbounded_channel();
    let (task_tx, task_rx) = mpsc::unbounded_channel();
    let manager = Manager {
        providers,
        storage,
        app_tx,
        task_tx,
        records: BTreeMap::new(),
        pending: VecDeque::new(),
        tasks: HashMap::new(),
        finish_actions: HashMap::new(),
        sem: Arc::new(Semaphore::new(concurrency.max(1))),
        concurrency: concurrency.max(1),
        next_id: 1,
        history_limit,
        resume_queue,
    };
    tokio::spawn(manager.run(cmd_rx, task_rx));
    (ManagerHandle { cmd: cmd_tx }, app_rx)
}

async fn run_download(
    provider: Arc<dyn DownloadProvider>,
    request: DownloadRequest,
    id: DownloadId,
    tx: mpsc::UnboundedSender<DownloadEvent>,
    control: DownloadControl,
    permit: OwnedSemaphorePermit,
) {
    let ps = ProgressSender::new(id, tx);
    ps.send(EventKind::Started);
    match provider.download(request, ps.clone(), control).await {
        Ok(res) => ps.send(EventKind::Completed { output_path: res.output_path }),
        Err(CoreError::Cancelled) => ps.send(EventKind::Cancelled),
        Err(e) => ps.send(EventKind::Failed(e.to_string())),
    }
    drop(permit);
}

impl Manager {
    async fn run(
        mut self,
        mut cmd_rx: mpsc::UnboundedReceiver<ManagerCommand>,
        mut task_rx: mpsc::UnboundedReceiver<DownloadEvent>,
    ) {
        if let Err(e) = self.load_state().await {
            tracing::error!(error = %e, "failed to load persisted state");
            let _ = self.app_tx.send(ManagerEvent::Warning(format!("state load failed: {e}")));
        }
        loop {
            self.schedule().await;
            let mut shutdown = false;
            tokio::select! {
                cmd = cmd_rx.recv() => match cmd {
                    Some(ManagerCommand::Shutdown) | None => shutdown = true,
                    Some(c) => self.handle_command(c).await,
                },
                ev = task_rx.recv() => {
                    if let Some(ev) = ev { self.handle_event(ev).await; }
                }
            }
            if shutdown {
                self.shutdown().await;
                break;
            }
        }
    }

    async fn load_state(&mut self) -> Result<()> {
        let mut records = self.storage.load().await?;
        for r in &mut records {
            r.loaded_from_disk = true;
            if r.state.is_active() || r.state == DownloadState::Pending {
                if self.resume_queue {
                    // yt-dlp continues partial (.part) files on restart.
                    r.state = DownloadState::Pending;
                    r.stage = None;
                } else {
                    r.state = DownloadState::Cancelled;
                    r.error = Some("interrupted by previous exit (resume disabled)".into());
                    r.finished_at = Some(utils::now_secs());
                    r.in_queue = false;
                }
            }
            if r.state.is_terminal() {
                r.in_queue = false;
            }
            self.next_id = self.next_id.max(r.id + 1);
            if r.state == DownloadState::Pending {
                self.pending.push_back(r.id);
            }
            let _ = self.app_tx.send(ManagerEvent::Updated(Box::new(r.clone())));
            self.records.insert(r.id, r.clone());
        }
        Ok(())
    }

    async fn persist(&self) {
        let records: Vec<DownloadRecord> = self.records.values().cloned().collect();
        if let Err(e) = self.storage.save(&records).await {
            tracing::error!(error = %e, "failed to persist state");
            let _ = self.app_tx.send(ManagerEvent::Warning(format!("state save failed: {e}")));
        }
    }

    fn notify(&self, id: DownloadId) {
        if let Some(r) = self.records.get(&id) {
            let _ = self.app_tx.send(ManagerEvent::Updated(Box::new(r.clone())));
        }
    }

    async fn resolve(&self, req: &DownloadRequest) -> Result<Arc<dyn DownloadProvider>> {
        if let Some(name) = &req.provider {
            return self.providers.by_name(name).ok_or_else(|| {
                CoreError::NoProvider(format!("provider '{name}' is not registered"))
            });
        }
        self.providers.detect(&req.url).await
    }

    async fn schedule(&mut self) {
        while let Some(id) = self.pending.front().copied() {
            let permit = match self.sem.clone().try_acquire_owned() {
                Ok(p) => p,
                Err(_) => break,
            };
            self.pending.pop_front();
            let Some(rec) = self.records.get(&id).cloned() else { continue };
            if rec.state != DownloadState::Pending {
                continue;
            }
            let provider = match self.resolve(&rec.request).await {
                Ok(p) => p,
                Err(e) => {
                    if let Some(r) = self.records.get_mut(&id) {
                        r.state = DownloadState::Failed;
                        r.error = Some(e.to_string());
                        r.finished_at = Some(utils::now_secs());
                    }
                    self.persist().await;
                    self.notify(id);
                    continue;
                }
            };
            let (control, ctrl_rx) = control_channel();
            let join = tokio::spawn(run_download(
                provider,
                rec.request.clone(),
                id,
                self.task_tx.clone(),
                ctrl_rx,
                permit,
            ));
            self.tasks.insert(id, TaskHandle { control, join });
        }
    }

    async fn handle_command(&mut self, cmd: ManagerCommand) {
        match cmd {
            ManagerCommand::Enqueue(req) => {
                let req = *req;
                let id = self.next_id;
                self.next_id += 1;
                let rec = DownloadRecord {
                    id,
                    request: req,
                    state: DownloadState::Pending,
                    progress: None,
                    stage: None,
                    error: None,
                    output_path: None,
                    created_at: utils::now_secs(),
                    finished_at: None,
                    loaded_from_disk: false,
                    in_queue: true,
                };
                self.records.insert(id, rec);
                self.pending.push_back(id);
                self.persist().await;
                self.notify(id);
            }
            ManagerCommand::RememberPreferences(prefs) => {
                let prefs = *prefs;
                if let Err(e) = self.storage.save_preferences(&prefs).await {
                    tracing::error!(error = %e, "failed to persist download preferences");
                    let _ = self
                        .app_tx
                        .send(ManagerEvent::Warning(format!("preferences save failed: {e}")));
                }
                let _ = self.app_tx.send(ManagerEvent::PreferencesUpdated(Box::new(prefs)));
            }
            ManagerCommand::Cancel(id) => {
                if let Some(t) = self.tasks.get(&id) {
                    t.control.send(ControlSignal::Cancel).await;
                } else if let Some(r) = self.records.get_mut(&id) {
                    if r.state == DownloadState::Pending || r.state == DownloadState::Paused {
                        self.pending.retain(|&x| x != id);
                        r.state = DownloadState::Cancelled;
                        r.finished_at = Some(utils::now_secs());
                        self.persist().await;
                        self.notify(id);
                    }
                }
            }
            ManagerCommand::Pause(id) => {
                if let Some(t) = self.tasks.get(&id) {
                    t.control.send(ControlSignal::Pause).await;
                } else if let Some(r) = self.records.get_mut(&id) {
                    if r.state == DownloadState::Pending {
                        self.pending.retain(|&x| x != id);
                        r.state = DownloadState::Paused;
                        self.persist().await;
                        self.notify(id);
                    }
                }
            }
            ManagerCommand::Resume(id) => {
                if let Some(t) = self.tasks.get(&id) {
                    t.control.send(ControlSignal::Resume).await;
                } else if let Some(r) = self.records.get_mut(&id) {
                    if r.state == DownloadState::Paused {
                        r.state = DownloadState::Pending;
                        self.pending.push_back(id);
                        self.persist().await;
                        self.notify(id);
                    }
                }
            }
            ManagerCommand::Retry(id) => {
                let eligible = self.records.get(&id).is_some_and(|r| r.state.is_terminal());
                if eligible {
                    if let Some(r) = self.records.get_mut(&id) {
                        r.state = DownloadState::Pending;
                        r.progress = None;
                        r.stage = None;
                        r.error = None;
                        r.output_path = None;
                        r.finished_at = None;
                        r.in_queue = true;
                        r.loaded_from_disk = false;
                    }
                    self.pending.push_back(id);
                    self.persist().await;
                    self.notify(id);
                }
            }
            ManagerCommand::Remove(id) => self.remove(id, FinishAction::RemoveFromQueue).await,
            ManagerCommand::Delete(id) => self.remove(id, FinishAction::Delete).await,
            ManagerCommand::ClearCompleted => {
                let ids: Vec<DownloadId> =
                    self.records.values().filter(|r| r.state.is_terminal()).map(|r| r.id).collect();
                for id in &ids {
                    self.records.remove(id);
                }
                self.persist().await;
                for id in ids {
                    let _ = self.app_tx.send(ManagerEvent::Removed(id));
                }
            }
            ManagerCommand::SetConcurrency(n) => {
                let n = n.clamp(1, 32);
                if n > self.concurrency {
                    self.sem.add_permits(n - self.concurrency);
                } else if n < self.concurrency {
                    let diff = self.concurrency - n;
                    let sem = self.sem.clone();
                    // Gradually shrink: acquire permits as tasks finish, then
                    // remove them from circulation.
                    tokio::spawn(async move {
                        let mut held = Vec::new();
                        for _ in 0..diff {
                            if let Ok(p) = sem.clone().acquire_owned().await {
                                held.push(p);
                            }
                        }
                        for p in held {
                            p.forget();
                        }
                    });
                }
                self.concurrency = n;
            }
            ManagerCommand::SetProviders(p) => self.providers = p,
            ManagerCommand::Shutdown => {}
        }
    }

    async fn remove(&mut self, id: DownloadId, action: FinishAction) {
        if self.tasks.contains_key(&id) {
            self.finish_actions.insert(id, action);
            if let Some(t) = self.tasks.get(&id) {
                t.control.send(ControlSignal::Cancel).await;
            }
            return;
        }
        self.pending.retain(|&x| x != id);
        let deleted = match action {
            FinishAction::Delete => {
                self.records.remove(&id);
                true
            }
            FinishAction::RemoveFromQueue => {
                if let Some(r) = self.records.get_mut(&id) {
                    r.in_queue = false;
                    if r.state == DownloadState::Pending || r.state == DownloadState::Paused {
                        r.state = DownloadState::Cancelled;
                        r.finished_at = Some(utils::now_secs());
                    }
                }
                false
            }
        };
        self.persist().await;
        if deleted {
            let _ = self.app_tx.send(ManagerEvent::Removed(id));
        } else {
            self.notify(id);
        }
    }

    async fn handle_event(&mut self, ev: DownloadEvent) {
        let DownloadEvent { id, kind } = ev;
        if let EventKind::Log(msg) = &kind {
            tracing::info!(download = id, "{msg}");
            return;
        }
        let terminal = matches!(
            kind,
            EventKind::Completed { .. } | EventKind::Failed(_) | EventKind::Cancelled
        );
        {
            let Some(r) = self.records.get_mut(&id) else { return };
            match &kind {
                EventKind::Started => r.state = DownloadState::Downloading,
                EventKind::Progress(p) => {
                    if r.state == DownloadState::Downloading || r.state == DownloadState::Paused {
                        r.progress = Some(p.clone());
                    }
                }
                EventKind::Stage(s) => {
                    r.state = DownloadState::Processing;
                    r.stage = Some(s.clone());
                }
                EventKind::Paused => r.state = DownloadState::Paused,
                EventKind::Resumed => r.state = DownloadState::Downloading,
                EventKind::Completed { output_path } => {
                    r.state = DownloadState::Completed;
                    r.output_path = output_path.clone();
                    r.error = None;
                    r.stage = None;
                    r.finished_at = Some(utils::now_secs());
                    if let Some(p) = &mut r.progress {
                        if let Some(t) = p.total_bytes {
                            p.downloaded_bytes = t;
                        }
                    }
                }
                EventKind::Failed(msg) => {
                    r.state = DownloadState::Failed;
                    r.error = Some(msg.clone());
                    r.finished_at = Some(utils::now_secs());
                }
                EventKind::Cancelled => {
                    r.state = DownloadState::Cancelled;
                    r.finished_at = Some(utils::now_secs());
                }
                EventKind::Log(_) => {}
            }
        }
        if terminal {
            self.tasks.remove(&id);
            // Persist BEFORE notifying so consumers never observe a state
            // that isn't durable yet (also makes tests deterministic).
            let deleted = match self.finish_actions.remove(&id) {
                Some(FinishAction::Delete) => {
                    self.records.remove(&id);
                    true
                }
                Some(FinishAction::RemoveFromQueue) => {
                    if let Some(r) = self.records.get_mut(&id) {
                        r.in_queue = false;
                    }
                    false
                }
                None => false,
            };
            self.trim_history();
            self.persist().await;
            if deleted {
                let _ = self.app_tx.send(ManagerEvent::Removed(id));
            } else {
                self.notify(id);
            }
        } else {
            self.persist_if_transition(&kind).await;
            self.notify(id);
        }
    }

    async fn persist_if_transition(&mut self, kind: &EventKind) {
        if matches!(
            kind,
            EventKind::Started | EventKind::Paused | EventKind::Resumed | EventKind::Stage(_)
        ) {
            self.persist().await;
        }
    }

    fn trim_history(&mut self) {
        let mut terminal: Vec<(DownloadId, u64)> = self
            .records
            .values()
            .filter(|r| r.state.is_terminal())
            .map(|r| (r.id, r.finished_at.unwrap_or(r.created_at)))
            .collect();
        if terminal.len() <= self.history_limit {
            return;
        }
        terminal.sort_by_key(|&(_, t)| t);
        let excess = terminal.len() - self.history_limit;
        for (id, _) in terminal.into_iter().take(excess) {
            self.records.remove(&id);
            let _ = self.app_tx.send(ManagerEvent::Removed(id));
        }
    }

    async fn shutdown(&mut self) {
        let handles: Vec<TaskHandle> = std::mem::take(&mut self.tasks).into_values().collect();
        for t in &handles {
            t.control.try_send(ControlSignal::Cancel);
        }
        // Interrupted downloads become Pending so the next start resumes
        // them via yt-dlp's .part continuation.
        for r in self.records.values_mut() {
            if r.state.is_active() {
                r.state = DownloadState::Pending;
                r.stage = None;
            }
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
        for t in handles {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            let _ = tokio::time::timeout(remaining, t.join).await;
        }
        self.persist().await;
        let _ = self.app_tx.send(ManagerEvent::ShutdownComplete);
    }
}
