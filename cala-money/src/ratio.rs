//! `Ratio` and `Share`: exact fractions of two integers.
//!
//! A ratio is never rounded. Rounding happens once, when a ratio is applied to
//! an amount (`Amount::mul_ratio`, `Amount::split`, `Rate::convert`), and a
//! comparison against a ratio is done by cross-multiplication, with no
//! division at all.

use core::cmp::Ordering;

use crate::{
    AboveWhole, Amount, Currency, Decimal, DivisionByZero, Overflow, PercentShareRejection,
    PrecisionTooFine, Rounding, ShareRejection, SignedAmount, StaticCurrency, raw,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*};

/// The fraction `num / den`, with `den != 0`. Not reduced: the two integers
/// are kept as given.
#[derive(Clone, Copy, Debug)]
pub struct Ratio {
    num: u128,
    den: u128,
}

#[cfg(creusot)]
impl Invariant for Ratio {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { self.den_log() != 0 }
    }
}

#[cfg(creusot)]
impl Ratio {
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

impl Ratio {
    /// `num / den`. `DivisionByZero` exactly when `den == 0`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log() == num@ && r.den_log() == den@,
        Err(_) => den@ == 0,
    }))]
    pub fn try_new(num: u128, den: u128) -> Result<Self, DivisionByZero> {
        if den == 0 {
            Err(DivisionByZero)
        } else {
            Ok(Self { num, den })
        }
    }

    /// The ratio equal to `value`: its units over `10^exponent`. Exact, and
    /// cannot fail.
    #[cfg_attr(creusot, ensures(
        result.num_log() == value.units_log()
            && result.den_log() == pow10_spec(value.exponent_log())
    ))]
    pub fn from_decimal(value: Decimal) -> Self {
        proof_assert!({
            lemma_pow10_pos(value.exponent_log());
            true
        });
        match raw::pow10(value.exponent()) {
            Some(den) => Self {
                num: value.units(),
                den,
            },
            // Proved unreachable: the exponent of a `Decimal` is at most 38.
            None => {
                proof_assert!(false);
                Self { num: 0, den: 1 }
            }
        }
    }

    /// The ratio `percent / 100`: its units over `10^(exponent + 2)`. Exact.
    /// `PrecisionTooFine` exactly when `percent` has more than 36 decimal
    /// places.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log() == percent.units_log()
            && r.den_log() == pow10_spec(percent.exponent_log() + 2),
        Err(_) => percent.exponent_log() > 36,
    }))]
    pub fn from_percent(percent: Decimal) -> Result<Self, PrecisionTooFine> {
        // The exponent is at most 38, so the sum fits in a `u8`.
        let exponent = match percent.exponent().checked_add(2) {
            Some(exponent) => exponent,
            None => return Err(PrecisionTooFine),
        };
        proof_assert!({
            lemma_pow10_pos(exponent@);
            true
        });
        match raw::pow10(exponent) {
            Some(den) => Ok(Self {
                num: percent.units(),
                den,
            }),
            None => Err(PrecisionTooFine),
        }
    }

    /// The numerator.
    #[cfg_attr(creusot, ensures(result@ == self.num_log()))]
    pub fn num(self) -> u128 {
        self.num
    }

    /// The denominator. Never zero.
    #[cfg_attr(creusot, ensures(result@ == self.den_log() && result@ != 0))]
    pub fn den(self) -> u128 {
        self.den
    }

    /// `den / num`. Exact. `DivisionByZero` exactly when the numerator is zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log() == self.den_log() && r.den_log() == self.num_log(),
        Err(_) => self.num_log() == 0,
    }))]
    pub fn inverse(self) -> Result<Self, DivisionByZero> {
        Self::try_new(self.den, self.num)
    }

    /// Compares the fraction `a / b` with this ratio, exactly: the result is
    /// the order of `a * den` against `num * b`, computed on the full 256-bit
    /// products. There is no division, no rounding and no overflow.
    ///
    /// For `b != 0` that is the order of `a / b` against `num / den`. For
    /// `b == 0` it is `Greater` unless `a` is zero too.
    #[cfg_attr(creusot, ensures(match result {
        Ordering::Less => a@ * self.den_log() < self.num_log() * b@,
        Ordering::Equal => a@ * self.den_log() == self.num_log() * b@,
        Ordering::Greater => a@ * self.den_log() > self.num_log() * b@,
    }))]
    pub fn cmp_fraction(self, a: u128, b: u128) -> Ordering {
        raw::cmp_products(a, self.den, self.num, b)
    }

    /// Compares `part / whole` with this ratio, exactly, as
    /// [`Ratio::cmp_fraction`] on the units. Both amounts have the same
    /// currency and precision, so the units compare as the values do.
    #[cfg_attr(creusot, ensures(match result {
        Ordering::Less => part.units_log() * self.den_log() < self.num_log() * whole.units_log(),
        Ordering::Equal => part.units_log() * self.den_log() == self.num_log() * whole.units_log(),
        Ordering::Greater => part.units_log() * self.den_log() > self.num_log() * whole.units_log(),
    }))]
    pub fn cmp_amounts<C: StaticCurrency, const SUB: u8>(
        self,
        part: Amount<C, SUB>,
        whole: Amount<C, SUB>,
    ) -> Ordering {
        self.cmp_fraction(part.units(), whole.units())
    }

    /// Compares this ratio with `other`, exactly: the order of
    /// `num * other.den` against `other.num * den`, on the full 256-bit
    /// products. Both denominators are positive, so that is the order of the
    /// two fractions; `1/2` and `2/4` are equal.
    #[cfg_attr(creusot, ensures(match result {
        Ordering::Less => self.num_log() * other.den_log() < other.num_log() * self.den_log(),
        Ordering::Equal => self.num_log() * other.den_log() == other.num_log() * self.den_log(),
        Ordering::Greater => self.num_log() * other.den_log() > other.num_log() * self.den_log(),
    }))]
    pub fn cmp_ratio(self, other: Ratio) -> Ordering {
        raw::cmp_products(self.num, other.den, other.num, self.den)
    }

    /// `self * other`: the numerators multiplied and the denominators
    /// multiplied. Exact; the result is not reduced. `Overflow` exactly when
    /// one of the two products does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log() == self.num_log() * other.num_log()
            && r.den_log() == self.den_log() * other.den_log(),
        Err(_) => self.num_log() * other.num_log() > u128::MAX@
            || self.den_log() * other.den_log() > u128::MAX@,
    }))]
    pub fn checked_mul(self, other: Ratio) -> Result<Ratio, Overflow> {
        let num = match self.num.checked_mul(other.num) {
            Some(num) => num,
            None => return Err(Overflow),
        };
        let den = match self.den.checked_mul(other.den) {
            Some(den) => den,
            None => return Err(Overflow),
        };
        proof_assert!({
            lemma_mul_grows(self.den_log(), other.den_log());
            self.den_log() * other.den_log() >= 1
        });
        Ok(Self { num, den })
    }

    /// `self + other`, over the product of the denominators:
    /// `(num * other.den + other.num * den) / (den * other.den)`. Exact; the
    /// result is not reduced. `Overflow` exactly when one of the three
    /// products, or the sum, does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log()
                == self.num_log() * other.den_log() + other.num_log() * self.den_log()
            && r.den_log() == self.den_log() * other.den_log(),
        Err(_) => self.num_log() * other.den_log() > u128::MAX@
            || other.num_log() * self.den_log() > u128::MAX@
            || self.num_log() * other.den_log() + other.num_log() * self.den_log() > u128::MAX@
            || self.den_log() * other.den_log() > u128::MAX@,
    }))]
    pub fn checked_add(self, other: Ratio) -> Result<Ratio, Overflow> {
        let left = match self.num.checked_mul(other.den) {
            Some(left) => left,
            None => return Err(Overflow),
        };
        let right = match other.num.checked_mul(self.den) {
            Some(right) => right,
            None => return Err(Overflow),
        };
        let num = match raw::checked_add(left, right) {
            Some(num) => num,
            None => return Err(Overflow),
        };
        let den = match self.den.checked_mul(other.den) {
            Some(den) => den,
            None => return Err(Overflow),
        };
        proof_assert!({
            lemma_mul_grows(self.den_log(), other.den_log());
            self.den_log() * other.den_log() >= 1
        });
        Ok(Self { num, den })
    }

    /// The whole number `n`: `n / 1`.
    #[cfg_attr(creusot, ensures(result.num_log() == n@ && result.den_log() == 1))]
    pub fn from_integer(n: u128) -> Self {
        Self { num: n, den: 1 }
    }

    /// The same fraction with the numerator and the denominator divided by
    /// their greatest common divisor: `6/4` becomes `3/2`. Use it between the
    /// steps of a chain of [`Ratio::checked_mul`] or [`Ratio::checked_add`],
    /// which do not reduce, to keep the two integers small.
    ///
    /// Proved: the value is unchanged, and neither integer grows. That the
    /// result is in lowest terms is tested, not proved.
    #[cfg_attr(creusot, ensures(
        result.num_log() * self.den_log() == self.num_log() * result.den_log()
            && result.num_log() <= self.num_log()
            && result.den_log() <= self.den_log()
    ))]
    pub fn reduced(self) -> Self {
        let divisor = raw::gcd(self.num, self.den);
        match (
            raw::div_exact(self.num, divisor),
            raw::div_exact(self.den, divisor),
        ) {
            (Some(num), Some(den)) => {
                proof_assert!(num@ * divisor@ == self.num_log());
                proof_assert!(den@ * divisor@ == self.den_log());
                proof_assert!(divisor@ >= 1 && den@ != 0);
                proof_assert!({
                    lemma_mul_grows(num@, divisor@);
                    lemma_mul_grows(den@, divisor@);
                    num@ <= self.num_log() && den@ <= self.den_log()
                });
                proof_assert!({
                    lemma_mul_assoc(num@, den@, divisor@);
                    lemma_mul_swap(num@, den@, divisor@);
                    num@ * (den@ * divisor@) == (num@ * divisor@) * den@
                });
                Self { num, den }
            }
            // Not taken: the greatest common divisor divides both.
            _ => self,
        }
    }

    /// The value as a decimal with the most decimal places that fit:
    /// `num / den` rounded once, with `rounding`, at the largest exponent in
    /// `0..=38` whose rounded units fit in 128 bits. Cannot fail: at exponent
    /// 0 the result is at most the numerator.
    ///
    /// The result is not normalised: `1/4` is `0.25` followed by zeros up to
    /// that exponent. [`Decimal::normalize`] removes them without changing the
    /// value.
    #[cfg_attr(creusot, ensures(
        result.units_log() == round_div(
            self.num_log() * pow10_spec(result.exponent_log()), self.den_log(), rounding)
    ))]
    #[cfg_attr(creusot, ensures(
        forall<e: Int> result.exponent_log() < e && e <= 38 ==> round_div(
            self.num_log() * pow10_spec(e), self.den_log(), rounding) > u128::MAX@
    ))]
    pub fn to_decimal(self, rounding: Rounding) -> Decimal {
        let mut exponent = raw::MAX_DIGITS;
        #[cfg_attr(creusot, invariant(exponent@ <= 38))]
        #[cfg_attr(creusot, invariant(
            forall<e: Int> exponent@ < e && e <= 38 ==> round_div(
                self.num_log() * pow10_spec(e), self.den_log(), rounding) > u128::MAX@
        ))]
        #[cfg_attr(creusot, variant(exponent@))]
        while exponent > 0 {
            if let Some(units) = raw::div_up(self.num, exponent, self.den, rounding) {
                return Decimal::from_raw(units, exponent);
            }
            exponent = match exponent.checked_sub(1) {
                Some(next) => next,
                // Proved unreachable: the loop runs only while `exponent > 0`.
                None => {
                    proof_assert!(false);
                    return Decimal::from_raw(0, 0);
                }
            };
        }
        proof_assert!(exponent@ == 0);
        match raw::div_up(self.num, 0, self.den, rounding) {
            Some(units) => Decimal::from_raw(units, 0),
            // Proved unreachable: `num / den` rounded is at most `num`.
            None => {
                proof_assert!(pow10_spec(0) == 1);
                proof_assert!(self.num_log() * pow10_spec(0) == self.num_log());
                proof_assert!({
                    lemma_mul_grows(self.num_log(), self.den_log());
                    self.num_log() <= self.num_log() * self.den_log()
                });
                proof_assert!(self.num_log() <= self.den_log() * self.num_log());
                proof_assert!({
                    lemma_round_div_upper(self.num_log(), self.den_log(), self.num_log(), rounding);
                    round_div(self.num_log(), self.den_log(), rounding) <= self.num_log()
                });
                proof_assert!(false);
                Decimal::from_raw(0, 0)
            }
        }
    }
}

