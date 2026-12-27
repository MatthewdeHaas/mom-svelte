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
        # ---- SvelteKit web app --------------------------------------------
        # Offline pnpm install from the lockfile (fixed-output fetch, hash
        # pinned). Build-time SSR placeholders only, same as Dockerfile.prod;
        # real values come from the runtime environment.
        webSrc = lib.cleanSourceWith {
          src = ./.;
          filter = p: type:
            let base = baseNameOf p; in
            !(builtins.elem base [ "node_modules" "build" "result" ".svelte-kit" "target" ".git" ".direnv" "playwright-report" "test-results" "admin-operations-rust" ])
            && lib.cleanSourceFilter p type;
        };

        webDeps = pkgs.fetchPnpmDeps {
          pname = "mom-svelte";
          version = "0.0.1";
          src = webSrc;
          pnpm = pkgs.pnpm_10;
          fetcherVersion = 5;
          hash = "sha256-9HPhOtcW0LoxaqvgEI47IIGLnJviMKU22S/jKaLeZeE=";
        };

        web = pkgs.stdenv.mkDerivation {
          pname = "mom-svelte";
          version = "0.0.1";
          src = webSrc;
          pnpmDeps = webDeps;
          nativeBuildInputs = [ pkgs.nodejs_26 pkgs.pnpm_10 pkgs.pnpmConfigHook ];
          BETTER_AUTH_SECRET = "build-time-placeholder";
          BETTER_AUTH_URL = "http://localhost:3000";
          buildPhase = ''
            runHook preBuild
            pnpm run build
            runHook postBuild
          '';
          installPhase = ''
            runHook preInstall
            pnpm prune --prod --ignore-scripts
            mkdir -p $out
            cp -r build package.json node_modules $out/
            runHook postInstall
          '';
        };

        # Layered OCI image. Node 26 + cacert + the built app under /app.
        # No pnpm, Corepack, or scripts/ in the runtime. Seeding is a one-off.
        webApp = pkgs.runCommand "mom-svelte-app" { } ''
          mkdir -p $out/app
          cp -r ${web}/. $out/app/
        '';
        webImage = pkgs.dockerTools.buildLayeredImage {
          name = "mom-svelte";
          tag = "nix";
          contents = [ pkgs.nodejs_26 pkgs.cacert webApp ];
          config = {
            WorkingDir = "/app";
            Cmd = [ "/bin/node" "build" ];
            ExposedPorts = { "3000/tcp" = { }; };
            Env = [ "NODE_ENV=production" "PORT=3000" ];
            User = "1000:1000";
          };
        };
      in
      {
        packages = {
          inherit api web;
          default = api;
        } // staticPackages // lib.optionalAttrs isX86Linux { web-image = webImage; };

        apps.api = flake-utils.lib.mkApp {
          drv = api;
        };

        devShells.default = pkgs.mkShell {
          packages = [ rustToolchain ] ++ (with pkgs; [
            nodejs_26
            pnpm_10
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
