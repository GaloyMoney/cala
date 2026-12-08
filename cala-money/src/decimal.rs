//! `Decimal` and `SignedDecimal`: decimal values in major units, cala's
//! decimal type.
//!
//! A value is `units / 10^exponent` with `exponent <= 38`. Every contract is
//! stated through `value38`, the value multiplied by `10^38`, which is always a
//! whole number. Two values are equal exactly when their `value38` is equal.

use core::cmp::Ordering;

use crate::{
    DivRejection, DivisionByZero, Inexact, MulRejection, Negative, Overflow, PrecisionTooFine,
    RescaleExactRejection, RescaleRejection, SubRejection, raw, raw::Rounding,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{
    invariant::{Invariant, inv},
    logic::{
        Int,
        ord::{OrdLogic, PartialOrdLogic},
    },
    macros::*,
    model::DeepModel,
};

/// A non-negative decimal value: `units / 10^exponent`, with `exponent <= 38`.
///
/// `Decimal { units: 15, exponent: 1 }` is `1.5`. Values compare by value, so
/// `1.0 == 1`, while the exponent is kept: arithmetic results take the finer
/// exponent of their operands.
#[derive(Clone, Copy, Debug)]
pub struct Decimal {
    units: u128,
    exponent: u8,
}

#[cfg(creusot)]
impl Invariant for Decimal {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { self.exponent_log() <= 38 }
    }
}

#[cfg(creusot)]
impl DeepModel for Decimal {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.value38()
    }
}

#[cfg(creusot)]
impl Decimal {
    /// The units, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn units_log(self) -> Int {
        pearlite! { self.units@ }
    }

    /// The exponent, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= 255)]
    pub fn exponent_log(self) -> Int {
        pearlite! { self.exponent@ }
    }

    /// The value multiplied by `10^38`.
    #[logic(open)]
    pub fn value38(self) -> Int {
        pearlite! { self.units_log() * pow10_spec(38 - self.exponent_log()) }
    }

    /// The finer of two exponents: the exponent of a sum or difference.
    #[logic(open)]
    pub fn max_exponent(self, other: Decimal) -> Int {
        max_int(self.exponent_log(), other.exponent_log())
    }

    /// The units of `self` at the finer exponent of `self` and `other`.
    #[logic(open)]
    pub fn aligned_units(self, other: Decimal) -> Int {
        pearlite! { self.units_log() * pow10_spec(self.max_exponent(other) - self.exponent_log()) }
    }

    /// The aligned units carry the value: `aligned * 10^(38 - max) == value38`.
    #[logic]
    #[requires(self.exponent_log() <= 38 && other.exponent_log() <= 38)]
    #[ensures(self.aligned_units(other) * pow10_spec(38 - self.max_exponent(other)) == self.value38())]
    #[ensures(pow10_spec(38 - self.max_exponent(other)) >= 1)]
    pub fn lemma_aligned_value(self, other: Decimal) {
        lemma_rescale_value(
            self.aligned_units(other),
            self.max_exponent(other),
            self.units_log(),
            self.exponent_log(),
        );
        lemma_pow10_pos(38 - self.max_exponent(other))
    }
}

/// Aligns two values to the finer exponent by widening the coarser one.
/// `None` when the widened units do not fit.
#[cfg_attr(creusot, ensures(match result {
    Some((x, y, e)) => x@ == a.aligned_units(b)
        && y@ == b.aligned_units(a)
        && e@ == a.max_exponent(b),
    None => a.aligned_units(b) > u128::MAX@ || b.aligned_units(a) > u128::MAX@,
}))]
// The `match` is written out, as in `raw`.
#[allow(clippy::manual_map)]
fn align(a: Decimal, b: Decimal) -> Option<(u128, u128, u8)> {
    if a.exponent >= b.exponent {
        // `a.exponent >= b.exponent`: `abs_diff` is the difference.
        match raw::widen(b.units, a.exponent.abs_diff(b.exponent)) {
            Some(y) => Some((a.units, y, a.exponent)),
            None => None,
        }
    } else {
        match raw::widen(a.units, b.exponent.abs_diff(a.exponent)) {
            Some(x) => Some((x, b.units, b.exponent)),
            None => None,
        }
    }
}

/// `(a + b) / 10^exponent` for units already aligned to `exponent`; `None`
/// when the sum does not fit. Kept apart from [`Decimal::checked_add`] so each
/// proof goal stays small.
#[cfg_attr(creusot, requires(exponent@ <= 38))]
#[cfg_attr(creusot, ensures(match result {
    Some(r) => r.units_log() == a@ + b@ && r.exponent_log() == exponent@,
    None => a@ + b@ > u128::MAX@,
}))]
// The `match` is written out, as in `raw`.
#[allow(clippy::manual_map)]
fn add_aligned(a: u128, b: u128, exponent: u8) -> Option<Decimal> {
    match raw::checked_add(a, b) {
        Some(units) => Some(Decimal::from_raw(units, exponent)),
        None => None,
    }
}

/// The units of `a / b` at `exponent` decimal places, rounded as asked. `None`
/// when they do not fit. Kept apart from [`Decimal::checked_div`] so each proof
/// goal stays small.
#[cfg_attr(creusot, requires(exponent@ <= 38 && b.units_log() != 0))]
#[cfg_attr(creusot, ensures(match result {
    Some(q) => q@ == round_div(a.value38() * pow10_spec(exponent@), b.value38(), rounding),
    None => round_div(a.value38() * pow10_spec(exponent@), b.value38(), rounding) > u128::MAX@,
}))]
fn div_units(a: Decimal, b: Decimal, exponent: u8, rounding: Rounding) -> Option<u128> {
    // Both are at most 38, so the sum fits in a `u8`.
    let up = match b.exponent.checked_add(exponent) {
        Some(up) => up,
        None => {
            proof_assert!(false);
            return None;
        }
    };
    proof_assert!({
        lemma_pow10_pos(38 - a.exponent_log());
        lemma_pow10_pos(38 - b.exponent_log());
        lemma_pow10_pos(exponent@);
        lemma_pow10_add(38 - a.exponent_log(), exponent@);
        true
    });
    if up >= a.exponent {
        // a * 10^k / b, with k = b.exponent + exponent - a.exponent.
        let k = up.abs_diff(a.exponent);
        proof_assert!(k@ == b.exponent_log() + exponent@ - a.exponent_log());
        proof_assert!({
            lemma_pow10_add(k@, 38 - b.exponent_log());
            lemma_pow10_pos(k@);
            true
        });
        proof_assert!(
            k@ + (38 - b.exponent_log()) == (38 - a.exponent_log()) + exponent@
        );
        proof_assert!(
            pow10_spec(k@) * pow10_spec(38 - b.exponent_log())
                == pow10_spec(38 - a.exponent_log()) * pow10_spec(exponent@)
        );
        proof_assert!(
            (a.units_log() * pow10_spec(k@)) * pow10_spec(38 - b.exponent_log())
                == a.units_log() * (pow10_spec(k@) * pow10_spec(38 - b.exponent_log()))
        );
        proof_assert!(
            (a.units_log() * pow10_spec(k@)) * pow10_spec(38 - b.exponent_log())
                == a.value38() * pow10_spec(exponent@)
        );
        proof_assert!(a.units_log() * pow10_spec(k@) >= 0);
        proof_assert!({
            lemma_round_div_cancel(
                a.units_log() * pow10_spec(k@),
                b.units_log(),
                pow10_spec(38 - b.exponent_log()),
                rounding,
            );
            true
        });
        proof_assert!(
            round_div(a.value38() * pow10_spec(exponent@), b.value38(), rounding)
                == round_div(a.units_log() * pow10_spec(k@), b.units_log(), rounding)
        );
        raw::div_up(a.units, k, b.units, rounding)
    } else {
        // a / (b * 10^k), with k = a.exponent - b.exponent - exponent.
        let k = a.exponent.abs_diff(up);
        proof_assert!(k@ == a.exponent_log() - b.exponent_log() - exponent@);
        proof_assert!({
            lemma_pow10_add(k@, 38 - a.exponent_log() + exponent@);
            lemma_pow10_pos(k@);
            lemma_pow10_pos(38 - a.exponent_log() + exponent@);
            true
        });
        proof_assert!(
            pow10_spec(38 - a.exponent_log() + exponent@)
                == pow10_spec(38 - a.exponent_log()) * pow10_spec(exponent@)
        );
        proof_assert!(
            a.units_log() * pow10_spec(38 - a.exponent_log() + exponent@)
                == a.units_log() * (pow10_spec(38 - a.exponent_log()) * pow10_spec(exponent@))
        );
        proof_assert!(
            a.units_log() * pow10_spec(38 - a.exponent_log() + exponent@)
                == a.value38() * pow10_spec(exponent@)
        );
        proof_assert!(
            k@ + (38 - a.exponent_log() + exponent@) == 38 - b.exponent_log()
        );
        proof_assert!(
            pow10_spec(k@) * pow10_spec(38 - a.exponent_log() + exponent@)
                == pow10_spec(38 - b.exponent_log())
        );
        proof_assert!(
            (b.units_log() * pow10_spec(k@)) * pow10_spec(38 - a.exponent_log() + exponent@)
                == b.units_log()
                    * (pow10_spec(k@) * pow10_spec(38 - a.exponent_log() + exponent@))
        );
        proof_assert!(
            (b.units_log() * pow10_spec(k@)) * pow10_spec(38 - a.exponent_log() + exponent@)
                == b.value38()
        );
        proof_assert!(b.units_log() * pow10_spec(k@) > 0);
        proof_assert!({
            lemma_round_div_cancel(
                a.units_log(),
                b.units_log() * pow10_spec(k@),
                pow10_spec(38 - a.exponent_log() + exponent@),
                rounding,
            );
            true
        });
        proof_assert!(
            round_div(a.value38() * pow10_spec(exponent@), b.value38(), rounding)
                == round_div(a.units_log(), b.units_log() * pow10_spec(k@), rounding)
        );
        raw::div_down(a.units, b.units, k, rounding)
    }
}

