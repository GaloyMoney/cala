//! Additions and subtractions that decide exactly whether they fit.
//!
//! `SignedDecimal::checked_add` promises that an `Err(Overflow)` means the sum
//! does not fit, but not that an `Ok` means it does in the sense of
//! [`step_ok`](crate::spec::step_ok): a coarse operand may be too large to
//! widen even when the difference fits. These helpers check each operand at the
//! finer exponent first, so their result is `Ok` exactly when `step_ok` holds.
//! That is what lets a constructor establish an invariant stated with
//! `step_ok`, and lets an accessor use it to prove its own `checked_add` or
//! `checked_sub` cannot fail.

use cala_money::{MoneyRejection, SignedDecimal};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use cala_money::spec::max_int;
#[cfg(creusot)]
use creusot_std::macros::*;

/// The finer of two exponents.
#[cfg_attr(creusot, ensures(result@ == max_int(a.exponent_log(), b.exponent_log())))]
fn finer(a: SignedDecimal, b: SignedDecimal) -> u8 {
    if a.exponent() >= b.exponent() {
        a.exponent()
    } else {
        b.exponent()
    }
}

/// Whether `x` is representable at `exponent`, for an exponent at least as fine
/// as its own and at most 38.
#[cfg_attr(creusot, requires(x.exponent_log() <= exponent@ && exponent@ <= 38))]
#[cfg_attr(creusot, ensures(result == rep(x.value38(), exponent@)))]
fn fits_at(x: SignedDecimal, exponent: u8) -> bool {
    proof_assert!({
        x.lemma_invariant();
        lemma_rep_at(x.magnitude_log(), exponent@);
        true
    });
    match x.rescale_exact(exponent) {
        Ok(_r) => {
            proof_assert!({
                _r.lemma_invariant();
                lemma_rep_self(_r.magnitude_log());
                true
            });
            true
        }
        Err(_) => false,
    }
}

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
    let exponent = finer(a, b);
    if !fits_at(a, exponent) || !fits_at(b, exponent) {
        return Err(MoneyRejection::Overflow);
    }
    match a.checked_add(b) {
        Ok(r) => {
            proof_assert!({
                r.lemma_invariant();
                lemma_rep_self(r.magnitude_log());
                true
            });
            Ok(r)
        }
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
    let exponent = finer(a, b);
    if !fits_at(a, exponent) || !fits_at(b, exponent) {
        return Err(MoneyRejection::Overflow);
    }
    match a.checked_sub(b) {
        Ok(r) => {
            proof_assert!({
                r.lemma_invariant();
                lemma_rep_self(r.magnitude_log());
                true
            });
            Ok(r)
        }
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
