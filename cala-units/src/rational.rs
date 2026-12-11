//! `Rational<S>`: exact fractions of two integers, always in lowest terms, and
//! the crossings from them to fixed-point numbers.
//!
//! An exact value is never rounded. Multiplication and division of numbers
//! give an exact value; it becomes a fixed-point number only through a
//! crossing that names a rounding and returns what rounding dropped
//! ([`Remainder`]). Comparison is by cross-multiplication on 256-bit products,
//! with no division.
//!
//! Every value is in lowest terms (a proved type invariant). Each operation
//! cancels common factors before it multiplies (a product cancels across,
//! a sum works over the least common multiple of the denominators) and
//! reduces its result, so a chain of operations does not grow the
//! denominator past what its value needs.

// As in `raw`: `match` is written out (no closures, no `?`) so the proofs can
// attach to each arm.
#![allow(clippy::manual_map, clippy::question_mark)]

use core::cmp::Ordering;
use core::marker::PhantomData;

use crate::{
    AnyScale, DivRejection, DivisionByZero, FixedPoint, Inexact, Negative, Overflow, Polarity,
    RescaleRejection, Rounding, RoundingSpec, Scale, Sign, Signed, StaticScale, SubRejection,
    Unsigned, raw,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{
    invariant::{Invariant, inv},
    logic::{Int, ord::OrdLogic, ord::PartialOrdLogic, real::Real},
    macros::*,
    model::DeepModel,
};

/// The fraction `num / den`, with `den != 0`, and a sign when `S` is
/// [`Signed`]. Always in lowest terms: `gcd(num, den) == 1`, and zero is
/// `0/1`. Every constructor reduces (`Rational::try_new(2, 4)` is `1/2`, a
/// fixed-point `1.5000` becomes `3/2`), so equality is structural.
///
/// For arithmetic only: an exact value has no stored form. What is persisted
/// is quantized (a [`FixedPoint`] number); the way in and out is [`Rational::num`],
/// [`Rational::den`], the sign, and `try_new`.
///
/// ```compile_fail
/// #[derive(serde::Serialize)]
/// struct Stored {
///     rate: cala_units::Rational,
/// }
/// ```
#[derive(Debug)]
pub struct Rational<S: Sign = Unsigned> {
    num: u128,
    den: u128,
    negative: bool,
    sign: PhantomData<S>,
}

impl<S: Sign> Clone for Rational<S> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: Sign> Copy for Rational<S> {}

#[cfg(creusot)]
impl<S: Sign> Invariant for Rational<S> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! {
            self.den_log() != 0
                && gcd_log(self.num_log(), self.den_log()) == 1
                && !(self.negative_log() && self.num_log() == 0)
                && (!S::signed_log() ==> !self.negative_log())
        }
    }
}

#[cfg(creusot)]
impl<S: Sign> Rational<S> {
    /// The numerator of the magnitude.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn num_log(self) -> Int {
        pearlite! { self.num@ }
    }

    /// The denominator.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn den_log(self) -> Int {
        pearlite! { self.den@ }
    }

    /// Whether the value is below zero.
    #[logic]
    pub fn negative_log(self) -> bool {
        self.negative
    }

    /// The numerator with the sign: the value is `snum / den`.
    #[logic(open)]
    pub fn snum_log(self) -> Int {
        pearlite! { if self.negative_log() { -self.num_log() } else { self.num_log() } }
    }

    /// The type invariant, stated through the logic accessors.
    #[logic]
    #[requires(inv(self))]
    #[ensures(self.den_log() >= 1)]
    #[ensures(gcd_log(self.num_log(), self.den_log()) == 1)]
    #[ensures(!(self.negative_log() && self.num_log() == 0))]
    #[ensures(!S::signed_log() ==> !self.negative_log())]
    pub fn lemma_invariant(self) {}
}

/// Whether the product `(an / ad) * (bn / bd)` overflows after cancelling
/// across: `an` against `bd`, `bn` against `ad`. Those cancelled products
/// are what [`Rational::checked_mul`] computes.
#[cfg(creusot)]
#[logic(open)]
pub fn mul_overflows(an: Int, ad: Int, bn: Int, bd: Int) -> bool {
    pearlite! {
        (an / gcd_log(an, bd)) * (bn / gcd_log(bn, ad)) > u128::MAX@
            || (ad / gcd_log(bn, ad)) * (bd / gcd_log(an, bd)) > u128::MAX@
    }
}

/// Whether the sum or difference of `an / ad` and `bn / bd` overflows over
/// the least common multiple `(ad / g) * bd`, `g = gcd(ad, bd)`: one of the
/// cross products, the multiple, or (`adding`, operands of one sign) the sum
/// of the cross products does not fit.
#[cfg(creusot)]
#[logic(open)]
pub fn sum_overflows(an: Int, ad: Int, bn: Int, bd: Int, adding: bool) -> bool {
    pearlite! {
        an * (bd / gcd_log(ad, bd)) > u128::MAX@
            || bn * (ad / gcd_log(ad, bd)) > u128::MAX@
            || (ad / gcd_log(ad, bd)) * bd > u128::MAX@
            || (adding
                && an * (bd / gcd_log(ad, bd)) + bn * (ad / gcd_log(ad, bd)) > u128::MAX@)
    }
}

/// The count of `10^-t` in `n / d`, rounded: `n * 10^t / d` for `t >= 0`,
/// `n / (d * 10^-t)` for `t < 0`.
#[cfg(creusot)]
#[logic(open)]
pub fn cross_unscaled(n: Int, d: Int, t: Int, rounding: Rounding) -> Int {
    if t >= 0 {
        round_div(n * pow10_spec(t), d, rounding)
    } else {
        round_div(n, d * pow10_spec(-t), rounding)
    }
}

/// When rounding `n / d` to the scale `t` does not fit: the rounded count is
/// above 128 bits, or, at a negative scale, the whole units are, or the
/// denominator times `10^-t` is.
#[cfg(creusot)]
#[logic(open)]
pub fn round_overflows(n: Int, d: Int, t: Int, rounding: Rounding) -> bool {
    pearlite! {
        if t >= 0 {
            cross_unscaled(n, d, t, rounding) > u128::MAX@
        } else {
            d * pow10_spec(-t) > u128::MAX@
                || cross_unscaled(n, d, t, rounding) * pow10_spec(-t) > u128::MAX@
        }
    }
}

/// What a rounding to the scale `T` dropped, as an exact fraction of one unit
/// of that scale: the rounded value plus this remainder, times `10^-scale`,
/// is the value before rounding, exactly. Its magnitude is below one unit.
///
/// The fraction is held over the denominator of the rounding (not reduced).
/// [`Remainder::fraction`] gives it in lowest terms, still as a fraction of
/// one unit of the scale; [`Remainder::try_into_rational`] gives the
/// remainder as a value, in whole units.
#[derive(Debug)]
pub struct Remainder<T: Scale> {
    num: u128,
    den: u128,
    negative: bool,
    scale: T,
}

impl<T: Scale> Clone for Remainder<T> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: Scale> Copy for Remainder<T> {}

#[cfg(creusot)]
impl<T: Scale> Invariant for Remainder<T> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { self.den_log() != 0 && !(self.negative_log() && self.num_log() == 0) }
    }
}

#[cfg(creusot)]
impl<T: Scale> Remainder<T> {
    /// The numerator of the magnitude, over [`Remainder::den_log`].
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn num_log(self) -> Int {
        pearlite! { self.num@ }
    }

