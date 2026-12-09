{
  description = "tui-downloader — multi-source TUI download manager";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs { inherit system; };
      in
      {
        packages = {
          tui-downloader = pkgs.callPackage ./nix/package.nix { };
          default = self.packages.${system}.tui-downloader;
        };

        apps.default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/tui-downloader";
        };

        devShells.default = pkgs.callPackage ./nix/dev-shell.nix { };

        formatter = pkgs.nixpkgs-fmt;
      });
}
