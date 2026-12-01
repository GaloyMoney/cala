# creusot-compose

Handoff addendum part C: do Creusot proofs compose across crates and through the
generic `Amount<C, SUB>`? Three levels, so the crate boundary is crossed twice:

| Level | Crate | Depends on | Contents |
|---|---|---|---|
| 1 | `../money-creusot` | `creusot-std` | the raw core (`make verify-creusot`) |
| 2 | `amount/` (`compose-amount`) | level 1 | `Amount<C, SUB>` ported from `cala-money/src/amount.rs`, `AnyAmount`, `PositiveAmount` |
| 3 | `facility/` (`compose-facility`) | level 2 only | toy loan code: `total_due`, `interest_for_period`, `sum_amounts`, `sats_to_msats`, a generic `to_millisats`, `one_less`, and the uncontracted `amount_owed` |

This directory is one Cargo workspace with two members, outside the root
workspace. `Amount::value` is an opaque `#[logic]` function: level 3 sees only
its bounds and the contracts that mention it, never the `units` field.

## Run

From the repository root:

```sh
make verify-creusot                        # level 1
make -C verification verify-creusot-compose   # levels 2 and 3
make -C verification check-creusot-stable  # build, test, clippy, fmt on stable Rust
```

Expected output of `verify-creusot-compose`:

```
Proved (89 files) ✔
```

`cargo creusot` proves only the members of this workspace. It compiles
`money-creusot` for its contract metadata (a `.cmeta` file under
`target/creusot/debug/build/money-creusot/*/out/`) but does not prove it again.

Results, mutation checks and timings are in `verification/REPORT.md`,
"Addendum: Creusot follow-up", part C.