/// The units of `a * num / den` at `exponent` decimal places, rounded as asked.
///
/// The power of ten that moves `a` to `exponent` is folded into `num` when
/// `exponent` is finer than `a`, and into `den` when it is coarser. `None`
/// when the rounded units do not fit, or when that scaled `num` or `den` does
/// not fit.
#[cfg_attr(creusot, requires(exponent@ <= 38 && den@ != 0))]
#[cfg_attr(creusot, ensures(match result {
    Some(q) => q@ == round_div(
        (a.value38() * num@) * pow10_spec(exponent@), den@ * pow10_spec(38), rounding),
    None => round_div(
            (a.value38() * num@) * pow10_spec(exponent@), den@ * pow10_spec(38), rounding)
            > u128::MAX@
        || (exponent@ >= a.exponent_log()
            && num@ * pow10_spec(exponent@ - a.exponent_log()) > u128::MAX@)
        || (exponent@ < a.exponent_log()
            && den@ * pow10_spec(a.exponent_log() - exponent@) > u128::MAX@),
}))]
// The `match` is written out, as in `raw`.
#[allow(clippy::question_mark)]
fn ratio_units(a: Decimal, num: u128, den: u128, exponent: u8, rounding: Rounding) -> Option<u128> {
    proof_assert!({
        lemma_pow10_pos(38);
        lemma_pow10_pos(38 - a.exponent_log());
        lemma_pow10_pos(exponent@);
        pow10_spec(38) >= 1 && pow10_spec(38 - a.exponent_log()) >= 1 && pow10_spec(exponent@) >= 1
    });
    if exponent >= a.exponent {
        // a.units * (num * 10^k) / den, with k = exponent - a.exponent.
        let k = exponent.abs_diff(a.exponent);
        proof_assert!(k@ == exponent@ - a.exponent_log());
        proof_assert!({
            lemma_pow10_add(k@, 38);
            lemma_pow10_add(38 - a.exponent_log(), exponent@);
            pow10_spec(k@) * pow10_spec(38)
                == pow10_spec(38 - a.exponent_log()) * pow10_spec(exponent@)
        });
        let scaled = match raw::widen(num, k) {
            Some(scaled) => scaled,
            None => return None,
        };
        proof_assert!({
            lemma_ratio_scale_up(
                a.units_log(),
                num@,
                pow10_spec(k@),
                pow10_spec(38),
                pow10_spec(38 - a.exponent_log()),
                pow10_spec(exponent@),
            );
            (a.units_log() * scaled@) * pow10_spec(38)
                == (a.value38() * num@) * pow10_spec(exponent@)
        });
        proof_assert!(a.units_log() * scaled@ >= 0);
        proof_assert!({
            lemma_round_div_cancel(a.units_log() * scaled@, den@, pow10_spec(38), rounding);
            round_div(
                (a.units_log() * scaled@) * pow10_spec(38),
                den@ * pow10_spec(38),
                rounding,
            ) == round_div(a.units_log() * scaled@, den@, rounding)
        });
        raw::mul_div(a.units, scaled, den, rounding)
    } else {
        // a.units * num / (den * 10^k), with k = a.exponent - exponent.
        let k = a.exponent.abs_diff(exponent);
        proof_assert!(k@ == a.exponent_log() - exponent@ && 1 <= k@ && k@ <= 38);
        proof_assert!({
            lemma_pow10_add(38 - a.exponent_log(), exponent@);
            lemma_pow10_add(k@, 38 - k@);
            lemma_pow10_pos(38 - k@);
            lemma_pow10_pos(k@);
            pow10_spec(38 - a.exponent_log()) * pow10_spec(exponent@) == pow10_spec(38 - k@)
                && pow10_spec(k@) * pow10_spec(38 - k@) == pow10_spec(38)
                && pow10_spec(38 - k@) >= 1
                && pow10_spec(k@) >= 1
        });
        let scaled = match raw::widen(den, k) {
            Some(scaled) => scaled,
            None => return None,
        };
        proof_assert!({
            lemma_ratio_scale_down(
                a.units_log(),
                num@,
                den@,
                pow10_spec(k@),
                pow10_spec(38 - k@),
                pow10_spec(38 - a.exponent_log()),
                pow10_spec(exponent@),
                pow10_spec(38),
            );
            (a.units_log() * num@) * pow10_spec(38 - k@)
                == (a.value38() * num@) * pow10_spec(exponent@)
                && scaled@ * pow10_spec(38 - k@) == den@ * pow10_spec(38)
        });
        proof_assert!(a.units_log() * num@ >= 0 && scaled@ > 0);
        proof_assert!({
            lemma_round_div_cancel(a.units_log() * num@, scaled@, pow10_spec(38 - k@), rounding);
            round_div(
                (a.units_log() * num@) * pow10_spec(38 - k@),
                scaled@ * pow10_spec(38 - k@),
                rounding,
            ) == round_div(a.units_log() * num@, scaled@, rounding)
        });
        raw::mul_div(a.units, num, scaled, rounding)
    }
}

/// The units of `a * b / 10^(ae + be)` at `exponent` decimal places, rounded as
/// asked. `Overflow` exactly when they do not fit. `PrecisionTooFine` only when
/// `ae + be - exponent > 38`: more than 38 digits would be rounded away and
/// the product is too large for that to be done in one step.
#[cfg_attr(creusot, requires(ae@ <= 38 && be@ <= 38 && exponent@ <= 38))]
#[cfg_attr(creusot, ensures(match result {
    Ok(q) => q@ == round_div(
        (a@ * b@) * pow10_spec(76 - ae@ - be@), pow10_spec(76 - exponent@), rounding),
    Err(MulRejection::Overflow(_)) => round_div(
        (a@ * b@) * pow10_spec(76 - ae@ - be@), pow10_spec(76 - exponent@), rounding)
        > u128::MAX@,
    Err(MulRejection::PrecisionTooFine(_)) => ae@ + be@ - exponent@ > 38,
}))]
fn mul_units(
    a: u128,
    ae: u8,
    b: u128,
    be: u8,
    exponent: u8,
    rounding: Rounding,
) -> Result<u128, MulRejection> {
    // Both are at most 38, so the sum fits in a `u8`.
    let sum = match ae.checked_add(be) {
        Some(sum) => sum,
        None => {
            proof_assert!(false);
            return Err(MulRejection::PrecisionTooFine(PrecisionTooFine));
        }
    };
    proof_assert!({
        lemma_pow10_pos(76 - sum@);
        lemma_pow10_pos(76 - exponent@);
        true
    });
    if exponent >= sum {
        // Exact: a * b * 10^k, with k = exponent - sum.
        let k = exponent.abs_diff(sum);
        proof_assert!(k@ == exponent@ - sum@ && k@ + (76 - exponent@) == 76 - sum@);
        proof_assert!({
            lemma_pow10_add(k@, 76 - exponent@);
            lemma_pow10_pos(k@);
            true
        });
        proof_assert!(pow10_spec(76 - sum@) == pow10_spec(k@) * pow10_spec(76 - exponent@));
        proof_assert!(
            (a@ * b@) * (pow10_spec(k@) * pow10_spec(76 - exponent@))
                == ((a@ * b@) * pow10_spec(k@)) * pow10_spec(76 - exponent@)
        );
        proof_assert!(
            (a@ * b@) * pow10_spec(76 - sum@)
                == ((a@ * b@) * pow10_spec(k@)) * pow10_spec(76 - exponent@)
        );
        proof_assert!((a@ * b@) * pow10_spec(k@) >= 0);
        proof_assert!({
            lemma_round_div_exact(
                (a@ * b@) * pow10_spec(k@),
                pow10_spec(76 - exponent@),
                rounding,
            );
            round_div(
                ((a@ * b@) * pow10_spec(k@)) * pow10_spec(76 - exponent@),
                pow10_spec(76 - exponent@),
                rounding,
            ) == (a@ * b@) * pow10_spec(k@)
        });
        proof_assert!(
            round_div(
                (a@ * b@) * pow10_spec(76 - sum@), pow10_spec(76 - exponent@), rounding)
                == (a@ * b@) * pow10_spec(k@)
        );
        let (high, low) = raw::mul_wide(a, b);
        if high != 0 {
            proof_assert!(a@ * b@ > u128::MAX@);
            proof_assert!({
                lemma_mul_grows(a@ * b@, pow10_spec(k@));
                true
            });
            proof_assert!((a@ * b@) * pow10_spec(k@) >= a@ * b@);
            return Err(MulRejection::Overflow(Overflow));
        }
        match raw::widen(low, k) {
            Some(units) => Ok(units),
            None => Err(MulRejection::Overflow(Overflow)),
        }
    } else {
        // a * b / 10^k, with k = sum - exponent.
        let k = sum.abs_diff(exponent);
        proof_assert!(k@ == sum@ - exponent@ && 1 <= k@ && k@ <= 76);
        proof_assert!({
            lemma_pow10_add(k@, 76 - sum@);
            lemma_pow10_pos(k@);
            lemma_round_div_cancel(a@ * b@, pow10_spec(k@), pow10_spec(76 - sum@), rounding);
            true
        });
        proof_assert!(pow10_spec(76 - exponent@) == pow10_spec(k@) * pow10_spec(76 - sum@));
        proof_assert!(
            round_div(
                (a@ * b@) * pow10_spec(76 - sum@), pow10_spec(76 - exponent@), rounding)
                == round_div(a@ * b@, pow10_spec(k@), rounding)
        );
        match raw::pow10(k) {
            Some(divisor) => match raw::mul_div(a, b, divisor, rounding) {
                Some(units) => Ok(units),
                None => Err(MulRejection::Overflow(Overflow)),
            },
            None => {
                // `k > 38`: divide by 10^38 and then by the rest.
                let j = k.abs_diff(raw::MAX_DIGITS);
                proof_assert!({
                    lemma_pow10_add(38, j@);
                    true
                });
                match raw::mul_down_wide(a, b, j, rounding) {
                    Some(units) => Ok(units),
                    None => Err(MulRejection::PrecisionTooFine(PrecisionTooFine)),
                }
            }
        }
    }
}

impl Decimal {
    /// Zero, at exponent 0. Opaque to proofs (Creusot cannot expose a constant
    /// built from private fields); proofs use [`Decimal::zero`].
    #[cfg_attr(creusot, trusted)]
    pub const ZERO: Self = Self {
        units: 0,
        exponent: 0,
    };

    /// One, at exponent 0. Opaque to proofs, as [`Decimal::ZERO`].
    #[cfg_attr(creusot, trusted)]
    pub const ONE: Self = Self {
        units: 1,
        exponent: 0,
    };

    /// Ten, at exponent 0. Opaque to proofs, as [`Decimal::ZERO`].
    #[cfg_attr(creusot, trusted)]
    pub const TEN: Self = Self {
        units: 10,
        exponent: 0,
    };

    /// One hundred, at exponent 0. Opaque to proofs, as [`Decimal::ZERO`].
    #[cfg_attr(creusot, trusted)]
    pub const ONE_HUNDRED: Self = Self {
        units: 100,
        exponent: 0,
    };