    /// The denominator of the rounding.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn den_log(self) -> Int {
        pearlite! { self.den@ }
    }

    /// Whether the remainder is below zero.
    #[logic]
    pub fn negative_log(self) -> bool {
        self.negative
    }

    /// The numerator with the sign.
    #[logic(open)]
    pub fn snum_log(self) -> Int {
        pearlite! { if self.negative_log() { -self.num_log() } else { self.num_log() } }
    }

    /// The scale marker.
    #[logic]
    pub fn scale_value_log(self) -> T {
        self.scale
    }
}

impl<T: Scale> Remainder<T> {
    /// From the parts over the denominator of the rounding.
    #[cfg_attr(creusot, requires(den@ != 0))]
    #[cfg_attr(creusot, ensures(result.num_log() == num@ && result.den_log() == den@
        && result.negative_log() == (negative && num@ != 0) && result.scale_value_log() == scale))]
    fn from_parts(negative: bool, num: u128, den: u128, scale: T) -> Self {
        Self {
            num,
            den,
            negative: negative && num != 0,
            scale,
        }
    }

    /// The remainder as a fraction of one unit of the scale, in lowest terms:
    /// `1/3` for a third of a cent dropped at scale 2. It is not the
    /// remainder's value: that is this fraction times `10^-scale`
    /// (`1/300`), which [`Remainder::try_into_rational`] gives.
    #[cfg_attr(creusot, ensures(
        result.snum_log() * self.den_log() == self.snum_log() * result.den_log()
    ))]
    pub fn fraction(self) -> Rational<Signed> {
        Rational::from_parts(self.negative, self.num, self.den)
    }

    /// The scale it is a fraction of a unit of, of any mode.
    #[cfg_attr(creusot, ensures(result == self.scale_value_log()))]
    pub(crate) fn marker(self) -> T {
        self.scale
    }

    /// Whether nothing was dropped.
    #[cfg_attr(creusot, ensures(result == (self.num_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.num == 0
    }

    /// The remainder as a value, in whole units, in lowest terms:
    /// [`Remainder::fraction`] (a fraction of one unit of the scale) times
    /// `10^-scale`, so `1/300` for a third of a cent dropped at scale 2. This
    /// is what adds to the rounded value to give the value before rounding.
    /// `Overflow` exactly when the denominator (for a scale above
    /// zero) or the numerator (below zero) times the power of ten does not
    /// fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => if self.scale_value_log().scale_log() >= 0 {
                r.snum_log() * (self.den_log() * pow10_spec(self.scale_value_log().scale_log()))
                    == self.snum_log() * r.den_log()
            } else {
                r.snum_log() * self.den_log()
                    == (self.snum_log() * pow10_spec(-self.scale_value_log().scale_log()))
                        * r.den_log()
            },
        Err(_) => if self.scale_value_log().scale_log() >= 0 {
                self.den_log() * pow10_spec(self.scale_value_log().scale_log()) > u128::MAX@
            } else {
                self.num_log() * pow10_spec(-self.scale_value_log().scale_log()) > u128::MAX@
            },
    }))]
    pub fn try_into_rational(self) -> Result<Rational<Signed>, Overflow> {
        let t = self.scale.scale();
        if t >= 0 {
            match raw::widen(self.den, t.unsigned_abs()) {
                Some(den) => {
                    proof_assert!({
                        lemma_pow10_pos(t@);
                        lemma_mul_grows(self.den_log(), pow10_spec(t@));
                        true
                    });
                    Ok(Rational::from_parts(self.negative, self.num, den))
                }
                None => Err(Overflow),
            }
        } else {
            match raw::widen(self.num, t.unsigned_abs()) {
                Some(num) => {
                    proof_assert!(self.negative ==> num@ != 0);
                    let r = Rational::from_parts(self.negative, num, self.den);
                    proof_assert!(
                        (if self.negative { -num@ } else { num@ })
                            == self.snum_log() * pow10_spec(-t@)
                    );
                    Ok(r)
                }
                None => Err(Overflow),
            }
        }
    }
}

impl<T: crate::OpenScale> Remainder<T> {
    /// The marker of the scale it is a fraction of a unit of. Not handed out
    /// for a [`UnitScale`](crate::UnitScale) remainder.
    #[cfg_attr(creusot, ensures(result == self.scale_value_log()))]
    pub fn scale_marker(self) -> T {
        self.scale
    }
}

