{ mkShell, rustPlatform, cargo, rustc, rustfmt, clippy, rust-analyzer, yt-dlp, ffmpeg }:

mkShell {
  packages = [
    cargo
    rustc
    rustfmt
    clippy
    rust-analyzer
    yt-dlp
    ffmpeg
  ];

  RUST_SRC_PATH = "${rustPlatform.rustLibSrc}";
  RUST_LOG = "info";

  shellHook = ''
    echo "tui-downloader dev shell"
    echo "  cargo run            # launch the TUI"
    echo "  cargo test           # offline test suite"
    echo "  nix build .#         # build the wrapped package"
    if [ ! -f Cargo.lock ]; then
      echo "  !! Cargo.lock missing — run: cargo generate-lockfile (and commit it)"
    fi
  '';
}