    /// `units / 10^exponent`. `PrecisionTooFine` exactly when `exponent > 38`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.units_log() == units@ && s.exponent_log() == exponent@,
        Err(_) => exponent@ > 38,
    }))]
    pub fn try_new(units: u128, exponent: u8) -> Result<Self, PrecisionTooFine> {
        if exponent > raw::MAX_DIGITS {
            Err(PrecisionTooFine)
        } else {
            Ok(Self { units, exponent })
        }
    }

    /// `units / 10^exponent` for an exponent the caller has already bounded.
    #[cfg_attr(creusot, requires(exponent@ <= 38))]
    #[cfg_attr(creusot, ensures(result.units_log() == units@ && result.exponent_log() == exponent@))]
    pub(crate) fn from_raw(units: u128, exponent: u8) -> Self {
        Self { units, exponent }
    }

    /// The value of a decimal literal, for [`dec!`](crate::dec). `None` when
    /// `text` is not a non-negative decimal of at most 38 decimal places that
    /// fits.
    #[doc(hidden)]
    pub const fn parse_literal(text: &str) -> Option<Self> {
        match crate::literal::parse_literal(text) {
            Some((negative, units, exponent)) => {
                if exponent > raw::MAX_DIGITS || (negative && units != 0) {
                    None
                } else {
                    Some(Self { units, exponent })
                }
            }
            None => None,
        }
    }

    /// The parsed literal, or zero. [`dec!`](crate::dec) asserts at build time
    /// that there is one.
    #[doc(hidden)]
    pub const fn literal_or_zero(parsed: Option<Self>) -> Self {
        match parsed {
            Some(value) => value,
            None => Self {
                units: 0,
                exponent: 0,
            },
        }
    }

    /// Zero, at exponent 0.
    #[cfg_attr(creusot, ensures(result.value38() == 0 && result.exponent_log() == 0))]
    pub fn zero() -> Self {
        Self::ZERO
    }

    /// Whether the value is zero, at any exponent.
    #[cfg_attr(creusot, ensures(result == (self.value38() == 0)))]
    pub fn is_zero(self) -> bool {
        proof_assert!({
            lemma_pow10_pos(38 - self.exponent_log());
            true
        });
        self.units == 0
    }

    /// The units: the value is `units / 10^exponent`.
    #[cfg_attr(creusot, ensures(result@ == self.units_log()))]
    pub fn units(self) -> u128 {
        self.units
    }

    /// The number of decimal places.
    #[cfg_attr(creusot, ensures(result@ == self.exponent_log()))]
    pub fn exponent(self) -> u8 {
        self.exponent
    }

    /// `self + other`, at the finer of the two exponents. `Overflow` exactly
    /// when the aligned units add above 128 bits.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() + other.value38()
            && r.exponent_log() == self.max_exponent(other)
            && self.aligned_units(other) + other.aligned_units(self) <= u128::MAX@,
        Err(_) => self.aligned_units(other) + other.aligned_units(self) > u128::MAX@,
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, Overflow> {
        proof_assert!({
            self.lemma_aligned_value(other);
            other.lemma_aligned_value(self);
            true
        });
        proof_assert!(other.max_exponent(self) == self.max_exponent(other));
        match align(self, other) {
            None => {
                // An aligned operand alone exceeds the limit; the other is not
                // negative, so the sum does too.
                proof_assert!(self.aligned_units(other) >= 0 && other.aligned_units(self) >= 0);
                proof_assert!(
                    self.aligned_units(other) + other.aligned_units(self) > u128::MAX@
                );
                Err(Overflow)
            }
            Some((a, b, exponent)) => match add_aligned(a, b, exponent) {
                Some(sum) => {
                    proof_assert!(a@ == self.aligned_units(other));
                    proof_assert!(b@ == other.aligned_units(self));
                    proof_assert!(exponent@ == self.max_exponent(other));
                    proof_assert!(sum.value38() == (a@ + b@) * pow10_spec(38 - exponent@));
                    proof_assert!({
                        lemma_distrib(a@, b@, pow10_spec(38 - exponent@));
                        (a@ + b@) * pow10_spec(38 - exponent@)
                            == a@ * pow10_spec(38 - exponent@) + b@ * pow10_spec(38 - exponent@)
                    });
                    proof_assert!(a@ * pow10_spec(38 - exponent@) == self.value38());
                    proof_assert!(b@ * pow10_spec(38 - exponent@) == other.value38());
                    proof_assert!(
                        self.aligned_units(other) + other.aligned_units(self) == sum.units_log()
                    );
                    Ok(sum)
                }
                None => Err(Overflow),
            },
        }
    }

    /// `self - other`, at the finer of the two exponents. `Negative` exactly
    /// when `other > self`. `Overflow` when `self` is the coarser operand and
    /// its units do not fit once widened to the finer exponent. On `Ok` both
    /// operands fit at the finer exponent.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() - other.value38()
            && r.exponent_log() == self.max_exponent(other)
            && self.aligned_units(other) <= u128::MAX@
            && other.aligned_units(self) <= u128::MAX@,
        Err(SubRejection::Negative(_)) => other.value38() > self.value38(),
        Err(SubRejection::Overflow(_)) => other.value38() <= self.value38()
            && self.aligned_units(other) > u128::MAX@,
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, SubRejection> {
        proof_assert!({
            self.lemma_aligned_value(other);
            other.lemma_aligned_value(self);
            lemma_scale_cmp(
                self.aligned_units(other),
                other.aligned_units(self),
                pow10_spec(38 - self.max_exponent(other)),
            );
            true
        });
        proof_assert!(other.max_exponent(self) == self.max_exponent(other));
        proof_assert!(
            self.aligned_units(other) * pow10_spec(38 - self.max_exponent(other)) == self.value38()
        );
        proof_assert!(
            other.aligned_units(self) * pow10_spec(38 - self.max_exponent(other))
                == other.value38()
        );
        if self.exponent >= other.exponent {
            // `other` is the coarser operand: if it does not fit once widened,
            // it is the larger value.
            proof_assert!(self.max_exponent(other) == self.exponent_log());
            proof_assert!(self.aligned_units(other) == self.units_log());
            match raw::widen(other.units, self.exponent.abs_diff(other.exponent)) {
                None => {
                    proof_assert!(other.aligned_units(self) > self.aligned_units(other));
                    proof_assert!(other.value38() > self.value38());
                    Err(SubRejection::Negative(Negative))
                }
                Some(b) => match raw::checked_sub(self.units, b) {
                    Some(units) => {
                        proof_assert!(
                            units@ * pow10_spec(38 - self.exponent_log())
                                == self.units_log() * pow10_spec(38 - self.exponent_log())
                                    - b@ * pow10_spec(38 - self.exponent_log())
                        );
                        proof_assert!(other.aligned_units(self) == b@);
                        Ok(Self {
                            units,
                            exponent: self.exponent,
                        })
                    }
                    None => {
                        proof_assert!(other.aligned_units(self) == b@);
                        proof_assert!(other.aligned_units(self) > self.aligned_units(other));
                        proof_assert!(other.value38() > self.value38());
                        Err(SubRejection::Negative(Negative))
                    }
                },
            }
        } else {
            match raw::widen(self.units, other.exponent.abs_diff(self.exponent)) {
                None => {
                    // `self` is the coarser operand and does not fit once
                    // widened, so it is the larger value.
                    proof_assert!(self.max_exponent(other) == other.exponent_log());
                    proof_assert!(other.aligned_units(self) == other.units_log());
                    proof_assert!(self.aligned_units(other) > other.aligned_units(self));
                    proof_assert!(self.value38() > other.value38());
                    Err(SubRejection::Overflow(Overflow))
                }
                Some(a) => match raw::checked_sub(a, other.units) {
                    Some(units) => {
                        proof_assert!(
                            units@ * pow10_spec(38 - other.exponent_log())
                                == a@ * pow10_spec(38 - other.exponent_log())
                                    - other.units_log() * pow10_spec(38 - other.exponent_log())
                        );
                        proof_assert!(self.aligned_units(other) == a@);
                        proof_assert!(other.aligned_units(self) == other.units_log());
                        Ok(Self {
                            units,
                            exponent: other.exponent,
                        })
                    }
                    None => {
                        proof_assert!(self.aligned_units(other) == a@);
                        proof_assert!(other.aligned_units(self) == other.units_log());
                        proof_assert!(other.aligned_units(self) > self.aligned_units(other));
                        proof_assert!(other.value38() > self.value38());
                        Err(SubRejection::Negative(Negative))
                    }
                },
            }
        }
    }

    /// `self * other`, exact. Trailing zeros are stripped from both operands
    /// first. `Overflow` when the product of the units does not fit,
    /// `PrecisionTooFine` when the exponents sum above 38.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() * pow10_spec(38) == self.value38() * other.value38(),
        Err(_) => true,
    }))]
    pub fn checked_mul(self, other: Self) -> Result<Self, MulRejection> {
        let (a, ae) = raw::strip_zeros(self.units, self.exponent);
        let (b, be) = raw::strip_zeros(other.units, other.exponent);
        proof_assert!({
            lemma_rescale_value(self.units_log(), self.exponent_log(), a@, ae@);
            lemma_rescale_value(other.units_log(), other.exponent_log(), b@, be@);
            lemma_pow10_add(38 - ae@, 38 - be@);
            true
        });
        // `ae, be <= 38`, so the sum fits in a `u8`.
        let exponent = match ae.checked_add(be) {
            Some(exponent) => exponent,
            None => return Err(MulRejection::PrecisionTooFine(PrecisionTooFine)),
        };
        if exponent > raw::MAX_DIGITS {
            return Err(MulRejection::PrecisionTooFine(PrecisionTooFine));
        }
        proof_assert!({
            lemma_pow10_add(38 - exponent@, 38);
            true
        });
        let (high, low) = raw::mul_wide(a, b);
        if high != 0 {
            return Err(MulRejection::Overflow(Overflow));
        }
        proof_assert!(low@ == a@ * b@);
        proof_assert!(self.value38() == a@ * pow10_spec(38 - ae@));
        proof_assert!(other.value38() == b@ * pow10_spec(38 - be@));
        proof_assert!(
            pow10_spec(38 - ae@) * pow10_spec(38 - be@)
                == pow10_spec(38 - exponent@) * pow10_spec(38)
        );
        proof_assert!(
            (a@ * pow10_spec(38 - ae@)) * (b@ * pow10_spec(38 - be@))
                == (a@ * b@) * (pow10_spec(38 - ae@) * pow10_spec(38 - be@))
        );
        proof_assert!(
            (low@ * pow10_spec(38 - exponent@)) * pow10_spec(38)
                == (a@ * b@) * (pow10_spec(38 - exponent@) * pow10_spec(38))
        );
        proof_assert!(
            (low@ * pow10_spec(38 - exponent@)) * pow10_spec(38)
                == self.value38() * other.value38()
        );
        Ok(Self {
            units: low,
            exponent,
        })
    }

    /// `self * other` at `exponent` decimal places, rounded with `rounding`:
    /// the units are `self * other * 10^exponent`, rounded once.
    ///
    /// `Overflow` exactly when the rounded units do not fit. `PrecisionTooFine`
    /// when `exponent > 38`, and otherwise only when more than 38 digits would
    /// be rounded away and the product is too large for one step.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@
            && r.units_log() == round_div(
                self.value38() * other.value38(), pow10_spec(76 - exponent@), rounding),
        Err(MulRejection::Overflow(_)) => exponent@ <= 38 && round_div(
            self.value38() * other.value38(), pow10_spec(76 - exponent@), rounding)
            > u128::MAX@,
        Err(MulRejection::PrecisionTooFine(_)) => exponent@ > 38
            || self.exponent_log() + other.exponent_log() - exponent@ > 38,
    }))]
    pub fn mul_round(
        self,
        other: Self,
        exponent: u8,
        rounding: Rounding,
    ) -> Result<Self, MulRejection> {
        if exponent > raw::MAX_DIGITS {
            return Err(MulRejection::PrecisionTooFine(PrecisionTooFine));
        }
        let (a, ae) = raw::strip_zeros(self.units, self.exponent);
        let (b, be) = raw::strip_zeros(other.units, other.exponent);
        proof_assert!({
            lemma_rescale_value(self.units_log(), self.exponent_log(), a@, ae@);
            lemma_rescale_value(other.units_log(), other.exponent_log(), b@, be@);
            lemma_pow10_add(38 - ae@, 38 - be@);
            true
        });
        proof_assert!(self.value38() == a@ * pow10_spec(38 - ae@));
        proof_assert!(other.value38() == b@ * pow10_spec(38 - be@));
        proof_assert!(pow10_spec(76 - ae@ - be@) == pow10_spec(38 - ae@) * pow10_spec(38 - be@));
        proof_assert!(
            (a@ * pow10_spec(38 - ae@)) * (b@ * pow10_spec(38 - be@))
                == (a@ * b@) * (pow10_spec(38 - ae@) * pow10_spec(38 - be@))
        );
        proof_assert!(
            self.value38() * other.value38() == (a@ * b@) * pow10_spec(76 - ae@ - be@)
        );
        match mul_units(a, ae, b, be, exponent, rounding) {
            Ok(units) => Ok(Self { units, exponent }),
            Err(e) => Err(e),
        }
    }

    /// `self / other` at `exponent` decimal places, rounded with `rounding`:
    /// the units are `self * 10^exponent / other`, rounded once.
    ///
    /// `PrecisionTooFine` exactly when `exponent > 38`, `DivisionByZero`
    /// exactly when `other` is zero, `Overflow` exactly when the rounded units
    /// do not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@
            && other.value38() != 0
            && r.units_log() == round_div(
                self.value38() * pow10_spec(exponent@), other.value38(), rounding),
        Err(DivRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(DivRejection::DivisionByZero(_)) => exponent@ <= 38 && other.value38() == 0,
        Err(DivRejection::Overflow(_)) => exponent@ <= 38
            && other.value38() != 0
            && round_div(self.value38() * pow10_spec(exponent@), other.value38(), rounding)
                > u128::MAX@,
    }))]
    pub fn checked_div(
        self,
        other: Self,
        exponent: u8,
        rounding: Rounding,
    ) -> Result<Self, DivRejection> {
        if exponent > raw::MAX_DIGITS {
            return Err(DivRejection::PrecisionTooFine(PrecisionTooFine));
        }
        proof_assert!({
            lemma_pow10_pos(38 - other.exponent_log());
            true
        });
        if other.units == 0 {
            return Err(DivRejection::DivisionByZero(DivisionByZero));
        }
        match div_units(self, other, exponent, rounding) {
            Some(units) => Ok(Self { units, exponent }),
            None => Err(DivRejection::Overflow(Overflow)),
        }
    }

    /// `self * ratio` at `exponent` decimal places, rounded with `rounding`:
    /// the units are `self * num * 10^exponent / den`, rounded once.
    ///
    /// `PrecisionTooFine` exactly when `exponent > 38`. `Overflow` when the
    /// rounded units do not fit, and also when the ratio cannot be scaled to
    /// the exponent: `num * 10^(exponent - self.exponent)` for a finer
    /// exponent, `den * 10^(self.exponent - exponent)` for a coarser one.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@
            && r.units_log() == round_div(
                (self.value38() * ratio.num_log()) * pow10_spec(exponent@),
                ratio.den_log() * pow10_spec(38), rounding),
        Err(MulRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(MulRejection::Overflow(_)) => exponent@ <= 38 && (
            round_div(
                (self.value38() * ratio.num_log()) * pow10_spec(exponent@),
                ratio.den_log() * pow10_spec(38), rounding) > u128::MAX@
            || (exponent@ >= self.exponent_log()
                && ratio.num_log() * pow10_spec(exponent@ - self.exponent_log()) > u128::MAX@)
            || (exponent@ < self.exponent_log()
                && ratio.den_log() * pow10_spec(self.exponent_log() - exponent@) > u128::MAX@)),
    }))]
    pub fn mul_ratio(
        self,
        ratio: crate::Ratio,
        exponent: u8,
        rounding: Rounding,
    ) -> Result<Self, MulRejection> {
        if exponent > raw::MAX_DIGITS {
            return Err(MulRejection::PrecisionTooFine(PrecisionTooFine));
        }
        match ratio_units(self, ratio.num(), ratio.den(), exponent, rounding) {
            Some(units) => Ok(Self { units, exponent }),
            None => Err(MulRejection::Overflow(Overflow)),
        }
    }

    /// The value rounded to a whole number with `rounding`. `Overflow` cannot
    /// happen: the result is at most the units.
    #[cfg_attr(creusot, ensures(
        result@ == round_div(self.units_log(), pow10_spec(self.exponent_log()), rounding)
    ))]
    // The `match` is written out: its `None` arm carries the `proof_assert`,
    // which a normal build erases.
    #[allow(clippy::manual_unwrap_or_default)]
    pub fn to_integer(self, rounding: Rounding) -> u128 {
        proof_assert!({
            lemma_pow10_pos(self.exponent_log());
            lemma_round_div_upper(
                self.units_log(),
                pow10_spec(self.exponent_log()),
                self.units_log(),
                rounding,
            );
            true
        });
        proof_assert!(self.units_log() == self.units_log() * 1);
        match raw::div_down(self.units, 1, self.exponent, rounding) {
            Some(whole) => whole,
            None => {
                proof_assert!(false);
                0
            }
        }
    }

    /// The value rounded to a whole number with `rounding`, as a `u64`.
    /// `Overflow` exactly when the rounded value is above `u64::MAX`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(n) => n@ == round_div(self.units_log(), pow10_spec(self.exponent_log()), rounding),
        Err(_) => round_div(self.units_log(), pow10_spec(self.exponent_log()), rounding)
            > u64::MAX@,
    }))]
    // The range is checked on the line before the cast, and Creusot proves
    // the cast keeps the value (the `ensures`).
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_u64(self, rounding: Rounding) -> Result<u64, Overflow> {
        let whole = self.to_integer(rounding);
        if whole > MAX_U64 {
            return Err(Overflow);
        }
        Ok(whole as u64)
    }

    /// The value rounded to a whole number with `rounding`, as a `u32`.
    /// `Overflow` exactly when the rounded value is above `u32::MAX`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(n) => n@ == round_div(self.units_log(), pow10_spec(self.exponent_log()), rounding),
        Err(_) => round_div(self.units_log(), pow10_spec(self.exponent_log()), rounding)
            > u32::MAX@,
    }))]
    // As `to_u64`: the range is checked before the cast.
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_u32(self, rounding: Rounding) -> Result<u32, Overflow> {
        let whole = self.to_integer(rounding);
        if whole > MAX_U32 {
            return Err(Overflow);
        }
        Ok(whole as u32)
    }

    /// The same value with trailing zeros removed: `exponent == 0` or the units
    /// are not a multiple of 10.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.value38()
            && result.exponent_log() <= self.exponent_log()
            && (result.exponent_log() == 0 || result.units_log() % 10 != 0)
    ))]
    pub fn normalize(self) -> Self {
        let (units, exponent) = raw::strip_zeros(self.units, self.exponent);
        proof_assert!({
            lemma_rescale_value(self.units_log(), self.exponent_log(), units@, exponent@);
            true
        });
        Self { units, exponent }
    }

    /// The value at `exponent` decimal places. To a finer exponent the value is
    /// widened exactly (`Overflow` when it does not fit); to a coarser one it is
    /// rounded with `rounding`. `PrecisionTooFine` exactly when `exponent > 38`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@
            && (exponent@ >= self.exponent_log() ==> r.value38() == self.value38())
            && (exponent@ < self.exponent_log() ==> r.units_log() == round_div(
                self.units_log(), pow10_spec(self.exponent_log() - exponent@), rounding)),
        Err(RescaleRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(RescaleRejection::Overflow(_)) => exponent@ <= 38 && (
            (exponent@ >= self.exponent_log() && self.units_log()
                * pow10_spec(exponent@ - self.exponent_log()) > u128::MAX@)
            || (exponent@ < self.exponent_log() && round_div(
                self.units_log(), pow10_spec(self.exponent_log() - exponent@), rounding)
                > u128::MAX@)),
    }))]
    pub fn rescale(self, exponent: u8, rounding: Rounding) -> Result<Self, RescaleRejection> {
        if exponent > raw::MAX_DIGITS {
            return Err(RescaleRejection::PrecisionTooFine(PrecisionTooFine));
        }
        if exponent >= self.exponent {
            match raw::widen(self.units, exponent.abs_diff(self.exponent)) {
                None => Err(RescaleRejection::Overflow(Overflow)),
                Some(units) => {
                    proof_assert!({
                        lemma_rescale_value(units@, exponent@, self.units_log(), self.exponent_log());
                        true
                    });
                    Ok(Self { units, exponent })
                }
            }
        } else {
            match raw::pow10(self.exponent.abs_diff(exponent)) {
                None => Err(RescaleRejection::PrecisionTooFine(PrecisionTooFine)),
                Some(divisor) => match raw::mul_div(self.units, 1, divisor, rounding) {
                    None => Err(RescaleRejection::Overflow(Overflow)),
                    Some(units) => Ok(Self { units, exponent }),
                },
            }
        }
    }

    /// The same value at `exponent` decimal places. `Inexact` when that is
    /// coarser and digits would be lost, `Overflow` when it is finer and the
    /// units do not fit, `PrecisionTooFine` exactly when `exponent > 38`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@ && r.value38() == self.value38(),
        Err(RescaleExactRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(RescaleExactRejection::Overflow(_)) => exponent@ <= 38
            && exponent@ >= self.exponent_log()
            && self.units_log() * pow10_spec(exponent@ - self.exponent_log()) > u128::MAX@,
        Err(RescaleExactRejection::Inexact(_)) => exponent@ < self.exponent_log()
            && self.units_log() % pow10_spec(self.exponent_log() - exponent@) != 0,
    }))]
    pub fn rescale_exact(self, exponent: u8) -> Result<Self, RescaleExactRejection> {
        if exponent > raw::MAX_DIGITS {
            return Err(RescaleExactRejection::PrecisionTooFine(PrecisionTooFine));
        }
        if exponent >= self.exponent {
            match raw::widen(self.units, exponent.abs_diff(self.exponent)) {
                None => Err(RescaleExactRejection::Overflow(Overflow)),
                Some(units) => {
                    proof_assert!({
                        lemma_rescale_value(units@, exponent@, self.units_log(), self.exponent_log());
                        true
                    });
                    Ok(Self { units, exponent })
                }
            }
        } else {
            match raw::narrow_exact(self.units, self.exponent.abs_diff(exponent)) {
                None => Err(RescaleExactRejection::Inexact(Inexact)),
                Some(units) => {
                    proof_assert!({
                        lemma_pow10_pos(self.exponent_log() - exponent@);
                        lemma_div_exact(
                            self.units_log(),
                            pow10_spec(self.exponent_log() - exponent@),
                        );
                        true
                    });
                    proof_assert!(
                        self.units_log() == units@ * pow10_spec(self.exponent_log() - exponent@)
                    );
                    proof_assert!({
                        lemma_rescale_value(self.units_log(), self.exponent_log(), units@, exponent@);
                        true
                    });
                    Ok(Self { units, exponent })
                }
            }
        }
    }
}