impl<S: Sign> Rational<S> {
    /// `±num / den` in lowest terms; a zero numerator is never negative.
    #[cfg_attr(creusot, requires(den@ != 0 && (!S::signed_log() ==> !negative)))]
    #[cfg_attr(creusot, ensures(
        result.num_log() * den@ == num@ * result.den_log()
            && result.snum_log() * den@
                == (if negative { -num@ } else { num@ }) * result.den_log()
            && result.negative_log() == (negative && num@ != 0)
            && result.num_log() == num@ / gcd_log(num@, den@)
            && result.den_log() == den@ / gcd_log(num@, den@)
            && (result.num_log() == 0) == (num@ == 0)
            && (gcd_log(num@, den@) == 1 ==> result.num_log() == num@ && result.den_log() == den@)
    ))]
    pub(crate) fn from_parts(negative: bool, num: u128, den: u128) -> Self {
        let (n, d) = raw::lowest_terms(num, den);
        let r = Self::from_lowest(negative, n, d);
        proof_assert!(r.negative_log() == (negative && num@ != 0));
        proof_assert!(negative && num@ != 0 ==>
            r.snum_log() * den@ == -(num@ * r.den_log()));
        r
    }

    /// From parts already in lowest terms; a zero numerator is never
    /// negative.
    #[cfg_attr(creusot, requires(den@ != 0 && gcd_log(num@, den@) == 1
        && (!S::signed_log() ==> !negative)))]
    #[cfg_attr(creusot, ensures(
        result.num_log() == num@ && result.den_log() == den@
            && result.negative_log() == (negative && num@ != 0)
    ))]
    fn from_lowest(negative: bool, num: u128, den: u128) -> Self {
        Self {
            num,
            den,
            negative: negative && num != 0,
            sign: PhantomData,
        }
    }

    /// The numerator of the magnitude.
    #[cfg_attr(creusot, ensures(result@ == self.num_log()))]
    pub fn num(self) -> u128 {
        self.num
    }

    /// The denominator. Never zero.
    #[cfg_attr(creusot, ensures(result@ == self.den_log() && result@ != 0))]
    pub fn den(self) -> u128 {
        self.den
    }

    /// Whether the value is zero.
    #[cfg_attr(creusot, ensures(result == (self.num_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.num == 0
    }

    /// Whether the value is below zero. Never for an unsigned value.
    #[cfg_attr(creusot, ensures(result == self.negative_log()))]
    pub fn is_negative(self) -> bool {
        self.negative
    }

    /// `den / num`, with the same sign. Exact. `DivisionByZero` exactly when
    /// the value is zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log() == self.den_log() && r.den_log() == self.num_log()
            && r.negative_log() == self.negative_log(),
        Err(_) => self.num_log() == 0,
    }))]
    pub fn inverse(self) -> Result<Self, DivisionByZero> {
        if self.num == 0 {
            return Err(DivisionByZero);
        }
        proof_assert!({
            self.lemma_invariant();
            lemma_gcd_sym(self.num_log(), self.den_log());
            gcd_log(self.den_log(), self.num_log()) == 1
        });
        Ok(Self::from_lowest(self.negative, self.den, self.num))
    }

    /// Compares two values exactly, by cross-multiplication on the full
    /// 256-bit products: the order of `self.snum * other.den` against
    /// `other.snum * self.den`. Never overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ordering::Less => self.snum_log() * other.den_log() < other.snum_log() * self.den_log(),
        Ordering::Equal => self.snum_log() * other.den_log() == other.snum_log() * self.den_log(),
        Ordering::Greater => self.snum_log() * other.den_log() > other.snum_log() * self.den_log(),
    }))]
    pub(crate) fn cmp_exact(self, other: Self) -> Ordering {
        proof_assert!({
            self.lemma_invariant();
            other.lemma_invariant();
            true
        });
        proof_assert!(
            self.num_log() * other.den_log() >= 0 && other.num_log() * self.den_log() >= 0
        );
        match (self.negative, other.negative) {
            (false, false) => raw::cmp_products(self.num, other.den, other.num, self.den),
            (true, true) => raw::cmp_products(other.num, self.den, self.num, other.den),
            (false, true) => Ordering::Greater,
            (true, false) => {
                proof_assert!(self.num_log() * other.den_log() > 0);
                Ordering::Less
            }
        }
    }

    /// `self * other`, exact, in lowest terms. Common factors are cancelled
    /// across first (`self.num` against `other.den`, `other.num` against
    /// `self.den`), so `Overflow` exactly when a cancelled product does not
    /// fit (`mul_overflows`). Both operands are in lowest terms, so the
    /// cancelled products are the reduced result: it overflows only when the
    /// result itself does not fit (that last step is tested, not proved).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.snum_log() * (self.den_log() * other.den_log())
            == (self.snum_log() * other.snum_log()) * r.den_log(),
        Err(_) => mul_overflows(self.num_log(), self.den_log(), other.num_log(), other.den_log()),
    }))]
    pub(crate) fn mul_core(self, other: Self) -> Result<Self, Overflow> {
        let (a1, d1) = raw::lowest_terms(self.num, other.den);
        let (c1, b1) = raw::lowest_terms(other.num, self.den);
        let num = match a1.checked_mul(c1) {
            Some(num) => num,
            None => return Err(Overflow),
        };
        let den = match b1.checked_mul(d1) {
            Some(den) => den,
            None => return Err(Overflow),
        };
        proof_assert!({
            lemma_mul_grows(b1@, d1@);
            b1@ * d1@ >= 1
        });
        let negative = self.negative != other.negative;
        proof_assert!({
            self.lemma_invariant();
            other.lemma_invariant();
            true
        });
        let r = Self::from_parts(negative, num, den);
        proof_assert!(r.num_log() * (b1@ * d1@) == (a1@ * c1@) * r.den_log());
        proof_assert!({
            lemma_cancel_mul(
                self.num_log(),
                self.den_log(),
                other.num_log(),
                other.den_log(),
                a1@,
                b1@,
                c1@,
                d1@,
                gcd_log(self.num_log(), other.den_log()),
                gcd_log(other.num_log(), self.den_log()),
                r.num_log(),
                r.den_log(),
            );
            r.num_log() * (self.den_log() * other.den_log())
                == (self.num_log() * other.num_log()) * r.den_log()
        });
        proof_assert!((num@ == 0) == (self.num_log() == 0 || other.num_log() == 0));
        proof_assert!(
            self.snum_log() * other.snum_log()
                == if negative {
                    -(self.num_log() * other.num_log())
                } else {
                    self.num_log() * other.num_log()
                }
        );
        proof_assert!(r.negative_log() == (negative && num@ != 0));
        proof_assert!(num@ == 0 ==> r.num_log() == 0 && self.num_log() * other.num_log() == 0);
        // The signed statement, case by case, so a replay does not depend on
        // the solver finding the split.
        proof_assert!(num@ == 0 ==>
            r.snum_log() == 0 && self.snum_log() * other.snum_log() == 0);
        proof_assert!(num@ != 0 && negative ==>
            r.snum_log() == -r.num_log()
                && self.snum_log() * other.snum_log() == -(self.num_log() * other.num_log()));
        proof_assert!(num@ != 0 && !negative ==>
            r.snum_log() == r.num_log()
                && self.snum_log() * other.snum_log() == self.num_log() * other.num_log());
        proof_assert!(num@ != 0 && negative ==>
            r.snum_log() * (self.den_log() * other.den_log())
                == -(r.num_log() * (self.den_log() * other.den_log())));
        proof_assert!(num@ != 0 && negative ==>
            (self.snum_log() * other.snum_log()) * r.den_log()
                == -((self.num_log() * other.num_log()) * r.den_log()));
        proof_assert!(
            r.snum_log() * (self.den_log() * other.den_log())
                == (self.snum_log() * other.snum_log()) * r.den_log()
        );
        Ok(r)
    }

    /// `self / other`, exact, in lowest terms: `self` times the inverse of
    /// `other`. `DivisionByZero` exactly when `other` is zero, `Overflow`
    /// exactly when it is not and that product overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.snum_log() * (self.den_log() * other.snum_log())
            == (self.snum_log() * other.den_log()) * r.den_log(),
        Err(DivRejection::DivisionByZero(_)) => other.num_log() == 0,
        Err(DivRejection::Overflow(_)) => other.num_log() != 0
            && mul_overflows(self.num_log(), self.den_log(), other.den_log(), other.num_log()),
    }))]
    pub(crate) fn div_core(self, other: Self) -> Result<Self, DivRejection> {
        let inverse = match other.inverse() {
            Ok(inverse) => inverse,
            Err(e) => return Err(DivRejection::DivisionByZero(e)),
        };
        match self.mul_core(inverse) {
            Ok(r) => {
                proof_assert!(
                    r.snum_log() * (self.den_log() * other.num_log())
                        == (self.snum_log() * inverse.snum_log()) * r.den_log()
                );
                proof_assert!(other.negative_log() ==>
                    inverse.snum_log() == -other.den_log()
                        && other.snum_log() == -other.num_log());
                proof_assert!(!other.negative_log() ==>
                    inverse.snum_log() == other.den_log()
                        && other.snum_log() == other.num_log());
                proof_assert!(other.negative_log() ==>
                    r.snum_log() * (self.den_log() * other.snum_log())
                        == -(r.snum_log() * (self.den_log() * other.num_log())));
                Ok(r)
            }
            Err(e) => Err(DivRejection::Overflow(e)),
        }
    }

    /// `self + other`, exact, in lowest terms, computed over the least common
    /// multiple of the denominators. `Overflow` exactly when `sum_overflows`:
    /// a cross product, the multiple, or, for operands of the same sign, the
    /// sum of the cross products does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.snum_log() * (self.den_log() * other.den_log())
            == (self.snum_log() * other.den_log() + other.snum_log() * self.den_log()) * r.den_log(),
        Err(_) => sum_overflows(self.num_log(), self.den_log(), other.num_log(), other.den_log(),
            self.negative_log() == other.negative_log()),
    }))]
    pub(crate) fn add_core(self, other: Self) -> Result<Self, Overflow> {
        let (b1, d1) = raw::lowest_terms(self.den, other.den);
        let left = match self.num.checked_mul(d1) {
            Some(left) => left,
            None => return Err(Overflow),
        };
        let right = match other.num.checked_mul(b1) {
            Some(right) => right,
            None => return Err(Overflow),
        };
        let den = match b1.checked_mul(other.den) {
            Some(den) => den,
            None => return Err(Overflow),
        };
        proof_assert!({
            self.lemma_invariant();
            other.lemma_invariant();
            lemma_mul_grows(b1@, other.den_log());
            b1@ * other.den_log() >= 1
        });
        let (negative, num) = if self.negative == other.negative {
            match raw::checked_add(left, right) {
                Some(num) => (self.negative, num),
                None => return Err(Overflow),
            }
        } else if left >= right {
            (self.negative, left.abs_diff(right))
        } else {
            (other.negative, right.abs_diff(left))
        };
        proof_assert!(
            (if negative { -num@ } else { num@ })
                == self.snum_log() * d1@ + other.snum_log() * b1@
        );
        let r = Self::from_parts(negative, num, den);
        proof_assert!({
            lemma_lcm_sum(
                self.snum_log(),
                other.snum_log(),
                self.den_log(),
                other.den_log(),
                b1@,
                d1@,
                gcd_log(self.den_log(), other.den_log()),
                self.snum_log() * d1@ + other.snum_log() * b1@,
                r.snum_log(),
                r.den_log(),
            );
            true
        });
        Ok(r)
    }

    /// The value rounded to `target`, with what rounding dropped. The
    /// magnitude is rounded with `rounding`, whatever the sign. The rounded
    /// value plus the remainder is the value, exactly.
    ///
    /// `Overflow` exactly when `round_overflows`: the rounded value does not
    /// fit at `target`, or, for a negative scale, the denominator times
    /// `10^-scale` does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok((r, rest)) => rounded_to(self.negative_log(), self.num_log(), self.den_log(),
            target, rounding, r, rest),
        Err(_) => round_overflows(self.num_log(), self.den_log(), target.scale_log(),
            signed_rounding(rounding, self.negative_log())),
    }))]
    pub(crate) fn round_parts<T: Scale>(
        self,
        target: T,
        rounding: Rounding,
    ) -> Result<(FixedPoint<T, S>, Remainder<T>), Overflow> {
        proof_assert!(wide(0, self.num_log()) == self.num_log());
        cross(self.negative, 0, self.num, self.den, target, rounding)
    }

    /// The value rounded to the static scale `T`, named by the type the
    /// result is bound to: `let cents: DecimalAt<2> = e.round(r)?`. The
    /// rounding mode is always explicit; what rounding dropped is not
    /// returned (see [`Rational::round_with_remainder`]).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<rest: Remainder<T>> rounded_to(self.negative_log(), self.num_log(),
            self.den_log(), T::marker_log(), rounding, r, rest),
        Err(_) => round_overflows(self.num_log(), self.den_log(), T::marker_log().scale_log(),
            signed_rounding(rounding, self.negative_log())),
    }))]
    pub fn round<T: StaticScale>(self, rounding: Rounding) -> Result<FixedPoint<T, S>, Overflow> {
        match self.round_parts(T::marker(), rounding) {
            Ok((r, _)) => Ok(r),
            Err(e) => Err(e),
        }
    }

    /// The value rounded to the static scale `T`, with what rounding dropped.
    /// The rounded value plus the remainder is the value, exactly.
    #[cfg_attr(creusot, ensures(match result {
        Ok((r, rest)) => rounded_to(self.negative_log(), self.num_log(), self.den_log(),
            T::marker_log(), rounding, r, rest),
        Err(_) => round_overflows(self.num_log(), self.den_log(), T::marker_log().scale_log(),
            signed_rounding(rounding, self.negative_log())),
    }))]
    pub fn round_with_remainder<T: StaticScale>(
        self,
        rounding: Rounding,
    ) -> Result<(FixedPoint<T, S>, Remainder<T>), Overflow> {
        self.round_parts(T::marker(), rounding)
    }

    /// The value rounded to a scale known only at run time; what rounding
    /// dropped is not returned.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<rest: Remainder<AnyScale>> rounded_to(self.negative_log(),
            self.num_log(), self.den_log(), scale, rounding, r, rest),
        Err(_) => round_overflows(self.num_log(), self.den_log(), scale.scale_log(),
            signed_rounding(rounding, self.negative_log())),
    }))]
    pub fn round_to(
        self,
        scale: AnyScale,
        rounding: Rounding,
    ) -> Result<FixedPoint<AnyScale, S>, Overflow> {
        match self.round_parts(scale, rounding) {
            Ok((r, _)) => Ok(r),
            Err(e) => Err(e),
        }
    }

    /// The value rounded as `spec` says: to its scale, with its rounding;
    /// what rounding dropped is not returned.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<rest: Remainder<AnyScale>> rounded_to(self.negative_log(),
            self.num_log(), self.den_log(), spec.scale_marker_log(), spec.rounding_log(), r, rest),
        Err(_) => round_overflows(self.num_log(), self.den_log(),
            spec.scale_marker_log().scale_log(),
            signed_rounding(spec.rounding_log(), self.negative_log())),
    }))]
    pub fn round_with(self, spec: RoundingSpec) -> Result<FixedPoint<AnyScale, S>, Overflow> {
        self.round_to(spec.scale_marker(), spec.rounding())
    }

    /// The value at the static scale `T`, exactly, named by the type the
    /// result is bound to; see [`Rational::rescale_to`] for a scale known at
    /// run time.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => rounded_exactly(self.negative_log(), self.num_log(), self.den_log(),
            T::marker_log(), r),
        Err(RescaleRejection::Overflow(_)) => round_overflows(self.num_log(), self.den_log(),
            T::marker_log().scale_log(), Rounding::TowardZero),
        Err(RescaleRejection::Inexact(_)) => !round_overflows(self.num_log(), self.den_log(),
            T::marker_log().scale_log(), Rounding::TowardZero),
    }))]
    pub fn rescale<T: StaticScale>(self) -> Result<FixedPoint<T, S>, RescaleRejection> {
        self.rescale_in(T::marker())
    }

    /// The value at a scale known only at run time, exactly.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => rounded_exactly(self.negative_log(), self.num_log(), self.den_log(), scale, r),
        Err(RescaleRejection::Overflow(_)) => round_overflows(self.num_log(), self.den_log(),
            scale.scale_log(), Rounding::TowardZero),
        Err(RescaleRejection::Inexact(_)) => !round_overflows(self.num_log(), self.den_log(),
            scale.scale_log(), Rounding::TowardZero),
    }))]
    pub fn rescale_to(self, scale: AnyScale) -> Result<FixedPoint<AnyScale, S>, RescaleRejection> {
        self.rescale_in(scale)
    }

    /// The value at `target`, exactly. `Inexact` exactly when it does not fit
    /// without rounding and rounding toward zero does not overflow;
    /// `Overflow` exactly when rounding toward zero overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => rounded_exactly(self.negative_log(), self.num_log(), self.den_log(), target, r),
        Err(RescaleRejection::Overflow(_)) =>
            round_overflows(self.num_log(), self.den_log(), target.scale_log(), Rounding::TowardZero),
        Err(RescaleRejection::Inexact(_)) =>
            !round_overflows(self.num_log(), self.den_log(), target.scale_log(), Rounding::TowardZero),
    }))]
    pub(crate) fn rescale_in<T: Scale>(
        self,
        target: T,
    ) -> Result<FixedPoint<T, S>, RescaleRejection> {
        match self.round_parts(target, Rounding::TowardZero) {
            Ok((r, rest)) => {
                if rest.is_zero() {
                    Ok(r)
                } else {
                    Err(RescaleRejection::Inexact(Inexact))
                }
            }
            Err(e) => Err(RescaleRejection::Overflow(e)),
        }
    }
}

