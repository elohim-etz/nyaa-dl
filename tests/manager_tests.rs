//! Offline manager tests using a mock provider — proves the core is
//! backend-independent and exercises queue/cancel/pause/retry/persistence.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc::UnboundedReceiver;

use tui_downloader::core::errors::{CoreError, Result};
use tui_downloader::core::events::{
    ControlSignal, DownloadControl, EventKind, ManagerEvent, ProgressSender,
};
use tui_downloader::core::models::{
    DownloadId, DownloadOptions, DownloadRecord, DownloadRequest, DownloadResult, DownloadState,
    FormatSelection, MediaMetadata, ProgressInfo,
};
use tui_downloader::downloads::manager::{spawn_manager, ManagerCommand, ManagerHandle};
use tui_downloader::providers::traits::{DownloadProvider, ProviderCapabilities};
use tui_downloader::providers::ProviderRegistry;
use tui_downloader::storage::{JsonStore, Storage};

#[derive(Clone)]
struct MockProvider {
    fail: Arc<AtomicBool>,
    running: Arc<AtomicUsize>,
    max_seen: Arc<AtomicUsize>,
    ticks: u64,
}

impl MockProvider {
    fn new(ticks: u64) -> Self {
        Self {
            fail: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicUsize::new(0)),
            max_seen: Arc::new(AtomicUsize::new(0)),
            ticks,
        }
    }
}

#[async_trait]
impl DownloadProvider for MockProvider {
    fn name(&self) -> &str {
        "mock"
    }
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities { pause: true, live_progress: true, ..Default::default() }
    }
    fn availability(&self) -> Result<()> {
        Ok(())
    }
    async fn supports_url(&self, _url: &str) -> Result<bool> {
        Ok(true)
    }
    async fn extract_metadata(&self, url: &str) -> Result<MediaMetadata> {
        Ok(MediaMetadata { title: format!("mock {url}"), ..Default::default() })
    }
    async fn download(
        &self,
        request: DownloadRequest,
        ps: ProgressSender,
        mut control: DownloadControl,
    ) -> Result<DownloadResult> {
        let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_seen.fetch_max(now, Ordering::SeqCst);
        let result = async {
            let mut i = 0u64;
            while i < self.ticks {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(10)) => {
                        i += 1;
                        ps.progress(ProgressInfo {
                            downloaded_bytes: i * 100,
                            total_bytes: Some(self.ticks * 100),
                            ..Default::default()
                        });
                    }
                    sig = control.rx.recv() => match sig {
                        Some(ControlSignal::Cancel) | None => return Err(CoreError::Cancelled),
                        Some(ControlSignal::Pause) => {
                            ps.send(EventKind::Paused);
                            loop {
                                match control.rx.recv().await {
                                    Some(ControlSignal::Resume) => { ps.send(EventKind::Resumed); break; }
                                    Some(ControlSignal::Cancel) | None => return Err(CoreError::Cancelled),
                                    _ => {}
                                }
                            }
                        }
                        Some(ControlSignal::Resume) => {}
                    },
                }
            }
            if self.fail.load(Ordering::SeqCst) {
                Err(CoreError::Download("mock failure".into()))
            } else {
                Ok(DownloadResult {
                    output_path: Some(format!("/tmp/mock/{}", request.url)),
                    bytes_downloaded: Some(self.ticks * 100),
                })
            }
        }
        .await;
        self.running.fetch_sub(1, Ordering::SeqCst);
        result
    }
}

fn req(url: &str) -> DownloadRequest {
    DownloadRequest {
        url: url.into(),
        provider: Some("mock".into()),
        title_hint: Some(url.into()),
        selection: FormatSelection::Best,
        output_dir: "/tmp".into(),
        filename_template: "{title}.{ext}".into(),
        options: DownloadOptions::default(),
    }
}

fn enqueue(h: &ManagerHandle, url: &str) {
    h.send(ManagerCommand::Enqueue(Box::new(req(url))));
}

async fn wait_state(
    rx: &mut UnboundedReceiver<ManagerEvent>,
    id: DownloadId,
    want: DownloadState,
) -> DownloadRecord {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            match rx.recv().await {
                Some(ManagerEvent::Updated(r)) if r.id == id && r.state == want => return *r,
                Some(_) => continue,
                None => panic!("manager channel closed"),
            }
        }
    })
    .await
    .expect("timed out waiting for state")
}

fn setup(
    mock: MockProvider,
    concurrency: usize,
    dir: &tempfile::TempDir,
) -> (ManagerHandle, UnboundedReceiver<ManagerEvent>, Arc<JsonStore>) {
    let registry = Arc::new(ProviderRegistry::from_providers(vec![Arc::new(mock)]));
    let store = Arc::new(JsonStore::new(dir.path().join("state.json")));
    let (handle, rx) = spawn_manager(registry, store.clone(), concurrency, true, 100);
    (handle, rx, store)
}

#[tokio::test]
async fn concurrency_limit_respected() {
    let dir = tempfile::tempdir().unwrap();
    let mock = MockProvider::new(8);
    let (h, mut rx, store) = setup(mock.clone(), 1, &dir);
    enqueue(&h, "https://a/1");
    enqueue(&h, "https://a/2");
    wait_state(&mut rx, 1, DownloadState::Completed).await;
    wait_state(&mut rx, 2, DownloadState::Completed).await;
    assert_eq!(mock.max_seen.load(Ordering::SeqCst), 1);
    let saved = store.load().await.unwrap();
    assert_eq!(saved.len(), 2);
    assert!(saved.iter().all(|r| r.state == DownloadState::Completed));
    h.send(ManagerCommand::Shutdown);
}