impl PartialEq for Decimal {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        matches!(
            raw::cmp_scaled(self.units, self.exponent, other.units, other.exponent),
            Ordering::Equal
        )
    }
}

impl Eq for Decimal {}

impl PartialOrd for Decimal {
    #[cfg_attr(creusot, ensures(
        result == (*self).deep_model().partial_cmp_log((*other).deep_model())
    ))]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().cmp_log((*other).deep_model())))]
    fn cmp(&self, other: &Self) -> Ordering {
        raw::cmp_scaled(self.units, self.exponent, other.units, other.exponent)
    }
}

impl From<u64> for Decimal {
    #[cfg_attr(creusot, ensures(result.units_log() == value@ && result.exponent_log() == 0))]
    fn from(value: u64) -> Self {
        Self {
            units: value as u128,
            exponent: 0,
        }
    }
}

impl From<u32> for Decimal {
    #[cfg_attr(creusot, ensures(result.units_log() == value@ && result.exponent_log() == 0))]
    fn from(value: u32) -> Self {
        Self {
            units: value as u128,
            exponent: 0,
        }
    }
}

/// `u64::MAX`, as a `u128`.
const MAX_U64: u128 = 18_446_744_073_709_551_615;

/// `u32::MAX`, as a `u128`.
const MAX_U32: u128 = 4_294_967_295;

