//! Event and control plumbing between the manager and providers/app.

use tokio::sync::mpsc;

use crate::core::models::{DownloadId, DownloadPreferences, DownloadRecord, ProgressInfo};

/// What a provider reports while a download runs.
#[derive(Clone, Debug)]
pub enum EventKind {
    Started,
    Progress(ProgressInfo),
    /// A processing stage (merging, audio extraction, …).
    Stage(String),
    Paused,
    Resumed,
    Log(String),
    Completed {
        output_path: Option<String>,
    },
    Failed(String),
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct DownloadEvent {
    pub id: DownloadId,
    pub kind: EventKind,
}

/// Handle given to providers; pre-bound to a download id.
#[derive(Clone)]
pub struct ProgressSender {
    id: DownloadId,
    tx: mpsc::UnboundedSender<DownloadEvent>,
}

impl ProgressSender {
    pub fn new(id: DownloadId, tx: mpsc::UnboundedSender<DownloadEvent>) -> Self {
        Self { id, tx }
    }

    pub fn send(&self, kind: EventKind) {
        // A closed channel means the manager is shutting down; nothing to do.
        let _ = self.tx.send(DownloadEvent { id: self.id, kind });
    }

    pub fn progress(&self, p: ProgressInfo) {
        self.send(EventKind::Progress(p));
    }

    pub fn stage(&self, s: impl Into<String>) {
        self.send(EventKind::Stage(s.into()));
    }

    pub fn log(&self, s: impl Into<String>) {
        self.send(EventKind::Log(s.into()));
    }
}

/// Generic control signals. Providers decide what they can honor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlSignal {
    Pause,
    Resume,
    Cancel,
}

pub struct DownloadControl {
    pub rx: mpsc::Receiver<ControlSignal>,
}

#[derive(Clone)]
pub struct ControlHandle {
    tx: mpsc::Sender<ControlSignal>,
}

impl ControlHandle {
    pub async fn send(&self, sig: ControlSignal) {
        let _ = self.tx.send(sig).await;
    }

    pub fn try_send(&self, sig: ControlSignal) {
        let _ = self.tx.try_send(sig);
    }
}

pub fn control_channel() -> (ControlHandle, DownloadControl) {
    let (tx, rx) = mpsc::channel(8);
    (ControlHandle { tx }, DownloadControl { rx })
}

/// Manager → app snapshots. Records are boxed to keep the enum small.
#[derive(Debug)]
pub enum ManagerEvent {
    Updated(Box<DownloadRecord>),
    Removed(DownloadId),
    Warning(String),
    PreferencesUpdated(Box<DownloadPreferences>),
    ShutdownComplete,
}
