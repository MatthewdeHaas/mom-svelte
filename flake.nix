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
        # Image inputs that CI already built and tested. Nix never compiles
        # them. Pass a directory via the env var with `nix build --impure`.
        prebuiltFrom = envVar:
          let v = builtins.getEnv envVar; in
          if v == "" then throw "${envVar} must name a directory (use nix build --impure)"
          else /. + v;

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
            # Layered OCI image wrapping the tested binary ($PREBUILT_API/api).
            # Packaging only: no cargo invocation. Built and loaded by
            # release.yaml (`docker load < result`).
            apiPrebuilt = pkgs.runCommand "api-prebuilt" { } ''
              mkdir -p $out/bin
              cp ${prebuiltFrom "PREBUILT_API"}/api $out/bin/api
              chmod 755 $out/bin/api
            '';
            api-image = pkgs.dockerTools.buildLayeredImage {
              name = "mom-rust-api";
              tag = "nix";
              contents = [ apiPrebuilt pkgs.cacert ];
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
        # pinned). Build-time SSR placeholders only;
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
          hash = "sha256-hDTLLkWFpIxXoZWBuexA8tx5BF0kVvwHmdJrdUu1VM8=";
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
        # $PREBUILT_WEB is the output of `nix build .#web` from CI (build/,
        # package.json, node_modules). Copied in, not rebuilt.
        webApp = pkgs.runCommand "mom-svelte-app" { } ''
          mkdir -p $out/app
          cp -r ${prebuiltFrom "PREBUILT_WEB"}/. $out/app/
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

        # ---- Local Postgres 18 (replaces the docker compose db) ------------
        # State lives outside the Nix store, in ${PG_ROOT:-$PWD/.nix-pg}:
        #   data/  cluster   sock/  unix socket dir   postgres.log
        # Listens on 127.0.0.1 only. Auth is trust: this is local dev only.
        pgPkg = pkgs.postgresql_18 or pkgs.postgresql;
        pgCtl = pkgs.writeShellApplication {
          name = "pg-dev";
          runtimeInputs = [ pgPkg ];
          text = ''
            PG_ROOT="''${PG_ROOT:-$PWD/.nix-pg}"
            data_dir="$PG_ROOT/data"
            sock_dir="$PG_ROOT/sock"
            log_file="$PG_ROOT/postgres.log"
            pg_port="''${POSTGRES_PORT:-5432}"
            db_user="''${POSTGRES_USER:-postgres}"
            db_name="''${POSTGRES_DB:-meals_dev}"

            usage() {
              cat <<EOF
            usage: pg-dev <command>
              start    initialise (first run) and start Postgres on 127.0.0.1:$pg_port
              stop     stop Postgres (fast shutdown)
              status   show whether it is running
              psql ... run psql against $db_name (extra args are passed through)
              reset    stop and DELETE the cluster in $PG_ROOT (asks first)
            state: $PG_ROOT
            EOF
            }

            running() {
              [ -f "$data_dir/postmaster.pid" ] && pg_ctl -D "$data_dir" status >/dev/null 2>&1
            }

            cmd_start() {
              mkdir -p "$data_dir" "$sock_dir"
              if running; then
                echo "pg-dev: already running on 127.0.0.1:$pg_port"
              else
                if [ ! -f "$data_dir/PG_VERSION" ]; then
                  echo "pg-dev: initialising cluster in $data_dir (user $db_user)"
                  initdb -D "$data_dir" -U "$db_user" --auth=trust --encoding=UTF8 --locale=C.UTF-8 >/dev/null
                fi
                pg_ctl -D "$data_dir" -l "$log_file" -w -t 60 \
                  -o "-k $sock_dir -p $pg_port -c listen_addresses=127.0.0.1" start >/dev/null
              fi
              for _ in $(seq 1 30); do
                pg_isready -q -h 127.0.0.1 -p "$pg_port" -U "$db_user" && break
                sleep 1
              done
              pg_isready -h 127.0.0.1 -p "$pg_port" -U "$db_user" >/dev/null || { echo "pg-dev: not ready, see $log_file" >&2; exit 1; }
              exists=$(psql -h "$sock_dir" -p "$pg_port" -U "$db_user" -d postgres -tAc "SELECT 1 FROM pg_database WHERE datname = '$db_name'")
              if [ "$exists" != 1 ]; then
                createdb -h "$sock_dir" -p "$pg_port" -U "$db_user" "$db_name"
                echo "pg-dev: created database $db_name"
              fi
              echo "pg-dev: ready at postgresql://$db_user@127.0.0.1:$pg_port/$db_name"
            }

            cmd_stop() {
              if running; then
                pg_ctl -D "$data_dir" -m fast -w stop >/dev/null
                echo "pg-dev: stopped"
              else
                echo "pg-dev: not running"
              fi
            }

            cmd_status() {
              if running; then
                pg_ctl -D "$data_dir" status | head -1
                pg_isready -h 127.0.0.1 -p "$pg_port" -U "$db_user"
              else
                echo "pg-dev: not running (state: $PG_ROOT)"
                exit 3
              fi
            }

            cmd_psql() {
              exec psql -h "$sock_dir" -p "$pg_port" -U "$db_user" -d "$db_name" "$@"
            }

            cmd_reset() {
              printf 'This deletes the local Postgres cluster in %s. Type yes to continue: ' "$PG_ROOT"
              read -r reply
              [ "$reply" = yes ] || { echo "aborted"; exit 1; }
              cmd_stop
              rm -rf "$data_dir" "$sock_dir" "$log_file"
              echo "pg-dev: cluster removed"
              cmd_start
            }

            case "''${1:-}" in
              start)  cmd_start ;;
              stop)   cmd_stop ;;
              status) cmd_status ;;
              psql)   shift; cmd_psql "$@" ;;
              reset)  cmd_reset ;;
              -h|--help|help|"") usage ;;
              *) usage; exit 2 ;;
            esac
          '';
        };
      in
      {
        packages = {
          inherit api web pgCtl;
          default = api;
        } // staticPackages // lib.optionalAttrs isX86Linux { web-image = webImage; };

        apps.api = flake-utils.lib.mkApp {
          drv = api;
        };

        apps.pg = flake-utils.lib.mkApp {
          drv = pgCtl;
        };

        devShells.default = pkgs.mkShell {
          packages = [ rustToolchain pgCtl pgPkg ] ++ (with pkgs; [
            nodejs_26
            pnpm_10
            pkg-config
            openssl
            sqlx-cli
            cargo-nextest
            jq
            curl
            railway
          ]);

        };

        # `nix flake check` builds every derivation listed here, not just evaluates it.
        checks = {
          api-builds = api;
        } // lib.optionalAttrs isX86Linux {
          api-static-builds = staticPackages.api-static;
        };
      });
}
