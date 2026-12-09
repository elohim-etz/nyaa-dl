
# Architecture

## Layers
- `core/` — provider-agnostic models (`DownloadRequest`, `FormatSelection`,
  `MediaMetadata`, `DownloadRecord`), errors, and event/control types.
- `providers/` — `DownloadProvider` trait + `ProviderRegistry`. The only
  place yt-dlp knowledge exists is `providers/yt_dlp/`.
- `downloads/manager.rs` — an independent Tokio task owning the queue,
  a semaphore scheduler, per-task control channels, and persistence.
- `app/` — UI state, async event loop, key dispatch, form engine.
- `ui/` — pure ratatui rendering; never performs I/O.
- `config/`, `storage/`, `utils/` — cross-cutting services.

## Event Flow

```text
crossterm thread ──AppEvent::Term────┐
metadata tasks ────AppEvent::Metadata┤
manager task ──────ManagerEvent──────┘
                                      ↓
                                App Event Loop
                                      ↓
                                  ui::draw

app ──ManagerCommand──→ manager
                           │
                           └──ControlSignal──→ provider task

provider ──DownloadEvent (ProgressSender)──→ manager
```

Downloads never block rendering; rendering never blocks downloads.
The manager forwards throttled record snapshots; the app mirrors them.

## Cancellation & pause
Each yt-dlp child runs in its own process group (`process_group(0)`).
Cancel = SIGKILL to the group (FFmpeg children die too). Pause = SIGSTOP,
resume = SIGCONT. `kill_on_drop(true)` guards against task abandonment.
On shutdown, active downloads are persisted as `Pending` so the next
start resumes them via yt-dlp `.part` continuation.

## Persistence
`storage::Storage` trait; JSON backend with atomic tmp+rename writes and
corrupt-file quarantine. A SQLite backend can be added without touching
the manager.

## Decisions
- Structured output (`--dump-single-json`, `--progress-template …%(progress)j`,
  `--print after_move:…`) instead of parsing human-readable output.
- Provider-specific options ride in `DownloadOptions.provider_extras`;
  providers must reject unknown keys (no silent ignoring).
- `--ignore-config` (configurable) makes behavior independent of the
  user's global yt-dlp.conf.
