//! `Share`: a fraction of a whole, from none to all of it, and splitting a
//! quantity by one.

use crate::{
    AboveWhole, DivisionByZero, FixedPoint, NumericUnit, PureValue, Quantity, Rational, Rounding,
    Scale, ShareRejection, ShareValueRejection, Signed, Unit, Unsigned, raw,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{
    invariant::Invariant,
    logic::{
        Int,
        ord::{OrdLogic, PartialOrdLogic},
        real::Real,
    },
    macros::*,
    model::DeepModel,
};

/// A share of a whole: an unsigned [`Rational`] with `num <= den`.
#[derive(Clone, Copy, Debug)]
pub struct Share {
    num: u128,
    den: u128,
}

#[cfg(creusot)]
impl Invariant for Share {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { self.num_log() <= self.den_log() && self.den_log() != 0 }
    }
}

#[cfg(creusot)]
impl Share {
    /// The numerator, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn num_log(self) -> Int {
        pearlite! { self.num@ }
    }

    /// The denominator, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn den_log(self) -> Int {
        pearlite! { self.den@ }
    }
}

impl TryFrom<Rational<Unsigned>> for Share {
    type Error = AboveWhole;

    /// The share with the numerator and denominator of `value`. `AboveWhole`
    /// exactly when the value is above one.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.num_log() == value.num_log() && s.den_log() == value.den_log(),
        Err(_) => value.num_log() > value.den_log(),
    }))]
    fn try_from(value: Rational<Unsigned>) -> Result<Self, Self::Error> {
        match Share::try_new(value.num(), value.den()) {
            Ok(s) => Ok(s),
            Err(ShareRejection::AboveWhole(e)) => Err(e),
            // Not taken: the denominator is not zero, and `try_new` never
            // returns `Negative`.
            Err(ShareRejection::DivisionByZero(_)) | Err(ShareRejection::Negative(_)) => {
                proof_assert!(false);
                Err(AboveWhole)
            }
        }
    }
}

impl TryFrom<Rational<Signed>> for Share {
    type Error = ShareRejection;

    /// The share with the numerator and denominator of `value`. `Negative`
    /// exactly when the value is below zero, `AboveWhole` exactly when it is
    /// above one.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => !value.negative_log()
            && s.num_log() == value.num_log() && s.den_log() == value.den_log(),
        Err(ShareRejection::Negative(_)) => value.negative_log(),
        Err(ShareRejection::AboveWhole(_)) => !value.negative_log()
            && value.num_log() > value.den_log(),
        Err(_) => false,
    }))]
    fn try_from(value: Rational<Signed>) -> Result<Self, Self::Error> {
        let magnitude = match value.try_unsigned() {
            Ok(m) => m,
            Err(e) => return Err(ShareRejection::Negative(e)),
        };
        match Share::try_from(magnitude) {
            Ok(s) => Ok(s),
            Err(e) => Err(ShareRejection::AboveWhole(e)),
        }
    }
}

// A numeric quantity as a share, in one step: its value (`2.5 %` is `1/40`),
// in `0..=1`. One impl per number type and sign, through the proved
// `TryFrom<Rational>` above.

macro_rules! share_from_unsigned_numeric {
    ($number:ty, [$($generics:tt)*]) => {
impl<V: NumericUnit, $($generics)*> TryFrom<Quantity<V, $number>> for Share {
    type Error = ShareValueRejection;

    /// The share with the value of `value` (its count over `PER_ONE`).
    /// `AboveWhole` exactly when the value is above one, `Overflow` when the
    /// value does not fit a `Rational`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => exists<v: Rational<Unsigned>> value.pure_value_log(v)
            && s.num_log() == v.num_log() && s.den_log() == v.den_log(),
        Err(ShareValueRejection::AboveWhole(_)) => exists<v: Rational<Unsigned>>
            value.pure_value_log(v) && v.num_log() > v.den_log(),
        Err(ShareValueRejection::Overflow(_)) => value.value_overflows_log(),
        Err(ShareValueRejection::Negative(_)) => false,
    }))]
    fn try_from(value: Quantity<V, $number>) -> Result<Self, ShareValueRejection> {
        let v = match value.try_value() {
            Ok(v) => v,
            Err(e) => return Err(ShareValueRejection::Overflow(e)),
        };
        match Share::try_from(v) {
            Ok(s) => Ok(s),
            Err(e) => Err(ShareValueRejection::AboveWhole(e)),
        }
    }
}
    };
}