// ------------------------------------------------------------------ signed

/// A signed decimal value in sign-and-magnitude form. Zero is never negative.
///
/// Arithmetic follows [`Decimal`]: results take the finer exponent of their
/// operands, and values compare by value.
#[derive(Clone, Copy, Debug)]
pub struct SignedDecimal {
    negative: bool,
    magnitude: Decimal,
}

#[cfg(creusot)]
impl Invariant for SignedDecimal {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { !(self.negative_log() && self.magnitude_log().units_log() == 0) }
    }
}

#[cfg(creusot)]
impl DeepModel for SignedDecimal {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.value38()
    }
}

#[cfg(creusot)]
impl SignedDecimal {
    /// Whether the value is below zero.
    #[logic]
    pub fn negative_log(self) -> bool {
        self.negative
    }

    /// The magnitude.
    #[logic]
    pub fn magnitude_log(self) -> Decimal {
        self.magnitude
    }

    /// The value multiplied by `10^38`; negative for a negative value.
    #[logic(open)]
    pub fn value38(self) -> Int {
        pearlite! {
            if self.negative_log() {
                -self.magnitude_log().value38()
            } else {
                self.magnitude_log().value38()
            }
        }
    }

    /// The exponent of the magnitude.
    #[logic(open)]
    pub fn exponent_log(self) -> Int {
        self.magnitude_log().exponent_log()
    }

    /// Whether adding a value of sign `na` and magnitude `a` to one of sign `nb`
    /// and magnitude `b` overflows: with equal signs, when the aligned
    /// magnitudes add above 128 bits; with different signs, when the coarser
    /// magnitude does not fit once widened.
    #[logic(open)]
    pub fn add_overflows(na: bool, a: Decimal, nb: bool, b: Decimal) -> bool {
        pearlite! {
            if na == nb {
                a.aligned_units(b) + b.aligned_units(a) > u128::MAX@
            } else {
                a.aligned_units(b) > u128::MAX@ || b.aligned_units(a) > u128::MAX@
            }
        }
    }

    /// The type invariant, stated through the logic accessors. Outside this
    /// module `negative_log` and `magnitude_log` are opaque, so a proof in
    /// another crate cannot read the invariant from the fields; it calls this
    /// lemma instead.
    #[logic]
    #[requires(inv(self))]
    #[ensures(self.exponent_log() <= 38)]
    #[ensures(!(self.negative_log() && self.magnitude_log().units_log() == 0))]
    pub fn lemma_invariant(self) {}
}

impl SignedDecimal {
    /// Zero, at exponent 0. Opaque to proofs (Creusot cannot expose a constant
    /// built from private fields); proofs use [`SignedDecimal::zero`].
    #[cfg_attr(creusot, trusted)]
    pub const ZERO: Self = Self {
        negative: false,
        magnitude: Decimal::ZERO,
    };

    /// One, at exponent 0. Opaque to proofs, as [`SignedDecimal::ZERO`].
    #[cfg_attr(creusot, trusted)]
    pub const ONE: Self = Self {
        negative: false,
        magnitude: Decimal::ONE,
    };

    /// One hundred, at exponent 0. Opaque to proofs, as [`SignedDecimal::ZERO`].
    #[cfg_attr(creusot, trusted)]
    pub const ONE_HUNDRED: Self = Self {
        negative: false,
        magnitude: Decimal::ONE_HUNDRED,
    };

    /// A value from its sign and magnitude; a zero magnitude is never negative.
    #[cfg_attr(creusot, ensures(
        result.magnitude_log() == magnitude
            && result.negative_log() == (negative && magnitude.units_log() != 0)
            && result.value38() == if negative { -magnitude.value38() } else { magnitude.value38() }
    ))]
    fn from_parts(negative: bool, magnitude: Decimal) -> Self {
        proof_assert!({
            lemma_pow10_pos(38 - magnitude.exponent_log());
            true
        });
        Self {
            negative: negative && magnitude.units != 0,
            magnitude,
        }
    }

    /// `-units / 10^exponent` if `negative`, else `units / 10^exponent`.
    /// `PrecisionTooFine` exactly when `exponent > 38`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.magnitude_log().units_log() == units@
            && s.exponent_log() == exponent@
            && s.negative_log() == (negative && units@ != 0),
        Err(_) => exponent@ > 38,
    }))]
    pub fn try_new(negative: bool, units: u128, exponent: u8) -> Result<Self, PrecisionTooFine> {
        match Decimal::try_new(units, exponent) {
            Ok(magnitude) => Ok(Self::from_parts(negative, magnitude)),
            Err(e) => Err(e),
        }
    }

    /// `±units / 10^exponent` for an exponent the caller has already bounded.
    #[cfg_attr(creusot, requires(exponent@ <= 38))]
    #[cfg_attr(creusot, ensures(
        result.magnitude_log().units_log() == units@
            && result.exponent_log() == exponent@
            && result.negative_log() == (negative && units@ != 0)
            && result.value38() == if negative {
                -(units@ * pow10_spec(38 - exponent@))
            } else {
                units@ * pow10_spec(38 - exponent@)
            }
    ))]
    pub(crate) fn from_raw(negative: bool, units: u128, exponent: u8) -> Self {
        Self::from_parts(negative, Decimal::from_raw(units, exponent))
    }

    /// The value of a decimal literal, for [`sdec!`](crate::sdec). `None` when
    /// `text` is not a decimal of at most 38 decimal places that fits.
    #[doc(hidden)]
    pub const fn parse_literal(text: &str) -> Option<Self> {
        match crate::literal::parse_literal(text) {
            Some((negative, units, exponent)) => {
                if exponent > raw::MAX_DIGITS {
                    None
                } else {
                    Some(Self {
                        negative: negative && units != 0,
                        magnitude: Decimal { units, exponent },
                    })
                }
            }
            None => None,
        }
    }

    /// The parsed literal, or zero. [`sdec!`](crate::sdec) asserts at build
    /// time that there is one.
    #[doc(hidden)]
    pub const fn literal_or_zero(parsed: Option<Self>) -> Self {
        match parsed {
            Some(value) => value,
            None => Self {
                negative: false,
                magnitude: Decimal {
                    units: 0,
                    exponent: 0,
                },
            },
        }
    }

    /// Zero, at exponent 0.
    #[cfg_attr(creusot, ensures(result.value38() == 0 && result.exponent_log() == 0))]
    pub fn zero() -> Self {
        Self::from_parts(false, Decimal::zero())
    }

    /// Whether the value is zero, at any exponent.
    #[cfg_attr(creusot, ensures(result == (self.value38() == 0)))]
    pub fn is_zero(self) -> bool {
        self.magnitude.is_zero()
    }

    /// Whether the value is below zero.
    #[cfg_attr(creusot, ensures(result == (self.value38() < 0)))]
    pub fn is_negative(self) -> bool {
        proof_assert!({
            lemma_pow10_pos(38 - self.exponent_log());
            true
        });
        self.negative
    }

    /// The magnitude: the value without its sign.
    #[cfg_attr(creusot, ensures(result == self.magnitude_log()))]
    pub fn magnitude(self) -> Decimal {
        self.magnitude
    }

    /// The absolute value.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.magnitude_log().value38()
            && result.magnitude_log() == self.magnitude_log()
    ))]
    pub fn abs(self) -> Self {
        Self::from_parts(false, self.magnitude)
    }

    /// The units of the magnitude.
    #[cfg_attr(creusot, ensures(result@ == self.magnitude_log().units_log()))]
    pub fn units(self) -> u128 {
        self.magnitude.units
    }

    /// The number of decimal places.
    #[cfg_attr(creusot, ensures(result@ == self.exponent_log()))]
    pub fn exponent(self) -> u8 {
        self.magnitude.exponent
    }

    /// `-self`. Cannot overflow in sign-and-magnitude form.
    // Money types implement no operator traits: arithmetic is by named method.
    #[allow(clippy::should_implement_trait)]
    #[cfg_attr(creusot, ensures(
        result.value38() == -self.value38()
            && result.magnitude_log() == self.magnitude_log()
            && result.negative_log()
                == (!self.negative_log() && self.magnitude_log().units_log() != 0)
    ))]
    pub fn neg(self) -> Self {
        Self::from_parts(!self.negative, self.magnitude)
    }

    /// `self + other`, at the finer of the two exponents. `Overflow` exactly
    /// when `add_overflows`, the specification predicate, holds.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() + other.value38()
            && r.exponent_log() == self.magnitude_log().max_exponent(other.magnitude_log())
            && !SignedDecimal::add_overflows(
                self.negative_log(), self.magnitude_log(),
                other.negative_log(), other.magnitude_log()),
        Err(_) => SignedDecimal::add_overflows(
            self.negative_log(), self.magnitude_log(),
            other.negative_log(), other.magnitude_log()),
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, Overflow> {
        proof_assert!({
            self.magnitude.lemma_aligned_value(other.magnitude);
            other.magnitude.lemma_aligned_value(self.magnitude);
            lemma_scale_cmp(
                self.magnitude.aligned_units(other.magnitude),
                other.magnitude.aligned_units(self.magnitude),
                pow10_spec(38 - self.magnitude.max_exponent(other.magnitude)),
            );
            true
        });
        proof_assert!(
            other.magnitude.max_exponent(self.magnitude)
                == self.magnitude.max_exponent(other.magnitude)
        );
        if self.negative == other.negative {
            match self.magnitude.checked_add(other.magnitude) {
                Ok(magnitude) => Ok(Self::from_parts(self.negative, magnitude)),
                Err(e) => Err(e),
            }
        } else if self.magnitude >= other.magnitude {
            // The larger magnitude is subtracted from, so `Negative` cannot
            // be returned: the contract below is proved for that arm too.
            match self.magnitude.checked_sub(other.magnitude) {
                Ok(magnitude) => Ok(Self::from_parts(self.negative, magnitude)),
                Err(_) => Err(Overflow),
            }
        } else {
            match other.magnitude.checked_sub(self.magnitude) {
                Ok(magnitude) => Ok(Self::from_parts(other.negative, magnitude)),
                Err(_) => Err(Overflow),
            }
        }
    }

    /// `self - other`: the sum with the negation of `other`. `Overflow`
    /// exactly when that sum overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() - other.value38()
            && r.exponent_log() == self.magnitude_log().max_exponent(other.magnitude_log())
            && !SignedDecimal::add_overflows(
                self.negative_log(), self.magnitude_log(),
                !other.negative_log() && other.magnitude_log().units_log() != 0,
                other.magnitude_log()),
        Err(_) => SignedDecimal::add_overflows(
            self.negative_log(), self.magnitude_log(),
            !other.negative_log() && other.magnitude_log().units_log() != 0,
            other.magnitude_log()),
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, Overflow> {
        self.checked_add(other.neg())
    }

    /// `self * other`, exact; as [`Decimal::checked_mul`] on the magnitudes.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() * pow10_spec(38) == self.value38() * other.value38(),
        Err(_) => true,
    }))]
    pub fn checked_mul(self, other: Self) -> Result<Self, MulRejection> {
        match self.magnitude.checked_mul(other.magnitude) {
            Ok(magnitude) => Ok(Self::from_parts(self.negative != other.negative, magnitude)),
            Err(e) => Err(e),
        }
    }

    /// As [`Decimal::mul_round`] on the magnitudes: rounding is toward or away
    /// from zero, whatever the sign. The result is negative exactly when the
    /// signs differ and the rounded magnitude is not zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@
            && r.magnitude_log().units_log() == round_div(
                self.magnitude_log().value38() * other.magnitude_log().value38(),
                pow10_spec(76 - exponent@), rounding)
            && r.negative_log() == (self.negative_log() != other.negative_log()
                && r.magnitude_log().units_log() != 0),
        Err(MulRejection::Overflow(_)) => exponent@ <= 38 && round_div(
            self.magnitude_log().value38() * other.magnitude_log().value38(),
            pow10_spec(76 - exponent@), rounding) > u128::MAX@,
        Err(MulRejection::PrecisionTooFine(_)) => exponent@ > 38
            || self.exponent_log() + other.exponent_log() - exponent@ > 38,
    }))]
    pub fn mul_round(
        self,
        other: Self,
        exponent: u8,
        rounding: Rounding,
    ) -> Result<Self, MulRejection> {
        match self
            .magnitude
            .mul_round(other.magnitude, exponent, rounding)
        {
            Ok(magnitude) => Ok(Self::from_parts(self.negative != other.negative, magnitude)),
            Err(e) => Err(e),
        }
    }

    /// As [`Decimal::checked_div`] on the magnitudes: rounding is toward or
    /// away from zero, whatever the sign. The result is negative exactly when
    /// the signs differ and the rounded magnitude is not zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@
            && other.value38() != 0
            && r.magnitude_log().units_log() == round_div(
                self.magnitude_log().value38() * pow10_spec(exponent@),
                other.magnitude_log().value38(), rounding)
            && r.negative_log() == (self.negative_log() != other.negative_log()
                && r.magnitude_log().units_log() != 0),
        Err(DivRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(DivRejection::DivisionByZero(_)) => exponent@ <= 38 && other.value38() == 0,
        Err(DivRejection::Overflow(_)) => exponent@ <= 38
            && other.value38() != 0
            && round_div(
                self.magnitude_log().value38() * pow10_spec(exponent@),
                other.magnitude_log().value38(), rounding) > u128::MAX@,
    }))]
    pub fn checked_div(
        self,
        other: Self,
        exponent: u8,
        rounding: Rounding,
    ) -> Result<Self, DivRejection> {
        match self
            .magnitude
            .checked_div(other.magnitude, exponent, rounding)
        {
            Ok(magnitude) => Ok(Self::from_parts(self.negative != other.negative, magnitude)),
            Err(e) => Err(e),
        }
    }

    /// As [`Decimal::mul_ratio`] on the magnitude: rounding is toward or away
    /// from zero, whatever the sign. The result keeps the sign unless the
    /// rounded magnitude is zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@
            && r.magnitude_log().units_log() == round_div(
                (self.magnitude_log().value38() * ratio.num_log()) * pow10_spec(exponent@),
                ratio.den_log() * pow10_spec(38), rounding)
            && r.negative_log()
                == (self.negative_log() && r.magnitude_log().units_log() != 0),
        Err(MulRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(MulRejection::Overflow(_)) => exponent@ <= 38 && (
            round_div(
                (self.magnitude_log().value38() * ratio.num_log()) * pow10_spec(exponent@),
                ratio.den_log() * pow10_spec(38), rounding) > u128::MAX@
            || (exponent@ >= self.exponent_log()
                && ratio.num_log() * pow10_spec(exponent@ - self.exponent_log()) > u128::MAX@)
            || (exponent@ < self.exponent_log()
                && ratio.den_log() * pow10_spec(self.exponent_log() - exponent@) > u128::MAX@)),
    }))]
    pub fn mul_ratio(
        self,
        ratio: crate::Ratio,
        exponent: u8,
        rounding: Rounding,
    ) -> Result<Self, MulRejection> {
        match self.magnitude.mul_ratio(ratio, exponent, rounding) {
            Ok(magnitude) => Ok(Self::from_parts(self.negative, magnitude)),
            Err(e) => Err(e),
        }
    }

    /// The same value with trailing zeros removed.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.value38()
            && result.exponent_log() <= self.exponent_log()
            && (result.exponent_log() == 0 || result.magnitude_log().units_log() % 10 != 0)
    ))]
    pub fn normalize(self) -> Self {
        Self::from_parts(self.negative, self.magnitude.normalize())
    }

    /// The value rounded to a whole number, as an `i64`. Rounding is on the
    /// magnitude, as everywhere for a signed value: `TowardZero` rounds toward
    /// zero for a negative value too. `Overflow` exactly when the rounded
    /// magnitude is above `i64::MAX`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(n) => n@ == (if self.negative_log() { -1 } else { 1 }) * round_div(
            self.magnitude_log().units_log(), pow10_spec(self.exponent_log()), rounding),
        Err(_) => round_div(
            self.magnitude_log().units_log(), pow10_spec(self.exponent_log()), rounding)
            > i64::MAX@,
    }))]
    // The `match` is written out, as in `raw`.
    #[allow(clippy::question_mark)]
    pub fn to_i64(self, rounding: Rounding) -> Result<i64, Overflow> {
        let whole = self.magnitude.to_integer(rounding);
        let magnitude = match crate::amount::units_to_i64(whole) {
            Ok(magnitude) => magnitude,
            Err(e) => return Err(e),
        };
        if self.negative {
            crate::amount::negate_i64(magnitude)
        } else {
            Ok(magnitude)
        }
    }

    /// As [`Decimal::rescale`] on the magnitude: rounding is toward or away from
    /// zero, whatever the sign.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@
            && (exponent@ >= self.exponent_log() ==> r.value38() == self.value38())
            && (exponent@ < self.exponent_log() ==>
                r.magnitude_log().units_log() == round_div(
                    self.magnitude_log().units_log(),
                    pow10_spec(self.exponent_log() - exponent@),
                    rounding)
                && r.negative_log()
                    == (self.negative_log() && r.magnitude_log().units_log() != 0)),
        Err(RescaleRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(RescaleRejection::Overflow(_)) => exponent@ <= 38 && (
            (exponent@ >= self.exponent_log() && self.magnitude_log().units_log()
                * pow10_spec(exponent@ - self.exponent_log()) > u128::MAX@)
            || (exponent@ < self.exponent_log() && round_div(
                self.magnitude_log().units_log(),
                pow10_spec(self.exponent_log() - exponent@),
                rounding) > u128::MAX@)),
    }))]
    pub fn rescale(self, exponent: u8, rounding: Rounding) -> Result<Self, RescaleRejection> {
        match self.magnitude.rescale(exponent, rounding) {
            Ok(magnitude) => Ok(Self::from_parts(self.negative, magnitude)),
            Err(e) => Err(e),
        }
    }

    /// As [`Decimal::rescale_exact`] on the magnitude.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@ && r.value38() == self.value38(),
        Err(RescaleExactRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(RescaleExactRejection::Overflow(_)) => exponent@ <= 38
            && exponent@ >= self.exponent_log()
            && self.magnitude_log().units_log()
                * pow10_spec(exponent@ - self.exponent_log()) > u128::MAX@,
        Err(RescaleExactRejection::Inexact(_)) => exponent@ < self.exponent_log()
            && self.magnitude_log().units_log()
                % pow10_spec(self.exponent_log() - exponent@) != 0,
    }))]
    pub fn rescale_exact(self, exponent: u8) -> Result<Self, RescaleExactRejection> {
        match self.magnitude.rescale_exact(exponent) {
            Ok(magnitude) => Ok(Self::from_parts(self.negative, magnitude)),
            Err(e) => Err(e),
        }
    }
}

