# Verification of `cala-ledger-kernel`

`cala-ledger-kernel` holds the rules that decide whether money is right: the
double-entry check and the arithmetic of a balance. They carry contracts for
the [Creusot](https://github.com/creusot-rs/creusot) verifier (v0.15.0) and are
proved for **all inputs**, against the contracts of `cala-money`
(`cala-money/VERIFICATION.md`), across the crate boundary. The conventions are
the same as `cala-money`'s.

Nothing here affects a normal build. `cfg(creusot)` is set only by
`cargo creusot`; without it every contract attribute disappears and
`creusot-std` (LGPL-2.1-or-later) is not compiled or linked.

## The specification model

Every amount is a `SignedDecimal`, specified by `value38` (its value times
`10^38`) and its exponent, as in `cala-money`.

**Double entry** (`legs.rs`). `net38(legs, currency, layer)` is the sum, over
the legs of that currency and layer, of `+units.value38()` for a credit and
`-units.value38()` for a debit. Currencies and layers are compared by their
deep models (the enum discriminants), which is what `==` on them means.

**Balance** (`balance.rs`). `total(layer, direction)` is the stored total
(`Debit` is `dr`, `Credit` is `cr`). From it: `net38(layer, direction)`
(`cr - dr` for `Credit`, `dr - cr` for `Debit`), `available38` (the net of the
layer plus the nets below it, in the order `net(E) + (net(P) + net(S))`), and
`cumulative_dr38` / `cumulative_cr38` (the totals from `Settled` up).

**Representability** (`spec.rs`). `rep(v38, e)` holds when
`|v38| <= u128::MAX * 10^(38 - e)`: the value fits in 128 bits of units at
exponent `e`. `step_ok(a, ea, b, eb)` holds when `a`, `b` and `a + b` are all
representable at the finer exponent `max(ea, eb)`. The lemma
`lemma_add_overflows` proves that `step_ok` is **exactly** the negation of
`cala-money`'s `SignedDecimal::add_overflows`, so `step_ok` holds exactly when
`checked_add` (or `checked_sub` with `-b`) succeeds.

**The invariant of `Balance`** (`balance_ok`, the listed computations; the
fallback bound of the handoff was not needed). A `Balance` exists only if every
computation an accessor performs fits, in the order the accessors perform it:

1. for each layer, `cr - dr`;
2. `net(Pending) + net(Settled)`, then `net(Encumbrance) +` that result;
3. `dr(Settled) + dr(Pending)`, then `+ dr(Encumbrance)`; the same for `cr`.

All of it is stated in logic from the six totals' `value38` and exponents: an
intermediate result's value and exponent are known (the exact sum, at the finer
exponent). The `Debit` direction of steps 1 and 2 negates both operands, and
`rep` is symmetric under negation, so it fits exactly when the `Credit`
direction does; only `Credit` is listed.

### How a total accessor is proved

`SignedDecimal::checked_add` promises `Err(Overflow) ==> add_overflows` but not
`Ok ==> !add_overflows`, so an `Ok` result alone cannot establish the
invariant. `fit_add` / `fit_sub` (`fit.rs`) therefore check each operand at the
finer exponent with `rescale_exact`, whose `Overflow` contract is exactly
"the widened units do not fit", and then perform the operation. Their result is
`Ok` exactly when `step_ok` holds. `try_new` runs every computation of the
invariant through them, so its `Err(Overflow)` is exactly the invariant
failing; `try_apply` and `try_diff` build their result through `try_new`.

The accessors call `total_add` / `total_sub`, private helpers whose
precondition is `step_ok` (from the invariant). With `lemma_add_overflows`, the
`Err` arm of their `checked_add` / `checked_sub` contradicts the callee's
contract, which is what proves it dead. The accessors have no `requires`, no
panic and no `#[trusted]`.

Outside `cala-money`'s `decimal.rs`, the logic accessors of `SignedDecimal`
(`negative_log`, `magnitude_log`) are opaque, so the type invariant
(`exponent <= 38`) cannot be read from the fields. `cala-money` provides
`SignedDecimal::lemma_invariant` for this, and the kernel calls it.

## Proved and assumed

**No contract is assumed.** Every item that carries a contract is proved, and
every `#[trusted]` item carries none. `tests/creusot_trust.rs` enforces this in
the normal test suite.

Trusted items, all without contracts:

| Item | Why |
|---|---|
| `Balance::ZERO` | Creusot cannot expose a constant built from private fields. Proofs use `Balance::zero()`, which has a contract. |

Not part of the Creusot run (behind cargo features, which `cargo creusot` does
not enable): the `serde`, `sqlx`, `strum` and `schemars` derives on
`DebitOrCredit` and `Layer`. In a normal build both enums use the standard
`PartialEq` derive (and `Hash` for `Layer`); under Creusot `PartialEq` is
written by hand against a `DeepModel` and proved. Kernel code branches on them
with `match`, so no proof depends on `PartialEq`.