macro_rules! share_from_signed_numeric {
    ($number:ty, [$($generics:tt)*]) => {
impl<V: NumericUnit, $($generics)*> TryFrom<Quantity<V, $number>> for Share {
    type Error = ShareValueRejection;

    /// The share with the value of `value` (its count over `PER_ONE`).
    /// `Negative` exactly when the value is below zero, `AboveWhole` exactly
    /// when it is above one, `Overflow` when the value does not fit a
    /// `Rational`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => exists<v: Rational<Signed>> value.pure_value_log(v) && !v.negative_log()
            && s.num_log() == v.num_log() && s.den_log() == v.den_log(),
        Err(ShareValueRejection::Negative(_)) => exists<v: Rational<Signed>>
            value.pure_value_log(v) && v.negative_log(),
        Err(ShareValueRejection::AboveWhole(_)) => exists<v: Rational<Signed>>
            value.pure_value_log(v) && !v.negative_log() && v.num_log() > v.den_log(),
        Err(ShareValueRejection::Overflow(_)) => value.value_overflows_log(),
    }))]
    fn try_from(value: Quantity<V, $number>) -> Result<Self, ShareValueRejection> {
        let v = match value.try_value() {
            Ok(v) => v,
            Err(e) => return Err(ShareValueRejection::Overflow(e)),
        };
        match Share::try_from(v) {
            Ok(s) => Ok(s),
            Err(ShareRejection::Negative(e)) => Err(ShareValueRejection::Negative(e)),
            Err(ShareRejection::AboveWhole(e)) => Err(ShareValueRejection::AboveWhole(e)),
            // Not taken: `TryFrom<Rational<Signed>>` returns neither.
            Err(ShareRejection::DivisionByZero(_)) => {
                proof_assert!(false);
                Err(ShareValueRejection::Overflow(crate::Overflow))
            }
        }
    }
}
    };
}

share_from_unsigned_numeric!(Rational<Unsigned>, []);
share_from_unsigned_numeric!(FixedPoint<Sc, Unsigned>, [Sc: Scale]);
share_from_signed_numeric!(Rational<Signed>, []);
share_from_signed_numeric!(FixedPoint<Sc, Signed>, [Sc: Scale]);

impl From<Share> for Rational<Unsigned> {
    #[cfg_attr(creusot, ensures(result.num_log() * share.den_log() == share.num_log() * result.den_log()))]
    fn from(share: Share) -> Self {
        Rational::from_parts(false, share.num, share.den)
    }
}

impl Share {
    /// The share `num / den`. `DivisionByZero` exactly when `den == 0`,
    /// `AboveWhole` exactly when `den != 0` and `num > den`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.num_log() == num@ && s.den_log() == den@,
        Err(ShareRejection::DivisionByZero(_)) => den@ == 0,
        Err(ShareRejection::AboveWhole(_)) => den@ != 0 && num@ > den@,
        Err(ShareRejection::Negative(_)) => false,
    }))]
    pub fn try_new(num: u128, den: u128) -> Result<Self, ShareRejection> {
        if den == 0 {
            return Err(ShareRejection::DivisionByZero(DivisionByZero));
        }
        if num > den {
            return Err(ShareRejection::AboveWhole(AboveWhole));
        }
        Ok(Self { num, den })
    }

    /// No part of the whole: `0 / 1`.
    #[cfg_attr(creusot, ensures(result.num_log() == 0 && result.den_log() == 1))]
    pub fn none() -> Self {
        Self { num: 0, den: 1 }
    }

    /// All of the whole: `1 / 1`.
    #[cfg_attr(creusot, ensures(result.num_log() == 1 && result.den_log() == 1))]
    pub fn whole() -> Self {
        Self { num: 1, den: 1 }
    }

    /// The numerator. At most the denominator.
    #[cfg_attr(creusot, ensures(result@ == self.num_log() && result@ <= self.den_log()))]
    pub fn num(self) -> u128 {
        self.num
    }

    /// The denominator. Never zero.
    #[cfg_attr(creusot, ensures(result@ == self.den_log() && result@ != 0))]
    pub fn den(self) -> u128 {
        self.den
    }

    /// This share as an exact value, in lowest terms.
    #[cfg_attr(creusot, ensures(result.num_log() * self.den_log() == self.num_log() * result.den_log()))]
    pub fn to_rational(self) -> Rational<Unsigned> {
        Rational::from(self)
    }

    /// The rest of the whole: `(den - num) / den`. Exact.
    #[cfg_attr(creusot, ensures(
        result.num_log() == self.den_log() - self.num_log() && result.den_log() == self.den_log()
    ))]
    pub fn complement(self) -> Self {
        match raw::checked_sub(self.den, self.num) {
            Some(num) => Self { num, den: self.den },
            // Proved unreachable: a share has `num <= den`.
            None => {
                proof_assert!(false);
                self
            }
        }
    }
}

