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

- **A. 128-bit `mul_div` (P8): yes.** `mul_wide`, `div_wide` and `mul_div`
  (plus split conservation) are proved for all inputs on rung 2 of the ladder:
  bridging lemmas about `&`, `|`, `<<`, `>>`, each proved by Creusot in
  `#[bitwise_proof]` mode. Nothing is `#[trusted]`, and the executable code is
  identical to `cala-money/src/raw.rs`.
- **B. Stable toolchain: yes, with caveats.** The annotated crate builds, tests,
  lints and formats on Rust 1.100.0 and is `no_std`. Caveats: `creusot-std` is
  LGPL-2.1-or-later and fails the repo's `cargo deny` licence policy; loop
  invariants need an enclosing contract to compile on stable; erased ghost code
  leaves unused-variable lints that need small rewrites; the two modes rewrite
  `Cargo.lock` differently.
- **C. Composition: yes, with caveats.** Three crate levels verify with proofs
  resting only on the exported contracts (`value()` is opaque to level 3), all
  four mutations are caught, and the proofs are generic in `C` and `SUB`.
  Caveats: std derives on `Amount` must be hand-written (no `PhantomData` specs),
  `Hash` cannot be verified, trait contracts need a helper trait and are not
  inherited by impls, associated consts are opaque, and imports of logic items
  need `#[cfg(creusot)]`.