## What is proved

| Function | Contract | Status |
|---|---|---|
| `check_balanced(legs)` | `Ok` ⇒ `net38 == 0` for every currency and layer; `Unbalanced { c, l, d }` ⇒ `d.value38() == net38(legs, c, l) != 0` (first unbalanced group in leg order); `Overflow` carries no claim | proved |
| `Balance::zero()` | every total has `value38 == 0` and exponent 0 | proved |
| `Balance::try_new(six totals)` | `Ok(b)` ⇒ each total of `b` is the input (same value, same exponent); `Err(Overflow)` exactly when `balance_ok` fails | proved |
| `dr(layer)`, `cr(layer)` | the stored total, unchanged | proved |
| `net(layer, direction)` | `value38 == net38(layer, direction)`, exponent the finer of the layer's two; total | proved |
| `available(layer, direction)` | `value38 == available38(layer, direction)`; total | proved |
| `cumulative_dr(layer)`, `cumulative_cr(layer)` | `value38 ==` the matching logic function; total | proved |
| `exceeds(layer, direction, limit)` | `result == (available38 > limit.value38())` | proved |
| `try_apply(layer, direction, units)` | `Ok(b)`: the named total is `old + units` at the exponent `checked_add` gives, the other five unchanged; `Err(Overflow)` exactly when that addition overflows or the result fails the invariant | proved |
| `try_diff(since)` | `Ok(b)`: each total is `self - since` at the finer exponent; `Err(Overflow)` ⇒ a subtraction overflows or the result fails the invariant | proved |
| `fit_add`, `fit_sub` (private) | `Ok` exactly when `step_ok` holds, with the exact result | proved |
| `total_add`, `total_sub` (private, `requires step_ok`) | the exact result; total | proved |
| `lemma_rep_at`, `lemma_rep_aligned`, `lemma_rep_self`, `lemma_add_overflows`, `lemma_absent_group` | see `spec.rs`, `legs.rs` | proved |

Totals: 48 certificate files for the kernel (1322 in `why3find.proofs/` with
`cala-money`'s). A run of `make creusot-prove` for both crates with
`verif/`, `.why3find/` and `target/creusot/` deleted (certificates kept) took
4 min 16 s on an Apple M-series laptop under load from another Creusot run.

## Mutation checks

Each mutation was applied, `make creusot-prove` run, the failure recorded, and
the change reverted. A caller is checked against its callee's contract, not
its body, so each failure is at the mutated function or the contract it breaks.

| | Mutation | Failed goal |
|---|---|---|
| 1 | `check_balanced`: a debit adds its units instead of subtracting | `vc_group_total` (19/20): the running total no longer matches `net38` |
| 2 | `check_balanced`: legs grouped by currency only, ignoring the layer | `vc_same_group` (15/21): the grouping helper no longer meets its contract |
| 3 | `Balance::net`: operands swapped for `Credit` | `vc_net` (9/10) |
| 4 | `Balance::available`: the `Encumbrance` case leaves out `Pending` | `vc_available` (11/13) |
| 5 | `Balance::try_apply`: a `Debit` on `Settled` is written to `cr` | `vc_try_apply` (27/31) |
| 6 | `Balance::try_new`: the `+ dr(Encumbrance)` step is not checked | `vc_totals_fit` (38/39): the check no longer decides the invariant, so `try_new` cannot establish it |
| 6b | (added) the same step also dropped from the invariant | `vc_cumulative_dr` (7/8): the accessor that performs it can no longer prove its `Err` arm dead |

With a type invariant, an unchecked computation in the constructor is caught
where the invariant is established (6). The accessor's proof fails once the
invariant no longer guarantees the computation (6b). The milestone 0 gate
showed the same pair: removing the constructor's check failed
`GatePair::try_new`; removing the invariant failed `GatePair::net`.

## Running it

```sh
make creusot-prove    # search for proofs, updating why3find.proofs/
make creusot-replay   # check the committed proofs only
nix build .#cala-money-creusot -L   # what CI runs (.github/workflows/creusot.yml)
```

Both make targets run `cargo creusot` on the packages under
`[workspace.metadata.creusot] default-members` (`cala-money`,
`cala-ledger-kernel`). `cargo creusot` rewrites `Cargo.lock`; run
`git checkout Cargo.lock` before committing. See `cala-money/VERIFICATION.md`
for the prover configuration, the why3find cache and how to see open goals.

## Limits

- The proofs rest on Creusot, Why3 and the SMT solvers, on Creusot's
  specifications of the standard library, and on `cala-money`'s contracts.
- The keyed folds (`SnapshotFold`, `DeltaAccumulator`) and everything in
  `cala-ledger` are not proved; they call the proved per-balance step.
