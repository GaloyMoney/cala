NIX_DEPS_DIR := .nix-deps

# Seconds each fuzz target runs in `make fuzz`.
FUZZ_TIME := 60

# Offline sqlx cache for every crate, including registry crates such as `job`
# whose own shipped cache goes stale when es-entity changes generated SQL.
# Only the SQLX_OFFLINE=true recipes below read it; `sqlx prepare` writes its own.
SQLX_OFFLINE_DIR := $(CURDIR)/cala-ledger/.sqlx

.PHONY: next-watch start-deps clean-deps setup-db reset-deps reset-deps-perf rust-example check-code build sqlx-prepare event-schemas check-event-schemas fuzz creusot-prove creusot-replay

next-watch:
	cargo watch -s 'cargo nextest run'

start-deps:
	@mkdir -p $(NIX_DEPS_DIR)
	@set -e; \
	  eval "$$(nix run .#dev-env)"; \
	  nix run .#nix-deps-base -- up -D; \
	  for i in $$(seq 1 60); do \
	    if nix run .#nix-deps-base -- project is-ready 2>/dev/null; then break; fi; \
	    if [ "$$i" = "60" ]; then \
	      echo "ERROR: deps not ready after 5 minutes" >&2; \
	      nix run .#nix-deps-base -- process list || true; \
	      exit 1; \
	    fi; \
	    sleep 5; \
	  done; \
	  nix run .#setup-db-dev

clean-deps:
	-@eval "$$(nix run .#dev-env)"; nix run .#nix-deps-base -- down
	chmod -R u+w $(NIX_DEPS_DIR) 2>/dev/null || true
	rm -rf $(NIX_DEPS_DIR)

setup-db:
	nix run .#setup-db-dev

reset-deps: clean-deps start-deps

reset-deps-perf: clean-deps start-deps
	@eval "$$(nix run .#dev-env)"; psql "$$DATABASE_URL" -f ./cala-perf/pg-tools/setup.sql

rust-example:
	cargo run --bin cala-ledger-example-rust

check-code:
	nix flake check

build:
	SQLX_OFFLINE=true SQLX_OFFLINE_DIR=$(SQLX_OFFLINE_DIR) cargo build --locked

sqlx-prepare:
	dev/bin/sqlx-prepare.sh
	SQLX_OFFLINE=true SQLX_OFFLINE_DIR=$(SQLX_OFFLINE_DIR) cargo doc --no-deps

event-schemas:
	SQLX_OFFLINE=true SQLX_OFFLINE_DIR=$(SQLX_OFFLINE_DIR) cargo run -p cala-ledger --bin event-schemas --features json-schema

check-event-schemas: event-schemas
	git diff --exit-code cala-ledger/schemas
	@# Fail if generator produced untracked files (e.g., when a schema file was missing)
	@test -z "$$(git ls-files --others --exclude-standard -- cala-ledger/schemas)"

# Coverage-guided fuzzing via the shared script (ci/vendor/tasks/fuzz.sh), also
# used by `nix run .#fuzz` and the Concourse `fuzz` job. Runs all targets in
# parallel for $(FUZZ_TIME)s; the shared script auto-merges any
# fuzz/seeds/<target>/ into fuzz/corpus/<target>/ before each run. The corpus
# lives in fuzz/corpus/ (gitignored); seeds are committed.
fuzz:
	SQLX_OFFLINE=true SQLX_OFFLINE_DIR=$(SQLX_OFFLINE_DIR) FUZZ_SECONDS=$(FUZZ_TIME) bash ci/vendor/tasks/fuzz.sh

# Creusot proofs of the cala-units and cala-core contracts
# (cala-units/VERIFICATION.md, cala-core/VERIFICATION.md).
# `creusot-prove` searches for proofs and rewrites why3find.proofs/. The time
# budget is 5 s per goal: the bit-level lemmas behind `mul_wide` and `div_wide`
# and the generated precision conversions need 1 to 3 s and are not split
# further by the tactics. `creusot-replay` checks the committed proofs and is
# what `nix build .#cala-units-creusot` runs. Both rewrite Cargo.lock: run
# `git checkout Cargo.lock` before committing.
#
# Replay runs each recorded prover step again with a time limit, and finds no
# new proof. The limit is the recorded time plus 20 %, rounded up to a quarter
# of `--time`, times the prover velocity measured on the machine. With the
# 10 s of why3find.json a step recorded at 1.9 s has 2.5 s, which a GitHub
# runner does not always meet, on a different step each run. At 60 s every
# step has at least 15 s. The limit only bounds the wait for a step that no
# longer proves. The flake uses the same value: keep the two in step.
CREUSOT_PROVE_ARGS := --why3find-arg=--fast --why3find-arg=50ms \
	--why3find-arg=--time --why3find-arg=5s
CREUSOT_REPLAY_ARGS := --why3find-arg=--time --why3find-arg=60s

creusot-prove:
	nix develop .#creusot -c cargo creusot $(CREUSOT_PROVE_ARGS)

creusot-replay:
	nix develop .#creusot -c cargo creusot --replay $(CREUSOT_REPLAY_ARGS)