/// A share of a whole, from none to all of it: a [`Ratio`] with
/// `num <= den`.
#[derive(Clone, Copy, Debug)]
pub struct Share {
    ratio: Ratio,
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
        pearlite! { self.ratio.num_log() }
    }

    /// The denominator, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn den_log(self) -> Int {
        pearlite! { self.ratio.den_log() }
    }
}

impl TryFrom<Ratio> for Share {
    type Error = ShareRejection;

    /// The share with the same numerator and denominator as `ratio`; the
    /// rejections of [`Share::try_new`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.num_log() == ratio.num_log() && s.den_log() == ratio.den_log(),
        Err(ShareRejection::DivisionByZero(_)) => ratio.den_log() == 0,
        Err(ShareRejection::AboveWhole(_)) =>
            ratio.den_log() != 0 && ratio.num_log() > ratio.den_log(),
    }))]
    fn try_from(ratio: Ratio) -> Result<Self, Self::Error> {
        Share::try_new(ratio.num, ratio.den)
    }
}

impl Share {
    /// The share `num / den`. `DivisionByZero` exactly when `den == 0`,
    /// `AboveWhole` exactly when `den != 0` and `num > den`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.num_log() == num@ && s.den_log() == den@,
        Err(ShareRejection::DivisionByZero(_)) => den@ == 0,
        Err(ShareRejection::AboveWhole(_)) => den@ != 0 && num@ > den@,
    }))]
    pub fn try_new(num: u128, den: u128) -> Result<Self, ShareRejection> {
        if den == 0 {
            return Err(ShareRejection::DivisionByZero(DivisionByZero));
        }
        if num > den {
            return Err(ShareRejection::AboveWhole(AboveWhole));
        }
        Ok(Self {
            ratio: Ratio { num, den },
        })
    }

    /// The share `percent / 100`. Exact. `PrecisionTooFine` exactly when
    /// `percent` has more than 36 decimal places, `AboveWhole` exactly when it
    /// has at most 36 and is above 100.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.num_log() == percent.units_log()
            && s.den_log() == pow10_spec(percent.exponent_log() + 2),
        Err(PercentShareRejection::PrecisionTooFine(_)) => percent.exponent_log() > 36,
        Err(PercentShareRejection::AboveWhole(_)) => percent.exponent_log() <= 36
            && percent.units_log() > pow10_spec(percent.exponent_log() + 2),
    }))]
    pub fn from_percent(percent: Decimal) -> Result<Self, PercentShareRejection> {
        match Ratio::from_percent(percent) {
            Err(e) => Err(PercentShareRejection::PrecisionTooFine(e)),
            Ok(ratio) => {
                if ratio.num > ratio.den {
                    Err(PercentShareRejection::AboveWhole(AboveWhole))
                } else {
                    Ok(Self { ratio })
                }
            }
        }
    }

    /// No part of the whole: `0 / 1`.
    #[cfg_attr(creusot, ensures(result.num_log() == 0 && result.den_log() == 1))]
    pub fn none() -> Self {
        Self {
            ratio: Ratio { num: 0, den: 1 },
        }
    }

    /// All of the whole: `1 / 1`.
    #[cfg_attr(creusot, ensures(result.num_log() == 1 && result.den_log() == 1))]
    pub fn whole() -> Self {
        Self {
            ratio: Ratio { num: 1, den: 1 },
        }
    }

    /// The numerator. At most the denominator.
    #[cfg_attr(creusot, ensures(result@ == self.num_log() && result@ <= self.den_log()))]
    pub fn num(self) -> u128 {
        self.ratio.num
    }

    /// The denominator. Never zero.
    #[cfg_attr(creusot, ensures(result@ == self.den_log() && result@ != 0))]
    pub fn den(self) -> u128 {
        self.ratio.den
    }

    /// This share as a plain ratio.
    #[cfg_attr(creusot, ensures(
        result.num_log() == self.num_log() && result.den_log() == self.den_log()
    ))]
    pub fn ratio(self) -> Ratio {
        self.ratio
    }

    /// The rest of the whole: `(den - num) / den`. Exact.
    #[cfg_attr(creusot, ensures(
        result.num_log() == self.den_log() - self.num_log()
            && result.den_log() == self.den_log()
    ))]
    pub fn complement(self) -> Self {
        match raw::checked_sub(self.ratio.den, self.ratio.num) {
            Some(num) => Self {
                ratio: Ratio {
                    num,
                    den: self.ratio.den,
                },
            },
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
fn split_units(units: u128, share: Share, rounding: raw::Rounding) -> (u128, u128) {
    proof_assert!(units@ * share.num_log() <= share.den_log() * units@);
    proof_assert!({
        lemma_round_div_upper(units@ * share.num_log(), share.den_log(), units@, rounding);
        true
    });
    let part = match raw::mul_div(units, share.num(), share.den(), rounding) {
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

impl<C: Currency, const SUB: u8> Amount<C, SUB> {
    /// Splits `share` off this amount: `(part, rest)` with `part` equal to
    /// `self * share` rounded with `rounding`, and `rest` what is left. The two
    /// always add back to `self`, whatever the rounding, and the split cannot
    /// fail: `part` is at most `self`. Both keep the currency.
    #[cfg_attr(creusot, ensures(
        result.0.units_log() == round_div(
            self.units_log() * share.num_log(), share.den_log(), rounding)
            && result.0.units_log() + result.1.units_log() == self.units_log()
            && result.0.currency_log() == self.currency_log()
            && result.1.currency_log() == self.currency_log()
    ))]
    pub fn split_share(self, share: Share, rounding: raw::Rounding) -> (Self, Self) {
        let (part, rest) = split_units(self.units(), share, rounding);
        let currency = self.currency_instance();
        (Self::of(currency, part), Self::of(currency, rest))
    }
}

impl<C: Currency, const SUB: u8> SignedAmount<C, SUB> {
    /// Splits `share` off this signed amount: `(part, rest)`, both with the
    /// sign of `self` (or zero). The magnitude of `part` is the magnitude of
    /// `self * share` rounded with `rounding`, so rounding is by magnitude:
    /// `TowardZero` rounds toward zero for a negative amount too. The two
    /// always add back to `self`, and both keep the currency.
    #[cfg_attr(creusot, ensures(
        result.0.magnitude_log() == round_div(
            self.magnitude_log() * share.num_log(), share.den_log(), rounding)
            && result.0.signed_units_log() + result.1.signed_units_log()
                == self.signed_units_log()
            && result.0.currency_log() == self.currency_log()
            && result.1.currency_log() == self.currency_log()
    ))]
    pub fn split_share(self, share: Share, rounding: raw::Rounding) -> (Self, Self) {
        let (part, rest) = split_units(self.units(), share, rounding);
        let (currency, negative) = (self.currency_instance(), self.is_negative());
        (
            Self::of(currency, negative, part),
            Self::of(currency, negative, rest),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rounding, currencies::Usd};

    fn d(units: u128, exponent: u8) -> Decimal {
        Decimal::try_new(units, exponent).unwrap()
    }

    #[test]
    fn a_ratio_keeps_its_integers() {
        let r = Ratio::try_new(6, 4).unwrap();
        assert_eq!((r.num(), r.den()), (6, 4));
        assert!(Ratio::try_new(1, 0).is_err());
        let inv = r.inverse().unwrap();
        assert_eq!((inv.num(), inv.den()), (4, 6));
        assert!(Ratio::try_new(0, 4).unwrap().inverse().is_err());
    }

    #[test]
    fn reducing_keeps_the_value_and_reaches_lowest_terms() {
        let parts = |r: Ratio| (r.num(), r.den());
        assert_eq!(parts(Ratio::try_new(6, 4).unwrap().reduced()), (3, 2));
        assert_eq!(parts(Ratio::try_new(0, 5).unwrap().reduced()), (0, 1));
        assert_eq!(parts(Ratio::try_new(7, 7).unwrap().reduced()), (1, 1));
        assert_eq!(parts(Ratio::try_new(9, 4).unwrap().reduced()), (9, 4));
        assert_eq!(
            parts(Ratio::try_new(u128::MAX, u128::MAX).unwrap().reduced()),
            (1, 1)
        );
        let ten_28 = 10u128.pow(28);
        assert_eq!(
            parts(Ratio::try_new(15 * ten_28, 10 * ten_28).unwrap().reduced()),
            (3, 2)
        );

        for num in 0u128..60 {
            for den in 1u128..60 {
                let r = Ratio::try_new(num, den).unwrap().reduced();
                assert_eq!(r.num() * den, num * r.den(), "{num}/{den}");
                let shared =
                    (2..=r.den()).any(|k| r.num().is_multiple_of(k) && r.den().is_multiple_of(k));
                assert!(!shared, "{num}/{den} reduced to {}/{}", r.num(), r.den());
            }
        }
    }

    #[test]
    fn a_reduced_chain_fits_where_a_plain_one_overflows() {
        let step = Ratio::try_new(10u128.pow(20), 10u128.pow(19)).unwrap();
        assert!(step.checked_mul(step).is_err());
        let r = step.reduced().checked_mul(step.reduced()).unwrap();
        assert_eq!((r.num(), r.den()), (100, 1));
    }

    #[test]
    fn to_decimal_keeps_the_most_places_that_fit() {
        let threes: u128 = "3".repeat(38).parse().unwrap();
        let third = Ratio::try_new(1, 3).unwrap();
        let v = third.to_decimal(Rounding::TowardZero);
        assert_eq!((v.units(), v.exponent()), (threes, 38));

        let two_thirds = Ratio::try_new(2, 3).unwrap();
        let down = two_thirds.to_decimal(Rounding::TowardZero);
        assert_eq!((down.units(), down.exponent()), (threes * 2, 38));
        let up = two_thirds.to_decimal(Rounding::AwayFromZero);
        assert_eq!((up.units(), up.exponent()), (threes * 2 + 1, 38));
        let half = two_thirds.to_decimal(Rounding::HalfAwayFromZero);
        assert_eq!((half.units(), half.exponent()), (threes * 2 + 1, 38));

        // Exact quotients keep the exponent; `normalize` shortens them.
        let quarter = Ratio::try_new(1, 4)
            .unwrap()
            .to_decimal(Rounding::TowardZero);
        assert_eq!(quarter.exponent(), 38);
        let quarter = quarter.normalize();
        assert_eq!((quarter.units(), quarter.exponent()), (25, 2));

        // A larger integer part leaves fewer places: 1000 has 35.
        let thousand = Ratio::from_integer(1000).to_decimal(Rounding::TowardZero);
        assert_eq!(
            (thousand.units(), thousand.exponent()),
            (10u128.pow(38), 35)
        );

        // Nothing is left for the fraction, and it still cannot fail.
        let most = Ratio::from_integer(u128::MAX).to_decimal(Rounding::AwayFromZero);
        assert_eq!((most.units(), most.exponent()), (u128::MAX, 0));
        let zero = Ratio::try_new(0, 7)
            .unwrap()
            .to_decimal(Rounding::AwayFromZero);
        assert_eq!((zero.units(), zero.exponent()), (0, 38));
    }

    #[test]
    fn to_decimal_takes_the_largest_exponent_that_fits() {
        for (num, den) in [
            (1u128, 3u128),
            (22, 7),
            (123_456_789, 1_000),
            (u128::MAX, 10),
        ] {
            let ratio = Ratio::try_new(num, den).unwrap();
            let v = ratio.to_decimal(Rounding::TowardZero);
            let again = Decimal::from(1u32)
                .mul_ratio(ratio, v.exponent(), Rounding::TowardZero)
                .unwrap();
            assert_eq!(again.units(), v.units(), "{num}/{den}");
            if v.exponent() < 38 {
                assert!(
                    Decimal::from(1u32)
                        .mul_ratio(ratio, v.exponent() + 1, Rounding::TowardZero)
                        .is_err(),
                    "{num}/{den}"
                );
            }
        }
    }

    #[test]
    fn a_ratio_from_a_decimal_is_exact() {
        let r = Ratio::from_decimal(d(6712345, 2));
        assert_eq!((r.num(), r.den()), (6712345, 100));
        let r = Ratio::from_decimal(d(7, 0));
        assert_eq!((r.num(), r.den()), (7, 1));
        let r = Ratio::from_percent(d(1255, 1)).unwrap();
        assert_eq!((r.num(), r.den()), (1255, 1000));
        assert!(Ratio::from_percent(d(1, 36)).is_ok());
        assert!(Ratio::from_percent(d(1, 37)).is_err());
    }

    #[test]
    fn comparing_a_fraction_does_not_divide() {
        // 150 %
        let limit = Ratio::from_percent(d(150, 0)).unwrap();
        assert_eq!(limit.cmp_fraction(150, 100), Ordering::Equal);
        assert_eq!(limit.cmp_fraction(149, 100), Ordering::Less);
        assert_eq!(limit.cmp_fraction(151, 100), Ordering::Greater);
        // One unit either side of the boundary, at a scale where a rounded
        // quotient would not tell them apart.
        let big = 10u128.pow(30);
        assert_eq!(limit.cmp_fraction(3 * big, 2 * big), Ordering::Equal);
        assert_eq!(limit.cmp_fraction(3 * big - 1, 2 * big), Ordering::Less);
        assert_eq!(limit.cmp_fraction(3 * big + 1, 2 * big), Ordering::Greater);
        // The products are above 128 bits.
        let r = Ratio::try_new(u128::MAX, u128::MAX - 1).unwrap();
        assert_eq!(r.cmp_fraction(u128::MAX, u128::MAX - 1), Ordering::Equal);
        assert_eq!(r.cmp_fraction(u128::MAX - 1, u128::MAX - 1), Ordering::Less);
        // A zero divisor.
        assert_eq!(limit.cmp_fraction(1, 0), Ordering::Greater);
        assert_eq!(limit.cmp_fraction(0, 0), Ordering::Equal);
        let a = Amount::<Usd>::from_units(301);
        let b = Amount::<Usd>::from_units(200);
        assert_eq!(limit.cmp_amounts(a, b), Ordering::Greater);
    }

    #[test]
    fn a_share_is_at_most_the_whole() {
        assert!(Share::try_new(1, 1).is_ok());
        assert!(matches!(
            Share::try_new(2, 1),
            Err(ShareRejection::AboveWhole(_))
        ));
        assert!(matches!(
            Share::try_new(0, 0),
            Err(ShareRejection::DivisionByZero(_))
        ));
        let s = Share::from_percent(d(25, 1)).unwrap();
        assert_eq!((s.num(), s.den()), (25, 1000));
        let c = s.complement();
        assert_eq!((c.num(), c.den()), (975, 1000));
        assert!(Share::from_percent(d(100, 0)).is_ok());
        assert!(matches!(
            Share::from_percent(d(10001, 2)),
            Err(PercentShareRejection::AboveWhole(_))
        ));
        assert!(matches!(
            Share::from_percent(d(1, 37)),
            Err(PercentShareRejection::PrecisionTooFine(_))
        ));
        assert_eq!((Share::none().num(), Share::none().den()), (0, 1));
        assert_eq!((Share::whole().num(), Share::whole().den()), (1, 1));
    }

    #[test]
    fn a_split_adds_back() {
        let amount = Amount::<Usd>::from_units(1001);
        let third = Share::try_new(1, 3).unwrap();
        for (rounding, part) in [
            (Rounding::TowardZero, 333),
            (Rounding::AwayFromZero, 334),
            (Rounding::HalfAwayFromZero, 334),
        ] {
            let (p, rest) = amount.split_share(third, rounding);
            assert_eq!(p.units(), part);
            assert_eq!(p.units() + rest.units(), 1001);
        }
        let (p, rest) = amount.split_share(Share::none(), Rounding::AwayFromZero);
        assert_eq!((p.units(), rest.units()), (0, 1001));
        let (p, rest) = amount.split_share(Share::whole(), Rounding::TowardZero);
        assert_eq!((p.units(), rest.units()), (1001, 0));
        let max = Amount::<Usd>::from_units(u128::MAX);
        let (p, rest) = max.split_share(
            Share::try_new(u128::MAX - 1, u128::MAX).unwrap(),
            Rounding::HalfAwayFromZero,
        );
        assert_eq!(p.units() + rest.units(), u128::MAX);
    }
}