/// `r` and `rest` are the value `±n / d` rounded to `target`: the count of
/// `r` is the rounded count, `r` has the sign unless it is zero, and the
/// remainder, over `d * 10^-t` for a negative scale, makes up the difference.
#[cfg(creusot)]
#[logic(open)]
pub fn rounded_to<T: Scale, S: Sign>(
    negative: bool,
    n: Int,
    d: Int,
    target: T,
    rounding: Rounding,
    r: FixedPoint<T, S>,
    rest: Remainder<T>,
) -> bool {
    pearlite! {
        r.scale_value_log() == target
            && rest.scale_value_log() == target
            && r.unscaled_log()
                == cross_unscaled(n, d, target.scale_log(), signed_rounding(rounding, negative))
            && r.negative_log() == (negative && r.unscaled_log() != 0)
            && rest.den_log() == d * pow10_spec(max_int(0, -target.scale_log()))
            && rest.num_log() < rest.den_log()
            && (if negative { -n } else { n }) * pow10_spec(max_int(0, target.scale_log()))
                == r.signed_unscaled_log() * rest.den_log() + rest.snum_log()
    }
}

/// `r` is exactly the value `±n / d` at `target`.
#[cfg(creusot)]
#[logic(open)]
pub fn rounded_exactly<T: Scale, S: Sign>(
    negative: bool,
    n: Int,
    d: Int,
    target: T,
    r: FixedPoint<T, S>,
) -> bool {
    pearlite! {
        r.scale_value_log() == target
            && (if negative { -n } else { n }) * pow10_spec(max_int(0, target.scale_log()))
                == r.signed_unscaled_log() * (d * pow10_spec(max_int(0, -target.scale_log())))
    }
}

