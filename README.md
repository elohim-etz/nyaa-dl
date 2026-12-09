# Nyaa-dl

A modern, keyboard-driven TUI download manager for Linux, written in Rust. Built with NixOS as a first-class target.

Powered by **yt-dlp**, with an extensible provider architecture designed to support additional download sources.

## Features

- **TUI Dashboard** — Keyboard-driven interface with queue, history, settings, and help.
- **Format Selection** — Independent video/audio selection, presets, exact format IDs, and custom yt-dlp expressions.
- **Download Management** — Concurrent downloads, pause/resume, cancel, retry, and persistent queues.
- **Advanced Options** — Subtitles, audio extraction, SponsorBlock, cookies, proxy, and rate limits.
- **Configuration** — TOML configuration with environment and CLI overrides.
- **Structured Integration** — JSON metadata and progress reporting.
- **Themes** — Default and Catppuccin Mocha.
- **CLI Mode** — Non-interactive downloads for scripting.

## Installation

### NixOS / Nix (Recommended)

Run directly without installing:

```bash
nix run github:elohim-etz/nyaa-dl
```

## AI Attribution

Parts of this project were developed with assistance from large language models (LLMs).
