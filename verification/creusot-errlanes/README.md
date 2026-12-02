# creusot-errlanes

Follow-up spike to the Creusot addendum. Two questions:

- **a.** Can a rejection chain built with `errlanes` (`derive(Rejection)`,
  `derive(Lift)`, `compose`, `Fail`) carry Creusot contracts, and does errlanes
  itself need Creusot code for that?
- **b.** Can such a crate be compiled with no `creusot-std` in a normal build?

Short answers: **b. yes**, and **a. yes for contracts that say when a rejection
happens; contracts that say which rejection comes out need the conversion to
carry a contract**, which the errlanes derives do not emit today. Details are in
`verification/REPORT.md`, "Addendum 2: errlanes rejection chain".

| Crate | Contents |
|---|---|
| `money/` (`errlanes-money`) | `MoneyRejection` (`derive(Rejection)`), `checked_add` returning `Result<Money, MoneyRejection>` |
| `facility/` (`errlanes-facility`) | `FacilityRejection` (`derive(Lift)`), `LedgerRejection` (`compose`), `SettlementRejection` (hand-written `From` with a contract), `LimitRejection` (hand-written partial `Lift`), and R1–R5 and L1–L5 below |

| | Function | Conversion | Contract can name the rejection? |
|---|---|---|---|
| R1 | `total_due` | `?` through `derive(Lift)`'s `From` | no |
| R2 | `post` | `?` through `compose`'s `From` | no |
| R3 | `settle` | `?` through a `From` with a contract | yes |
| R4 | `settle_fail` | `?` from a bare rejection into `Fail<_, lanes!(Fatal)>` | yes, given contracts for errlanes |
| R5 | `settle_lift` | `.lift()` | yes, given contracts for errlanes |

Lane preservation (`facility/src/lanes.rs`). The contracts name the lane and,
in the `Rejected` lane, the rejection; they say nothing about a fault's payload.

| | Function | What it uses |
|---|---|---|
| L1 | `add_within_limit` | a partial lift: the unmapped case goes to `Fatal` |
| L2 | `add_or_fatal` | `narrow_rejected()` on a bare rejection |
| L3 | `settle_or_fatal` | `narrow_rejected()` on a `Fail` |
| L4 | `settle_wide` | `?` widening `lanes!(Fatal)` to `lanes!(Transient, Fatal)` |
| L5 | `accrue` | a fault passed in keeps its lane; otherwise only named rejections |

`facility/src/service.rs` is an async shell that calls `accrue`. Creusot 0.15
does not support `async fn`, so that module is `#[trusted]` and not verified.

`facility/src/errlanes_spec.rs` holds the 16 contracts that R4, R5 and L1–L5
assume for errlanes' own conversions. They are not proved against the errlanes
source.

This directory is one Cargo workspace with two members, outside the root
workspace. It uses errlanes 0.24.0 from crates.io, the version the root
workspace locks.

## Run

```sh
make -C verification verify-creusot-errlanes          # expect: Proved (15 files)
make -C verification check-creusot-stable             # build, test, clippy, fmt on stable Rust
make -C verification check-creusot-errlanes-release   # no creusot-std in a release build; licences ok
```

## How creusot-std stays out of normal builds

- `creusot-std` is declared under `[target.'cfg(creusot)'.dependencies]`. Only
  `cargo creusot` sets `cfg(creusot)`.
- Every contract is `#[cfg_attr(creusot, ensures(...))]`, and every other use of
  `creusot_std` is behind `#[cfg(creusot)]`.
- `Cargo.lock` still lists `creusot-std`, because a lockfile covers every
  target. `cargo tree`, the build and `cargo deny` (with the repo's `deny.toml`)
  do not see it.

## What the errlanes derives need under Creusot 0.15

Worked around in this spike from the consuming crate:

- The rejection types live in a module marked `#[trusted]` for Creusot.
  `derive(Rejection)` emits a public `CODES` const that reads a private helper
  const, which Creusot rejects.
- Each generated `*Code` enum needs a hand-written `DeepModel` impl, because its
  derived `PartialEq` must type check against Creusot's contract for `eq`.
- `creusot_std::prelude::*` cannot be glob-imported next to the derives; the
  macros are imported by name.
