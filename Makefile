NIX_DEPS_DIR := .nix-deps

# Seconds each fuzz target runs in `make fuzz`.
FUZZ_TIME := 60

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
	SQLX_OFFLINE=true cargo build --locked

sqlx-prepare:
	cd cala-ledger && cargo sqlx prepare -- --all-features
	SQLX_OFFLINE=true cargo doc --no-deps

event-schemas:
	SQLX_OFFLINE=true cargo run -p cala-ledger --bin event-schemas --features json-schema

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
	SQLX_OFFLINE=true FUZZ_SECONDS=$(FUZZ_TIME) bash ci/vendor/tasks/fuzz.sh

# Creusot proofs of the cala-money and cala-ledger-kernel contracts
# (cala-money/VERIFICATION.md, cala-ledger-kernel/VERIFICATION.md).
# `creusot-prove` searches for proofs and rewrites why3find.proofs/. The time
# budget is 5 s per goal: the bit-level lemmas behind `mul_wide` and `div_wide`
# and the generated precision conversions need 1 to 3 s and are not split
# further by the tactics. Replay scales each recorded time by the measured
# prover velocity (`time` in why3find.json). `creusot-replay` checks the
# committed proofs and is what `nix build .#cala-money-creusot` runs. Both
# rewrite Cargo.lock: run `git checkout Cargo.lock` before committing.
CREUSOT_PROVE_ARGS := --why3find-arg=--fast --why3find-arg=50ms \
	--why3find-arg=--time --why3find-arg=5s

creusot-prove:
	nix develop .#creusot -c cargo creusot $(CREUSOT_PROVE_ARGS)

creusot-replay:
	nix develop .#creusot -c cargo creusot --replay
