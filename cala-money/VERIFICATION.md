# Verification of `cala-money`

`cala-money` carries contracts for the [Creusot](https://github.com/creusot-rs/creusot)
verifier (v0.15.0). This file is the guide to what is proved and how to run
it. It follows the conventions of `errlanes/VERIFICATION.md` in es-entity#314.

## Toolchain gates (milestone 0)

| Gate | Result |
|---|---|
| 1. A loop invariant, `variant`, `proof_assert!` and `snapshot!` written under `cfg(creusot)`-only dependencies | **Variant 1 worked**: the attributes as written (`#[cfg_attr(creusot, invariant(..))]`, `#[cfg_attr(creusot, variant(..))]` on the loop), with the enclosing function carrying `#[cfg_attr(creusot, ensures(..))]`. The `feature(stmt_expr_attributes, proc_macro_hygiene)` variant was not needed. `proof_assert!` is a local no-op macro in normal builds; the `let` that holds a `snapshot!` carries `#[cfg(creusot)]`. Changing the invariant to a false one, and changing the `proof_assert!` to a false statement, each made the proof fail (`Goal Coma.vc_count_up: ✘`). Build, test, clippy `--all-features -D warnings` and `fmt --check` passed on stable. `count_up` was then deleted. |
| 2. No Creusot in a normal build | `cargo tree -p cala-money -e all --prefix none \| grep -i creusot` prints nothing (positive control: the same tree lists `errlanes`). |
| 3. One rejection, proved | `checked_add(u128, u128) -> Result<u128, MoneyRejection>` with a contract naming `Overflow` verified with `#[rejection(creusot)]` on the enum and no `#[trusted]` module. Deleted afterwards. |

Gate 1 detail: the loop's `variant` import is reported as unused by rustc
(the enclosing contract consumes the attribute by name) yet the build fails
without it, so the import carries `#[allow(unused_imports)]`.

## errlanes pin

errlanes with Creusot support is not released. The workspace pins the head of
es-entity#314 (`d3786856fadcffc7ac9a33efb8f85146d18da42f`). Approach A, a
`[patch.crates-io]` section, does not work: the branch's crates are versioned
`0.24.1-dev`, a pre-release does not satisfy the `^0.24.0` requirement `job`
and `obix` place on `es-entity`, and cargo reports every patch as unused.
Approach B is in use: `errlanes` is a workspace dependency from the git commit,
used only by `cala-money`. The rest of the workspace reaches the released
errlanes through `es-entity`, so the lockfile holds two copies.

## Running it

```sh
make creusot-prove    # search for proofs, updating why3find.proofs/
make creusot-replay   # check the committed proofs only
nix build .#cala-money-creusot -L   # what CI runs (creusot.yml)
```

Both make targets enter `nix develop .#creusot` and run `cargo creusot`.
`cargo creusot` rewrites `Cargo.lock`; run `git checkout Cargo.lock` before
committing. To see the open goals of a failing function:

```sh
nix develop .#creusot -c cargo creusot --why3find-arg=-X
```
