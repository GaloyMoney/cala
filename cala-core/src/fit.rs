//! Additions and subtractions stated in terms of [`step_ok`](crate::spec::step_ok).
//!
//! `FixedPoint::checked_add` and `checked_sub` on signed floating values overflow
//! exactly when `add_overflows` holds, and `lemma_add_overflows` shows that is
//! exactly the failure of `step_ok`. These helpers apply the lemma once, so
//! their callers reason with `step_ok` alone: a constructor establishes an
//! invariant stated with it, and an accessor uses the invariant to prove its
//! own addition or subtraction cannot fail.

// The `Ok` arms carry proof steps, which a normal build erases.
#![allow(clippy::needless_match)]

use cala_units::{Overflow, SignedDecimal};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use cala_units::spec::max_int;
#[cfg(creusot)]
use creusot_std::macros::*;

/// A signed total, with its scale on the instance.
pub(crate) type Total = SignedDecimal;

/// `a + b`, `Ok` exactly when [`step_ok`](crate::spec::step_ok) holds.
#[cfg_attr(creusot, ensures(match result {
    Ok(r) => r.value38() == a.value38() + b.value38()
        && r.exponent_log() == max_int(a.exponent_log(), b.exponent_log())
        && step_ok(a.value38(), a.exponent_log(), b.value38(), b.exponent_log()),
    Err(_) => !step_ok(a.value38(), a.exponent_log(), b.value38(), b.exponent_log()),
}))]
pub(crate) fn fit_add(a: Total, b: Total) -> Result<Total, Overflow> {
    proof_assert!({
        a.lemma_invariant();
        b.lemma_invariant();
        lemma_add_overflows(
            a.negative_log(),
            a.units_log(),
            a.exponent_log(),
            b.negative_log(),
            b.units_log(),
            b.exponent_log(),
        );
        true
    });
    match a.checked_add(b) {
        Ok(r) => {
            proof_assert!(<Total as cala_units::Addend<
                cala_units::AnyScale,
                cala_units::Signed,
            >>::sum_log(b, a, Ok(r)));
            proof_assert!(r.value38() == a.value38() + b.value38());
            proof_assert!(!cala_units::add_overflows(
                a.negative_log(),
                cala_units::spec::aligned(a.units_log(), a.exponent_log(), b.exponent_log()),
                b.negative_log(),
                cala_units::spec::aligned(b.units_log(), b.exponent_log(), a.exponent_log())
            ));
            proof_assert!({
                a.lemma_invariant();
                b.lemma_invariant();
                lemma_add_overflows(
                    a.negative_log(),
                    a.units_log(),
                    a.exponent_log(),
                    b.negative_log(),
                    b.units_log(),
                    b.exponent_log(),
                );
                step_ok(a.value38(), a.exponent_log(), b.value38(), b.exponent_log())
            });
            proof_assert!({
                r.lemma_invariant();
                r.exponent_log() == max_int(a.exponent_log(), b.exponent_log())
            });
            Ok(r)
        }
        Err(e) => Err(e),
    }
}

/// `a - b`, `Ok` exactly when [`step_ok`](crate::spec::step_ok) holds for `a`
/// and `-b`.
#[cfg_attr(creusot, ensures(match result {
    Ok(r) => r.value38() == a.value38() - b.value38()
        && r.exponent_log() == max_int(a.exponent_log(), b.exponent_log())
        && step_ok(a.value38(), a.exponent_log(), -b.value38(), b.exponent_log()),
    Err(_) => !step_ok(a.value38(), a.exponent_log(), -b.value38(), b.exponent_log()),
}))]
pub(crate) fn fit_sub(a: Total, b: Total) -> Result<Total, Overflow> {
    proof_assert!({
        a.lemma_invariant();
        b.lemma_invariant();
        lemma_add_overflows(
            a.negative_log(),
            a.units_log(),
            a.exponent_log(),
            !b.negative_log() && b.units_log() != 0,
            b.units_log(),
            b.exponent_log(),
        );
        true
    });
    match a.checked_sub(b) {
        Ok(r) => {
            proof_assert!(<Total as cala_units::Subtrahend<
                cala_units::AnyScale,
                cala_units::Signed,
            >>::difference_log(b, a, Ok(r)));
            proof_assert!(r.value38() == a.value38() - b.value38());
            proof_assert!(!cala_units::add_overflows(
                a.negative_log(),
                cala_units::spec::aligned(a.units_log(), a.exponent_log(), b.exponent_log()),
                !b.negative_log() && b.units_log() != 0,
                cala_units::spec::aligned(b.units_log(), b.exponent_log(), a.exponent_log())
            ));
            proof_assert!({
                a.lemma_invariant();
                b.lemma_invariant();
                lemma_add_overflows(
                    a.negative_log(),
                    a.units_log(),
                    a.exponent_log(),
                    !b.negative_log() && b.units_log() != 0,
                    b.units_log(),
                    b.exponent_log(),
                );
                step_ok(
                    a.value38(),
                    a.exponent_log(),
                    -b.value38(),
                    b.exponent_log(),
                )
            });
            proof_assert!({
                r.lemma_invariant();
                r.exponent_log() == max_int(a.exponent_log(), b.exponent_log())
            });
            Ok(r)
        }
        Err(e) => Err(e),
    }
}

/// `a + b` for a sum known to fit. Total: the precondition says `checked_add`
/// cannot overflow, which is what proves the `Err` arm dead.
#[cfg_attr(creusot, requires(step_ok(a.value38(), a.exponent_log(), b.value38(), b.exponent_log())))]
#[cfg_attr(creusot, ensures(result.value38() == a.value38() + b.value38()
    && result.exponent_log() == max_int(a.exponent_log(), b.exponent_log())))]
pub(crate) fn total_add(a: Total, b: Total) -> Total {
    match fit_add(a, b) {
        Ok(sum) => sum,
        // Proved unreachable by the precondition.
        Err(_) => a,
    }
}

/// `a - b` for a difference known to fit. Total, as [`total_add`].
#[cfg_attr(creusot, requires(step_ok(a.value38(), a.exponent_log(), -b.value38(), b.exponent_log())))]
#[cfg_attr(creusot, ensures(result.value38() == a.value38() - b.value38()
    && result.exponent_log() == max_int(a.exponent_log(), b.exponent_log())))]
pub(crate) fn total_sub(a: Total, b: Total) -> Total {
    match fit_sub(a, b) {
        Ok(difference) => difference,
        // Proved unreachable by the precondition.
        Err(_) => a,
    }
}
