# money-aeneas

The raw core translated to Lean 4 by [Charon](https://github.com/AeneasVerif/charon)
and [Aeneas](https://github.com/AeneasVerif/aeneas), with hand-written proofs about
the generated definitions. The Rust is not annotated.

- `src/raw.rs`: a byte-identical copy of `cala-money/src/raw.rs`
  (`make -C verification check-copies` fails on any difference).
- `src/lib.rs`: also holds `checked_add_std`, experiment X1.
- `lean/MoneyAeneas/MoneyAeneas.lean`: **generated**, committed. Do not edit.
- `lean/Proofs/Raw.lean`: the proofs (P1–P7, X1).
- `lean/Proofs/P8.lean`: the P8 stretch (`mul_wide`, `div_wide`, `mul_div`).
- `lean/Proofs/Axioms.lean`: prints the axioms each main theorem depends on.

## Install

Nothing to install by hand. `nix develop .#aeneas` provides:

- `aeneas` and `charon` built by nix from the Aeneas flake (flake input pinned to
  `b434e6e8`, nightly-2026.12.01), and the Rust nightly Charon needs
  (`nightly-2026-11-25`) from the Charon flake;
- `elan`, which installs the Lean version from `lean/lean-toolchain`
  (`v4.36.0`, the one Aeneas pins) into `.nix-deps/provers/elan/`.

The first `lake` run clones the Aeneas Lean library (same commit) and its
dependencies into `lean/.lake/`, downloads the Mathlib build cache
(`lake exe cache get`) instead of compiling Mathlib, and compiles the Aeneas
library. About 6 minutes and 7.8 GB on macOS arm64.

## Run

From the repository root:

```sh
make verify-aeneas     # check-copies, regenerate, fail on drift, build all proofs
```

Individual steps:

```sh
make -C verification aeneas-extract        # Rust -> LLBC -> Lean
make -C verification aeneas-check-extract  # fails if the committed Lean is stale
make -C verification aeneas-build          # lake build: checks every proof
```

Expected end of output:

```
Build completed successfully (3626 jobs).
```

and, from `Proofs/Axioms.lean`, every theorem depends only on
`[propext, Classical.choice, Quot.sound]` (no `sorryAx`).

## How the proofs read

Each theorem is a total-correctness triple `f args ⦃ r => Q r ⦄`: `f` returns
`ok r` (no panic, overflow, division by zero or out-of-bounds index, which would be
`fail`) and `Q r` holds, with `Q` stated over `Nat` / `Int`. P1 is therefore part
of every spec. The P6 loop is proved for slices of any length with
`loop.spec_decr_nat` (invariant: the accumulators hold the sums of the first `i`
entries). The P7 split lemma is adapted from the lana-bank research note
`SplitShare.lean`.
