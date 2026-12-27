{
  description = "factorio-harness: dev shell with the Rust toolchain from rust-toolchain.toml";

  # Inputs: where things come from. Exact commits are pinned in flake.lock;
  # `nix flake update` moves them forward.
  inputs = {
    # Same branch as nix-config.
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

    # Every Rust release, and a function that builds a toolchain from rust-toolchain.toml.
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      # Use our nixpkgs instead of rust-overlay's own copy, so there's one version.
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  # Outputs: what this flake provides. Here, only a dev shell.
  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      # The Mac, and Linux x86 machines (Arca, CI).
      systems = [
        "aarch64-darwin"
        "x86_64-linux"
      ];

      # Build the same attribute set once per system:
      # forAllSystems f = { aarch64-darwin = f "aarch64-darwin"; x86_64-linux = ...; }
      forAllSystems = f: nixpkgs.lib.genAttrs systems f;
    in
    {
      # Enter with `nix develop`, or automatically on `cd` with direnv (.envrc).
      devShells = forAllSystems (
        system:
        let
          # nixpkgs for this system, with rust-overlay's packages added.
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
          };

          # rustc, cargo, clippy, rustfmt, rust-analyzer and rust-src,
          # exactly as rust-toolchain.toml lists them.
          rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        in
        {
          default = pkgs.mkShell {
            packages = [
              rust
              # On macOS, /usr/bin/git is a stub that looks for git under DEVELOPER_DIR.
              # This shell points DEVELOPER_DIR at Nix's Apple SDK, which has no git,
              # so the stub fails. Nix's own git comes first on PATH instead.
              pkgs.git
            ];
          };
        }
      );
    };
}