/// Rounds `±(high * 2^128 + low) / d` to `target`. As [`Rational::round_to`].
#[cfg_attr(creusot, requires(d@ != 0 && (!S::signed_log() ==> !negative)))]
#[cfg_attr(creusot, ensures(match result {
    Ok((r, rest)) => rounded_to(negative, wide(high@, low@), d@, target, rounding, r, rest),
    Err(_) => round_overflows(wide(high@, low@), d@, target.scale_log(),
        signed_rounding(rounding, negative)),
}))]
fn cross<T: Scale, S: Sign>(
    negative: bool,
    high: u128,
    low: u128,
    d: u128,
    target: T,
    rounding: Rounding,
) -> Result<(FixedPoint<T, S>, Remainder<T>), Overflow> {
    let rounding = rounding.for_sign(negative);
    let t = target.scale();
    let k = t.unsigned_abs();
    proof_assert!(k@ == if t@ >= 0 { t@ } else { -t@ });
    proof_assert!({
        lemma_pow10_pos(k@);
        true
    });
    if t >= 0 {
        let (count, rest, below) = match raw::cross_up(high, low, d, k, rounding) {
            Some(parts) => parts,
            None => return Err(Overflow),
        };
        proof_assert!(max_int(0, -t@) == 0 && pow10_spec(0) == 1);
        proof_assert!(max_int(0, t@) == t@ && k@ == t@);
        proof_assert!(d@ * pow10_spec(max_int(0, -t@)) == d@);
        let rounded: FixedPoint<T, S> =
            FixedPoint::from_stored(count, crate::decimal::stored_exponent(t), negative, target);
        let remainder = Remainder::from_parts(negative != below, rest, d, target);
        proof_assert!(rounded.unscaled_log() == count@);
        proof_assert!(rounded.negative_log() == (negative && rounded.unscaled_log() != 0));
        proof_assert!(remainder.den_log() == d@ * pow10_spec(max_int(0, -t@)));
        proof_assert!(remainder.num_log() < remainder.den_log());
        proof_assert!(rounded.signed_unscaled_log() == if negative { -count@ } else { count@ });
        proof_assert!(remainder.snum_log() == if negative != below { -rest@ } else { rest@ });
        proof_assert!(
            wide(high@, low@) * pow10_spec(max_int(0, t@))
                == count@ * d@ + (if below { -rest@ } else { rest@ })
        );
        proof_assert!(
            (if negative { -wide(high@, low@) } else { wide(high@, low@) })
                * pow10_spec(max_int(0, t@))
                == rounded.signed_unscaled_log() * d@ + remainder.snum_log()
        );
        proof_assert!(rounded.scale_value_log() == target);
        proof_assert!(remainder.scale_value_log() == target);
        proof_assert!(
            rounded.unscaled_log() == cross_unscaled(wide(high@, low@), d@, target.scale_log(), rounding)
        );
        Ok((rounded, remainder))
    } else {
        let (count, rest, below) = match raw::cross_down(high, low, d, k, rounding) {
            Some(parts) => parts,
            None => return Err(Overflow),
        };
        let stored = match raw::widen(count, k) {
            Some(stored) => stored,
            None => return Err(Overflow),
        };
        let den = match raw::widen(d, k) {
            Some(den) => den,
            None => {
                proof_assert!(false);
                return Err(Overflow);
            }
        };
        proof_assert!({
            lemma_mul_div_pow10(count@, k@);
            true
        });
        proof_assert!(max_int(0, t@) == 0 && pow10_spec(0) == 1);
        proof_assert!(max_int(0, -t@) == k@ && -t@ == k@);
        let rounded: FixedPoint<T, S> = FixedPoint::from_stored(stored, 0, negative, target);
        proof_assert!(den@ >= 1);
        let remainder = Remainder::from_parts(negative != below, rest, den, target);
        proof_assert!(rounded.unscaled_log() == stored@ / pow10_spec(k@));
        proof_assert!(rounded.unscaled_log() == count@);
        proof_assert!((stored@ == 0) == (count@ == 0));
        proof_assert!(rounded.negative_log() == (negative && rounded.unscaled_log() != 0));
        proof_assert!(remainder.den_log() == d@ * pow10_spec(max_int(0, -t@)));
        proof_assert!(remainder.num_log() < remainder.den_log());
        proof_assert!(rounded.signed_unscaled_log() == if negative { -count@ } else { count@ });
        proof_assert!(remainder.snum_log() == if negative != below { -rest@ } else { rest@ });
        proof_assert!(
            wide(high@, low@) * pow10_spec(max_int(0, t@))
                == count@ * den@ + (if below { -rest@ } else { rest@ })
        );
        proof_assert!(
            (if negative { -wide(high@, low@) } else { wide(high@, low@) })
                * pow10_spec(max_int(0, t@))
                == rounded.signed_unscaled_log() * den@ + remainder.snum_log()
        );
        proof_assert!(rounded.scale_value_log() == target);
        proof_assert!(remainder.scale_value_log() == target);
        proof_assert!(
            rounded.unscaled_log() == cross_unscaled(wide(high@, low@), d@, target.scale_log(), rounding)
        );
        Ok((rounded, remainder))
    }
}

impl<S: Sign> Rational<S> {
    /// `num / den` in lowest terms, not negative, for either sign.
    /// `DivisionByZero` exactly when `den == 0`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log() * den@ == num@ * r.den_log()
            && r.num_log() == num@ / gcd_log(num@, den@)
            && r.den_log() == den@ / gcd_log(num@, den@)
            && !r.negative_log(),
        Err(_) => den@ == 0,
    }))]
    pub fn try_new(num: u128, den: u128) -> Result<Self, DivisionByZero> {
        if den == 0 {
            return Err(DivisionByZero);
        }
        Ok(Self::from_parts(false, num, den))
    }
}

