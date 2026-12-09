# Providers

## Contract
Implement `providers::traits::DownloadProvider`:
- `name`, `capabilities`, `availability` (dependency check)
- `supports_url` (detection; registry order = priority, first match wins)
- `extract_metadata` / `get_formats`
- `download(request, progress: ProgressSender, control: DownloadControl)`
- optional: `preferred_selection`, `default_filename_template`,
  `default_options`, `version`

Report progress via `ProgressSender` (`progress`, `stage`, `log`, Paused/
Resumed events). Honor `ControlSignal::{Pause, Resume, Cancel}` to the
extent your backend safely can; set `capabilities.pause = false` otherwise.
Return `CoreError::Cancelled` when cancelled.

## Adding a provider
1. Create `src/providers/<name>/` with the impl + pure, testable helpers.
2. Register it in `ProviderRegistry::new` (before yt-dlp if it should win
   detection for specific URL patterns; yt-dlp claims generic http(s)).
3. Add a `[providers.<name>]` config section (typed, validated).
4. Add offline fixtures + tests. Do not modify the manager or UI.

Provider-specific request options go in `options.provider_extras`;
reject unknown keys with `CoreError::Config`.

## yt-dlp integration details
- Metadata: `--dump-single-json --flat-playlist` (playlists return flat
  entries; per-item downloads use `--playlist-items`).
- Progress: `--progress-template 'download:TD:P%(progress)j'` and
  `postprocess:TD:PP%(progress)j` → JSON lines, classified in `parser.rs`.
- Final path: `--no-simulate --print 'after_move:TD:F%(filepath)s'`.
- Merging: `--merge-output-format` + `--ffmpeg-location <resolved path>`.
- Pause: SIGSTOP/SIGCONT on the child's process group (unix). Long pauses
  may hit server timeouts; yt-dlp retries/resumes automatically.
- Extras keys: sponsorblock_remove, sponsorblock_mark,
  cookies_from_browser, format_sort.
- Advanced mode: `options.extra_args` appended last (before the URL), so
  users can override any flag we set.