impl PartialEq for SignedDecimal {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        proof_assert!({
            lemma_pow10_pos(38 - self.exponent_log());
            lemma_pow10_pos(38 - other.exponent_log());
            true
        });
        self.negative == other.negative && self.magnitude == other.magnitude
    }
}

impl Eq for SignedDecimal {}

impl PartialOrd for SignedDecimal {
    #[cfg_attr(creusot, ensures(
        result == (*self).deep_model().partial_cmp_log((*other).deep_model())
    ))]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SignedDecimal {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().cmp_log((*other).deep_model())))]
    fn cmp(&self, other: &Self) -> Ordering {
        proof_assert!({
            lemma_pow10_pos(38 - self.exponent_log());
            lemma_pow10_pos(38 - other.exponent_log());
            true
        });
        match (self.negative, other.negative) {
            (false, false) => self.magnitude.cmp(&other.magnitude),
            (true, true) => other.magnitude.cmp(&self.magnitude),
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
        }
    }
}

impl From<Decimal> for SignedDecimal {
    #[cfg_attr(creusot, ensures(
        result.value38() == value.value38() && result.magnitude_log() == value
    ))]
    fn from(value: Decimal) -> Self {
        Self::from_parts(false, value)
    }
}

impl TryFrom<SignedDecimal> for Decimal {
    type Error = Negative;

    /// `Negative` exactly when the value is below zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.value38() == value.value38() && s == value.magnitude_log(),
        Err(_) => value.value38() < 0,
    }))]
    fn try_from(value: SignedDecimal) -> Result<Self, Self::Error> {
        if value.is_negative() {
            Err(Negative)
        } else {
            Ok(value.magnitude)
        }
    }
}

impl From<u64> for SignedDecimal {
    #[cfg_attr(creusot, ensures(result.value38() == value@ * pow10_spec(38)
        && result.exponent_log() == 0))]
    fn from(value: u64) -> Self {
        Self::from_parts(false, Decimal::from(value))
    }
}

impl From<u32> for SignedDecimal {
    #[cfg_attr(creusot, ensures(result.value38() == value@ * pow10_spec(38)
        && result.exponent_log() == 0))]
    fn from(value: u32) -> Self {
        Self::from_parts(false, Decimal::from(value))
    }
}

impl From<i64> for SignedDecimal {
    #[cfg_attr(creusot, ensures(result.value38() == value@ * pow10_spec(38)
        && result.exponent_log() == 0))]
    fn from(value: i64) -> Self {
        let wide = value as i128;
        let units = wide.unsigned_abs();
        Self::from_parts(wide < 0, Decimal { units, exponent: 0 })
    }
}

impl From<i32> for SignedDecimal {
    #[cfg_attr(creusot, ensures(result.value38() == value@ * pow10_spec(38)
        && result.exponent_log() == 0))]
    fn from(value: i32) -> Self {
        Self::from(value as i64)
    }
}

// ------------------------------------------------------------------ laws
//
// Proof-only functions: each returns `true`, and Creusot proves it does for all
// inputs. The unit tests run them on samples; a release build does not contain
// them.

/// `a + b == b + a` whenever both sides succeed.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, ensures(result))]
pub fn law_add_commutes(a: Decimal, b: Decimal) -> bool {
    match (a.checked_add(b), b.checked_add(a)) {
        (Ok(x), Ok(y)) => x == y,
        _ => true,
    }
}

/// `(a + b) - b == a` whenever both steps succeed.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, ensures(result))]
pub fn law_add_sub(a: Decimal, b: Decimal) -> bool {
    match a.checked_add(b) {
        Ok(s) => match s.checked_sub(b) {
            Ok(d) => d == a,
            Err(_) => true,
        },
        Err(_) => true,
    }
}