impl Rational<Unsigned> {
    /// `self - other`, exact, in lowest terms, over the least common multiple
    /// of the denominators. `Overflow` exactly when a cross product or the
    /// multiple does not fit (`sum_overflows`); otherwise `Negative` exactly
    /// when `other > self`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log() * (self.den_log() * other.den_log())
            == (self.num_log() * other.den_log() - other.num_log() * self.den_log()) * r.den_log(),
        Err(SubRejection::Overflow(_)) => sum_overflows(self.num_log(), self.den_log(),
            other.num_log(), other.den_log(), false),
        Err(SubRejection::Negative(_)) => !sum_overflows(self.num_log(), self.den_log(),
                other.num_log(), other.den_log(), false)
            && self.num_log() * other.den_log() < other.num_log() * self.den_log(),
    }))]
    pub(crate) fn sub_core(self, other: Self) -> Result<Self, SubRejection> {
        let (b1, d1) = raw::lowest_terms(self.den, other.den);
        let left = match self.num.checked_mul(d1) {
            Some(left) => left,
            None => return Err(SubRejection::Overflow(Overflow)),
        };
        let right = match other.num.checked_mul(b1) {
            Some(right) => right,
            None => return Err(SubRejection::Overflow(Overflow)),
        };
        let den = match b1.checked_mul(other.den) {
            Some(den) => den,
            None => return Err(SubRejection::Overflow(Overflow)),
        };
        proof_assert!({
            self.lemma_invariant();
            other.lemma_invariant();
            lemma_mul_grows(b1@, other.den_log());
            true
        });
        proof_assert!(self.num_log() * other.den_log()
            == (self.num_log() * d1@) * gcd_log(self.den_log(), other.den_log()));
        proof_assert!(other.num_log() * self.den_log()
            == (other.num_log() * b1@) * gcd_log(self.den_log(), other.den_log()));
        match raw::checked_sub(left, right) {
            Some(num) => {
                let r = Self::from_parts(false, num, den);
                proof_assert!({
                    lemma_lcm_sum(
                        self.num_log(),
                        -other.num_log(),
                        self.den_log(),
                        other.den_log(),
                        b1@,
                        d1@,
                        gcd_log(self.den_log(), other.den_log()),
                        num@,
                        r.num_log(),
                        r.den_log(),
                    );
                    true
                });
                Ok(r)
            }
            None => {
                proof_assert!({
                    lemma_scale_cmp(left@, right@, gcd_log(self.den_log(), other.den_log()));
                    true
                });
                Err(SubRejection::Negative(Negative))
            }
        }
    }
}

impl Rational<Signed> {
    /// `-num / den` when `negative`, else `num / den`, in lowest terms.
    /// `DivisionByZero` exactly when `den == 0`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.snum_log() * den@ == (if negative { -num@ } else { num@ }) * r.den_log()
            && r.num_log() == num@ / gcd_log(num@, den@)
            && r.den_log() == den@ / gcd_log(num@, den@)
            && r.negative_log() == (negative && num@ != 0),
        Err(_) => den@ == 0,
    }))]
    pub fn try_from_parts(negative: bool, num: u128, den: u128) -> Result<Self, DivisionByZero> {
        if den == 0 {
            return Err(DivisionByZero);
        }
        Ok(Self::from_parts(negative, num, den))
    }

    /// `-self`. The proved core of the unary `-` operator (the `Neg` impl
    /// below), which is the public form.
    #[allow(clippy::should_implement_trait)]
    #[cfg_attr(creusot, ensures(result.snum_log() == -self.snum_log()
        && result.num_log() == self.num_log() && result.den_log() == self.den_log()
        && result.negative_log() == (!self.negative_log() && self.num_log() != 0)))]
    pub(crate) fn neg(self) -> Self {
        proof_assert!({
            self.lemma_invariant();
            true
        });
        Self::from_lowest(!self.negative, self.num, self.den)
    }

    /// The absolute value.
    #[cfg_attr(creusot, ensures(result.snum_log() == self.num_log() && result.den_log() == self.den_log()))]
    pub fn abs(self) -> Self {
        proof_assert!({
            self.lemma_invariant();
            true
        });
        Self::from_lowest(false, self.num, self.den)
    }

    /// `self - other`: the sum with `-other`. `Overflow` exactly when that sum
    /// overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.snum_log() * (self.den_log() * other.den_log())
            == (self.snum_log() * other.den_log() - other.snum_log() * self.den_log()) * r.den_log(),
        Err(_) => sum_overflows(self.num_log(), self.den_log(), other.num_log(), other.den_log(),
            self.negative_log() == (!other.negative_log() && other.num_log() != 0)),
    }))]
    pub(crate) fn sub_signed_core(self, other: Self) -> Result<Self, Overflow> {
        proof_assert!({
            other.lemma_invariant();
            true
        });
        self.add_core(other.neg())
    }

    /// The sign and the unsigned magnitude.
    #[cfg_attr(creusot, ensures(
        result.1.num_log() == self.num_log() && result.1.den_log() == self.den_log()
            && (result.0 == Polarity::Negative) == self.negative_log()
    ))]
    pub fn sign_and_magnitude(self) -> (Polarity, Rational<Unsigned>) {
        proof_assert!({
            self.lemma_invariant();
            true
        });
        let magnitude = Rational::from_lowest(false, self.num, self.den);
        if self.negative {
            (Polarity::Negative, magnitude)
        } else {
            (Polarity::NonNegative, magnitude)
        }
    }

    /// The same value, unsigned. `Negative` exactly when it is below zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log() == self.num_log() && r.den_log() == self.den_log()
            && !self.negative_log(),
        Err(_) => self.negative_log(),
    }))]
    pub fn try_unsigned(self) -> Result<Rational<Unsigned>, Negative> {
        proof_assert!({
            self.lemma_invariant();
            true
        });
        if self.negative {
            Err(Negative)
        } else {
            Ok(Rational::from_lowest(false, self.num, self.den))
        }
    }
}

impl From<Rational<Unsigned>> for Rational<Signed> {
    #[cfg_attr(creusot, ensures(result.snum_log() == value.snum_log()
        && result.num_log() == value.num_log() && result.den_log() == value.den_log()))]
    fn from(value: Rational<Unsigned>) -> Self {
        proof_assert!({
            value.lemma_invariant();
            true
        });
        Self::from_lowest(false, value.num, value.den)
    }
}

// `From<integer>` (every unsigned integer for either sign, every integer for
// `Rational<Signed>`) is in `int.rs`.

impl<Sc: Scale, S: Sign> From<FixedPoint<Sc, S>> for Rational<S> {
    /// The exact value of a fixed-point number: its stored units over
    /// `10^exponent`, in lowest terms (`1.5000` is `3/2`). Cannot fail.
    #[cfg_attr(creusot, ensures(
        result.snum_log() * pow10_spec(38) == value.value38() * result.den_log()
            && result.num_log() * pow10_spec(value.exponent_log())
                == value.units_log() * result.den_log()
            && (result.num_log() == 0) == (value.units_log() == 0)
            && result.negative_log() == value.negative_log()
    ))]
    fn from(value: FixedPoint<Sc, S>) -> Self {
        proof_assert!({
            value.lemma_invariant();
            lemma_pow10_pos(value.exponent_log());
            lemma_pow10_add(38 - value.exponent_log(), value.exponent_log());
            true
        });
        match raw::pow10(value.stored_exponent()) {
            Some(den) => {
                proof_assert!(den@ == pow10_spec(value.exponent_log()));
                proof_assert!(
                    pow10_spec(38 - value.exponent_log()) * den@ == pow10_spec(38)
                );
                let r = Self::from_parts(value.stored_negative(), value.stored_units(), den);
                proof_assert!(r.negative_log() == value.negative_log());
                proof_assert!(r.snum_log() * den@ == value.signed_units_log() * r.den_log());
                proof_assert!(
                    value.value38()
                        == value.signed_units_log() * pow10_spec(38 - value.exponent_log())
                );
                proof_assert!(
                    r.snum_log() * pow10_spec(38)
                        == (r.snum_log() * den@) * pow10_spec(38 - value.exponent_log())
                );
                proof_assert!(
                    (value.signed_units_log() * r.den_log())
                        * pow10_spec(38 - value.exponent_log())
                        == (value.signed_units_log() * pow10_spec(38 - value.exponent_log()))
                            * r.den_log()
                );
                r
            }
            None => {
                proof_assert!(false);
                Self::from_lowest(false, 0, 1)
            }
        }
    }
}

impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// `self * factor`, exact, in lowest terms: the exact value of `self`
    /// times `factor`. `Overflow` when that product overflows; the contract
    /// is one-directional.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => (r.snum_log() * pow10_spec(38)) * factor.den_log()
            == (self.value38() * factor.snum_log()) * r.den_log(),
        Err(_) => true,
    }))]
    pub(crate) fn mul_exact_by(self, factor: Rational<S>) -> Result<Rational<S>, Overflow> {
        let a = Rational::from(self);
        proof_assert!({
            a.lemma_invariant();
            factor.lemma_invariant();
            true
        });
        match a.mul_core(factor) {
            Ok(r) => {
                proof_assert!(
                    r.snum_log() * (a.den_log() * factor.den_log())
                        == (a.snum_log() * factor.snum_log()) * r.den_log()
                );
                proof_assert!(a.snum_log() * pow10_spec(38) == self.value38() * a.den_log());
                proof_assert!(
                    ((r.snum_log() * pow10_spec(38)) * factor.den_log()) * a.den_log()
                        == (r.snum_log() * (a.den_log() * factor.den_log())) * pow10_spec(38)
                );
                proof_assert!(
                    ((r.snum_log() * pow10_spec(38)) * factor.den_log()) * a.den_log()
                        == ((a.snum_log() * pow10_spec(38)) * factor.snum_log()) * r.den_log()
                );
                proof_assert!(
                    ((r.snum_log() * pow10_spec(38)) * factor.den_log()) * a.den_log()
                        == ((self.value38() * a.den_log()) * factor.snum_log()) * r.den_log()
                );
                proof_assert!(
                    ((self.value38() * a.den_log()) * factor.snum_log()) * r.den_log()
                        == ((self.value38() * factor.snum_log()) * r.den_log()) * a.den_log()
                );
                proof_assert!({
                    lemma_scale_cmp(
                        (r.snum_log() * pow10_spec(38)) * factor.den_log(),
                        (self.value38() * factor.snum_log()) * r.den_log(),
                        a.den_log(),
                    );
                    true
                });
                Ok(r)
            }
            Err(e) => Err(e),
        }
    }

    /// `self * other`, exact, in lowest terms: the product of the two exact
    /// values. `Overflow` when that product overflows; the contract is
    /// one-directional.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.snum_log() * pow10_spec(38) * pow10_spec(38)
            == self.value38() * other.value38() * r.den_log(),
        Err(_) => true,
    }))]
    #[allow(dead_code)]
    pub(crate) fn mul_decimal<Sc2: Scale>(
        self,
        other: FixedPoint<Sc2, S>,
    ) -> Result<Rational<S>, Overflow> {
        let a = Rational::from(self);
        let b = Rational::from(other);
        proof_assert!({
            a.lemma_invariant();
            b.lemma_invariant();
            true
        });
        match a.mul_core(b) {
            Ok(r) => {
                proof_assert!(
                    (r.snum_log() * a.den_log()) * b.den_log()
                        == (a.snum_log() * b.snum_log()) * r.den_log()
                );
                proof_assert!(a.snum_log() * pow10_spec(38) == self.value38() * a.den_log());
                proof_assert!(b.snum_log() * pow10_spec(38) == other.value38() * b.den_log());
                proof_assert!(
                    ((r.snum_log() * pow10_spec(38)) * pow10_spec(38))
                        * (a.den_log() * b.den_log())
                        == (((r.snum_log() * a.den_log()) * b.den_log()) * pow10_spec(38))
                            * pow10_spec(38)
                );
                proof_assert!(
                    ((r.snum_log() * pow10_spec(38)) * pow10_spec(38))
                        * (a.den_log() * b.den_log())
                        == ((a.snum_log() * pow10_spec(38)) * (b.snum_log() * pow10_spec(38)))
                            * r.den_log()
                );
                proof_assert!(
                    ((r.snum_log() * pow10_spec(38)) * pow10_spec(38))
                        * (a.den_log() * b.den_log())
                        == ((self.value38() * a.den_log()) * (other.value38() * b.den_log()))
                            * r.den_log()
                );
                proof_assert!(
                    ((r.snum_log() * pow10_spec(38)) * pow10_spec(38))
                        * (a.den_log() * b.den_log())
                        == ((self.value38() * other.value38()) * r.den_log())
                            * (a.den_log() * b.den_log())
                );
                proof_assert!({
                    lemma_mul_grows(a.den_log(), b.den_log());
                    lemma_scale_cmp(
                        (r.snum_log() * pow10_spec(38)) * pow10_spec(38),
                        (self.value38() * other.value38()) * r.den_log(),
                        a.den_log() * b.den_log(),
                    );
                    true
                });
                Ok(r)
            }
            Err(e) => Err(e),
        }
    }

    /// `self / other`, exact. `DivisionByZero` exactly when `other` is zero;
    /// `Overflow` when the products of [`Rational::checked_div`] on the exact
    /// values do not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.snum_log() * other.value38() == self.value38() * r.den_log(),
        Err(DivRejection::DivisionByZero(_)) => other.value38() == 0,
        Err(DivRejection::Overflow(_)) => other.value38() != 0,
    }))]
    #[allow(dead_code)]
    pub(crate) fn div_decimal<Sc2: Scale>(
        self,
        other: FixedPoint<Sc2, S>,
    ) -> Result<Rational<S>, DivRejection> {
        let a = Rational::from(self);
        let b = Rational::from(other);
        proof_assert!({
            self.lemma_invariant();
            other.lemma_invariant();
            a.lemma_invariant();
            b.lemma_invariant();
            true
        });
        proof_assert!((b.num_log() == 0) == (other.value38() == 0));
        proof_assert!(a.snum_log() * pow10_spec(38) == self.value38() * a.den_log());
        proof_assert!(b.snum_log() * pow10_spec(38) == other.value38() * b.den_log());
        match a.div_core(b) {
            Ok(r) => {
                // `r.snum * (a.den * b.snum) == (a.snum * b.den) * r.den`;
                // multiply by `10^38` and substitute both values.
                proof_assert!(
                    r.snum_log() * (a.den_log() * b.snum_log())
                        == (a.snum_log() * b.den_log()) * r.den_log()
                );
                proof_assert!(
                    ((r.snum_log() * other.value38()) * a.den_log()) * b.den_log()
                        == (r.snum_log() * a.den_log()) * (other.value38() * b.den_log())
                );
                proof_assert!(
                    ((r.snum_log() * other.value38()) * a.den_log()) * b.den_log()
                        == (r.snum_log() * a.den_log()) * (b.snum_log() * pow10_spec(38))
                );
                proof_assert!(
                    ((r.snum_log() * other.value38()) * a.den_log()) * b.den_log()
                        == (r.snum_log() * (a.den_log() * b.snum_log())) * pow10_spec(38)
                );
                proof_assert!(
                    ((r.snum_log() * other.value38()) * a.den_log()) * b.den_log()
                        == ((a.snum_log() * b.den_log()) * r.den_log()) * pow10_spec(38)
                );
                proof_assert!(
                    ((self.value38() * r.den_log()) * a.den_log()) * b.den_log()
                        == ((self.value38() * a.den_log()) * r.den_log()) * b.den_log()
                );
                proof_assert!(
                    ((self.value38() * r.den_log()) * a.den_log()) * b.den_log()
                        == ((a.snum_log() * pow10_spec(38)) * r.den_log()) * b.den_log()
                );
                proof_assert!(
                    ((a.snum_log() * pow10_spec(38)) * r.den_log()) * b.den_log()
                        == ((a.snum_log() * b.den_log()) * r.den_log()) * pow10_spec(38)
                );
                proof_assert!({
                    a.lemma_invariant();
                    b.lemma_invariant();
                    a.den_log() >= 1 && b.den_log() >= 1
                });
                proof_assert!({
                    lemma_mul_grows(a.den_log(), b.den_log());
                    a.den_log() * b.den_log() >= 1
                });
                proof_assert!({
                    lemma_mul_grows(a.den_log(), b.den_log());
                    lemma_mul_assoc(r.snum_log() * other.value38(), a.den_log(), b.den_log());
                    lemma_mul_assoc(self.value38() * r.den_log(), a.den_log(), b.den_log());
                    lemma_scale_cmp(
                        r.snum_log() * other.value38(),
                        self.value38() * r.den_log(),
                        a.den_log() * b.den_log(),
                    );
                    r.snum_log() * other.value38() == self.value38() * r.den_log()
                });
                proof_assert!(r.snum_log() * other.value38() == self.value38() * r.den_log());
                Ok(r)
            }
            Err(e) => Err(e),
        }
    }
}

