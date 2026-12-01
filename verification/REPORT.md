# Prover spike for the money core: report

Spec: `handoff-formal-verification-prover-spike.md` (cala-dev space). Everything
here was run on **macOS arm64** (Apple Silicon, Darwin 25.6), branch
`task/cala-money-prover-spike-01a23272`. Several nix builds and prover runs
overlapped on one machine, so wall-clock numbers are upper bounds.

## Recommendation

**Adopt Aeneas + Lean as the primary prover for the raw core, and drop Kani for
it.** Aeneas + Lean is the only tool that proved every property, including the
P8 stretch (128-bit `mul_div` with a 256-bit intermediate), over unbounded
integers, about the **unmodified** Rust: the crate under proof is byte-identical
to `cala-money/src/raw.rs`, and a make target fails if regenerating the Lean
changes it. No `sorry`, no axioms beyond Lean's standard three. The cost is
real: about 2 h 10 m of first-time nix build (Aeneas and Charon from source),
7.8 GB of Lean/Mathlib cache, and the most proof text (851 lines of Lean,
including P8). Verus and Creusot proved P2–P7 for any slice length in seconds,
with far less effort (Creusot even closed the nonlinear split-conservation lemma
with Z3 and no proof text). But both verify an **edited copy**, so their
guarantees drift unless the contracts move into the production crate. If the
team wants contracts that sit next to the Rust, Creusot is the better second
tool: its contracts are attributes on ordinary functions, while Verus needs the
code inside `verus!`. Kani installed fastest and needs no annotations, but CBMC
could not handle 128-bit division at full width. Every P4/P7 result is for
reduced operand widths (as small as 4 bits for P7), and P6 is bounded at four
entries. **Next to prove**: that the typed shell's macro-generated
`WidenInto`/`NarrowInto` impls are `raw::widen`/`raw::narrow` with the right `k`
(Aeneas would need the generics; see "Anything in raw.rs that had to change"),
and lana's `split_share` on top of `mul_div`.

## Table 1: per property, per tool

Line references are to the proof file of each crate:
Kani `money-kani/src/proofs.rs`, Aeneas `money-aeneas/lean/Proofs/Raw.lean` and
`Proofs/P8.lean`, Verus `money-verus/src/raw.rs`, Creusot `money-creusot/src/raw.rs`.

| | Kani | Aeneas + Lean | Verus | Creusot |
|---|---|---|---|---|
| **P1** no panics | proved (bounded: slices ≤ 4 entries; all other inputs fully symbolic; the P8 functions are covered only by the `p8` group), `p1_no_panics` L414 | proved (unbounded): every spec is a total-correctness triple, so `ok` is part of each theorem | proved (unbounded): Verus checks all executable code for overflow, division by zero and bounds | proved (unbounded): part of every function's verification conditions |
| **P2** add / sub | proved (unbounded), L41, L71, L84 | proved (unbounded), `checked_add_spec` L75, `checked_sub_spec` L86, `p2_add_then_sub` L107 | proved (unbounded), L309, L331, `p2_add_sub_round_trip` L180 | proved (unbounded), L188, L207, `p2_add_sub_round_trip` L213 |
| **P3** powers of ten | proved (unbounded): table starts at 1, each entry is 10× the previous, L97, L108 | proved (unbounded), `pow10_spec` L58 (table checked by `decide`, `POW10_map` L37) | proved (unbounded), L292 | proved (unbounded), L175 |
| **P4** widen / narrow | proved (bounded): one harness per k in 0..=38; `narrow` operand ≤ u32::MAX, `widen` operand ≤ u8::MAX; k > 38 fully symbolic. L121–L194 | proved (unbounded), `widen_spec` L150, `narrow_spec` L183, `p4_narrow_reconstructs` L200, `p4_widen_then_narrow` L215, `narrow_exact_spec` L234 | proved (unbounded), L368, L410, L430, L443 | proved (unbounded), L253, L277, L289, L298 |
| **P5** net | proved (unbounded), L206 | proved (unbounded), `net_spec` L119 | proved (unbounded), L343 | proved (unbounded), L228 |
| **P6** totals / is_balanced | proved (bounded: slices of at most 4 entries), L258 | proved (unbounded, any length), `totals_loop_spec` L303, `totals_spec` L363, `is_balanced_spec` L370 | proved (unbounded, any length), L462, L510 | proved (unbounded, any length), L316, L356 |
| **P7** mul_div_64 | proved (bounded: v, n, den ≤ 15); 8-bit floor/ceiling pass in the `full-width` group, 8-bit split and all 16/32/64-bit harnesses time out. L282–L348 | proved (unbounded), `mul_div_64_spec` L391, `split_conserves` L446, `p7_split_conserves` L481 | proved (unbounded), L524, `p7_split_conserves` L577 | proved (unbounded), L376, `lemma_split_conserves` L411, `p7_split_conserves` L416 |
| **P8** mul_div (stretch) | partial: `mul_wide` exact for 64-bit operands; `mul_div` agrees with `mul_div_64` for 4-bit operands; fully symbolic no-panic timed out. `p8` module L367 | proved (unbounded), `P8.lean`: `mul_wide_spec`, `div_wide_spec`, `mul_div_spec` | not attempted | not attempted |
| **X1** std `checked_add` | yes, L56 | yes, `x1_checked_add_std_spec` L96 | yes, L323 | yes, L198 |

