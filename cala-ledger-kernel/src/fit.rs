//! Additions and subtractions stated in terms of [`step_ok`](crate::spec::step_ok).
//!
//! `SignedDecimal::checked_add` and `checked_sub` overflow exactly when
//! `add_overflows` holds, and `lemma_add_overflows` shows that is exactly the
//! failure of `step_ok`. These helpers apply the lemma once, so their callers
//! reason with `step_ok` alone: a constructor establishes an invariant stated
//! with it, and an accessor uses the invariant to prove its own addition or
//! subtraction cannot fail.

use cala_money::{MoneyRejection, SignedDecimal};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use cala_money::spec::max_int;
#[cfg(creusot)]
use creusot_std::macros::*;

/// `a + b`, `Ok` exactly when [`step_ok`](crate::spec::step_ok) holds.
#[cfg_attr(creusot, ensures(match result {
    Ok(r) => r.value38() == a.value38() + b.value38()
        && r.exponent_log() == max_int(a.exponent_log(), b.exponent_log())
        && step_ok(a.value38(), a.exponent_log(), b.value38(), b.exponent_log()),
    Err(MoneyRejection::Overflow) =>
        !step_ok(a.value38(), a.exponent_log(), b.value38(), b.exponent_log()),
    Err(_) => false,
}))]
pub(crate) fn fit_add(a: SignedDecimal, b: SignedDecimal) -> Result<SignedDecimal, MoneyRejection> {
    proof_assert!({
        a.lemma_invariant();
        b.lemma_invariant();
        lemma_add_overflows(
            a.negative_log(),
            a.magnitude_log(),
            b.negative_log(),
            b.magnitude_log(),
        );
        true
    });
    match a.checked_add(b) {
        Ok(r) => Ok(r),
        Err(_) => Err(MoneyRejection::Overflow),
    }
}

/// `a - b`, `Ok` exactly when [`step_ok`](crate::spec::step_ok) holds for `a`
/// and `-b`.
#[cfg_attr(creusot, ensures(match result {
    Ok(r) => r.value38() == a.value38() - b.value38()
        && r.exponent_log() == max_int(a.exponent_log(), b.exponent_log())
        && step_ok(a.value38(), a.exponent_log(), -b.value38(), b.exponent_log()),
    Err(MoneyRejection::Overflow) =>
        !step_ok(a.value38(), a.exponent_log(), -b.value38(), b.exponent_log()),
    Err(_) => false,
}))]
pub(crate) fn fit_sub(a: SignedDecimal, b: SignedDecimal) -> Result<SignedDecimal, MoneyRejection> {
    proof_assert!({
        a.lemma_invariant();
        b.lemma_invariant();
        lemma_add_overflows(
            a.negative_log(),
            a.magnitude_log(),
            !b.negative_log() && b.magnitude_log().units_log() != 0,
            b.magnitude_log(),
        );
        true
    });
    match a.checked_sub(b) {
        Ok(r) => Ok(r),
        Err(_) => Err(MoneyRejection::Overflow),
    }
}

/// `a + b` for a sum known to fit. Total: the precondition says `checked_add`
/// cannot overflow, which is what proves the `Err` arm dead.
#[cfg_attr(creusot, requires(step_ok(a.value38(), a.exponent_log(), b.value38(), b.exponent_log())))]
#[cfg_attr(creusot, ensures(result.value38() == a.value38() + b.value38()
    && result.exponent_log() == max_int(a.exponent_log(), b.exponent_log())))]
pub(crate) fn total_add(a: SignedDecimal, b: SignedDecimal) -> SignedDecimal {
    proof_assert!({
        a.lemma_invariant();
        b.lemma_invariant();
        lemma_add_overflows(
            a.negative_log(),
            a.magnitude_log(),
            b.negative_log(),
            b.magnitude_log(),
        );
        true
    });
    match a.checked_add(b) {
        Ok(sum) => sum,
        // Proved unreachable by the precondition.
        Err(_) => SignedDecimal::zero(),
    }
}

/// `a - b` for a difference known to fit. Total, as [`total_add`].
#[cfg_attr(creusot, requires(step_ok(a.value38(), a.exponent_log(), -b.value38(), b.exponent_log())))]
#[cfg_attr(creusot, ensures(result.value38() == a.value38() - b.value38()
    && result.exponent_log() == max_int(a.exponent_log(), b.exponent_log())))]
pub(crate) fn total_sub(a: SignedDecimal, b: SignedDecimal) -> SignedDecimal {
    proof_assert!({
        a.lemma_invariant();
        b.lemma_invariant();
        lemma_add_overflows(
            a.negative_log(),
            a.magnitude_log(),
            !b.negative_log() && b.magnitude_log().units_log() != 0,
            b.magnitude_log(),
        );
        true
    });
    match a.checked_sub(b) {
        Ok(difference) => difference,
        // Proved unreachable by the precondition.
        Err(_) => SignedDecimal::zero(),
    }
}