// ------------------------------------------------------ equality and order
//
// An exact value is in lowest terms (the type invariant) and has one such
// form (`lemma_lowest_terms_unique`), so equality is structural and agrees
// with the order by cross products: both are stated against the real value
// `snum / den`.

#[cfg(creusot)]
impl<S: Sign> DeepModel for Rational<S> {
    type DeepModelTy = Real;

    #[logic(open)]
    fn deep_model(self) -> Real {
        frac(self.snum_log(), self.den_log())
    }
}

#[cfg(creusot)]
impl<S: Sign> Rational<S> {
    /// Two values compare as their cross products.
    #[logic]
    #[requires(inv(self) && inv(other))]
    #[ensures((self.deep_model() == other.deep_model())
        == (self.snum_log() * other.den_log() == other.snum_log() * self.den_log()))]
    #[ensures((self.deep_model() < other.deep_model())
        == (self.snum_log() * other.den_log() < other.snum_log() * self.den_log()))]
    pub fn lemma_value_cmp(self, other: Self) {
        pearlite! {
            self.lemma_invariant();
            other.lemma_invariant();
            lemma_frac_cmp(self.snum_log(), self.den_log(), other.snum_log(), other.den_log())
        }
    }

    /// Equal values have equal parts: the sign, the numerator and the
    /// denominator.
    #[logic]
    #[requires(inv(self) && inv(other))]
    #[requires(self.deep_model() == other.deep_model())]
    #[ensures(self.negative_log() == other.negative_log())]
    #[ensures(self.num_log() == other.num_log() && self.den_log() == other.den_log())]
    pub fn lemma_equal_values_equal_parts(self, other: Self) {
        pearlite! {
            self.lemma_invariant();
            other.lemma_invariant();
            self.lemma_value_cmp(other);
            proof_assert!(self.num_log() * other.den_log() >= 0
                && other.num_log() * self.den_log() >= 0);
            proof_assert!(self.num_log() == 0 ==> other.num_log() * self.den_log() == 0);
            proof_assert!(other.num_log() == 0 ==> self.num_log() * other.den_log() == 0);
            proof_assert!(self.negative_log() == other.negative_log());
            proof_assert!(self.num_log() * other.den_log() == other.num_log() * self.den_log());
            lemma_lowest_terms_unique(
                self.num_log(),
                self.den_log(),
                other.num_log(),
                other.den_log()
            )
        }
    }
}

impl<S: Sign> Rational<S> {
    /// What `Hash` hashes: the sign, the numerator and the denominator. Equal
    /// values give equal parts (`lemma_equal_values_equal_parts`).
    #[cfg_attr(creusot, ensures(result.0 == self.negative_log()
        && result.1@ == self.num_log() && result.2@ == self.den_log()))]
    pub(crate) fn hash_parts(self) -> (bool, u128, u128) {
        (self.negative, self.num, self.den)
    }
}

/// By value: true exactly when the cross products are equal. Each value is
/// in lowest terms, so that is the same sign, numerator and denominator.
impl<S: Sign> PartialEq for Rational<S> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    #[cfg_attr(creusot, ensures(result
        == (self.snum_log() * other.den_log() == other.snum_log() * self.den_log())))]
    fn eq(&self, other: &Self) -> bool {
        proof_assert!({
            self.lemma_value_cmp(*other);
            if self.deep_model() == other.deep_model() {
                self.lemma_equal_values_equal_parts(*other)
            }
            true
        });
        self.negative == other.negative && self.num == other.num && self.den == other.den
    }
}

impl<S: Sign> Eq for Rational<S> {}

impl<S: Sign> PartialOrd for Rational<S> {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().partial_cmp_log((*other).deep_model())))]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// By value, by cross products ([`Rational::cmp_exact`]).
impl<S: Sign> Ord for Rational<S> {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().cmp_log((*other).deep_model())))]
    fn cmp(&self, other: &Self) -> Ordering {
        proof_assert!({
            self.lemma_value_cmp(*other);
            true
        });
        self.cmp_exact(*other)
    }
}

// -------------------------------------------------- negation, conversion

/// `-x`: the public negation.
impl core::ops::Neg for Rational<Signed> {
    type Output = Self;

    #[cfg_attr(creusot, ensures(result.snum_log() == -self.snum_log()
        && result.den_log() == self.den_log()))]
    fn neg(self) -> Self {
        Rational::neg(self)
    }
}

/// The same value, unsigned ([`Rational::try_unsigned`]).
impl TryFrom<Rational<Signed>> for Rational<Unsigned> {
    type Error = Negative;

    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.num_log() == value.num_log() && r.den_log() == value.den_log()
            && !value.negative_log(),
        Err(_) => value.negative_log(),
    }))]
    fn try_from(value: Rational<Signed>) -> Result<Self, Self::Error> {
        value.try_unsigned()
    }
}

// ------------------------------------------------------ remainder equality

/// A remainder is its real value as a fraction of one unit of its scale, and
/// the scale.
#[cfg(creusot)]
impl<T: Scale + DeepModel> DeepModel for Remainder<T> {
    type DeepModelTy = (Real, T::DeepModelTy);

    #[logic(open)]
    fn deep_model(self) -> (Real, T::DeepModelTy) {
        (
            frac(self.snum_log(), self.den_log()),
            self.scale_value_log().deep_model(),
        )
    }
}

/// By value: the same fraction of one unit (`1/3 == 2/6`) of the same scale.
impl<T: Scale + PartialEq> PartialEq for Remainder<T> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        let a = self.fraction();
        let b = other.fraction();
        proof_assert!({
            a.lemma_invariant();
            b.lemma_invariant();
            lemma_frac_cmp(a.snum_log(), a.den_log(), self.snum_log(), self.den_log());
            lemma_frac_cmp(b.snum_log(), b.den_log(), other.snum_log(), other.den_log());
            a.deep_model() == frac(self.snum_log(), self.den_log())
                && b.deep_model() == frac(other.snum_log(), other.den_log())
        });
        a == b && self.marker() == other.marker()
    }
}

impl<T: Scale + Eq> Eq for Remainder<T> {}
