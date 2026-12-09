# Contributing

## Workflow
1. `nix develop` (or install Rust stable + yt-dlp + ffmpeg manually).
2. Make changes with tests and docs updated alongside code.
3. Before pushing:
   ```bash
   cargo fmt --all
   cargo clippy --all-targets -- -D warnings
   cargo test
   nix build .#
