# Verification of `cala-core`

Everything in `cala-core` is proved by Creusot; nothing unproved belongs here.
The graph module's proofs rest on nine assumed contracts of the standard
library; see "The membership graph".

`cala-core` holds the rules that decide whether money is right: the
double-entry check, the arithmetic of a balance, and the rules of the
account-set membership graph. They carry contracts for
the [Creusot](https://github.com/creusot-rs/creusot) verifier (v0.15.0) and are
proved for **all inputs**, against the contracts of `cala-units`
(`cala-units/VERIFICATION.md`), across the crate boundary. The conventions are
the same as `cala-units`'s.

Nothing here affects a normal build. `cfg(creusot)` is set only by
`cargo creusot`; without it every contract attribute disappears and
`creusot-std` (LGPL-2.1-or-later) is not compiled or linked.

## The specification model

Every amount is a signed floating value, `SignedDecimal` of `cala-units`,
specified by `value38` (its value times `10^38`) and its stored exponent
(`max(0, scale)`), as in `cala-units`.

**Double entry** (`legs.rs`). `net38(legs, currency, layer)` is the sum, over
the legs of that currency and layer, of `+units.value38()` for a credit and
`-units.value38()` for a debit. Currencies and layers are compared by their
deep models (the enum discriminants), which is what `==` on them means.

**Totals and balances** (`totals.rs`). A *total* is a running sum of debits or
of credits on one layer; a *balance* is one net value derived from totals.
`BalanceTotals<C>` holds the six totals of one balance in one currency `C`, and
`NetBalances<C>` is those totals seen from an account's normal side.

`total(layer, direction)` is the stored total (`Debit` is `dr`, `Credit` is
`cr`). From it: `net38(layer, direction)` (`cr - dr` for `Credit`, `dr - cr`
for `Debit`), `available38` (the net of the layer plus the nets below it, in
the order `net(E) + (net(P) + net(S))`), and `cumulative_dr38` /
`cumulative_cr38` (the totals from `Settled` up).

**Currency.** `C` is any `cala_units::Currency`: a static one
(`BalanceTotals<Usd>`), or the default `AnyCurrency`, where the code is a
stored value. The currency is stored once for all six totals, so they cannot
differ. Every accessor returns a `Quantity<C, SignedDecimal>` (money in
that currency). An operation that takes a second value (`try_apply`,
`try_add`, `try_diff`) returns `UnitMismatch` exactly when the codes differ;
with a static
currency that cannot happen, and mixing two currencies does not compile. The
arithmetic and the invariant do not depend on `C`, so each contract is proved
once for every currency.

**Representability** (`spec.rs`). `rep(v38, e)` holds when
`|v38| <= u128::MAX * 10^(38 - e)`: the value fits in 128 bits of units at
exponent `e`. `step_ok(a, ea, b, eb)` holds when `a`, `b` and `a + b` are all
representable at the finer exponent `max(ea, eb)`. The lemma
`lemma_add_overflows` proves that `step_ok` is **exactly** the negation of
`cala-units`'s `add_overflows` (stated over the stored units and exponents),
so `step_ok` holds exactly when `FixedPoint::checked_add` (or `checked_sub` with
`-b`) succeeds.

**The invariant of `BalanceTotals`** (`balance_ok`, the listed computations;
the fallback bound of the handoff was not needed). A `BalanceTotals` exists
only if every computation an accessor performs fits, in the order the
accessors perform it:

1. for each layer, `cr - dr`;
2. `net(Pending) + net(Settled)`, then `net(Encumbrance) +` that result;
3. `dr(Settled) + dr(Pending)`, then `+ dr(Encumbrance)`; the same for `cr`.

All of it is stated in logic from the six totals' `value38` and exponents: an
intermediate result's value and exponent are known (the exact sum, at the finer
exponent). The `Debit` direction of steps 1 and 2 negates both operands, and
`rep` is symmetric under negation, so it fits exactly when the `Credit`
direction does; only `Credit` is listed.

