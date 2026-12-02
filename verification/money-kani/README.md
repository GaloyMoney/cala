# money-kani

Bounded model checking of the raw core with [Kani](https://model-checking.github.io/kani/).
`src/raw.rs` is a byte-identical copy of `cala-money/src/raw.rs`
(`make -C verification check-copies` fails on any difference). The harnesses are in
`src/proofs.rs`, one per property clause.

## Install

Nothing to install by hand. `nix develop .#kani` provides:

- the Kani 0.68.0 release bundle (CBMC 6.11.0 included), fetched by nix with a
  pinned hash (`aarch64-darwin` and `x86_64-linux` only);
- the Rust toolchain that bundle was built against, `nightly-2026-08-21`, from
  rust-overlay;
- a `gcc` wrapper on macOS (CBMC's `goto-cc` calls `gcc`).

`verification/scripts/kani-setup.sh` (run automatically by the make target) builds
the `cargo kani` front end (`kani-verifier` 0.68.0, from crates.io) into
`.nix-deps/provers/kani/` and runs `cargo kani setup` with the nix-provided bundle
and toolchain. Nothing is written outside `.nix-deps/`.

## Run

From the repository root:

```sh
make verify-kani                               # every default harness, 10 min limit each
make -C verification verify-kani-full-width    # full-width P4/P7, expected to time out
```

One harness by hand:

```sh
nix develop .#kani -c bash -c 'cd verification/money-kani && cargo kani --harness p5_net_exact'
```

Expected end of output for `make verify-kani`:

```
Complete - N successfully verified harnesses, 0 failures, N total.
```

## Coverage

Kani has no unbounded integers, so "math" results are stated with `overflowing_*`
operations or with inequalities that cannot overflow. Reduced coverage (see
`verification/REPORT.md` for the measurements):

- P4: one harness per concrete `k` in `0..=38`; the operand of `narrow` is at most
  `u32::MAX`, the operand of `widen` at most `u8::MAX`.
- P6: slices of at most 4 entries.
- P7: operands of at most 15 (4 bits). The `full-width` feature adds 8-bit and
  64-bit P7 harnesses (8-bit floor/ceiling pass; the rest time out).
- P1 is covered on fully symbolic inputs (slices up to 4 entries) for the P1–P7
  functions. The P8 functions (`mul_wide`, `div_wide`, `mul_div`) are only
  exercised by the `p8` feature (`make -C verification verify-kani-p8`), whose
  fully symbolic no-panic harness times out.
