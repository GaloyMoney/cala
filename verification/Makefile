# Prover spike. Each target enters its own nix dev shell; run from anywhere,
# e.g. `make -C verification verify-verus` or `make verify-verus` at the root.
# See verification/REPORT.md.

ROOT := $(abspath $(dir $(lastword $(MAKEFILE_LIST)))/..)
REF  := $(ROOT)/cala-money/src/raw.rs
V    := $(ROOT)/verification
# Per-harness limit for Kani, in seconds (handoff: 10 minutes).
KANI_TIMEOUT ?= 600

.PHONY: check-copies \
	kani-setup verify-kani verify-kani-full-width verify-kani-p8 \
	aeneas-extract aeneas-check-extract aeneas-build verify-aeneas \
	verify-verus \
	verify-creusot verify-creusot-compose verify-creusot-errlanes \
	check-creusot-stable check-creusot-errlanes-release

# Kani and Aeneas must verify the reference raw core byte for byte.
check-copies:
	diff -u $(REF) $(V)/money-kani/src/raw.rs
	diff -u $(REF) $(V)/money-aeneas/src/raw.rs

# ── Kani ────────────────────────────────────────────────────────────────
kani-setup:
	cd $(ROOT) && nix develop .#kani -c $(V)/scripts/kani-setup.sh

verify-kani: check-copies kani-setup
	cd $(ROOT) && nix develop .#kani -c $(V)/scripts/kani-run.sh $(KANI_TIMEOUT)

# Harnesses on full-width operands; each is expected to hit the time limit.
verify-kani-full-width: kani-setup
	cd $(ROOT) && nix develop .#kani -c $(V)/scripts/kani-run.sh $(KANI_TIMEOUT) \
	  --features full-width --harness full_width

# P8 (stretch) harnesses for the 128-bit mul_div.
verify-kani-p8: kani-setup
	cd $(ROOT) && nix develop .#kani -c $(V)/scripts/kani-run.sh $(KANI_TIMEOUT) \
	  --features p8 --harness p8

# ── Aeneas + Lean ───────────────────────────────────────────────────────
# Regenerate the Lean translation of money-aeneas/src/raw.rs.
aeneas-extract: check-copies
	cd $(ROOT) && nix develop .#aeneas -c $(V)/scripts/aeneas-extract.sh

# Fails if regenerating changes the committed generated files.
aeneas-check-extract: aeneas-extract
	cd $(ROOT) && git diff --exit-code -- verification/money-aeneas/lean/MoneyAeneas

# Build the Lake project, which checks every proof.
aeneas-build:
	cd $(ROOT) && nix develop .#aeneas -c $(V)/scripts/aeneas-build.sh

verify-aeneas: aeneas-check-extract aeneas-build

# ── Verus ───────────────────────────────────────────────────────────────
verify-verus:
	cd $(V)/money-verus && nix develop $(ROOT)#verus -c verus --crate-type=lib src/lib.rs

# ── Creusot ─────────────────────────────────────────────────────────────
verify-creusot:
	cd $(V)/money-creusot && nix develop $(ROOT)#creusot -c cargo creusot

# Addendum part C: levels 2 and 3 (compose-amount, compose-facility), using the
# contracts of level 1 (money-creusot, verified by verify-creusot).
verify-creusot-compose:
	cd $(V)/creusot-compose && nix develop $(ROOT)#creusot -c cargo creusot

# Addendum part B: the annotated crates build, test, lint and format on the
# workspace's stable toolchain (default dev shell), with contracts erased.
CREUSOT_STABLE_MANIFESTS := $(V)/money-creusot/Cargo.toml \
	$(V)/creusot-compose/Cargo.toml \
	$(V)/creusot-errlanes/Cargo.toml

check-creusot-stable:
	cd $(ROOT) && nix develop -c sh -ec 'for m in $(CREUSOT_STABLE_MANIFESTS); do \
	  echo "== $$m"; \
	  cargo build --manifest-path $$m --workspace; \
	  cargo test --manifest-path $$m --workspace; \
	  cargo clippy --manifest-path $$m --workspace --all-targets --all-features -- --deny warnings; \
	  cargo fmt --manifest-path $$m --all --check; \
	done'

# Errlanes spike: a rejection chain (derive(Rejection), derive(Lift), compose,
# Fail) under Creusot contracts.
verify-creusot-errlanes:
	cd $(V)/creusot-errlanes && nix develop $(ROOT)#creusot -c cargo creusot

# The errlanes spike depends on creusot-std only under cfg(creusot). Fails if a
# normal release build has it in its dependency graph, or if the repo's licence
# policy rejects the graph.
check-creusot-errlanes-release:
	cd $(ROOT) && nix develop -c sh -ec 'm=$(V)/creusot-errlanes/Cargo.toml; \
	  cargo build --manifest-path $$m --workspace --release; \
	  if cargo tree --manifest-path $$m --workspace -e all --prefix none | grep -i creusot-std; then \
	    echo "creusot-std is in the release dependency graph"; exit 1; \
	  fi; \
	  cargo tree --manifest-path $$m --workspace -e all --prefix none | grep -q "^errlanes v"; \
	  cargo deny --manifest-path $$m --config deny.toml check licenses'
