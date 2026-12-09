# Configuration

Location: `$XDG_CONFIG_HOME/tui-downloader/config.toml`
(default `~/.config/tui-downloader/config.toml`). Missing file → defaults.
Precedence: **CLI flags > environment variables > config file > defaults**.
Unknown keys are preserved when the app saves the config.

## [general]
| Key | Default | Meaning |
|---|---|---|
| download_directory | "~/Downloads" | Default output directory (tilde expanded) |
| temporary_directory | "~/.cache/tui-downloader" | Cache/log area |
| max_concurrent_downloads | 3 | 1..=32; applied live from Settings |
| theme | "default" | "default" or "mocha" |
| show_notifications | true | Pop-up notifications (errors always shown) |
| resume_queue_on_start | true | Re-queue interrupted downloads on start |
| history_limit | 500 | Max persisted terminal records |
| log_level | "info" | error/warn/info/debug/trace |

## [providers.yt_dlp]
| Key | Default | Meaning |
|---|---|---|
| enabled | true | Register the provider |
| executable | "yt-dlp" | Name on $PATH or absolute path (Nix store OK) |
| ffmpeg_executable | "ffmpeg" | Same semantics |
| ignore_config | true | Pass --ignore-config to yt-dlp |

### [providers.yt_dlp.video]
default_quality ("bestvideo"), preferred_codec (av1/vp9/h264/h265 or null),
preferred_container (auto/mkv/mp4/webm).

### [providers.yt_dlp.audio]
default_quality ("bestaudio"), preferred_codec, extract_audio (bool),
audio_format (mp3/opus/m4a/flac/wav/vorbis/aac), audio_quality ("0").

### [providers.yt_dlp.download]
embed_metadata, embed_thumbnail, embed_chapters, embed_subtitles,
write_subtitles, write_auto_subtitles, subtitles_languages (list),
download_playlist, retries (≤100), fragment_retries (≤100),
concurrent_fragments (1..=32), rate_limit ("5M"), cookies_file,
cookies_from_browser ("brave"), proxy, sponsorblock_remove (list).

### [providers.yt_dlp.output]
filename_template — yt-dlp output template, relative, no "..".

## [ui]
confirm_before_download (true).

## Environment overrides
TUI_DOWNLOADER_DOWNLOAD_DIR, TUI_DOWNLOADER_MAX_CONCURRENT,
TUI_DOWNLOADER_THEME, TUI_DOWNLOADER_LOG_LEVEL, TUI_DOWNLOADER_YT_DLP,
TUI_DOWNLOADER_FFMPEG, RUST_LOG.

## CLI overrides
--config PATH, --download-dir DIR, --max-concurrent N, --provider NAME, -v/-vv.