Each part has its own table below (B1–B9, C1–C7 / G1–G6 / D1–D6 / M1–M4, and
the three part A functions).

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
| B8 | per-function only | `_creusot_erasure/` holds binary blobs of function bodies (rustc's typed HIR) that dependencies export for the cross-crate `#[erasure(path::to::f)]` check (guide `erasure.md`, `cargo-creusot/src/main.rs`). `#[erasure(f)]` checks that one annotated function equals another named function after removing ghost code and contracts, modulo A-normal form. There is no built-in check that a whole crate equals an unannotated copy; it would take one `#[erasure(cala_money::raw::f)]` per function, a dependency on the reference crate, and two builds |
| B9 | same source, different compilers | `creusot-std` 0.15.0 declares no `rust-version`; it is edition 2024 (so Rust ≥ 1.85). Its manifest says the `nightly` feature "must be disabled to build with stable Rust" (it is off by default). Creusot itself is pinned to `nightly-2026-08-03` (`rust-toolchain` in the Creusot repo). The same `raw.rs`, with no `cfg` switches, builds on stable 1.100.0 and verifies on the nightly. `cargo creusot` swaps in its own copy of `creusot-std` from the nix store (a cargo patch). Side effect: the two modes rewrite `Cargo.lock` differently. `cargo creusot` drops the crates.io `source`/`checksum` lines of `creusot-std` and `creusot-std-proc`, and stable cargo adds them back, so every switch between modes dirties the lockfile. The committed lockfile is the stable one; CI would need `--locked` on the stable side only, or a `git checkout Cargo.lock` after verifying |

Code changes for part B, in `verification/money-creusot` only: the B2 test
module, the three harness rewrites under B3, `#![no_std]`, `default-features =
false`, `license = "Apache-2.0"`, and the `check-creusot-stable` make target.
No `#[trusted]`, `#[requires]` or bound was added.

### Part C: composition across crates and through generic types

`verification/creusot-compose/` is one Cargo workspace with two members:
`compose-amount` (level 2, depends on `money-creusot`) and `compose-facility`
(level 3, depends on `compose-amount` only). `cargo creusot` handled the
workspace without changes, so the fallback to two standalone crates was not
needed. `make -C verification verify-creusot-compose`: **Proved (89 files)**.
Both crates also pass B1–B4 on stable (`check-creusot-stable`: 6 + 2 unit tests).

All four mutations were caught, each in the crate the handoff predicted. M1 also
broke level 1 itself, which the handoff did not expect (see the table).

| Id | Result | Note |
|---|---|---|
| C1 | proved | `checked_add` / `checked_sub` on `Amount<C, SUB>`: exact sum / difference of `value()`, `None` exactly when out of range. Written with `.map(Self::from_units)` as in the reference |
| C2 | proved | 10 macro-generated `WidenInto` impls (`SUB` 0..=3): `Ok(t)` gives `t.value() == self.value() * pow10_spec(B - A)`, `Err` exactly on overflow |
| C3 | proved | 6 macro-generated `NarrowInto` impls: `q * 10^(A-B) + r == self` and `r < 10^(A-B)`; `narrow_exact` likewise |
| C4 | proved | `narrow_pair` now has `#[requires(k@ <= 12)]` (private helper) and `proof_assert!(false)` in the `None` arm, which Creusot proves unreachable. The arm keeps its fallback value so the erased code is unchanged |
| C5 | proved | `mul_ratio(num: u64, den: u64, rounding)`: floor or ceiling of `value * num / den` (`ratio_spec`). First proved on `raw::mul_div_64` (`None` exactly when `den == 0`, `units > u64::MAX`, or the result exceeds `u64::MAX`; written with `Option::map` and a closure, no closure annotations needed). After part A it delegates to `raw::mul_div`, and `None` is exactly `den == 0` or the result exceeds `u128::MAX` |
| C6 | proved | `AnyAmount { units, currency: CurrencyCode }`: `None` exactly when currencies differ or the sum overflows; the result keeps the currency. `currency != other.currency` works with `#[derive(PartialEq, DeepModel)]` on the enum |
| C7 | proved | `PositiveAmount<C, SUB>` with `impl Invariant` (`value() > 0`) and a constructor returning `Option`. Level 3 `one_less(p)` proves its `None` arm unreachable from the invariant alone |
| G1 | yes | `Amount<C: StaticCurrency, const SUB: u8 = 0>`, a const generic with a default, is accepted; `Amount<Usd>` means `Amount<Usd, 0>` in specs too |
| G2 | yes | `#[logic(open)] fn exponent() -> Int { C::MINOR_EXPONENT@ + SUB@ }` is accepted, and the lemma `Amount::<Usd, 3>::exponent() == 5`, `Amount::<Btc>::exponent() == 8` is proved: the trait constant's value is visible to the provers |
| G3 | yes, poorly named | The generated impls verify. They are named by position, not by pair: `impl_WidenInto_for_Amount_C`, `…_C_0` … `…_C_8` in `verif/` and `why3find.proofs/`. A failure prints the macro's source line and the goal `vc_widen_into_Amount_C`, identical for every pair (M3 printed the same line 10 times). To find the failing pair you open the `.coma` file named in the path |
| G4 | yes, with a helper trait | The contract can be written once on `WidenInto::widen_into`, but only after adding a helper trait `Precision` (logic `value_of()`, `sub_of()`) as a bound, `trait WidenInto<T: Precision>: Precision`. A generic level 3 function, `to_millisats<A: WidenInto<Amount<Btc, 3>>>`, is proved from the trait contract alone. **Impls do not inherit it**: an impl method without a contract counts as `ensures(true)` and fails the refinement goal, so every impl still restates the contract (in the macro), and Creusot proves each one refines the trait's |
| G5 | once per impl, generic in `C` and `SUB` | Inherent methods (`checked_add`, `mul_ratio`, …) are proved once for all `C` and `SUB`; level 3's uses at `Usd`/`Btc` do not re-prove them. Each macro-generated impl is proved once for all `C` (7 leaf goals plus a 1-goal refinement for each `WidenInto` impl). In total 288 leaf goals in 89 files (level 2: 220 in 79, level 3: 68 in 10) |
| G6 | yes | `units` is private and `value()` is a plain `#[logic]` (opaque outside its module). In level 3's generated Why3, `value_Usd` is an abstract function with only the axiom `0 <= value_Usd self <= u128::MAX`; every level 3 proof goes through level 2's contracts |
| D1 | proved | `total_due`, also with the exact `None` condition |
| D2 | proved | `interest_for_period` via `mul_ratio(rate_bps * days, 3_650_000, Up)`: `Some(i)` gives `i.value() == interest_spec(p, rate, days)`; `None` exactly when the interest exceeds `u128::MAX` (with the `mul_div_64` version: when the principal or the interest exceeded `u64::MAX`) |
| D3 | proved | `lemma_daily_accrual` over `Int`, after splitting `x = q * d + m` and the cases `m == 0` / `m > 0` with 11 `proof_assert!`s |
| D4 | proved, `for` loop and `?` | `for x in xs { total = total.checked_add(*x)?; }`, contract with both `Some` (exact sum) and `None` (sum exceeds `u128::MAX`). About 30 minutes and three attempts. Compared with the index loop of `raw::totals` it needs no index variable or explicit bounds invariant (the `produced` ghost sequence replaces them), but it needed 3 `proof_assert!`s in the body (the element is `xs@[produced.len() - 1]`, a prefix identity, and a monotonicity lemma), and the start value had to be `Amount::from_units(0)`, not `Amount::ZERO` (see below). Creusot handled `?` on `Option` with no annotation |
| D5 | proved | `sats_to_msats` via `widen_into`: `m.value() == a.value() * 1000`; `pow10_spec(3)` from level 1 unfolds across two crate boundaries |
| D6 | pass | `amount_owed`, with no contracts, calls `interest_for_period` and `total_due` with `?`. Creusot still proves its absence of panics; its unit test passes on stable |
| M1 | caught | Without the `ensures` on `raw::checked_add`: level 2 fails in `Amount::checked_add` (`vc_checked_add_C ✘ (1/2)`) and `AnyAmount::checked_add` (`✘ (4/6)`); level 3 passes, because it uses only level 2's contracts. **Level 1 fails too** (3 files: `p2_add_sub_round_trip`, `totals`, `mul_div_64`, which call `checked_add` inside level 1); the handoff expected level 1 to pass |
| M2 | caught | `raw::checked_sub` in `Amount::checked_add`: level 2 `vc_checked_add_C ✘ (1/2)`; level 1 passes |
| M3 | caught | `$to - $from + 1` in the widen macro: all 10 `WidenInto` impls fail (`vc_widen_into_Amount_C ✘ (3/5)`); level 1 passes |
| M4 | caught | `Rounding::Down` in `interest_for_period`: level 3 `vc_interest_for_period ✘ (4/5)`; levels 1 and 2 pass. Re-run after the switch to `mul_div`: same result |

What the port needed beyond contracts (all in `compose-amount`, recorded here
because they change the shape of the reference code):

- **Derives.** The `creusot-std` prelude exports its own `Clone` and `PartialEq`
  derives, which clash with std's under a glob import; they must be named
  explicitly. Creusot's `PartialEq` derive and std's `PartialOrd`/`Ord` derives
  need a `DeepModel` for every field, and `creusot-std` has none for
  `PhantomData`. So `Amount` has hand-written `DeepModel` (its `value()`),
  `PartialEq`, `Eq`, `PartialOrd` and `Ord` (about 30 lines), and the currency
  markers get a `DeepModel` of `()`.
- **Dropped.** `Hash` on `Amount` and the markers, and `PartialOrd`/`Ord` on the
  markers. A derived `Hash` does not verify, because `creusot-std` specifies no
  hashing (the type invariant of `&mut H` cannot be shown after `u128::hash`), so
  keeping it would need `#[trusted]`. The markers' derived `PartialOrd`/`Ord`
  failed their refinement goals and are not needed now that `Amount`'s order is
  hand-written.
- **Trait signature.** `WidenInto` gained the `Precision` bounds (G4).
- **Associated consts are opaque.** `Amount::ZERO` and `EXPONENT` can carry no
  contract, so from another crate Creusot knows neither their value nor their
  type invariant. Level 3 uses `Amount::from_units(0)`.
- **Logic items need `#[cfg(creusot)]` on imports.** On stable, `#[logic]`
  expands to nothing, so `use money_creusot::raw::{ceil_div, pow10_spec}` does
  not resolve and the stable build fails. Imports and re-exports of logic
  functions (and of `Precision`, whose methods are all logic) carry
  `#[cfg(creusot)]` in both crates, as the guide recommends for Creusot-only
  code. This qualifies B9: the money core needs no `cfg`, but any crate that
  imports another crate's logic functions does.
- **rustfmt** reformats a multi-line `#[ensures]` inside a `macro_rules!` arm to
  a deeper indent on the first run and only reaches a fixed point on the second
  (B4 caveat; cosmetic).

Build mechanics:

- Contracts cross the crate boundary as metadata: `cargo creusot` writes one
  `.cmeta` file per crate under `target/creusot/debug/build/<crate>/<hash>/out/`
  (`libmoney_creusot-….cmeta`, `libcompose_amount-….cmeta`, also for
  `creusot-std`). Only workspace members are proved; `money-creusot` is compiled
  for its metadata and verified separately by `make verify-creusot`.
- Wall time for levels 2 and 3 on macOS arm64: clean (`target/`, `verif/` and
  certificates deleted, `--no-cache`) **32 s**, of which about 20 s is compiling
  dependencies; after a comment-only edit in level 3, only `compose-facility` is
  re-checked by rustc, but why3find re-runs all 89 files: **7.7 s** with
  `--no-cache`, **0.7 s** with the why3find cache. Level 1 adds 21 s clean
  before part A, 33 s after.
- One `why3find.proofs/` per workspace (not per crate): 89 certificate files
  for levels 2 and 3, plus level 1's 22. A full run after removing an item
  leaves its certificate behind (11 stale files appeared during development);
  I deleted the directory and regenerated it. After the M1 cycle,
  a full run re-searched three unchanged level 1 goals and recorded different
  proof trees, another reason for CI to use `--replay` (B6).

### Part A: the 128-bit `mul_div` (P8)

`LOW_64`, `TOP_BIT`, `mul_wide`, `div_wide` and `mul_div` are copied into
`money-creusot/src/raw.rs`. Executable code is identical to the reference:
with ghost lines (`proof_assert!`, `snapshot!`) and contracts stripped, the
three functions diff clean against `cala-money/src/raw.rs`. The five P8 unit
tests were copied too (14 tests in the crate, all pass on stable).

**How Creusot 0.15 models bit operations** (found before writing proofs): in
normal (integer) mode, `&`, `|`, `<<` and `>>` on `u128` translate to
`UInt128.bw_and`, `bw_or`, `shl` and `shr`, which the Why3 prelude
(`creusot/int.coma`, module `UInt128`) declares as **uninterpreted functions**,
with no axioms. Rung 1 therefore cannot work in principle. The attribute
`#[bitwise_proof]` exists (the handoff's guess was right) and switches a
function to module `UInt128BW`, where `u128` is Why3's `BV128` and the
operations are real bit-vector operations. The guide does not document it;
`creusot-std`'s `lib.rs` and Creusot's own tests (`tests/should_succeed/bitvectors/`)
do.

**Rung reached: 2 (bridging lemmas, proved).** Trusted items: **none**.

| Function | Result | Note |
|---|---|---|
| `mul_wide` | proved (rung 2) | Contract `result.0@ * 2^128 + result.1@ == a@ * b@`. Rung 1 left 10 of 17 goals open. Uses `lemma_split_64` (`x == (x >> 64) * 2^64 + (x & LOW_64)`, both parts `<= LOW_64`) and `lemma_join_64` (`lo \| (hi << 64) == lo + hi * 2^64` for 64-bit `lo`, `hi`), both `#[bitwise_proof]`, plus `lemma_wide_identity` over `Int` (Lean's `wide_identity`, proved by the SMT solvers directly) and 5 `proof_assert!`s |
| `div_wide` | proved (rung 2) | The handoff's contract. Loop invariant from the Lean proof, with the top bits of `low` kept as the `u128` value `low >> (128 - i)` instead of `low / 2^(128-i)` over `Int`: `quot * den + rem == high * 2^i + (low >> (128 - i))`, `rem < den`, `quot < 2^i`, `i <= 128`. Bit-vector lemmas: `lemma_shift_step` (one more bit of `low`), `lemma_shift_ends` (`low >> 128 == 0`, `low >> 0 == low`), `lemma_shift_in` (the `rem` update, with and without carry), `lemma_shift_quot` (the `quot` update and `\|= 1`). Integer lemmas: `pow2(127)`, `pow2(128)` as literals (CVC5 unfolds the recursive definition, 0.14 s), `pow2` positive and monotone. The carry branch (`rem + (u128::MAX - den) + 1`) needed no special lemma, only the `Int` facts asserted with 3 ghost snapshots; 17 `proof_assert!`s in the loop body in total |
| `mul_div` | proved | The handoff's contract (the `mul_div_64` contract on `u128`), proved from the contracts of `mul_wide` and `div_wide` with no annotations. `p8_split_conserves` (split conservation, as `p7_split_conserves`) also proved with no new lemma |

What worked and what did not with `#[bitwise_proof]`:

- Lemmas whose statement mixes bit-vectors and `Int` (`(x & LOW_64)@ == x@ % 2^64`)
  were **not proved**: in bit-vector mode `@` becomes a bv-to-int conversion,
  which the solvers did not handle in the time limits.
- Lemmas stated as `u128` equalities that use only `+`, `*` and comparisons
  besides the bit operations were proved at once. Integer mode then interprets
  `+` and `*` on `u128` through its in-bounds axioms, which turns each equality
  into an `Int` fact. This is the pattern to reuse.
- The logic lemma is proved in bit-vector mode but used from integer mode, where
  the bit operations are the uninterpreted symbols; the same statement is read
  in both theories.
- Matching the executable temporaries (`127 - i` computed by the program) with
  the logic term `127u32 - i` inside a shift took explicit stepping-stone
  assertions. That was most of the `div_wide` effort.

Time: part A took about 2 hours, against the 1.5-day timebox: `mul_wide` about
40 minutes, `div_wide` about an hour, `mul_div` none. Clean `make verify-creusot`
(level 1, 37 files, `--no-cache`): 33 s.

### Totals

| | Level 1 `money-creusot` | Level 2 `compose-amount` | Level 3 `compose-facility` |
|---|---|---|---|
| Certificate files | 37 | 79 | 10 |
| Leaf goals | — | 220 | 68 |
| Clean run (`--no-cache`) | 33 s | 32 s for levels 2 and 3 together | (with level 2) |
| Rerun after a level 3 edit | — | 7.7 s with `--no-cache`, 0.7 s cached (levels 2 and 3) | (with level 2) |
| Spec and proof lines added in this addendum | ≈ 200 for P8 (8 lemmas, contracts, ghost code), around 57 lines of executable code; part B changes are a few lines | ≈ 190, of which ≈ 45 are hand-written `PartialEq`/`Ord`/`DeepModel` impls | ≈ 125 (D3 and D4 lemmas ≈ 55) |

Line counts are approximate (counted by hand, excluding tests, including the
doc comments on lemmas).

### Corrections to handoff section 13

- 13.3: the uncommitted changes were not a rustfmt reformat of `src/raw.rs` (that
  file was clean and already formatted). They were `Cargo.lock` (stable cargo
  adding `source`/`checksum` lines, see B9) and one certificate left at `null`
  by my own planted-bug positive control in the spike. Both were mine.
- 13.6 M1: level 1 does not pass when `checked_add` loses its `ensures`;
  level 1's own callers fail.
- 13.6 G4: impls do not inherit a trait method's contract; each impl restates it.
- 13.7: rung 1 cannot succeed for any code using `&`, `|`, `<<`, `>>`, because
  integer mode treats them as uninterpreted. The attribute is `#[bitwise_proof]`,
  as guessed.
- 13.5 B9 ("no `cfg` switches"): true for `money-creusot`, but a crate that
  imports another crate's logic functions needs `#[cfg(creusot)]` on those
  imports.
- 13.6 (sketch) `#[logic] pub fn value(self) -> Int { pearlite! { self.units@ } }`
  works as written, and plain `#[logic]` is already opaque outside its module;
  no extra attribute was needed for G6.

### My view: Creusot as the single contract-based prover

**Yes, technically viable; the deciding question is the licence, not the
proofs.** All three questions came back positive: the hardest code in the core
(P8's bit-level long division) is proved without trusted lemmas, proofs compose
across crates through opaque contracts and generic types, and the annotated
file builds as an ordinary `no_std` crate on stable. The cost is friction, not a
blocker: hand-written std trait impls around `PhantomData`, a helper trait for
trait-level contracts, `#[cfg(creusot)]` on logic imports, `--replay` in CI
because certificates churn, and a nightly-pinned verifier. What could still
rule it out is B5: `creusot-std` is LGPL-2.1-or-later and fails the repo's
`cargo deny` policy, and it would be a dependency of the production crate.
That needs a decision on the licence (or a check that only its proc macros reach
the built artifact) before Creusot is adopted.

## Addendum 2: errlanes rejection chain

A follow-up to the addendum above, in `verification/creusot-errlanes`: two
crates that return `errlanes` 0.24.0 rejections instead of `Option`, with
`creusot-std` declared only under `cfg(creusot)`. Two questions:

- **a. Does errlanes need Creusot code for a rejection chain to verify? For
  precise contracts, yes, in `errlanes-derive`.** A chain through `derive(Lift)`
  or `compose` verifies today, but the generated `From` impl has no contract, so
  a caller can prove *when* a rejection happens and not *which* one. Creusot
  does not allow `extern_spec!` on an item of the crate being verified, so the
  contract has to be emitted by the derive (or the `From` written by hand). The
  conversions inside errlanes itself (`?` into `Fail`, `.lift()`) can be
  specified from outside with `extern_spec!`; nothing has to change in errlanes
  for those, but the specs are then assumed.
- **b. Can it be compiled with no Creusot in the release binary? Yes.** A stable
  release build compiles no `creusot-std`, `cargo tree` does not list it, and
  the repo's `cargo deny` licence check passes on the workspace.
- **c. Can lane preservation be proved (added after a and b)? Yes for
  synchronous code.** Partial lifts, `narrow_rejected()`, lane widening through
  `?` and fault pass-through all verify, with contracts that name the lane and,
  in the `Rejected` lane, the rejection. Creusot does not support `async fn`,
  so a service function has to be an unverified async shell around a verified
  synchronous core.

### The chain

Level 1 is `checked_add(a, b) -> Result<Money, MoneyRejection>` with a contract
that names each variant. Level 2 propagates it five ways:

| | Function | Conversion | Result |
|---|---|---|---|
| R1 | `total_due` | `?` through the `From` that `derive(Lift)` generates | proved, but only `Err(_) => <some failure condition holds>`; the contract cannot name the variant |
| R2 | `post` | `?` through the `From` that `compose` generates | proved, same limit as R1 |
| R3 | `settle` | `?` through a hand-written `From` with an `ensures` (the body `derive(Lift)` generates, copied) | proved, variant-precise: `Err(TotalOverflow)` exactly when level 1 returned `Overflow`. The `From` contract itself is proved, not trusted |
| R4 | `settle_fail` | `?` from a bare rejection into `Fail<SettlementRejection, lanes!(Fatal)>` | proved, variant-precise, and `Err(_) => false` for the fault lanes. Rests on assumed contracts for errlanes |
| R5 | `settle_lift` | `.lift()` | proved, as R4; the `Fatal` lane that `.lift()` enables is proved unreachable because the lift is total. Rests on assumed contracts for errlanes |

`make -C verification verify-creusot-errlanes`: `Proved (15 files)` with the
lane functions below; clean `--no-cache` run about 90 s.

Mutation checks (each reverted afterwards):

| Mutation | Expected | Seen |
|---|---|---|
| R1: drop the overflow disjunct from `Err(_)` | `total_due` fails | fails |
| Swap a variant in the body of the hand-written `From` | `from` fails | fails |
| R3: `Closed => open` | `settle` fails | fails |
| R4, R5: `WrongCurrency` when currencies are equal | both fail | both fail |
| R4, R5: add `ensures(false)` | both fail (the assumed contracts are not contradictory) | both fail; the other 7 files still prove |

### Lane preservation, narrowing and partial lifts

The contracts here say which lane a failure is in and, in the `Rejected` lane,
which rejection. They say nothing about the payload of a fault (`facility/src/lanes.rs`).

| | Function | What it uses | Proved |
|---|---|---|---|
| L1 | `add_within_limit` | a partial lift (`Unmapped = MoneyRejection`) through `.lift()` | the mapped case is `Rejected(LimitRejection::Overflow)` exactly on overflow; the unmapped case is `Fatal` exactly on a currency mismatch; nothing else |
| L2 | `add_or_fatal` | `narrow_rejected()` on a bare rejection, then `?` into `Fault<lanes!(Fatal)>` | every failure is `Fatal`, exactly when the addition rejects |
| L3 | `settle_or_fatal` | `narrow_rejected()` on a `Fail` | the three rejections become `Fatal` |
| L4 | `settle_wide` | `?` from `Fail<_, lanes!(Fatal)>` into `Fail<_, lanes!(Transient, Fatal)>` | the rejection is unchanged; no `Transient` or `Fatal` appears |
| L5 | `accrue` | takes `loaded: Result<Money, Fault<lanes!(Transient, Fatal)>>` (standing for an IO result), then `?` twice | a `Transient` input gives a `Transient` result, a `Fatal` gives a `Fatal`; otherwise the only failures are the two rejections of the addition, by name |

The partial lift for L1 is a hand-written `Lift<MoneyRejection>` impl with an
`ensures`, proved by Creusot. `#[lift(Source, unhandled = fatal)]` generates
that impl without a contract, so E3 below applies to partial lifts as well.

Mutation checks on L1–L5: a wrong lane or condition in each contract (five
mutations, one run) and `ensures(false)` on all five (one run). In both runs
each of the five functions fails and the other ten files still prove.

**Async.** Creusot 0.15 does not translate `async fn`: "async is not yet
supported", even for a body with no `.await`. A contract on an `async fn`
crashes the tool (an internal assertion while translating the contract). What works is an async shell
in a `#[trusted]` module that does the IO and calls a verified synchronous
function with the results (`facility/src/service.rs`: `accrue_interest` calls
`accrue`). The shell itself is not verified.

### How contracts in errlanes would reach a consumer

- Contracts are attributes in the source, and a published crate is source, so
  publishing errlanes with annotations behind `cfg(creusot)` publishes the
  contracts.
- `cargo creusot` compiles every dependency with its own compiler and
  `--cfg=creusot`. A dependency that links `creusot-std` is translated and its
  contracts exported for dependents (a `.cmeta` file under `target/creusot`);
  one that does not is compiled as plain Rust (`creusot-rustc/src/main.rs`).
  In this spike `creusot-std`, `errlanes-money` and `errlanes-facility` have a
  `.cmeta`; `errlanes` does not.
- A consumer does not re-prove a dependency (part C: level 2 is not re-proved
  when level 3 is checked). The proof certificates (`why3find.proofs/`) are
  needed only by errlanes' own CI, and need not be in the published package.
- The consumer's Creusot must match: `cargo creusot` replaces `creusot-std`
  with its own copy, so errlanes and its consumers have to agree on one
  `creusot-std` version. I have not tested a published annotated dependency.

### What is trusted or assumed

- **`#[trusted]` modules.** `money/src/rejection.rs` and
  `facility/src/rejection.rs` are marked `#[trusted]` for Creusot, so everything
  the errlanes derives generate there is not verified: `Display`, `Error`,
  `code()`, `level()`, the `*Code` enums and their std derives, the code
  catalogue consts, and the `From` impls of `derive(Lift)` and `compose`.
- **Assumed contracts for errlanes** (`facility/src/errlanes_spec.rs`, 16
  contracts, 201 lines with comments). For R4 and R5: `Classify::classify` for
  a bare rejection, the blanket `IntoLanes::into_lanes`, the blanket
  `Lift::lift` for a total `From`, `From<W> for Fail<D, M>`, and
  `ResultExt::lift`. For L1–L5: `IntoLanes` for `Fatal`, `Transient`, `Denied`
  and `Fault<L>`, `From<W> for Fault<M>`, `ResultExt::narrow_rejected` and the
  three impls behind it, and lane widening for two of the 19 profile pairs. I
  wrote them from reading `carrier.rs`, `classify.rs`, `fail.rs` and
  `result_ext.rs`; they are not checked against that source.
- **`#[trusted]` async shell.** `facility/src/service.rs`.
- Not covered: the `Denied` lane in a function (only its conversion contracts
  exist), `narrow_transient`, `narrow_denied`, `rejected()`, `Classify`
  wrappers for foreign errors, the other 17 widening pairs, the `Fault` to
  `Fault` widenings, and payload-carrying variants.

### What the errlanes derives hit under Creusot 0.15

| | Problem | Worked around here by | Fix in errlanes |
|---|---|---|---|
| E1 | `derive(Rejection)` emits `impl RejectionCode { const CODES = ... }` that reads the private const `__errlanes_code_parts_*`. Creusot: "Cannot make ... transparent ... as it would call a less-visible item" | putting the type in a `#[trusted]` module | emit the helper consts with the visibility of the type, or mark the generated items `#[trusted]` under `cfg(creusot)` |
| E2 | The std `derive(PartialEq)` on the generated `*Code` enum does not type check: Creusot's contract for `eq` needs `DeepModel` | a hand-written `DeepModel` per code enum, behind `cfg(creusot)` | emit that impl under `cfg(creusot)` |
| E3 | The generated `From` impls (`derive(Lift)`, `compose`) have no contract, and `extern_spec!` is refused on local items | writing `From` by hand with an `ensures` (R3) | emit `#[cfg_attr(creusot, ensures(...))]` on the generated `From`. The mapping is already in the derive's input, and R3 shows Creusot proves the generated body against it, including the `match never {}` arm |
| E4 | The derives emit unqualified `#[derive(Clone, PartialEq, ...)]`, which is ambiguous next to `use creusot_std::prelude::*` | importing the macros by name | emit `::core::clone::Clone` etc. |
| E5 | errlanes' own conversions have no contracts | `extern_spec!` in the consuming crate | ship those specs (in errlanes behind `cfg(creusot)`, or in a small companion crate) |

E1 hides whatever comes after it: with the module trusted I could not see
whether the generated `Hash`, `Display` or `Error` impls would verify.

### Keeping creusot-std out of normal builds

| | Check | Result |
|---|---|---|
| N1 | `creusot-std` under `[target.'cfg(creusot)'.dependencies]` resolves under `cargo creusot` | yes |
| N2 | Stable `cargo build --release` compiles `creusot-std` | no |
| N3 | `cargo tree -e all` on stable lists `creusot-std` | no (positive control: it lists `errlanes`) |
| N4 | `cargo deny check licenses` with the repo's `deny.toml` | `licenses ok`. For comparison B5: `money-creusot`, with a normal dependency, is rejected |
| N5 | Build, test, clippy `-D warnings`, fmt on Rust 1.100.0 | pass (`check-creusot-stable` now includes this workspace) |
| N6 | The release rlibs mention Creusot | only the directory name in source paths, one doc comment and the cfg name; no `creusot_std` symbol |
| N7 | `Cargo.lock` | still lists `creusot-std` and `creusot-std-proc`, because a lockfile covers every target. Tools that read the lockfile without evaluating targets would still report them |

What it costs in the source:

- Every contract is `#[cfg_attr(creusot, ensures(...))]` and every other use of
  `creusot_std` needs `#[cfg(creusot)]`. This spike has no loop invariants,
  `proof_assert!` or `snapshot!`; those would each need the same gating, which I
  did not test. A local wrapper macro could hide the `cfg_attr`.
- rustfmt formats inside `cfg_attr(creusot, ensures(...))`, and the proofs
  still pass after formatting.
- N4 is the observed result with this repo's `deny.toml`, which lists the
  targets to check. I did not test a `cargo deny` configuration without a
  target list.

### Effect on my view

The licence was the open question in the addendum above. N1–N5 remove it for
normal builds: `creusot-std` can be a verification-only dependency, at the price
of `cfg_attr` on every annotation. For errlanes, the money layer needs nothing
from it beyond the workarounds above, and contracts stay precise as long as each
conversion carries a contract. Making `derive(Lift)` and `compose` emit that
contract (E3) is the one change that matters; E1, E2 and E4 remove workarounds.
