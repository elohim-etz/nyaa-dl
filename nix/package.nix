{ lib, rustPlatform, makeWrapper, yt-dlp, ffmpeg }:

rustPlatform.buildRustPackage {
  pname = "tui-downloader";
  version = "0.1.0";

  src = lib.cleanSourceWith {
    src = ../.;
    filter = path: type:
      let base = baseNameOf (toString path); in
      !(lib.elem base [ "target" ".git" ".github" ".direnv" "result" ])
      && !(lib.hasSuffix ".log" base);
  };

  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [ makeWrapper ];

  # NixOS-first: never assume FHS paths. Put yt-dlp and ffmpeg on the
  # wrapped binary's PATH; the app discovers them via $PATH at runtime.
  postInstall = ''
    wrapProgram $out/bin/tui-downloader \
      --prefix PATH : ${lib.makeBinPath [ yt-dlp ffmpeg ]}
  '';

  # All tests are offline (mock provider + fixtures); safe in the sandbox.
  doCheck = true;

  meta = with lib; {
    description = "Multi-source, keyboard-driven TUI download manager";
    license = licenses.mit;
    mainProgram = "tui-downloader";
    platforms = platforms.unix;
  };
}