/// `normalize` is idempotent and keeps the value.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, ensures(result))]
pub fn law_normalize(a: Decimal) -> bool {
    let n = a.normalize();
    let nn = n.normalize();
    // If `nn` were coarser than `n`, `n`'s units would be a multiple of 10.
    proof_assert!(nn.exponent_log() < n.exponent_log() ==> {
        lemma_pow10_add(n.exponent_log() - nn.exponent_log(), 38 - n.exponent_log());
        lemma_pow10_pos(38 - n.exponent_log());
        lemma_scale_cmp(
            nn.units_log() * pow10_spec(n.exponent_log() - nn.exponent_log()),
            n.units_log(),
            pow10_spec(38 - n.exponent_log()),
        );
        lemma_pow10_mul_mod10(nn.units_log(), n.exponent_log() - nn.exponent_log());
        true
    });
    proof_assert!(nn.exponent_log() < n.exponent_log() ==>
        nn.units_log() * pow10_spec(38 - nn.exponent_log())
            == (nn.units_log() * pow10_spec(n.exponent_log() - nn.exponent_log()))
                * pow10_spec(38 - n.exponent_log()));
    proof_assert!(nn.exponent_log() < n.exponent_log() ==>
        nn.units_log() * pow10_spec(n.exponent_log() - nn.exponent_log()) == n.units_log());
    proof_assert!(nn.exponent_log() < n.exponent_log() ==> n.units_log() % 10 == 0);
    proof_assert!(nn.exponent_log() == n.exponent_log());
    proof_assert!({
        lemma_pow10_pos(38 - n.exponent_log());
        lemma_scale_cmp(
            nn.units_log(),
            n.units_log(),
            pow10_spec(38 - n.exponent_log()),
        );
        true
    });
    n == a && nn.units == n.units && nn.exponent == n.exponent
}