### How a total accessor is proved

`FixedPoint::checked_add` and `checked_sub` state their overflow exactly:
`Err(Overflow)` ⇒ `add_overflows`, and `Ok` ⇒ `!add_overflows`. `fit_add` /
`fit_sub` (`fit.rs`) apply `lemma_add_overflows` to that contract, so their
result is `Ok` exactly when `step_ok` holds; they perform no check of their
own. `try_new` runs every computation of the invariant through them, so its
`Err(Overflow)` is exactly the invariant failing; `try_apply`, `try_add` and
`try_diff` build their result through `try_new`.

The accessors call `total_add` / `total_sub`, private helpers whose
precondition is `step_ok` (from the invariant). With `lemma_add_overflows`, the
`Err` arm of their `checked_add` / `checked_sub` contradicts the callee's
contract, which is what proves it dead. The accessors have no `requires`, no
panic and no `#[trusted]`.

`NetBalances<C>` adds no arithmetic. It pairs the totals with a normal side and
its accessors return the same proved values with the direction filled in, so a
caller that wants an account's balances never names a direction or handles an
error.

Outside `cala-units`'s `decimal.rs`, the logic accessors of `FixedPoint`
(`units_log`, `exponent_log`, `negative_log`) are opaque, so the type invariant
(stored exponent `max(0, scale) <= 38`) cannot be read from the fields.
`cala-units` provides `FixedPoint::lemma_invariant` for this, and `cala-core` calls
it; it also gives the exponent of a sum, `max` of the operands' exponents.

### Rejection types