/// Splits `share` off `units`: `(part, rest)` with `part` equal to
/// `units * share` rounded with `rounding`, and `rest` what is left. The two
/// add back to `units`, whatever the rounding.
#[cfg_attr(creusot, ensures(
    result.0@ == round_div(units@ * share.num_log(), share.den_log(), rounding)
        && result.0@ + result.1@ == units@
))]
fn split_units(units: u128, share: Share, rounding: Rounding) -> (u128, u128) {
    proof_assert!(units@ * share.num_log() <= share.den_log() * units@);
    proof_assert!({
        lemma_round_div_upper(units@ * share.num_log(), share.den_log(), units@, rounding);
        true
    });
    let part = match raw::mul_div(units, share.num, share.den, rounding) {
        Some(part) => part,
        // Proved unreachable: the rounded part is at most `units`.
        None => {
            proof_assert!(false);
            return (units, 0);
        }
    };
    match raw::checked_sub(units, part) {
        Some(rest) => (part, rest),
        // Proved unreachable: `part <= units`.
        None => {
            proof_assert!(false);
            (units, 0)
        }
    }
}

impl<U: Unit, Sc: Scale> Quantity<U, FixedPoint<Sc, Unsigned>> {
    /// Splits `share` off this quantity: `(part, rest)` with the count of
    /// `part` equal to `self * share` rounded with `rounding`, and `rest` what
    /// is left. The two always add back to `self` and keep its unit and
    /// scale; the split cannot fail.
    ///
    /// Not "compute then round": the rounding only decides which part gets
    /// the indivisible remainder, so nothing is lost (as with `allocate`).
    #[cfg_attr(creusot, ensures(
        result.0.number_log().unscaled_log() == round_div(
            self.number_log().unscaled_log() * share.num_log(), share.den_log(), rounding)
            && result.0.number_log().value38() + result.1.number_log().value38()
                == self.number_log().value38()
            && result.0.unit_log() == self.unit_log()
            && result.1.unit_log() == self.unit_log()
    ))]
    pub fn split_share(self, share: Share, rounding: Rounding) -> (Self, Self) {
        let number = self.number();
        let (part, rest) = split_units(number.unscaled(), share, rounding);
        let (p, r) = number.split_unscaled(part, rest);
        (
            Quantity::pair(p, self.unit()),
            Quantity::pair(r, self.unit()),
        )
    }
}

impl<U: Unit, Sc: Scale> Quantity<U, FixedPoint<Sc, Signed>> {
    /// Splits `share` off this signed quantity: both parts have the sign of
    /// `self` (or are zero), the count of `part` is the magnitude times
    /// `share` rounded with `rounding` (rounding is by magnitude), and the
    /// two add back to `self`.
    #[cfg_attr(creusot, ensures(
        result.0.number_log().unscaled_log() == round_div(
            self.number_log().unscaled_log() * share.num_log(), share.den_log(), rounding)
            && result.0.number_log().value38() + result.1.number_log().value38()
                == self.number_log().value38()
            && result.0.unit_log() == self.unit_log()
            && result.1.unit_log() == self.unit_log()
    ))]
    pub fn split_share(self, share: Share, rounding: Rounding) -> (Self, Self) {
        let number = self.number();
        let (part, rest) = split_units(number.unscaled(), share, rounding);
        let (p, r) = number.split_unscaled(part, rest);
        (
            Quantity::pair(p, self.unit()),
            Quantity::pair(r, self.unit()),
        )
    }
}

// ------------------------------------------------------ equality and order

#[cfg(creusot)]
impl DeepModel for Share {
    type DeepModelTy = Real;

    #[logic(open)]
    fn deep_model(self) -> Real {
        frac(self.num_log(), self.den_log())
    }
}

impl Share {
    /// This share as an exact value, with the same real value.
    #[cfg_attr(creusot, ensures(result.num_log() * self.den_log() == self.num_log() * result.den_log()))]
    #[cfg_attr(creusot, ensures(result.deep_model() == self.deep_model()))]
    fn value(self) -> Rational<Unsigned> {
        let r = self.to_rational();
        proof_assert!({
            r.lemma_invariant();
            lemma_frac_cmp(r.snum_log(), r.den_log(), self.num_log(), self.den_log());
            r.snum_log() == r.num_log()
        });
        r
    }

    /// What `Hash` hashes: the exact value's parts. Equal shares have equal
    /// exact values, so equal parts (`Rational::lemma_equal_values_equal_parts`).
    #[cfg_attr(creusot, ensures(result.0 == false
        && result.1@ * self.den_log() == self.num_log() * result.2@))]
    pub(crate) fn hash_parts(self) -> (bool, u128, u128) {
        let r = self.value();
        proof_assert!({
            r.lemma_invariant();
            true
        });
        r.hash_parts()
    }
}

/// By value: `1/2 == 50/100`.
impl PartialEq for Share {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.value() == other.value()
    }
}

impl Eq for Share {}

impl PartialOrd for Share {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().partial_cmp_log((*other).deep_model())))]
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Share {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().cmp_log((*other).deep_model())))]
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.value().cmp(&other.value())
    }
}
