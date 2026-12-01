# money-creusot

The raw core with [Creusot](https://github.com/creusot-rs/creusot) contracts
(`#[requires]`, `#[ensures]`, loop `#[invariant]` / `#[variant]`, `#[logic]`
functions), proved through Why3 / why3find with Alt-Ergo, Z3, CVC4 and CVC5.

The handoff named the contracts crate `creusot-contracts`; in Creusot 0.15 it is
`creusot-std`.

## Install

Nothing to install by hand. `nix develop .#creusot` provides Creusot 0.15.0 from
its own flake (flake input pinned to the `v0.15.0` commit `fd4d85b2`), using the
flake's `free` package: `cargo-creusot`, its Rust toolchain
(`nightly-2026-08-03`), Why3 1.8.2, why3find 1.3.0, Alt-Ergo 2.4.3-free, Z3,
CVC4 1.8 and CVC5. The default package needs the unfree Alt-Ergo 2.6.

`cargo creusot` writes a `why3.conf` into the user config directory; the dev shell
points `HOME` at `.nix-deps/provers/creusot-home/` so nothing lands outside the
checkout. Do not run `cargo creusot new` or `init` here: they look for a parent
`Cargo.toml`, find the repository root and overwrite its `.gitignore`.

## Run

From the repository root:

```sh
make verify-creusot
```

or, by hand:

```sh
cd verification/money-creusot
nix develop ../..#creusot -c cargo creusot
```

Expected output:

```
Proved (22 files) ✔
```

`why3find.proofs/` holds the proof certificates (which prover closed each goal);
`cargo creusot --replay` re-checks them without searching again.

## Layout

- `src/raw.rs`: logic functions (`pow10_spec`, `debit_sum`, `credit_sum`,
  `ceil_div`), the lemma `lemma_sums_monotone`, the executable functions with
  contracts, and `p2_add_sub_round_trip`, `p4_widen_then_narrow`,
  `lemma_split_conserves`, `p7_split_conserves`.
- `checked_add_std` is experiment X1.

Executable code is unchanged from the reference apart from ghost
`proof_assert!` statements; see `verification/REPORT.md`.
