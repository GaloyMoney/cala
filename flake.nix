{
  description = "Cala";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs = {
        nixpkgs.follows = "nixpkgs";
      };
    };
    advisory-db = {
      url = "github:rustsec/advisory-db";
      flake = false;
    };
    crane.url = "github:ipetkov/crane";
    process-compose-flake.url = "github:Platonic-Systems/process-compose-flake";
    # The Creusot verifier, release v0.16.0. Used by `devShells.creusot` and
    # `packages.cala-units-creusot`; see cala-units/VERIFICATION.md and
    # cala-core/VERIFICATION.md. The version must match `creusot-std`
    # in cala-units/Cargo.toml and cala-core/Cargo.toml.
    creusot.url = "github:creusot-rs/creusot/bd2a1c60706e73bbf0ab720f2399467d5d22ec8c";
  };
  outputs = {
    self,
    nixpkgs,
    flake-utils,
    rust-overlay,
    advisory-db,
    crane,
    process-compose-flake,
    creusot,
  }:
    flake-utils.lib.eachDefaultSystem
    (system: let
      overlays = [
        (import rust-overlay)
        # nixpkgs' sqlx-cli 0.9.0 and samply 0.13.1 fail to link
        # (`cannot find -lsqlite3`): sqlite is missing from their buildInputs.
        # Drop this once nixpkgs fixes the packages.
        (final: prev: {
          sqlx-cli = prev.sqlx-cli.overrideAttrs (old: {
            buildInputs = (old.buildInputs or []) ++ [prev.sqlite];
          });
          samply = prev.samply.overrideAttrs (old: {
            buildInputs = (old.buildInputs or []) ++ [prev.sqlite];
          });
        })
      ];
      pkgs = import nixpkgs {
        inherit system overlays;
      };
      rustVersion = pkgs.pkgsBuildHost.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      rustToolchain = rustVersion.override {
        extensions = ["rust-analyzer" "rust-src" "clippy"];
      };
      craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;

      # Offline sqlx cache used for every crate in the build, including
      # registry crates such as `job`. A registry crate's own shipped cache
      # goes stale whenever es-entity changes the SQL it generates, while
      # `cargo sqlx prepare` in cala-ledger records those queries too.
      sqlxOfflineDir = "${./cala-ledger/.sqlx}";

      rustSource = pkgs.lib.cleanSourceWith {
        src = craneLib.path ./.;
        filter = path: type:
          craneLib.filterCargoSources path type
          || pkgs.lib.hasInfix "/.sqlx/" path
          || pkgs.lib.hasSuffix ".lalrpop" path
          || pkgs.lib.hasSuffix ".sql" path
          || (builtins.match ".*deny\.toml$" path != null);
      };
      # The root Cargo.toml is a workspace with no package, so crane has no
      # name or version to read and warns on every evaluation. Name the
      # derivations here; the version is fixed so that a release bump does
      # not rebuild the dependencies.
      craneName = {
        pname = "cala";
        version = "0.0.0";
      };
      commonArgs =
        craneName
        // {
          src = rustSource;
          SQLX_OFFLINE = "true";
          SQLX_OFFLINE_DIR = sqlxOfflineDir;
        };
      creusotPkg = creusot.packages.${system}.free;
      # For `packages.cala-units-creusot`: the Rust sources plus the prover
      # configuration and the committed proof certificates.
      creusotSource = pkgs.lib.cleanSourceWith {
        src = craneLib.path ./.;
        filter = path: type:
          (builtins.match ".*/why3find\.json$" path != null)
          || (builtins.match ".*/why3find\.proofs(/.*)?$" path != null)
          || (rustSource.filter path type);
      };
      creusotVendor = craneLib.vendorCargoDeps {src = rustSource;};
      cargoArtifacts = craneLib.buildDepsOnly commonArgs;

      nativeBuildInputs = with pkgs; [
        ytt
        gnuplot
        rustToolchain
        alejandra
        sqlx-cli
        cargo-nextest
        cargo-fuzz
        cargo-audit
        cargo-watch
        cargo-deny
        samply
        bacon
        postgresql_18
        process-compose
        bc
        jq
        python3
      ];

      pgPort = 5432;
      pgUser = "user";
      pgPassword = "password";
      pgDatabase = "pg";

      # ── Per-worktree dev env ───────────────────────────────────────────
      # Derives a base port from a CRC32 of the checkout path so multiple
      # cala checkouts can run their dev Postgres in parallel.
      devEnv = pkgs.writeShellApplication {
        name = "cala-dev-env";
        runtimeInputs = [pkgs.coreutils];
        text = ''
          cwd_hash=$(printf '%s' "$PWD" | cksum | cut -d' ' -f1)
          base_port=$((20000 + (cwd_hash % 120) * 100))

          PGPORT="''${PGPORT:-$base_port}"
          PC_PORT_NUM="''${PC_PORT_NUM:-$((base_port + 1))}"
          DATABASE_URL="postgres://${pgUser}:${pgPassword}@127.0.0.1:$PGPORT/${pgDatabase}?sslmode=disable"

          emit() { printf 'export %s=%q\n' "$1" "$2"; }
          emit PGPORT "$PGPORT"
          emit PC_PORT_NUM "$PC_PORT_NUM"
          emit PGHOST 127.0.0.1
          emit PGUSER ${pgUser}
          emit PGPASSWORD ${pgPassword}
          emit PGDATABASE ${pgDatabase}
          emit DATABASE_URL "$DATABASE_URL"
          emit PG_CON "$DATABASE_URL"
        '';
      };

      # ── Postgres start helper ──────────────────────────────────────────
      pg-start = pkgs.writeShellApplication {
        name = "pg-start";
        runtimeInputs =
          [pkgs.postgresql_18 pkgs.coreutils]
          ++ pkgs.lib.optionals pkgs.stdenv.isLinux [pkgs.util-linux];
        text = ''
          NAME="$1" PORT="$2" PGUSER="$3" DB="$4"
          PGDATA="$PWD/.nix-deps/$NAME"

          # PostgreSQL refuses to run as root. When running as root (e.g. CI),
          # drop privileges to _pgdev (UID 70) via setpriv.
          PG_UID=70
          PG_GID=70
          IS_ROOT=false
          if [ "$(id -u)" = "0" ]; then
            IS_ROOT=true
          fi

          run_pg() {
            if [ "$IS_ROOT" = "true" ]; then
              setpriv --reuid=$PG_UID --regid=$PG_GID --clear-groups -- "$@"
            else
              "$@"
            fi
          }

          mkdir -p "$PWD/.nix-deps"

          if [ ! -f "$PGDATA/PG_VERSION" ]; then
            echo "[$NAME] Initializing data directory at $PGDATA..."
            mkdir -p "$PGDATA"
            if [ "$IS_ROOT" = "true" ]; then chown -R $PG_UID:$PG_GID "$PGDATA"; fi
            run_pg initdb -D "$PGDATA" --username="$PGUSER" --auth=trust --no-locale -E UTF8
            {
              echo "port = $PORT"
              echo "unix_socket_directories = '/tmp'"
              echo "listen_addresses = '127.0.0.1'"
            } >> "$PGDATA/postgresql.conf"
          else
            if [ "$IS_ROOT" = "true" ]; then chown -R $PG_UID:$PG_GID "$PGDATA"; fi
          fi

          if [ -f "$PGDATA/postmaster.pid" ]; then
            run_pg pg_ctl -D "$PGDATA" stop -m immediate 2>/dev/null || rm -f "$PGDATA/postmaster.pid"
          fi

          run_pg postgres -D "$PGDATA" -p "$PORT" -k /tmp &
          PG_PID=$!
          trap 'kill $PG_PID 2>/dev/null; wait $PG_PID 2>/dev/null' EXIT

          while ! pg_isready -p "$PORT" -U "$PGUSER" -h 127.0.0.1 -q 2>/dev/null; do
            kill -0 "$PG_PID" 2>/dev/null || {
              echo "[$NAME] ERROR: postgres exited during startup (port $PORT)" >&2
              exit 1
            }
            sleep 0.1
          done

          if [ "$DB" != "$PGUSER" ]; then
            createdb -p "$PORT" -U "$PGUSER" -h 127.0.0.1 "$DB" 2>/dev/null || {
              if psql -p "$PORT" -U "$PGUSER" -h 127.0.0.1 -lqt | cut -d \| -f 1 | grep -qw "$DB"; then
                echo "[$NAME] Database '$DB' already exists"
              else
                echo "[$NAME] ERROR: Failed to create database '$DB'" >&2
                exit 1
              fi
            }
          fi

          echo "[$NAME] Ready on port $PORT (database: $DB)"
          wait $PG_PID
        '';
      };

      setupDbDev = pkgs.writeShellApplication {
        name = "setup-db-dev";
        runtimeInputs = [pkgs.sqlx-cli pkgs.coreutils];
        text = ''
          eval "$(${devEnv}/bin/cala-dev-env)"
          cd cala-ledger
          exec sqlx migrate run
        '';
      };

      # ── process-compose: core-pg ───────────────────────────────────────
      pcLib = import process-compose-flake.lib {inherit pkgs;};

      mkPg = {
        name,
        port,
        user,
        db,
      }: {
        command = "${
          pkgs.writeShellApplication {
            name = "start-${name}";
            runtimeInputs = [pg-start];
            text = ''
              exec pg-start ${name} "''${PGPORT:-${toString port}}" ${user} ${db}
            '';
          }
        }/bin/start-${name}";
        readiness_probe = {
          exec.command = "${
            pkgs.writeShellApplication {
              name = "ready-${name}";
              runtimeInputs = [pkgs.postgresql_18];
              text = ''
                exec psql -p "''${PGPORT:-${toString port}}" -U ${user} -h 127.0.0.1 -d ${db} -c 'SELECT 1' -t -q
              '';
            }
          }/bin/ready-${name}";
          initial_delay_seconds = 1;
          period_seconds = 1;
          failure_threshold = 60;
        };
        shutdown = {
          signal = 2;
          timeout_seconds = 10;
        };
      };

      # Only long-running services live in process-compose. Migrations are run
      # synchronously by callers (Makefile start-deps / nextest-runner) after
      # core-pg is healthy, so tests never start mid-migration.
      baseProcesses = {
        core-pg = mkPg {
          name = "core-pg";
          port = pgPort;
          user = pgUser;
          db = pgDatabase;
        };
      };

      nix-deps-base = pcLib.makeProcessCompose {
        name = "nix-deps-base";
        modules = [
          {
            settings = {
              log_level = "info";
              log_location = ".nix-deps/process-compose.log";
              processes = baseProcesses;
            };
          }
        ];
      };

      # Bring up process-compose Postgres, wait for readiness, run migrations.
      # Inlined into each runner (not a separate script) so the XDG_CONFIG_HOME
      # export and the `down` in the cleanup trap share one shell.
      depsUp = ''
        mkdir -p .nix-deps

        # process-compose reads/writes config under XDG_CONFIG_HOME; the
        # stripped CI image has no /root/.config. Point it at a writable dir.
        export XDG_CONFIG_HOME="''${XDG_CONFIG_HOME:-$PWD/.nix-deps/config}"
        mkdir -p "$XDG_CONFIG_HOME"

        # Create _pgdev user (UID 70) for pg-start's setpriv drop when running as root.
        if [ "$(id -u)" = "0" ]; then
          if ! getent passwd 70 >/dev/null 2>&1; then
            echo "_pgdev:x:70:70::/tmp:/bin/false" >> /etc/passwd
            echo "_pgdev:x:70:" >> /etc/group
          fi
        fi

        echo "Starting PostgreSQL via process-compose..."
        ${nix-deps-base}/bin/nix-deps-base up -D

        # Bounded readiness wait. `is-ready --wait` has no timeout and hangs on failure
        for i in $(seq 1 60); do
          if ${nix-deps-base}/bin/nix-deps-base project is-ready 2>/dev/null; then
            echo "Services ready after ''${i}x5s"
            break
          fi
          if [ "$i" = "60" ]; then
            echo "ERROR: services not ready after 5 minutes" >&2
            ${nix-deps-base}/bin/nix-deps-base process list || true
            exit 1
          fi
          sleep 5
        done

        echo "Running database migrations..."
        ${setupDbDev}/bin/setup-db-dev
      '';

      perf-runner = pkgs.writeShellScriptBin "perf-runner" ''
        set -e

        export SQLX_OFFLINE=true
        export SQLX_OFFLINE_DIR="${sqlxOfflineDir}"
        export PATH="${pkgs.lib.makeBinPath [
          pkgs.sqlx-cli
          pkgs.coreutils
          pkgs.gnumake
          pkgs.gnuplot
          pkgs.jq
          pkgs.bc
          pkgs.gnused
          pkgs.gnugrep
          pkgs.findutils
          pkgs.postgresql_18
          rustToolchain
          pkgs.stdenv.cc
        ]}:$PATH"

        eval "$(${devEnv}/bin/cala-dev-env)"

        if [ $# -eq 0 ]; then
          echo "Usage: perf-runner <output-file>"
          exit 1
        fi
        OUTPUT_FILE="$1"

        cleanup() {
          echo "Stopping deps..."
          ${nix-deps-base}/bin/nix-deps-base down 2>/dev/null || true
        }
        trap cleanup EXIT

        ${depsUp}

        echo "Running perf DB setup..."
        ${pkgs.postgresql_18}/bin/psql "$DATABASE_URL" -f ./cala-perf/pg-tools/setup.sql

        echo "Running benchmarks..."
        cargo bench -p cala-perf

        echo "Running load tests..."
        cargo run -p cala-perf 2>&1 | tee load-output.txt
        load_output=$(cat load-output.txt)

        {
        echo "## Cala Performance Benchmark Results (non-representative)"
        echo "### Criterion Benchmark Results (single-threaded)"
        echo ""
        echo "| Benchmark | Time per Run | Throughput | % vs Baseline |"
        echo "|-----------|--------------|------------|---------------|"

        baseline_time=""
        for json_file in target/criterion/*/new/estimates.json; do
            if [[ -f "$json_file" ]]; then
                bench_name=$(basename "$(dirname "$(dirname "$json_file")")")
                time_ns=$(${pkgs.jq}/bin/jq -r '.mean.point_estimate' "$json_file")
                if [[ -n "$time_ns" && "$time_ns" != "null" ]]; then
                    time_ms=$(echo "scale=3; $time_ns / 1000000" | ${pkgs.bc}/bin/bc -l)
                    time_display="''${time_ms}ms"
                    tx_per_sec=$(echo "scale=0; 1000000000 / $time_ns" | ${pkgs.bc}/bin/bc -l)
                    if [[ -z "$baseline_time" ]]; then
                        baseline_time=$time_ns
                        perc_diff="0 (baseline)"
                    else
                        perc_diff=$(echo "scale=2; ($time_ns - $baseline_time) / $baseline_time * 100" | ${pkgs.bc}/bin/bc -l | xargs printf "%.1f")
                        if (( $(echo "$perc_diff >= 0" | ${pkgs.bc}/bin/bc -l) )); then
                            perc_diff="-''${perc_diff}%"
                        else
                            perc_diff="+''${perc_diff#-}%"
                        fi
                    fi
                    echo "| ''${bench_name#* } | $time_display | ''${tx_per_sec} tx/s | $perc_diff |"
                fi
            fi
        done

        echo ""
        echo "### Load Testing Results (parallel-execution)"
        echo ""
        echo "$load_output" | ${pkgs.gnused}/bin/sed -n '/PERFORMANCE SUMMARY TABLE/,/All performance tests completed!/p' | ${pkgs.gnused}/bin/sed '$d' | ${pkgs.gnused}/bin/sed '1,2d'
        echo "---"
        echo ""
        echo "**Note**: Performance results may vary based on system resources and database state."
        } > "$OUTPUT_FILE"

        echo "Performance report generated: $OUTPUT_FILE"
      '';

      # Fuzz runner (cargo-fuzz / libFuzzer). Wraps the shared
      # ci/vendor/tasks/fuzz.sh (from galoy-concourse-shared) with the Rust
      # toolchain + cargo-fuzz on PATH so the same script runs locally
      # (`nix run .#fuzz` / `make fuzz`) and in the Concourse `fuzz` job.
      # Pure targets — no Postgres. FUZZ_SECONDS etc. are passed through the
      # environment. cala-ledger targets need SQLX_OFFLINE=true.
      fuzz-runner = pkgs.writeShellScriptBin "fuzz" ''
        set -e
        export SQLX_OFFLINE=true
        export SQLX_OFFLINE_DIR="${sqlxOfflineDir}"
        export PATH="${pkgs.lib.makeBinPath [
          rustToolchain
          pkgs.cargo-fuzz
          pkgs.gnutar
          pkgs.coreutils
          pkgs.git
          pkgs.stdenv.cc
        ]}:$PATH"
        exec bash ${./ci/vendor/tasks/fuzz.sh} "$@"
      '';

      nextest-runner = pkgs.writeShellScriptBin "nextest-runner" ''
        set -e

        export SQLX_OFFLINE=true
        export SQLX_OFFLINE_DIR="${sqlxOfflineDir}"
        export PATH="${pkgs.lib.makeBinPath [
          pkgs.sqlx-cli
          pkgs.cargo-nextest
          pkgs.coreutils
          pkgs.gnumake
          rustToolchain
          pkgs.stdenv.cc
        ]}:$PATH"

        eval "$(${devEnv}/bin/cala-dev-env)"

        cleanup() {
          echo "Stopping deps..."
          ${nix-deps-base}/bin/nix-deps-base down 2>/dev/null || true
        }
        trap cleanup EXIT

        ${depsUp}

        echo "Running nextest..."
        cargo nextest run --verbose --locked --workspace

        echo "Running doc tests..."
        cargo test --doc --workspace

        echo "Building docs..."
        cargo doc --no-deps --workspace

        echo "Tests completed successfully!"
      '';
    in
      with pkgs; {
        packages = {
          nextest = nextest-runner;
          perf = perf-runner;
          fuzz = fuzz-runner;
          setup-db-dev = setupDbDev;
          dev-env = devEnv;
          inherit nix-deps-base;

          # Replays the committed Creusot proofs of cala-units and
          # cala-core (their VERIFICATION.md files): fails if a
          # contract no longer holds
          # or a certificate is missing. Dependencies come from the vendored
          # lockfile, so this needs no network. It is a package, not a check:
          # building the Creusot toolchain is slow, so the `creusot.yml`
          # workflow builds it only when one of the two crates changes.
          cala-units-creusot = stdenv.mkDerivation {
            name = "cala-units-creusot";
            src = creusotSource;
            nativeBuildInputs = [creusotPkg];
            dontConfigure = true;
            buildPhase = ''
              # Everything the tools write stays under the build directory.
              export HOME="$TMPDIR/home"
              export CARGO_HOME="$TMPDIR/cargo-home"
              mkdir -p "$HOME" "$CARGO_HOME"
              cp ${creusotVendor}/config.toml "$CARGO_HOME/config.toml"
              export CARGO_NET_OFFLINE=true
              # `--time 60s` gives every recorded prover step at least 15 s
              # (the Makefile says why, at `CREUSOT_REPLAY_ARGS`).
              cargo creusot --replay --why3find-arg=--time --why3find-arg=60s
            '';
            installPhase = ''
              mkdir -p $out
            '';
          };
        };

        apps.setup-db-dev = flake-utils.lib.mkApp {
          drv = setupDbDev;
          name = "setup-db-dev";
        };

        apps.dev-env = flake-utils.lib.mkApp {
          drv = devEnv;
          name = "cala-dev-env";
        };

        apps.fuzz = flake-utils.lib.mkApp {
          drv = fuzz-runner;
          name = "fuzz";
        };

        checks = {
          workspace-fmt = craneLib.cargoFmt commonArgs;
          workspace-clippy = craneLib.cargoClippy (commonArgs
            // {
              inherit cargoArtifacts;
              cargoClippyExtraArgs = "--all-features -- --deny warnings";
            });
          workspace-audit = craneLib.cargoAudit {
            inherit advisory-db;
            src = rustSource;
          };
          workspace-deny = craneLib.cargoDeny (craneName
            // {
              src = rustSource;
            });
          check-fmt = stdenv.mkDerivation {
            name = "check-fmt";
            src = ./.;
            nativeBuildInputs = [alejandra];
            dontBuild = true;
            doCheck = true;
            checkPhase = ''
              alejandra -qc .
            '';
            installPhase = ''
              mkdir -p $out
            '';
          };
        };

        devShells.default = mkShell {
          inherit nativeBuildInputs;
          shellHook = ''
            eval "$(${devEnv}/bin/cala-dev-env)"
          '';
        };

        # `nix develop .#creusot -c cargo creusot` proves the cala-units and
        # cala-core contracts (their VERIFICATION.md files). The `free` package bundles
        # cargo-creusot, its pinned nightly toolchain, Why3, why3find and the
        # SMT solvers; the default package needs the unfree Alt-Ergo 2.6.
        # cargo-creusot writes a why3.conf under $HOME, so HOME points into
        # .nix-deps/ to keep everything inside the checkout.
        devShells.creusot = mkShell {
          packages = [creusotPkg coreutils gnumake git];
          shellHook = ''
            CREUSOT_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
            export HOME="$CREUSOT_ROOT/.nix-deps/creusot-home"
            mkdir -p "$HOME"
          '';
        };

        formatter = alejandra;
      });
}
