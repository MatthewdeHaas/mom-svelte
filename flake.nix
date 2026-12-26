{
  description = "Meals on the Move - SvelteKit + Rust dev shell + reproducible API build";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    flake-utils.url = "github:numtide/flake-utils";
    crane.url = "github:ipetkov/crane";
  };

  outputs = { nixpkgs, rust-overlay, flake-utils, crane, ... }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs { inherit system overlays; };
        lib = pkgs.lib;
        isX86Linux = system == "x86_64-linux";

        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          extensions = [ "rust-src" "clippy" "rustfmt" "rust-analyzer" ];
        };
        craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;

        # Filter out local build/ VCS noise before staging into buildRoot
        # so untracked target/ directories don't pollute store paths.
        cleanTree = path:
          lib.cleanSourceWith {
            src = path;
            filter = p: type:
              let base = baseNameOf p; in
              !(type == "directory" && (base == "target" || base == ".git"))
              && (lib.cleanSourceFilter p type);
          };

        rustWorkspaceSrc = cleanTree ./admin-operations-rust;
        staticSrc = cleanTree ./static;

        # Stage admin-operations-rust alongside static/ so 4-level-up
        # include_str! paths and sqlx::migrate! resolve inside the sandbox.
        buildRoot = pkgs.runCommand "api-build-root" { } ''
          mkdir -p $out/admin-operations-rust $out/static
          cp -r ${rustWorkspaceSrc}/. $out/admin-operations-rust/
          cp -r ${staticSrc}/. $out/static/
          chmod -R u+w $out
        '';

        src = lib.cleanSourceWith {
          src = buildRoot;
          filter = path: type:
            (builtins.match ".*\\.sql$" path != null)
            || (builtins.match ".*/\\.sqlx/.*" path != null)
            || (builtins.match ".*/\\.cargo/.*" path != null)
            || (builtins.match ".*/static(/.*)?$" path != null)
            || (craneLib.filterCargoSources path type);
        };

        commonArgs = {
          inherit src;
          sourceRoot = "source/admin-operations-rust";
          # Workspace manifest + lock live under admin-operations-rust/, not
          # at the root of `src`. Without these, crane looks at the top of
          # `src` and fails with "unable to find Cargo.lock".
          cargoToml = "${buildRoot}/admin-operations-rust/Cargo.toml";
          cargoLock = "${buildRoot}/admin-operations-rust/Cargo.lock";
          pname = "mom-rust-workspace";
          version = "0.1.0";
          strictDeps = true;
          SQLX_OFFLINE = "true";
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [ pkgs.openssl ];
        };

        mkApi = { craneDrv, args, namePrefix, installPhaseCommand ? null }:
          let
            deps = craneDrv.buildDepsOnly (args // {
              pname = "${namePrefix}-deps";
              cargoExtraArgs = "--workspace --locked";
            });
          in
          craneDrv.buildPackage (args // {
            cargoArtifacts = deps;
            pname = namePrefix;
            cargoExtraArgs = "-p api --locked";
            doCheck = false;
          } // lib.optionalAttrs (installPhaseCommand != null) {
            inherit installPhaseCommand;
          });

        api = mkApi {
          craneDrv = craneLib;
          args = commonArgs;
          namePrefix = "api";
        };

        # Static musl artifact is x86_64-linux specific (avoids Nix dynamic
        # loader ENOENT on stock ubuntu-latest runners).
        staticPackages = lib.optionalAttrs isX86Linux (
          let
            rustToolchainStatic = pkgs.rust-bin.stable.latest.default.override {
              extensions = [ "rust-src" ];
              targets = [ "x86_64-unknown-linux-musl" ];
            };
            craneLibStatic = (crane.mkLib pkgs).overrideToolchain rustToolchainStatic;

            api-static = mkApi {
              craneDrv = craneLibStatic;
              namePrefix = "api-static";
              args = commonArgs // {
                CARGO_BUILD_TARGET = "x86_64-unknown-linux-musl";
                CARGO_BUILD_RUSTFLAGS = "-C target-feature=+crt-static";
              };
              installPhaseCommand = ''
                mkdir -p $out/bin
                cp target/x86_64-unknown-linux-musl/release/api $out/bin/api
              '';
            };
            # Layered OCI image wrapping the already-built static binary.
            # Packaging only: no cargo invocation happens here. Built and
            # loaded by release.yaml (`docker load < result`).
            api-image = pkgs.dockerTools.buildLayeredImage {
              name = "mom-rust-api";
              tag = "nix";
              contents = [ api-static pkgs.cacert ];
              config = {
                Entrypoint = [ "/bin/api" ];
                ExposedPorts = { "8080/tcp" = { }; };
                Env = [ "PORT=8080" "RUST_LOG=info,sqlx::query=warn" ];
                User = "1000:1000";
              };
            };
          in
          { inherit api-static api-image; }
        );
      in
      {
        packages = {
          inherit api;
          default = api;
        } // staticPackages;

        apps.api = flake-utils.lib.mkApp {
          drv = api;
        };

        devShells.default = pkgs.mkShell {
          packages = [ rustToolchain ] ++ (with pkgs; [
            nodejs_26
            pkg-config
            openssl
            sqlx-cli
            railway
            cargo-nextest
          ]);

          shellHook = ''
            echo "Meals on the Move dev shell"
            echo "Rust $(rustc --version | cut -d' ' -f2) 🦀"
            echo "Node $(node --version) 🟢"
            echo "sqlx-cli  $(sqlx --version 2>/dev/null | cut -d' ' -f2 || echo missing) 🗄️"
            echo "railway   $(railway --version 2>/dev/null | awk '{print $NF}' || echo missing) 🚂"
          '';
        };

        # `nix flake check` builds every derivation listed here, not just evaluates it.
        checks = {
          api-builds = api;
        } // lib.optionalAttrs isX86Linux {
          api-static-builds = staticPackages.api-static;
        };
      });
}