/// `rescale_exact` to a finer exponent and back returns the original.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, ensures(result))]
pub fn law_rescale_round_trip(a: Decimal, exponent: u8) -> bool {
    if exponent < a.exponent {
        return true;
    }
    match a.rescale_exact(exponent) {
        Ok(w) => {
            // `w`'s units are `a`'s times `10^(exponent - a.exponent)`.
            proof_assert!(w.exponent_log() == exponent@ && exponent@ <= 38);
            proof_assert!(exponent@ >= a.exponent_log());
            proof_assert!({
                lemma_pow10_add(exponent@ - a.exponent_log(), 38 - exponent@);
                lemma_pow10_pos(38 - exponent@);
                lemma_scale_cmp(
                    a.units_log() * pow10_spec(exponent@ - a.exponent_log()),
                    w.units_log(),
                    pow10_spec(38 - exponent@),
                );
                lemma_mul_div_pow10(a.units_log(), exponent@ - a.exponent_log());
                lemma_pow10_pos(38 - a.exponent_log());
                true
            });
            proof_assert!(
                a.units_log() * pow10_spec(38 - a.exponent_log())
                    == (a.units_log() * pow10_spec(exponent@ - a.exponent_log()))
                        * pow10_spec(38 - exponent@)
            );
            proof_assert!(
                w.units_log() == a.units_log() * pow10_spec(exponent@ - a.exponent_log())
            );
            match w.rescale_exact(a.exponent) {
                Ok(back) => {
                    proof_assert!({
                        lemma_scale_cmp(
                            back.units_log(),
                            a.units_log(),
                            pow10_spec(38 - a.exponent_log()),
                        );
                        true
                    });
                    proof_assert!(back.value38() == a.value38());
                    proof_assert!(back.exponent_log() == a.exponent_log());
                    proof_assert!(
                        back.units_log() * pow10_spec(38 - a.exponent_log())
                            == a.units_log() * pow10_spec(38 - a.exponent_log())
                    );
                    proof_assert!(back.units_log() == a.units_log());
                    back.units == a.units && back.exponent == a.exponent
                }
                // One arm per case, so each is refuted on its own.
                Err(RescaleExactRejection::PrecisionTooFine(_)) => false,
                Err(RescaleExactRejection::Overflow(_)) => {
                    // Only when the exponents are equal, and then nothing is
                    // widened.
                    proof_assert!(exponent@ == a.exponent_log());
                    proof_assert!(pow10_spec(0) == 1);
                    false
                }
                Err(RescaleExactRejection::Inexact(_)) => {
                    proof_assert!(
                        (a.units_log() * pow10_spec(exponent@ - a.exponent_log()))
                            % pow10_spec(exponent@ - a.exponent_log())
                            == 0
                    );
                    false
                }
            }
        }
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(units: u128, exponent: u8) -> Decimal {
        Decimal::try_new(units, exponent).unwrap()
    }

    fn ss(value: i128, exponent: u8) -> SignedDecimal {
        SignedDecimal::try_new(value < 0, value.unsigned_abs(), exponent).unwrap()
    }

    fn parts(v: Decimal) -> (u128, u8) {
        (v.units(), v.exponent())
    }

    fn signed_parts(v: SignedDecimal) -> (bool, u128, u8) {
        (v.is_negative(), v.units(), v.exponent())
    }

    #[test]
    fn new_checks_precision() {
        assert_eq!(parts(s(15, 1)), (15, 1));
        assert_eq!(parts(s(1, 38)), (1, 38));
        assert!(matches!(Decimal::try_new(1, 39), Err(PrecisionTooFine)));
        assert!(matches!(
            SignedDecimal::try_new(true, 1, 39),
            Err(PrecisionTooFine)
        ));
    }

    #[test]
    fn zero() {
        assert!(Decimal::ZERO.is_zero());
        assert!(Decimal::zero().is_zero());
        assert!(s(0, 9).is_zero());
        assert!(!s(1, 9).is_zero());
        assert!(SignedDecimal::ZERO.is_zero());
        // Zero is never negative.
        let negative_zero = SignedDecimal::try_new(true, 0, 2).unwrap();
        assert!(!negative_zero.is_negative());
        assert_eq!(negative_zero, SignedDecimal::ZERO);
    }

    #[test]
    fn add_takes_the_finer_exponent() {
        assert_eq!(parts(s(15, 1).checked_add(s(1, 3)).unwrap()), (1501, 3));
        assert_eq!(parts(s(1, 3).checked_add(s(15, 1)).unwrap()), (1501, 3));
        assert_eq!(parts(s(2, 0).checked_add(s(3, 0)).unwrap()), (5, 0));
        assert!(matches!(
            s(u128::MAX, 0).checked_add(s(1, 0)),
            Err(Overflow)
        ));
        // The coarser operand does not fit once widened.
        assert!(matches!(
            s(u128::MAX, 0).checked_add(s(0, 1)),
            Err(Overflow)
        ));
    }

    #[test]
    fn sub() {
        assert_eq!(parts(s(15, 1).checked_sub(s(1, 3)).unwrap()), (1499, 3));
        assert_eq!(parts(s(15, 1).checked_sub(s(15, 1)).unwrap()), (0, 1));
        assert!(matches!(
            s(1, 3).checked_sub(s(15, 1)),
            Err(SubRejection::Negative(_))
        ));
        // `other` is coarser and does not fit once widened: it is larger.
        assert!(matches!(
            s(1, 38).checked_sub(s(u128::MAX, 0)),
            Err(SubRejection::Negative(_))
        ));
        // `self` is coarser and larger, but does not fit at exponent 38.
        assert!(matches!(
            s(4, 0).checked_sub(s(1, 38)),
            Err(SubRejection::Overflow(_))
        ));
    }

    #[test]
    fn mul_is_exact() {
        // 1.5 * 0.50 = 0.75: trailing zeros are stripped before multiplying.
        assert_eq!(parts(s(15, 1).checked_mul(s(50, 2)).unwrap()), (75, 2));
        assert_eq!(parts(s(2, 0).checked_mul(s(3, 0)).unwrap()), (6, 0));
        assert_eq!(parts(s(0, 5).checked_mul(s(7, 3)).unwrap()), (0, 3));
        assert!(matches!(
            s(1, 20).checked_mul(s(1, 19)),
            Err(MulRejection::PrecisionTooFine(_))
        ));
        assert!(matches!(
            s(u128::MAX, 0).checked_mul(s(2, 0)),
            Err(MulRejection::Overflow(_))
        ));
        assert_eq!(
            parts(s(u128::MAX, 0).checked_mul(s(1, 0)).unwrap()),
            (u128::MAX, 0)
        );
    }

    #[test]
    fn mul_round_rounds_once() {
        use Rounding::*;
        // 1.25 * 0.5 = 0.625, to two places.
        let (a, b) = (s(125, 2), s(5, 1));
        assert_eq!(parts(a.mul_round(b, 2, TowardZero).unwrap()), (62, 2));
        assert_eq!(parts(a.mul_round(b, 2, AwayFromZero).unwrap()), (63, 2));
        assert_eq!(parts(a.mul_round(b, 2, HalfAwayFromZero).unwrap()), (63, 2));
        // To a finer exponent the product is exact.
        assert_eq!(parts(a.mul_round(b, 5, TowardZero).unwrap()), (62500, 5));
        assert_eq!(parts(a.mul_round(b, 3, AwayFromZero).unwrap()), (625, 3));
        // Trailing zeros do not count as digits to round away.
        assert_eq!(
            parts(
                s(2 * 10u128.pow(28), 28)
                    .mul_round(s(3 * 10u128.pow(28), 28), 0, TowardZero)
                    .unwrap()
            ),
            (6, 0)
        );
        // 28 places times 28 places to 2: 54 digits are rounded away.
        let third = s(3_333_333_333_333_333_333_333_333_333, 28);
        assert_eq!(
            parts(third.mul_round(third, 2, TowardZero).unwrap()),
            (11, 2)
        );
        assert_eq!(
            parts(third.mul_round(third, 2, AwayFromZero).unwrap()),
            (12, 2)
        );
        assert_eq!(
            parts(third.mul_round(third, 1, HalfAwayFromZero).unwrap()),
            (1, 1)
        );
        assert!(matches!(
            a.mul_round(b, 39, TowardZero),
            Err(MulRejection::PrecisionTooFine(_))
        ));
        assert!(matches!(
            s(u128::MAX, 0).mul_round(s(2, 0), 0, TowardZero),
            Err(MulRejection::Overflow(_))
        ));
        assert!(matches!(
            s(u128::MAX, 1).mul_round(s(1, 0), 2, TowardZero),
            Err(MulRejection::Overflow(_))
        ));
        // u128::MAX * 0.5 fits once rounded.
        assert_eq!(
            parts(s(u128::MAX, 0).mul_round(s(5, 1), 0, TowardZero).unwrap()),
            (u128::MAX / 2, 0)
        );
    }

    #[test]
    fn div_rounds_once() {
        use Rounding::*;
        // 1 / 3 to four places.
        let (one, three) = (s(1, 0), s(3, 0));
        assert_eq!(
            parts(one.checked_div(three, 4, TowardZero).unwrap()),
            (3333, 4)
        );
        assert_eq!(
            parts(one.checked_div(three, 4, AwayFromZero).unwrap()),
            (3334, 4)
        );
        assert_eq!(
            parts(one.checked_div(three, 4, HalfAwayFromZero).unwrap()),
            (3333, 4)
        );
        // 2 / 3 rounds up at the half.
        assert_eq!(
            parts(s(2, 0).checked_div(three, 4, HalfAwayFromZero).unwrap()),
            (6667, 4)
        );
        // The exponents of the operands do not change the value: 1.50 / 0.5 = 3.
        assert_eq!(
            parts(s(150, 2).checked_div(s(5, 1), 0, TowardZero).unwrap()),
            (3, 0)
        );
        assert_eq!(
            parts(s(150, 2).checked_div(s(5, 1), 3, TowardZero).unwrap()),
            (3000, 3)
        );
        // A dividend finer than the result: 0.0049 / 1 to two places.
        assert_eq!(
            parts(s(49, 4).checked_div(one, 2, TowardZero).unwrap()),
            (0, 2)
        );
        assert_eq!(
            parts(s(49, 4).checked_div(one, 2, AwayFromZero).unwrap()),
            (1, 2)
        );
        assert_eq!(
            parts(s(49, 4).checked_div(one, 2, HalfAwayFromZero).unwrap()),
            (0, 2)
        );
        assert_eq!(
            parts(s(50, 4).checked_div(one, 2, HalfAwayFromZero).unwrap()),
            (1, 2)
        );
        // 1 / (1/3 at 28 places) at 28 places: a scale-up by 10^56.
        let third = s(3_333_333_333_333_333_333_333_333_333, 28);
        assert_eq!(
            parts(one.checked_div(third, 28, TowardZero).unwrap()),
            (30_000_000_000_000_000_000_000_000_003, 28)
        );
        assert_eq!(
            parts(s(0, 5).checked_div(three, 2, AwayFromZero).unwrap()),
            (0, 2)
        );
        assert!(matches!(
            one.checked_div(s(0, 3), 2, TowardZero),
            Err(DivRejection::DivisionByZero(_))
        ));
        assert!(matches!(
            one.checked_div(three, 39, TowardZero),
            Err(DivRejection::PrecisionTooFine(_))
        ));
        assert!(matches!(
            s(u128::MAX, 0).checked_div(s(1, 1), 0, TowardZero),
            Err(DivRejection::Overflow(_))
        ));
    }

    #[test]
    fn to_integer_rounds() {
        use Rounding::*;
        assert_eq!(s(25, 1).to_integer(TowardZero), 2);
        assert_eq!(s(25, 1).to_integer(AwayFromZero), 3);
        assert_eq!(s(25, 1).to_integer(HalfAwayFromZero), 3);
        assert_eq!(s(24, 1).to_integer(HalfAwayFromZero), 2);
        assert_eq!(s(7, 0).to_integer(AwayFromZero), 7);
        assert_eq!(s(u128::MAX, 0).to_integer(HalfAwayFromZero), u128::MAX);
        assert_eq!(s(1, 38).to_integer(AwayFromZero), 1);
        assert_eq!(s(u128::MAX, 38).to_integer(TowardZero), 3);
    }

    #[test]
    fn signed_div_and_mul_round() {
        use Rounding::*;
        assert_eq!(
            signed_parts(ss(-1, 0).checked_div(ss(3, 0), 2, AwayFromZero).unwrap()),
            (true, 34, 2)
        );
        assert_eq!(
            signed_parts(ss(-1, 0).checked_div(ss(-3, 0), 2, TowardZero).unwrap()),
            (false, 33, 2)
        );
        // A result rounded to zero is not negative.
        assert_eq!(
            signed_parts(ss(-1, 3).checked_div(ss(3, 0), 2, TowardZero).unwrap()),
            (false, 0, 2)
        );
        assert_eq!(
            signed_parts(ss(-125, 2).mul_round(ss(5, 1), 2, TowardZero).unwrap()),
            (true, 62, 2)
        );
        assert_eq!(
            signed_parts(ss(-1, 2).mul_round(ss(1, 2), 2, TowardZero).unwrap()),
            (false, 0, 2)
        );
        assert!(matches!(
            ss(-1, 0).checked_div(ss(0, 0), 2, TowardZero),
            Err(DivRejection::DivisionByZero(_))
        ));
    }

    #[test]
    fn normalize_strips_trailing_zeros() {
        assert_eq!(parts(s(1500, 3).normalize()), (15, 1));
        assert_eq!(parts(s(0, 7).normalize()), (0, 0));
        assert_eq!(parts(s(1500, 0).normalize()), (1500, 0));
        assert_eq!(signed_parts(ss(-2500, 3).normalize()), (true, 25, 1));
    }

    #[test]
    fn rescale() {
        assert_eq!(
            parts(s(15, 1).rescale(3, Rounding::TowardZero).unwrap()),
            (1500, 3)
        );
        assert_eq!(
            parts(s(1499, 3).rescale(1, Rounding::TowardZero).unwrap()),
            (14, 1)
        );
        assert_eq!(
            parts(s(1491, 3).rescale(1, Rounding::AwayFromZero).unwrap()),
            (15, 1)
        );
        assert_eq!(
            parts(s(1450, 3).rescale(1, Rounding::HalfAwayFromZero).unwrap()),
            (15, 1)
        );
        assert_eq!(
            parts(s(1449, 3).rescale(1, Rounding::HalfAwayFromZero).unwrap()),
            (14, 1)
        );
        assert!(matches!(
            s(u128::MAX, 0).rescale(1, Rounding::TowardZero),
            Err(RescaleRejection::Overflow(_))
        ));
        assert!(matches!(
            s(1, 0).rescale(39, Rounding::TowardZero),
            Err(RescaleRejection::PrecisionTooFine(_))
        ));
        // Rounding is on the magnitude.
        assert_eq!(
            signed_parts(ss(-1491, 3).rescale(1, Rounding::TowardZero).unwrap()),
            (true, 14, 1)
        );
        assert_eq!(
            signed_parts(ss(-1491, 3).rescale(1, Rounding::AwayFromZero).unwrap()),
            (true, 15, 1)
        );
        // A negative value that rounds to zero is zero, not negative zero.
        assert_eq!(
            signed_parts(ss(-4, 3).rescale(1, Rounding::TowardZero).unwrap()),
            (false, 0, 1)
        );
    }

    #[test]
    fn rescale_exact() {
        assert_eq!(parts(s(1500, 3).rescale_exact(1).unwrap()), (15, 1));
        assert_eq!(parts(s(15, 1).rescale_exact(4).unwrap()), (15000, 4));
        assert!(matches!(
            s(1501, 3).rescale_exact(1),
            Err(RescaleExactRejection::Inexact(_))
        ));
        assert!(matches!(
            s(u128::MAX, 0).rescale_exact(1),
            Err(RescaleExactRejection::Overflow(_))
        ));
        assert!(matches!(
            s(1, 0).rescale_exact(39),
            Err(RescaleExactRejection::PrecisionTooFine(_))
        ));
    }

    #[test]
    fn compares_by_value() {
        assert_eq!(s(10, 1), s(1, 0));
        assert_eq!(s(1, 0), s(10u128.pow(38), 38));
        assert!(s(15, 1) > s(149, 2));
        assert!(s(149, 2) < s(15, 1));
        assert!(s(u128::MAX, 0) > s(u128::MAX, 38));
        assert_eq!(s(0, 0), s(0, 38));
        assert_eq!(ss(-10, 1), ss(-1, 0));
        assert!(ss(-2, 0) < ss(-1, 0));
        assert!(ss(-1, 0) < ss(0, 0));
        assert!(ss(0, 3) < ss(1, 5));
        assert!(ss(-15, 1) < ss(-149, 2));
        assert_ne!(ss(-1, 0), ss(1, 0));
    }

    #[test]
    fn signed_add_and_sub() {
        assert_eq!(
            signed_parts(ss(15, 1).checked_add(ss(-1, 3)).unwrap()),
            (false, 1499, 3)
        );
        assert_eq!(
            signed_parts(ss(-15, 1).checked_add(ss(1, 3)).unwrap()),
            (true, 1499, 3)
        );
        assert_eq!(
            signed_parts(ss(1, 3).checked_sub(ss(15, 1)).unwrap()),
            (true, 1499, 3)
        );
        assert_eq!(
            signed_parts(ss(-2, 0).checked_add(ss(-3, 0)).unwrap()),
            (true, 5, 0)
        );
        assert_eq!(
            signed_parts(ss(-2, 0).checked_sub(ss(-2, 0)).unwrap()),
            (false, 0, 0)
        );
        assert_eq!(
            signed_parts(ss(0, 0).checked_sub(ss(0, 2)).unwrap()),
            (false, 0, 2)
        );
        let max = SignedDecimal::try_new(false, u128::MAX, 0).unwrap();
        let min = SignedDecimal::try_new(true, u128::MAX, 0).unwrap();
        assert!(matches!(max.checked_add(ss(1, 0)), Err(Overflow)));
        assert!(matches!(min.checked_sub(ss(1, 0)), Err(Overflow)));
        assert_eq!(signed_parts(min.checked_add(max).unwrap()), (false, 0, 0));
    }

    #[test]
    fn signed_mul() {
        assert_eq!(
            signed_parts(ss(-15, 1).checked_mul(ss(2, 0)).unwrap()),
            (true, 30, 1)
        );
        assert_eq!(
            signed_parts(ss(-15, 1).checked_mul(ss(-2, 0)).unwrap()),
            (false, 30, 1)
        );
        assert_eq!(
            signed_parts(ss(-15, 1).checked_mul(ss(0, 0)).unwrap()),
            (false, 0, 1)
        );
    }

    #[test]
    fn neg_abs_and_conversions() {
        assert_eq!(signed_parts(ss(5, 1).neg()), (true, 5, 1));
        assert_eq!(signed_parts(ss(-5, 1).neg()), (false, 5, 1));
        assert_eq!(signed_parts(ss(0, 1).neg()), (false, 0, 1));
        assert_eq!(signed_parts(ss(-5, 1).abs()), (false, 5, 1));
        assert_eq!(parts(ss(-5, 1).magnitude()), (5, 1));
        assert_eq!(parts(Decimal::try_from(ss(5, 1)).unwrap()), (5, 1));
        assert!(matches!(Decimal::try_from(ss(-5, 1)), Err(Negative)));
        assert_eq!(SignedDecimal::from(s(5, 1)), ss(5, 1));
        assert_eq!(parts(Decimal::from(7u64)), (7, 0));
        assert_eq!(parts(Decimal::from(7u32)), (7, 0));
        assert_eq!(signed_parts(SignedDecimal::from(7u64)), (false, 7, 0));
        assert_eq!(signed_parts(SignedDecimal::from(7u32)), (false, 7, 0));
        assert_eq!(signed_parts(SignedDecimal::from(-7i64)), (true, 7, 0));
        assert_eq!(signed_parts(SignedDecimal::from(-7i32)), (true, 7, 0));
        assert_eq!(
            signed_parts(SignedDecimal::from(i64::MIN)),
            (true, i64::MIN.unsigned_abs() as u128, 0)
        );
        assert_eq!(
            signed_parts(SignedDecimal::from(i64::MAX)),
            (false, i64::MAX as u128, 0)
        );
    }

    #[test]
    fn laws_hold_on_samples() {
        let samples = [
            s(0, 0),
            s(0, 38),
            s(1, 0),
            s(15, 1),
            s(1500, 3),
            s(7, 38),
            s(u128::MAX, 0),
            s(u128::MAX, 38),
            s(12345678901234567890, 11),
        ];
        for a in samples {
            assert!(law_normalize(a));
            for e in [0, 1, 3, 11, 38, 39] {
                assert!(law_rescale_round_trip(a, e));
            }
            for b in samples {
                assert!(law_add_commutes(a, b));
                assert!(law_add_sub(a, b));
            }
        }
    }
}