#[tokio::test]
async fn parallel_downloads_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let mock = MockProvider::new(10);
    let (h, mut rx, _store) = setup(mock.clone(), 2, &dir);
    enqueue(&h, "https://a/1");
    enqueue(&h, "https://a/2");
    wait_state(&mut rx, 1, DownloadState::Completed).await;
    wait_state(&mut rx, 2, DownloadState::Completed).await;
    assert_eq!(mock.max_seen.load(Ordering::SeqCst), 2);
    h.send(ManagerCommand::Shutdown);
}

#[tokio::test]
async fn cancel_running_download() {
    let dir = tempfile::tempdir().unwrap();
    let (h, mut rx, _store) = setup(MockProvider::new(10_000), 1, &dir);
    enqueue(&h, "https://a/1");
    wait_state(&mut rx, 1, DownloadState::Downloading).await;
    h.send(ManagerCommand::Cancel(1));
    let r = wait_state(&mut rx, 1, DownloadState::Cancelled).await;
    assert!(r.finished_at.is_some());
    h.send(ManagerCommand::Shutdown);
}

#[tokio::test]
async fn pause_and_resume() {
    let dir = tempfile::tempdir().unwrap();
    let (h, mut rx, _store) = setup(MockProvider::new(30), 1, &dir);
    enqueue(&h, "https://a/1");
    wait_state(&mut rx, 1, DownloadState::Downloading).await;
    h.send(ManagerCommand::Pause(1));
    wait_state(&mut rx, 1, DownloadState::Paused).await;
    h.send(ManagerCommand::Resume(1));
    wait_state(&mut rx, 1, DownloadState::Completed).await;
    h.send(ManagerCommand::Shutdown);
}

#[tokio::test]
async fn retry_failed_download() {
    let dir = tempfile::tempdir().unwrap();
    let mock = MockProvider::new(2);
    mock.fail.store(true, Ordering::SeqCst);
    let (h, mut rx, _store) = setup(mock.clone(), 1, &dir);
    enqueue(&h, "https://a/1");
    let failed = wait_state(&mut rx, 1, DownloadState::Failed).await;
    assert!(failed.error.as_deref().unwrap().contains("mock failure"));
    mock.fail.store(false, Ordering::SeqCst);
    h.send(ManagerCommand::Retry(1));
    wait_state(&mut rx, 1, DownloadState::Completed).await;
    h.send(ManagerCommand::Shutdown);
}

#[tokio::test]
async fn shutdown_marks_interrupted_as_pending() {
    let dir = tempfile::tempdir().unwrap();
    let (h, mut rx, store) = setup(MockProvider::new(10_000), 1, &dir);
    enqueue(&h, "https://a/1");
    wait_state(&mut rx, 1, DownloadState::Downloading).await;
    h.send(ManagerCommand::Shutdown);
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if matches!(rx.recv().await, Some(ManagerEvent::ShutdownComplete)) {
                break;
            }
        }
    })
    .await
    .expect("shutdown timed out");
    let saved = store.load().await.unwrap();
    assert_eq!(saved[0].state, DownloadState::Pending);
}

#[tokio::test]
async fn json_store_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonStore::new(dir.path().join("state.json"));
    let record = DownloadRecord {
        id: 1,
        request: req("https://a/1"),
        state: DownloadState::Completed,
        progress: None,
        stage: None,
        error: None,
        output_path: Some("/tmp/x.mkv".into()),
        created_at: 1,
        finished_at: Some(2),
        loaded_from_disk: false,
        in_queue: false,
    };
    store.save(std::slice::from_ref(&record)).await.unwrap();
    let loaded = store.load().await.unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, record.id);
    assert_eq!(loaded[0].request.url, record.request.url);
    assert_eq!(loaded[0].state, DownloadState::Completed);
}

#[tokio::test]
async fn corrupt_state_does_not_crash() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    tokio::fs::write(&path, "{ definitely not json").await.unwrap();
    let store = JsonStore::new(path.clone());
    let loaded = store.load().await.unwrap();
    assert!(loaded.is_empty());
    assert!(path.with_extension("json.corrupt").exists());
}

#[tokio::test]
async fn preferences_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonStore::new(dir.path().join("state.json"));

    let prefs = tui_downloader::core::models::DownloadPreferences {
        selection: FormatSelection::Custom("bestvideo[height<=1080]+bestaudio/best".into()),
        output_dir: "~/Videos".into(),
        filename_template: "%(title)s.%(ext)s".into(),
        options: DownloadOptions { merge_container: Some("mkv".into()), ..Default::default() },
    };

    store.save_preferences(&prefs).await.unwrap();
    let loaded = store.load_preferences().await.unwrap().unwrap();

    assert_eq!(loaded.output_dir, "~/Videos");
    assert_eq!(loaded.selection.expression(), prefs.selection.expression());
    assert_eq!(loaded.options.merge_container.as_deref(), Some("mkv"));
}