## Table 2: per tool

| Measure | Kani | Aeneas + Lean | Verus | Creusot |
|---|---|---|---|---|
| Version or commit pinned | Kani 0.68.0 (release bundle, sha256 in `flake.nix`; CBMC 6.11.0 inside) | Aeneas `b434e6e8` (flake input; nightly-2026.12.01); Charon 0.1.329 from Aeneas's own lock; Aeneas Lean library same commit; Lean v4.36.0 | 0.2026.11.29.f823b28 (binary release, sha256 in `flake.nix`) | 0.15.0 (flake input `fd4d85b2`); Why3 1.8.2, why3find 1.3.0, Alt-Ergo 2.4.3-free, Z3 5.3.2, CVC4 1.8, CVC5 |
| Rust toolchain it needs | nightly-2026-08-21 (+ rustc-dev, rust-src, llvm-tools), from rust-overlay | nightly-2026-11-25 (Charon's flake) | 1.100.0, the workspace's own toolchain; rustup bypassed | nightly-2026-08-03 (Creusot's flake) |
| How it was installed under nix; time spent | Bundle via `fetchurl`, toolchain via rust-overlay, `cargo kani setup --use-local-bundle --use-local-toolchain`; `kani-verifier` built into `.nix-deps/`. Shell 17 m 07 s (mostly the nightly download, under load) + setup 1 m 04 s | Aeneas flake input (OCaml + Rust built from source): shell 2 h 10 m. Lean via nixpkgs `elan` into `.nix-deps/`; `lake exe cache get` for Mathlib; first build 5 m 59 s, 7.8 GB | `fetchzip` of the release; `VERUS_USE_RUSTUP=0` with `DYLD_FALLBACK_LIBRARY_PATH` pointing at the nix toolchain: 1 m 39 s | Creusot flake input, `free` package (built from source): 1 h 47 m; plus 11 m on the default package before it stopped on the unfree Alt-Ergo licence |
| Platforms it ran on | macOS arm64. Linux x86_64 bundle hash pinned, not run | macOS arm64. Flake supports Linux, not run | macOS arm64. Linux x86_64 zip hash pinned, not run | macOS arm64. Flake lists aarch64-darwin, aarch64-linux, x86_64-linux; Linux not run |
| Lines of executable code changed versus the reference `raw.rs` | 0 (byte-identical; X1 lives in `lib.rs`) | 0 (byte-identical; X1 lives in `lib.rs`) | 0 semantic. 38 reference lines differ: 11 signatures gain a named return `(r: …)`, the `while` header gains `invariant`/`decreases`, two `None => return None` arms become blocks with ghost `proof {}`; 9 ghost `proof {}` blocks in total | 0 semantic. 24 reference lines differ: two `None => return None` arms become blocks with a ghost `proof_assert!`; 11 `proof_assert!` in total |
| Lines of specification and proof | 385 (P1–P7) + 46 (P8) in `proofs.rs`, + 4 in `lib.rs` | 510 (`Raw.lean`, P1–P7, X1) + 341 (`P8.lean`) | ≈ 353 added lines in `raw.rs` (589 total vs 236 reference) | ≈ 191 added lines in `raw.rs` (427 total vs 236 reference) |
| Wall-clock time to check everything | 715 s and 757 s for the 130 default harnesses in two runs (P1 alone 311 s); `p8` group 3 harnesses ≈ 11 min (one timeout) | extract 5.7 s + Lean check 33 s from a clean project build (generated module 4.9 s, P1–P7 proofs 8.3 s, P8 proofs 7.7 s; Mathlib and the Aeneas library cached) | 2.5 s wall including the nix shell (2.2 s by `verus --time`) | 27 s from clean (incl. compiling `creusot-std`); 2 s with cached certificates |
| Time spent writing proofs | not measured (rough session estimate: 1.5 h, mostly waiting on CBMC while shrinking widths) | not measured (rough estimate: 1.5 h for P1–P7, 1 h for P8) | not measured (rough estimate: 20 min) | not measured (rough estimate: 20 min) |
| Assumptions, trusted items, reduced bounds | `kani::assume` restricts operand widths (P4: narrow ≤ u32, widen ≤ u8; P7: ≤ 15) and slice length ≤ 4 (P6, P1). No stubs | none: no `sorry`, `axiom` or `admit`; `#print axioms` shows `propext`, `Classical.choice`, `Quot.sound` only. Trusted: Aeneas/Charon translation and the Aeneas library's models of Rust primitives | none: no `assume`, `admit`, `external_body` or `assume_specification`. Trusted: Verus and vstd's specs for primitives | none: no `#[trusted]`. Trusted: Creusot translation, creusot-std specs, Why3 and the solvers |
| X1: standard-library `checked_add` | yes, no extra work | yes: Aeneas models `u128::checked_add` as `U128.checked_add`, with spec lemma `U128.checked_add_bv_spec` | yes: vstd ships the spec, no annotation | yes: creusot-std ships the spec, no annotation |
| What it could not do | Prove anything involving symbolic 128-bit division at full width within 10 min: P4 at 32+ bits (`widen`) or 64+ bits (`narrow`), P7 at 16+ bits (split at 8 bits), P8 no-panics. Cannot prove P6 for unbounded length | Nothing within this scope. `step*` cannot see through a tuple `let` bound to an `if`; those branches were split by hand | P8 not attempted | P8 not attempted. `cargo creusot new/init` find the repo's root `Cargo.toml` and would overwrite its `.gitignore`; avoid them |

## Compile-time experiments (E1–E7)

All live in `cala-money/src/lib.rs` as doctests (`compile_fail` with the error
code for the negative ones). E6 and E7 were run in a throwaway crate under
`target/`, as `cargo check` and then `cargo build`.

| | Result |
|---|---|
| E1 `Amount<Btc>` passed where `impl WidenInto<Amount<Btc, 3>>` is wanted | compiles |
| E2 `Amount<Btc, 3>` passed where `impl WidenInto<Amount<Btc>>` is wanted | rejected, E0277 (trait bound not satisfied) |
| E3 BTC + USD, or SUB 0 + SUB 3 | rejected, E0308 (mismatched types), both cases |
| E4 unbalanced leg table behind `const _: () = assert!(is_balanced_table(&LEGS))` | rejected, E0080 (evaluation panicked) |
| E5 `Transfer` (SUB 3) asserted against `Onchain` (MAX_SUB 0) | rejected, E0080 |
| E6 is the error from `cargo check` or only `cargo build`? | **`cargo check`** reports E2, E4 and E5 |
| E7 `widen::<const TO: u8>()` starting with `const { assert!(SUB <= TO) }` | `cargo check` **passes**; only `cargo build` reports E0080. Not kept in the crate, as the handoff asks |

Widening and narrowing impls are generated by a recursive `macro_rules!` for
`SUB` 0..=12: 91 `WidenInto` impls (13 identities + 78 pairs) and 78
`NarrowInto` impls. A precision above 12 needs the list extended; past 38 the
raw core returns `None` anyway. There is no `From` impl in either direction, and
a doctest checks that `.into()` from finer to coarser does not compile.

## Anything in `raw.rs` that had to change for a tool

- **Nothing had to change for any tool.** Charon/Aeneas extracted the reference
  file as written, including the 39-entry `const` table, `u128`/`i128`, the
  slice of structs, `as` casts, early `return`s inside the loop and the derived
  `Clone`/`Copy` impls. The same held after adding P8 (bitwise ops, shifts and a
  128-iteration loop).
- Style decisions made up front so every tool could read it: no `?`, no
  closures (so `match` is written out), and hand-written overflow guards. Clippy
  flags the first two (`manual_map`, `question_mark`); `raw.rs` allows those two
  lints with a comment.
- Verus and Creusot copies: only ghost additions (listed in Table 2). Creusot
  needed `use creusot_std::prelude::Clone;`, because its prelude exports its own
  `Clone` derive and the plain `#[derive(Clone)]` is otherwise ambiguous.
- Not tested: generics. The typed shell (`amount.rs`) was not given to any tool.

## P8: how far each tool got

- **Aeneas + Lean**: proved in full. `mul_wide` is exact
  (`high * 2^128 + low = a * b`, through a schoolbook identity proved with
  `linear_combination`), the `div_wide` loop keeps
  `quot * den + rem = high * 2^i + topBits low i ∧ rem < den` across all 128
  rounds, including the carry branch, and `mul_div` meets the `mul_div_64`
  contract on `u128` (floor, ceiling, `None` exactly when the result exceeds
  `u128::MAX`). About 340 lines of Lean.
- **Kani**: `mul_wide` exact for 64-bit operands (14.9 s); `mul_div` agrees with
  `mul_div_64` for 4-bit operands (9.7 s); the fully symbolic no-panic harness
  timed out at 10 min. `make -C verification verify-kani-p8`.
- **Verus, Creusot**: not attempted (step 6 says Kani and Aeneas first). Their
  copies do not contain the P8 functions.

## What a CI job for each tool would need (not built)

- **Kani**: `nix develop .#kani` (nightly toolchain 2.5 GiB closure, bundle
  104 MiB, 354 MB unpacked under `.nix-deps/`) and the
  `kani-verifier` build (≈ 20 s); then `make verify-kani`, 12–13 min on an
  M-series laptop. A Linux x86_64 runner can use the pinned bundle. Cache `.nix-deps/provers/kani`.
- **Aeneas + Lean**: a nix binary cache for the Aeneas/Charon build (otherwise
  ≈ 2 h from source per runner), the elan toolchain, and a cache of
  `lean/.lake` (7.8 GB) or `lake exe cache get` per run (Mathlib download).
  Then `make verify-aeneas`: under 1 min including the regeneration check. The
  regeneration check is the valuable gate: it fails when `raw.rs` changes without
  the proofs being redone.
- **Verus**: `nix develop .#verus` (125 MiB unpacked release, nothing built), then
  `make verify-verus`, a few seconds. A job would also need the check that the
  Verus copy still matches the reference behaviour; nothing enforces that today.
- **Creusot**: a nix binary cache for the Creusot build (otherwise ≈ 1 h 45 m),
  then `make verify-creusot`, ≈ 30 s (or `--replay` against the committed
  `why3find.proofs/`). The same copy-drift caveat as Verus applies.

## Where the handoff and the tools disagreed

- **Creusot's contracts crate is `creusot-std`**, not `creusot-contracts`.
  Creusot's default nix package needs the **unfree** Alt-Ergo 2.6; the `free`
  package (Alt-Ergo 2.4.3) was used and proved everything.
- **Creusot writes outside the checkout**: `cargo creusot` writes `why3.conf` to
  the user config directory (`~/Library/Application Support/creusot.creusot/`).
  The first run did that before it was caught, and that file was deleted. The
  dev shell now points `HOME` into `.nix-deps/`.
- **Kani on macOS needs `gcc`** on `PATH` (CBMC's `goto-cc` calls it). The
  shell adds a `gcc` wrapper around the stdenv C compiler. The per-harness
  time limit is Kani's `--harness-timeout`, which is unstable
  (`-Z unstable-options`).
- **Verus does not need rustup here**: its pinned toolchain is 1.100.0, the same
  as the workspace's, so the third preference (rustup under `.nix-deps/`) was
  not needed.
- **Lean**: nixpkgs has 4.35.0, but Aeneas pins **v4.36.0**, so elan is required
  (the handoff anticipated this).
- **Aeneas tactics**: the current library calls the stepping tactic `step` /
  `step*` (older docs say `progress`), and loops extract to a `loop` combinator
  proved with `loop.spec_decr_nat`, not to recursive functions.
- **Release tooling** (section 4 asked for a check): `ci/tasks/set-dev-version.sh`
  and `update-repo.sh` rewrite `^version` in *every* `Cargo.toml` at depth ≥ 2,
  so release commits will touch `cala-money/Cargo.toml` and
  `verification/money-*/Cargo.toml`. Harmless: they carry the workspace version.
  `publish-to-crates.sh` names its crates explicitly, and `cala-money` is
  `publish = false`.

## How to reproduce

```sh
make verify-kani      # Kani, 130 harnesses
make verify-aeneas    # copies identical, regenerate, no drift, lake build
make verify-verus
make verify-creusot
make -C verification verify-kani-full-width   # wider Kani harnesses, expected timeouts
make -C verification verify-kani-p8           # Kani P8
```

Each target enters its own dev shell (`nix develop .#kani`, `.#aeneas`,
`.#verus`, `.#creusot`). None of them is part of `nix flake check`, and the
default dev shell is unchanged. Tool state lives under `.nix-deps/provers/`.

## Addendum: Creusot follow-up

Handoff section 13 asks three questions before Creusot is chosen. The
recommendation above is unchanged; my view on Creusot is at the end of this
section.

### Part B: the annotated crate on the stable toolchain

Commands run from the repository root in the default dev shell
(Rust 1.100.0); `make -C verification check-creusot-stable` runs B1–B4.
Verification runs in `nix develop .#creusot` (Rust `nightly-2026-08-03`).

| Id | Result | Note |
|---|---|---|
| B1 | pass | `cargo build` on stable. Contracts, `#[logic]` items and `proof_assert!` erase. The loop `#[invariant]`/`#[variant]` compile on stable **only because the enclosing function has a `#[requires]` or `#[ensures]`**: those macros strip loop attributes from the body. A function with a loop invariant and no contract fails with `error[E0658]: attributes on expressions are experimental` (checked with a throwaway function; the guide says the same and suggests `#[ensures(true)]`) |
| B2 | pass | The 9 tests from `cala-money/src/raw.rs` for functions present here, copied unchanged: 9/9 pass. `make verify-creusot` still proves 22 files with the test module present (`cargo creusot` does not compile `cfg(test)`) |
| B2 erasure | pass | With `proof_assert!(false);` at the top of `checked_add`: stable `cargo test` 9/9 pass; `cargo creusot` fails with `raw.rs, line 189, characters 19-24: proof failed / Goal Coma.vc_checked_add: ✘`. Reverted |
| B3 | pass after code change | The committed crate failed with 7 lints, all from erasure: 5 × `unused_variables` (variables used only inside `proof_assert!`, and the parameters of the empty `p4_widen_then_narrow`) and 2 × `clippy::single_match` (a `None => proof_assert!(false)` arm erases to `()`). Fixed without new `#[allow]`: `p2_add_sub_round_trip` and `p7_split_conserves` now return their results under an `#[ensures]` instead of asserting on locals, and `p4_widen_then_narrow` became a `#[logic]` lemma (it never had executable content). Same properties, same proof count |
| B4 | pass | `cargo fmt --check`: rustfmt leaves contract attributes and `pearlite!` alone |
| B5 | 7 crates; **`cargo deny` fails on licences** | With `creusot-std = { version = "0.15.0", default-features = false }` (see B7): `money-creusot`, `creusot-std`, and the build-time-only proc-macro chain `creusot-std-proc`, `syn`, `quote`, `proc-macro2`, `unicode-ident`. With default features it is 12, adding `pearlite-syn`, `uuid`, `getrandom`, `cfg-if`, `libc`. `cargo audit`: no advisories. `cargo deny check` with the repo's `deny.toml`: advisories, bans and sources ok; **licenses FAILED: `creusot-std` and `creusot-std-proc` are `LGPL-2.1-or-later`, which `deny.toml` does not allow.** (`money-creusot` itself was unlicensed; I gave it `cala-money`'s `Apache-2.0`.) Shipping the annotated file as the production crate means accepting an LGPL dependency, though only its macros contribute to the stable build; that is a policy decision, not made here |
| B6 | no | Certificates in `why3find.proofs/` are keyed by goal name (`vc_checked_add`), not by source position. Regenerated certificates, then split `checked_add` over 7 lines with two blank lines (every later span moves) and ran `cargo creusot --replay`: proved 22. Ran `cargo fmt` and replayed again: proved 22. A formatting-only commit does not break a CI `--replay`. The one source of churn is that a full (non-replay) run rewrites the `time` field in certificates, e.g. `0.006` → `0.005`, so CI should run `--replay`, not a full prove |
| B7 | pass | `#![no_std]` in `lib.rs`: B1–B4 and `make verify-creusot` pass. With `default-features = false` on `creusot-std` (its default `std` feature turned off), both modes still pass, so the whole dependency tree is `no_std` |
| B8 | per-function only | `_creusot_erasure/` holds binary blobs of THIR bodies that dependencies export for the cross-crate `#[erasure(path::to::f)]` check (guide `erasure.md`, `cargo-creusot/src/main.rs`). `#[erasure(f)]` checks that one annotated function equals another named function after removing ghost code and contracts, modulo A-normal form. There is no built-in check that a whole crate equals an unannotated copy; it would take one `#[erasure(cala_money::raw::f)]` per function, a dependency on the reference crate, and two builds |
| B9 | same source, different compilers | `creusot-std` 0.15.0 declares no `rust-version`; it is edition 2024 (so Rust ≥ 1.85). Its manifest says the `nightly` feature "must be disabled to build with stable Rust" (it is off by default). Creusot itself is pinned to `nightly-2026-08-03` (`rust-toolchain` in the Creusot repo). The same `raw.rs`, with no `cfg` switches, builds on stable 1.100.0 and verifies on the nightly. `cargo creusot` swaps in its own copy of `creusot-std` from the nix store (a cargo patch). Side effect: the two modes rewrite `Cargo.lock` differently. `cargo creusot` drops the crates.io `source`/`checksum` lines of `creusot-std` and `creusot-std-proc`, and stable cargo adds them back, so every switch between modes dirties the lockfile. The committed lockfile is the stable one; CI would need `--locked` on the stable side only, or a `git checkout Cargo.lock` after verifying |

Code changes for part B, in `verification/money-creusot` only: the B2 test
module, the three harness rewrites under B3, `#![no_std]`, `default-features =
false`, `license = "Apache-2.0"`, and the `check-creusot-stable` make target.
No `#[trusted]`, `#[requires]` or bound was added.