Each function returns only the rejections it can produce (the types are
`cala-units`'s, see its `VERIFICATION.md`):

| Returns | Functions |
|---|---|
| `Overflow` | `BalanceTotals::try_new` |
| `UnitMismatch` | `try_into_static` |
| `QuantityRejection` (UnitMismatch, Overflow) | `try_apply`, `try_add`, `try_diff` |
| `LegsRejection` (Unbalanced, Overflow) | `check_balanced` |

`LegsRejection` is defined in `error.rs` with the errlanes derive
(`#[rejection(creusot)]`). Its `Overflow` case holds the `Overflow` the failed
addition returned.

## Proved and assumed

Every item of this crate that carries a contract is proved, and every
`#[trusted]` item carries none. `tests/creusot_trust.rs` enforces this in the
normal test suite. `cala-core` has no `#[trusted]` item.

**Nine contracts of the standard library are assumed, not proved.** They are
used only by the graph module and are listed under "The membership graph"
below. The balance and double-entry proofs do not depend on them.

Not part of the Creusot run (behind cargo features, which `cargo creusot` does
not enable): the `serde`, `sqlx`, `strum` and `schemars` derives on
`DebitOrCredit` and `Layer`, and the `serde` implementation of
`BalanceTotals`. Reading totals with `serde` goes through `try_new`, so stored
totals that fail the invariant are rejected; that is tested, not proved.
`PartialEq` on `BalanceTotals`, `NetBalances` and `LegsRejection` exists only in a normal build. In a normal build both enums use the standard
`PartialEq` derive (and `Hash` for `Layer`); under Creusot `PartialEq` is
written by hand against a `DeepModel` and proved. The crate's code branches on them
with `match`, so no proof depends on `PartialEq`.

## What is proved

| Function | Contract | Status |
|---|---|---|
| `check_balanced(legs)` | `Ok` ⇒ `net38 == 0` for every currency and layer; `Unbalanced { c, l, d }` ⇒ `d.value38() == net38(legs, c, l) != 0` (first unbalanced group in leg order); `Overflow` carries no claim | proved |
| `BalanceTotals::zero(currency)` | the currency is the one given; every total has `value38 == 0` and exponent 0 | proved |
| `BalanceTotals::try_new(currency, six totals)` | `Ok(b)` ⇒ the currency and each total of `b` are the inputs (same value, same exponent); `Err(Overflow)` exactly when `balance_ok` fails | proved |
| `currency()` | the code of the stored currency | proved |
| `dr(layer)`, `cr(layer)` | the stored total, unchanged, in the totals' currency | proved |
| `cumulative_dr(layer)`, `cumulative_cr(layer)` | `value38 ==` the matching logic function, in the totals' currency; total | proved |
| `layer(layer)`, `cumulative_layer(layer)` | a `LayerTotals` whose `debit` and `credit` are `dr` / `cr` (or `cumulative_dr` / `cumulative_cr`) of the layer, with the same contracts | proved |
| `normalized(side)` | a `NetBalances` of these totals and that side | proved |
| `try_apply(layer, direction, amount)` | `Ok(b)`: same currency; the named total is `old + amount` at the exponent `checked_add` gives; the other five unchanged. `UnitMismatch` exactly when the amount's code differs. `Err(Overflow)` exactly when the codes match and that addition overflows or the result fails the invariant | proved |
| `try_add(other)` | `Ok(b)`: same currency; each total is `self + other` at the finer exponent. `UnitMismatch` exactly when the codes differ. `Err(Overflow)` ⇒ the codes match and an addition overflows or the result fails the invariant | proved |
| `try_diff(since)` | as `try_add`, with each total `self - since` | proved |
| `into_any()` | the same six totals; the runtime currency is the code of `C` | proved |
| `try_into_static::<S>()` | `Ok(b)` ⇒ the same six totals; `UnitMismatch` exactly when the code is not `S::CODE` | proved |
| `NetBalances::net(layer)`, `settled()`, `pending()`, `encumbrance()` | `value38 == net38(layer, side)`, exponent the finer of the layer's two, in the totals' currency; total | proved |
| `NetBalances::available(layer)` | `value38 == available38(layer, side)`, in the totals' currency; total | proved |
| `NetBalances::exceeds(layer, limit)` | `result == (available38(layer, side) > limit.value38())` | proved |
| `NetBalances::totals()`, `normal_side()` | the stored values | proved |
| `fit_add`, `fit_sub` (private) | `Ok` exactly when `step_ok` holds, with the exact result | proved |
| `total_add`, `total_sub` (private, `requires step_ok`) | the exact result; total | proved |
| `lemma_rep_aligned`, `lemma_add_overflows`, `lemma_absent_group` | see `spec.rs`, `legs.rs` | proved |

The account scale ceiling check is `cala_units::FixedPoint::fits_scale`, proved in
`cala-units` (its `VERIFICATION.md`); the ledger calls it directly.

Totals: 228 certificate files for `cala-core`, 145 of them for the graph
module (1562 in `why3find.proofs/` with `cala-units`'s 1334).

## The membership graph

`graph/` holds the rules of the account-set membership graph, generic over
the identifier type; there is no mapping from identifiers to indices. The
edges are a sequence, `existing` followed by `proposed`, and a path is a
non-empty sequence of edge indices, so an edge listed twice gives two paths.
The definitions are in `graph/spec.rs`.

### `check_set_memberships`

Each result is returned exactly in its case. The cases exclude one another,
so the table reads both ways.

| Result | Proved to hold |
|---|---|
| `Ok(())` | no cycle; at most one path between any two sets; no account in a set in two ways; no path longer than `max_depth` |
| `Cycle { proposed: i }` | the graph has a cycle; `proposed[i]` is a self-loop or its member reaches its container; no earlier proposed edge is |
| `StoredCycle` | the graph has a cycle; no proposed edge is a self-loop or has its member reach its container |
| `DuplicatePath` | no cycle; two paths join the same sets, or an account is in a set in two ways |
| `DepthExceeded { proposed: i, depth }` | no cycle, no duplicate; `depth` is the longest path with the proposed edges up to and including `i`, and exceeds `max_depth`; with the proposed edges before `i` no path is longer than `max_depth` |
| `StoredDepthExceeded { depth }` | no cycle, no duplicate; `depth` is the longest path of the existing edges alone, and exceeds `max_depth` |

The contract holds when `existing.len() + proposed.len() <= usize::MAX`.
Slices of identifiers that take memory cannot be longer. For zero-sized
identifiers the function returns `StoredCycle` without checking; that case is
outside the contract.

`DepthExceeded` reports the depth at the named edge, as the ledger did before,
not the depth of the whole batch.

How it is proved:

- **Kahn's traversal.** The count kept for a node is exactly the number of
  edges into it that were not followed yet. A node is reached when its count is
  zero, so its depth is final then and every edge leads to a greater depth:
  the depths are a rank, and a ranked graph has no cycle. When the traversal
  stops short, every node it did not reach has an edge from another such node;
  following those back for more steps than there are edges repeats an edge,
  which is a cycle. The traversal is therefore complete exactly when the graph
  has no cycle, its order is topological, and its greatest depth is the length
  of the longest path.
- **Unique paths.** Edges are taken container by container in topological
  order. The proof keeps, for every pair (a set above, a set), the path that
  put it there, and shows that every path ending with a taken edge is the one
  recorded. A set found twice above another has two paths; when every edge is
  taken and none was, paths are unique.
- **Cycle attribution.** The search from a member to its container is exact:
  every node waiting to be visited has a path from the start, and when none is
  left the visited nodes are closed under the edges.
- **Depth attribution.** A graph with fewer proposed edges is no deeper, which
  justifies the binary search.

### The stored graph

A `SetGraph` is described by what its accessors return: `parents(n)`,
`children(n)` and `meta(n)`. Its edges are the pairs `(c, m)` with `c` listed
in `parents(m)`. The type's invariant is that the two indexes agree: `c` is
in `parents(m)` exactly when `m` is in `children(c)`. The definitions are in
`graph/set_spec.rs`.

| Function | Proved to hold |
|---|---|
| `SetGraph::from_nodes(rows)` | `parents(n)` is the parents named by the rows of `n`, in row order; `children(n)` is the sets whose rows name `n`, in row order; `meta(n)` is the meta of the last row of `n`, `None` when it has none |
| `SetGraph::empty()` | every list is empty; no set has a meta |
| `parents`, `children`, `meta`, `len`, `is_empty` | the stored list, meta or count |
| `edges_connected_to(seeds)` | no edge is returned twice; `(c, m)` is returned exactly when it is an edge and `c` or `m` is in the component of an end of a seed |
| `GraphView::parents(n)`, `meta(n)` | the base graph's answer when it has one, else the overlay's |

Two sets are in the same component when a walk joins them: a sequence of sets,
each joined to the next by an edge taken in either direction. A set is in its
own component, so the ends of a seed that has no edge count.

`edges_connected_to` is proved as a closed-set argument. Every set waiting to
be visited is in a seed's component. When none waits, the visited sets hold
the ends of every seed and both ends of every edge they hold one end of, so
they are exactly those components, and every edge at a visited set was taken.
An edge is skipped at its second end only when its first end, already visited,
took it.

### The walks up from an account

A climb from a list of starting sets is a sequence of integers: the position
of a start, then, for each step up, the position of the container taken in
`parents` of the set it leaves. A set is above the starts when a climb ends at
it. Two climbs are the same only when they take the same entries, so a set
listed twice gives two climbs. For an account, the starts are its direct sets
in seed order (`direct_of`). The definitions are in `graph/expand_spec.rs`.

| Function | Proved to hold |
|---|---|
| `expand_ancestors(seeds, view, group)` | `None` exactly when, for some account, a set above its direct sets has no meta. `Some`: for every account, `kept` lists, each once, exactly the sets above its direct sets (those included) whose meta is of `group`; `strict` lists, each once, exactly those of them that are not lazy. Order is not specified |
| `has_duplicate_account_paths(proposed, existing, view)` | `Some(false)` exactly when, for every account, every set above its direct sets has a meta and no two climbs end at the same set. `Some(true)` implies some account has two climbs to one set. `None` implies some account has a set above it without a meta. When both hold, either is returned |
| `lock_pairs(strict, accounts, keys)` | the result increases strictly (sorted, no pair twice); `(n, key)` is in it exactly when some entry `i`, below both lengths, has `keys[i] == key` and `n` in the list of `accounts[i]` |

How they are proved:

- **`expand_ancestors`** is a closed-set argument per account: every set in
  the queue is above the starts, and when the queue is empty the visited sets
  hold the starts and the parents of every set they hold.
- **`has_duplicate_account_paths`** does not skip a set it has seen, so every
  entry of the queue stands for one climb. The proof keeps that climb for each
  entry and the climb recorded for each reached set, and shows that every
  climb either is the one recorded for its set or begins with a climb in the
  queue. A set taken off the queue that was reached before has two climbs.
  When the queue is empty every climb is the one recorded for its set.
- **`lock_pairs`**: the pairs collected are the specified ones; sorting keeps
  them, and de-duplication of a sorted list leaves it strictly increasing.
- **The loop over accounts** uses Creusot's contract for iterating a
  `HashMap`: every key is produced. The result does not depend on the order.

### Termination

Every loop of the graph module has a variant, and it is proved to decrease.
The searches (`traverse`, `reaches`, `edges_connected_to`, the two account
walks) measure the nodes of a finite set that they have not visited yet: the
nodes counted, the members of the edges, the sets that have a list, or the
sets that have a meta.

A whole function cannot be declared terminating when it calls a `HashMap` or
`HashSet` operation, or `==` on a generic identifier: Creusot rejects the call
("called program function ... in program (terminates) context"), because
those contracts do not say the operation returns, and whether it does depends
on the identifier's `Hash` and `Eq`. So termination is proved loop by loop,
given that each call returns. `copy_of`, which calls neither, is declared
terminating and proved.

### Assumed contracts of the standard library

Creusot 0.15.0 gives `HashMap` and `HashSet` a logical view (a finite map or
set over the keys' models) and specifies iteration, `contains` and `clone`,
but not creation, lookup or insertion. `src/std_spec.rs` states those. Each
says that the operation acts on the view as the finite-map or finite-set
operation of the same name, as Creusot's own contracts do for `FMap` and
`FSet`. They are at the same level of trust as Creusot's contracts for `Vec`.

| Operation | Assumed |
|---|---|
| `HashMap::new` | the map is empty |
| `HashMap::insert` | the view gains the key with the value; the result is the previous value |
| `HashMap::get` | the result is the view's value for the key |
| `HashMap::get_mut` | as `get`; writing through the reference updates that key only |
| `HashMap::len` | the number of keys of the view |
| `HashSet::new` | the set is empty |
| `HashSet::insert` | the view gains the value; the result says whether it was absent |
| `[T]::sort_unstable` | the result is a permutation of the input, in the order of the models |
| `Vec::dedup` | no two neighbours are equal; the result is a subsequence of the input and holds a copy of each of its elements |

Keys are compared through their models: an identifier's `==` and hash must
agree with its `DeepModel`, which is Creusot's contract for `PartialEq`.
`sort_unstable` and `dedup` are used only by `lock_pairs`.

### Mutation checks

Each was applied, the function proved again, the failure recorded, and the
change reverted.

| | Mutation | Failed goal |
|---|---|---|
| 1 | the cycle branch is never taken (`if false`) | `vc_check_set_memberships`: the duplicate-path pass requires a graph without a cycle |
| 2 | the depth limit is off by one (`> max_depth + 1`) | `vc_check_set_memberships` (46/47): `Ok` no longer implies the depth bound |
| 3 | a set found twice above another is not rejected | `vc_append_new` (36/38) |
| 4 | `Cycle` names proposed edge 0 instead of the one found | `vc_check_set_memberships` (46/47) |
| 5 | `edges_connected_to` does not walk down to the children | `vc_edges_connected_to` (191/192) |
| 6 | the account walk keeps a set that is not of the group (`\|\| !meta.lazy`) | `vc_sets_above` (89/90) |
| 7 | the duplicate-path walk does not check that a set is known | `vc_reaches_twice` (55/56) |
| 8 | (added) `from_nodes` lists the parent under the set in `children` | `vc_from_nodes` (39/40) |
| 9 | (added) `lock_pairs` does not de-duplicate | `vc_lock_pairs` (43/44) |
| 10 | (added) the duplicate-path walk goes on past a set reached twice | `vc_reaches_twice` (64/65) |

## Mutation checks

Each mutation was applied, `make creusot-prove` run, the failure recorded, and
the change reverted. A caller is checked against its callee's contract, not
its body, so each failure is at the mutated function or the contract it breaks.

| | Mutation | Failed goal |
|---|---|---|
| 1 | `check_balanced`: a debit adds its units instead of subtracting | `vc_group_total` (19/20): the running total no longer matches `net38` |
| 2 | `check_balanced`: legs grouped by currency only, ignoring the layer | `vc_same_group` (15/21): the grouping helper no longer meets its contract |
| 3 | the net of a layer: operands swapped for `Credit` | `vc_net_value` (9/10) |
| 4 | the available balance: the `Encumbrance` case leaves out `Pending` | `vc_available_value` (11/13) |
| 5 | `try_apply`: a `Debit` on `Settled` is written to `cr` | `vc_try_apply` (35/39) |
| 6 | `try_new`: the `+ dr(Encumbrance)` step is not checked | `vc_totals_fit` (38/39): the check no longer decides the invariant, so `try_new` cannot establish it |
| 6b | (added) the same step also dropped from the invariant | `vc_cumulative_dr` (6/7): the accessor that performs it can no longer prove its `Err` arm dead |
| 7 | `try_apply` skips the currency check | `vc_try_apply` (30/43) |
| 8 | `try_add` skips the currency check | `vc_try_add` (44/52) |

Mutations 3 to 8 were re-run on the generic `BalanceTotals<C>`. Mutations 1,
2, 7 and 8 were run again after the rejection types were split, and failed at
the same goals.

With a type invariant, an unchecked computation in the constructor is caught
where the invariant is established (6). The accessor's proof fails once the
invariant no longer guarantees the computation (6b). The milestone 0 gate
showed the same pair: removing the constructor's check failed
`GatePair::try_new`; removing the invariant failed `GatePair::net`.

## Running it

```sh
make creusot-prove    # search for proofs, updating why3find.proofs/
make creusot-replay   # check the committed proofs only
nix build .#cala-units-creusot -L   # what CI runs (.github/workflows/creusot.yml)
```

Both make targets run `cargo creusot` on the packages under
`[workspace.metadata.creusot] default-members` (`cala-units`,
`cala-core`). `cargo creusot` rewrites `Cargo.lock`; run
`git checkout Cargo.lock` before committing. See `cala-units/VERIFICATION.md`
for the prover configuration, the why3find cache and how to see open goals.

## Limits

- The proofs rest on Creusot, Why3 and the SMT solvers, on Creusot's
  specifications of the standard library, and on `cala-units`'s contracts.
- The graph proofs also rest on the nine assumed contracts above.
- Termination of the graph functions is proved loop by loop, not as a
  property of each function; see "Termination".
- The contracts of the walks are stated over what a `SetGraph` or a
  `GraphView` returns. That a view built by the ledger holds the rows of the
  database is the ledger's concern and is not proved.
- The ledger's adapter (`cala-ledger/src/account_set/graph_validation.rs`,
  `graph_cache.rs`) is not proved: it converts identifiers and maps the
  results to the ledger's rejections and faults.
- The keyed folds (`SnapshotFold`, `DeltaAccumulator`) and everything in
  `cala-ledger` are not proved; they call the proved per-balance step.
