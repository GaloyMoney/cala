# money-verus

The raw core (`cala-money/src/raw.rs`) rewritten inside `verus! { ... }`, with a
contract on every function covering P2–P7. Verus checks P1 (no panic, overflow
or out-of-bounds access) for all executable code without annotations.

## Install

Nothing to install. `nix develop .#verus` provides:

- the Verus binary release `0.2026.11.29.f823b28`, fetched by nix with a pinned
  hash (`aarch64-darwin` and `x86_64-linux` only);
- Rust 1.100.0, the toolchain this Verus release is built against. It is the same
  `rustToolchain` the workspace uses, so `VERUS_USE_RUSTUP=0` bypasses rustup
  entirely.

## Run

From the repository root:

```sh
make verify-verus
```

or, by hand:

```sh
cd verification/money-verus
nix develop ../..#verus -c verus --crate-type=lib src/lib.rs
```

Expected output:

```
verification results:: 39 verified, 0 errors
```

## Layout

- `src/raw.rs`: specification functions (`pow10_spec`, `debit_sum`, `credit_sum`,
  `floor_div`, `ceil_div`), lemmas, the executable functions with `requires` /
  `ensures`, and the property lemmas `p2_add_sub_round_trip`,
  `p4_widen_then_narrow` and `p7_split_conserves`.
- `checked_add_std` is experiment X1: the same contract as `checked_add`, but
  delegating to `u128::checked_add`.

Executable code is unchanged from the reference apart from ghost `proof { }`
blocks; see `verification/REPORT.md`.
