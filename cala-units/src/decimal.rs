//! `FixedPoint<Sc, S>`: fixed-point numbers, with the scale in the type
//! ([`DecimalAt`]) or on the instance ([`Decimal`], [`SignedDecimal`]).
//!
//! A value is a whole count of `10^-scale`, with `scale` in `-38..=38`. It is
//! stored as units at the exponent `max(0, scale)`: the value is
//! `±units / 10^exponent`. For a negative scale the exponent is 0 and the units
//! are a multiple of `10^-scale`, so every value, whatever its scale, is at most
//! `u128::MAX` whole units.
//!
//! Every contract is stated through `value38`, the value multiplied by `10^38`,
//! which is always a whole number. Two values are equal exactly when their
//! `value38` is equal, whatever their scales.

// As in `raw`: `match` is written out (no closures, no `?`) so the proofs can
// attach to each arm.
#![allow(clippy::manual_map, clippy::question_mark)]

use core::cmp::Ordering;
use core::marker::PhantomData;

use crate::{
    AnyScale, AtScale, Inexact, Join, Negative, Overflow, Polarity, RescaleRejection, Rounding,
    Scale, ScaleRejection, Sign, Signed, StaticScale, SubRejection, Unsigned, raw,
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

/// A fixed-point number: a whole count of `10^-scale`, never rounded
/// silently. `Sc` says where the scale lives ([`AtScale`] or [`AnyScale`]),
/// `S` whether the value may be negative.
///
/// Values compare by value: `2.0 == 2.00`, and both hash alike.
#[derive(Debug)]
pub struct FixedPoint<Sc: Scale, S: Sign = Unsigned> {
    units: u128,
    exponent: u8,
    negative: bool,
    scale: Sc,
    sign: PhantomData<S>,
}

/// An unsigned fixed-point number whose scale is on the value: a balance
/// read, or a value at a configured scale. Addition takes the finer scale.
pub type Decimal = FixedPoint<AnyScale, Unsigned>;

/// A signed fixed-point number whose scale is on the value.
pub type SignedDecimal = FixedPoint<AnyScale, Signed>;

/// A fixed-point number whose scale `N` is in the type: `DecimalAt<2>` counts
/// hundredths.
pub type DecimalAt<const N: i8, S = Unsigned> = FixedPoint<AtScale<N>, S>;

/// What [`FixedPoint::round_with_remainder`] returns: the value rounded to the
/// scale `T`, and the signed remainder at the original scale `Sc`.
pub type Rounded<T, Sc, S> = (FixedPoint<T, S>, FixedPoint<Sc, Signed>);

impl<Sc: Scale, S: Sign> Clone for FixedPoint<Sc, S> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Sc: Scale, S: Sign> Copy for FixedPoint<Sc, S> {}

#[cfg(creusot)]
impl<Sc: Scale, S: Sign> Invariant for FixedPoint<Sc, S> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! {
            -38 <= self.scale_log() && self.scale_log() <= 38
                && self.exponent_log() == max_int(0, self.scale_log())
                && (self.scale_log() < 0 ==> self.units_log() % pow10_spec(-self.scale_log()) == 0)
                && (!S::signed_log() ==> !self.negative_log())
                && !(self.negative_log() && self.units_log() == 0)
        }
    }
}

#[cfg(creusot)]
impl<Sc: Scale, S: Sign> DeepModel for FixedPoint<Sc, S> {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.value38()
    }
}

#[cfg(creusot)]
impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// The stored units of the magnitude, at [`FixedPoint::exponent_log`].
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn units_log(self) -> Int {
        pearlite! { self.units@ }
    }

    /// The stored exponent: `max(0, scale)`.
    #[logic]
    #[ensures(0 <= result && result <= 255)]
    pub fn exponent_log(self) -> Int {
        pearlite! { self.exponent@ }
    }

    /// Whether the value is below zero.
    #[logic]
    pub fn negative_log(self) -> bool {
        self.negative
    }

    /// The scale marker.
    #[logic]
    pub fn scale_value_log(self) -> Sc {
        self.scale
    }

    /// The scale.
    #[logic(open)]
    pub fn scale_log(self) -> Int {
        self.scale_value_log().scale_log()
    }

    /// The magnitude multiplied by `10^38`.
    #[logic(open)]
    pub fn mag38(self) -> Int {
        v38(self.units_log(), self.exponent_log())
    }

    /// The value multiplied by `10^38`; negative for a negative value.
    #[logic(open)]
    pub fn value38(self) -> Int {
        pearlite! { if self.negative_log() { -self.mag38() } else { self.mag38() } }
    }

    /// The stored units, negative for a negative value.
    #[logic(open)]
    pub fn signed_units_log(self) -> Int {
        pearlite! { if self.negative_log() { -self.units_log() } else { self.units_log() } }
    }

    /// The count of `10^-scale` in the magnitude.
    #[logic(open)]
    pub fn unscaled_log(self) -> Int {
        pearlite! {
            if self.scale_log() >= 0 {
                self.units_log()
            } else {
                self.units_log() / pow10_spec(-self.scale_log())
            }
        }
    }

    /// The count of `10^-scale`, negative for a negative value.
    #[logic(open)]
    pub fn signed_unscaled_log(self) -> Int {
        pearlite! { if self.negative_log() { -self.unscaled_log() } else { self.unscaled_log() } }
    }

    /// The magnitude is the count times one unit of the scale.
    #[logic]
    #[requires(inv(self))]
    #[ensures(self.mag38() == self.unscaled_log() * pow10_spec(38 - self.scale_log()))]
    #[ensures(self.unscaled_log() >= 0)]
    pub fn lemma_unscaled_value(self) {
        pearlite! {
            self.lemma_invariant();
            if self.scale_log() < 0 {
                lemma_pow10_pos(-self.scale_log());
                lemma_div_exact(self.units_log(), pow10_spec(-self.scale_log()));
                lemma_pow10_add(-self.scale_log(), 38);
                proof_assert!(38 - self.scale_log() == -self.scale_log() + 38);
                lemma_mul_assoc(
                    self.unscaled_log(),
                    pow10_spec(-self.scale_log()),
                    pow10_spec(38)
                );
                lemma_div_lower(self.units_log(), pow10_spec(-self.scale_log()), 0)
            }
        }
    }

    /// The type invariant, stated through the logic accessors, for proofs in
    /// other modules and crates.
    #[logic]
    #[requires(inv(self))]
    #[ensures(-38 <= self.scale_log() && self.scale_log() <= 38)]
    #[ensures(self.exponent_log() == max_int(0, self.scale_log()) && self.exponent_log() <= 38)]
    #[ensures(!S::signed_log() ==> !self.negative_log())]
    #[ensures(!(self.negative_log() && self.units_log() == 0))]
    #[ensures(self.scale_log() < 0 ==> self.units_log() % pow10_spec(-self.scale_log()) == 0)]
    #[ensures(self.mag38() >= 0)]
    #[ensures((self.mag38() == 0) == (self.units_log() == 0))]
    pub fn lemma_invariant(self) {
        lemma_pow10_pos(38 - self.exponent_log())
    }
}

/// Whether adding a value of sign `na` and aligned magnitude `a` to one of
/// sign `nb` and aligned magnitude `b` overflows: with equal signs, when the
/// aligned magnitudes add above 128 bits; with different signs, when one of
/// them does not fit.
#[cfg(creusot)]
#[logic(open)]
pub fn add_overflows(na: bool, a: Int, nb: bool, b: Int) -> bool {
    pearlite! {
        if na == nb { a + b > u128::MAX@ } else { a > u128::MAX@ || b > u128::MAX@ }
    }
}

// ----------------------------------------------------------- magnitude core
//
// Functions on the stored form `units / 10^exponent`, `exponent <= 38`.

/// Aligns two magnitudes to the finer exponent by widening the coarser one.
/// `None` when the widened units do not fit.
#[cfg_attr(creusot, ensures(match result {
    Some((x, y, e)) => x@ == aligned(au@, ae@, be@)
        && y@ == aligned(bu@, be@, ae@)
        && e@ == max_int(ae@, be@),
    None => aligned(au@, ae@, be@) > u128::MAX@ || aligned(bu@, be@, ae@) > u128::MAX@,
}))]
#[cfg_attr(creusot, requires(ae@ <= 38 && be@ <= 38))]
#[allow(clippy::manual_map)]
fn align(au: u128, ae: u8, bu: u128, be: u8) -> Option<(u128, u128, u8)> {
    if ae >= be {
        match raw::widen(bu, ae.abs_diff(be)) {
            Some(y) => Some((au, y, ae)),
            None => None,
        }
    } else {
        match raw::widen(au, be.abs_diff(ae)) {
            Some(x) => Some((x, bu, be)),
            None => None,
        }
    }
}

/// `a + b` for magnitudes, at the finer exponent. `Overflow` exactly when the
/// aligned units add above 128 bits.
#[cfg_attr(creusot, requires(ae@ <= 38 && be@ <= 38))]
#[cfg_attr(creusot, ensures(match result {
    Ok((u, e)) => v38(u@, e@) == v38(au@, ae@) + v38(bu@, be@)
        && e@ == max_int(ae@, be@)
        && u@ == aligned(au@, ae@, be@) + aligned(bu@, be@, ae@),
    Err(_) => aligned(au@, ae@, be@) + aligned(bu@, be@, ae@) > u128::MAX@,
}))]
fn mag_add(au: u128, ae: u8, bu: u128, be: u8) -> Result<(u128, u8), Overflow> {
    proof_assert!({
        lemma_aligned_value(au@, ae@, be@);
        lemma_aligned_value(bu@, be@, ae@);
        true
    });
    proof_assert!(max_int(be@, ae@) == max_int(ae@, be@));
    proof_assert!(aligned(au@, ae@, be@) * pow10_spec(38 - max_int(ae@, be@)) == v38(au@, ae@));
    proof_assert!(aligned(bu@, be@, ae@) * pow10_spec(38 - max_int(ae@, be@)) == v38(bu@, be@));
    match align(au, ae, bu, be) {
        None => {
            proof_assert!(aligned(au@, ae@, be@) >= 0 && aligned(bu@, be@, ae@) >= 0);
            Err(Overflow)
        }
        Some((a, b, exponent)) => match raw::checked_add(a, b) {
            Some(sum) => {
                proof_assert!(a@ == aligned(au@, ae@, be@));
                proof_assert!(b@ == aligned(bu@, be@, ae@));
                proof_assert!(exponent@ == max_int(ae@, be@));
                proof_assert!({
                    lemma_distrib(a@, b@, pow10_spec(38 - exponent@));
                    true
                });
                proof_assert!(
                    (a@ + b@) * pow10_spec(38 - exponent@)
                        == a@ * pow10_spec(38 - exponent@) + b@ * pow10_spec(38 - exponent@)
                );
                proof_assert!(v38(sum@, exponent@) == (a@ + b@) * pow10_spec(38 - exponent@));
                Ok((sum, exponent))
            }
            None => Err(Overflow),
        },
    }
}

/// `a - b` for magnitudes, at the finer exponent. `Negative` exactly when
/// `b > a`. `Overflow` when `a` is the coarser operand and does not fit once
/// widened.
#[cfg_attr(creusot, requires(ae@ <= 38 && be@ <= 38))]
#[cfg_attr(creusot, ensures(match result {
    Ok((u, e)) => v38(u@, e@) == v38(au@, ae@) - v38(bu@, be@)
        && e@ == max_int(ae@, be@)
        && u@ == aligned(au@, ae@, be@) - aligned(bu@, be@, ae@)
        && aligned(au@, ae@, be@) <= u128::MAX@
        && aligned(bu@, be@, ae@) <= u128::MAX@,
    Err(SubRejection::Negative(_)) => v38(bu@, be@) > v38(au@, ae@),
    Err(SubRejection::Overflow(_)) => v38(bu@, be@) <= v38(au@, ae@)
        && aligned(au@, ae@, be@) > u128::MAX@,
}))]
fn mag_sub(au: u128, ae: u8, bu: u128, be: u8) -> Result<(u128, u8), SubRejection> {
    proof_assert!({
        lemma_aligned_value(au@, ae@, be@);
        lemma_aligned_value(bu@, be@, ae@);
        lemma_scale_cmp(
            aligned(au@, ae@, be@),
            aligned(bu@, be@, ae@),
            pow10_spec(38 - max_int(ae@, be@)),
        );
        true
    });
    proof_assert!(max_int(be@, ae@) == max_int(ae@, be@));
    proof_assert!(aligned(au@, ae@, be@) * pow10_spec(38 - max_int(ae@, be@)) == v38(au@, ae@));
    proof_assert!(aligned(bu@, be@, ae@) * pow10_spec(38 - max_int(ae@, be@)) == v38(bu@, be@));
    proof_assert!(
        (aligned(au@, ae@, be@) < aligned(bu@, be@, ae@)) == (v38(au@, ae@) < v38(bu@, be@))
    );
    if ae >= be {
        proof_assert!(aligned(au@, ae@, be@) == au@);
        match raw::widen(bu, ae.abs_diff(be)) {
            None => {
                proof_assert!(aligned(bu@, be@, ae@) > aligned(au@, ae@, be@));
                Err(SubRejection::Negative(Negative))
            }
            Some(b) => match raw::checked_sub(au, b) {
                Some(units) => {
                    proof_assert!(aligned(bu@, be@, ae@) == b@);
                    proof_assert!(
                        units@ * pow10_spec(38 - ae@)
                            == au@ * pow10_spec(38 - ae@) - b@ * pow10_spec(38 - ae@)
                    );
                    Ok((units, ae))
                }
                None => {
                    proof_assert!(aligned(bu@, be@, ae@) == b@);
                    Err(SubRejection::Negative(Negative))
                }
            },
        }
    } else {
        proof_assert!(aligned(bu@, be@, ae@) == bu@);
        match raw::widen(au, be.abs_diff(ae)) {
            None => {
                proof_assert!(aligned(au@, ae@, be@) > aligned(bu@, be@, ae@));
                Err(SubRejection::Overflow(Overflow))
            }
            Some(a) => match raw::checked_sub(a, bu) {
                Some(units) => {
                    proof_assert!(aligned(au@, ae@, be@) == a@);
                    proof_assert!(
                        units@ * pow10_spec(38 - be@)
                            == a@ * pow10_spec(38 - be@) - bu@ * pow10_spec(38 - be@)
                    );
                    Ok((units, be))
                }
                None => {
                    proof_assert!(aligned(au@, ae@, be@) == a@);
                    Err(SubRejection::Negative(Negative))
                }
            },
        }
    }
}

// ------------------------------------------------------------------ fixed

impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// Builds a value from its stored form. The caller has checked the
    /// invariant; a zero magnitude is never negative.
    #[cfg_attr(creusot, requires(
        -38 <= scale.scale_log() && scale.scale_log() <= 38
            && exponent@ == max_int(0, scale.scale_log())
            && (scale.scale_log() < 0 ==> units@ % pow10_spec(-scale.scale_log()) == 0)
            && (!S::signed_log() ==> !negative)
    ))]
    #[cfg_attr(creusot, ensures(
        result.units_log() == units@
            && result.exponent_log() == exponent@
            && result.negative_log() == (negative && units@ != 0)
            && result.scale_value_log() == scale
            && result.scale_log() == scale.scale_log()
    ))]
    pub(crate) fn from_stored(units: u128, exponent: u8, negative: bool, scale: Sc) -> Self {
        Self {
            units,
            exponent,
            negative: negative && units != 0,
            scale,
            sign: PhantomData,
        }
    }

    /// Zero at `scale`.
    #[cfg_attr(creusot, ensures(result.value38() == 0 && result.scale_value_log() == scale
        && result.units_log() == 0 && !result.negative_log()
        && result.exponent_log() == max_int(0, scale.scale_log())))]
    pub fn zero_in(scale: Sc) -> Self {
        let s = scale.scale();
        proof_assert!({
            lemma_pow10_pos(-s@);
            true
        });
        Self::from_stored(0, stored_exponent(s), false, scale)
    }

    /// `unscaled` units of `10^-scale` at a scale that is not negative, not
    /// negative. Total: at such a scale the count is the stored units. (The
    /// public form, for any scale, is [`FixedPoint::try_from_unscaled_in`].)
    #[cfg_attr(creusot, requires(scale.scale_log() >= 0))]
    #[cfg_attr(creusot, ensures(result.unscaled_log() == unscaled@ && result.units_log() == unscaled@
        && !result.negative_log() && result.scale_value_log() == scale
        && result.exponent_log() == scale.scale_log()))]
    pub(crate) fn from_unscaled_in(unscaled: u128, scale: Sc) -> Self {
        let s = scale.scale();
        Self::from_stored(unscaled, stored_exponent(s), false, scale)
    }

    /// The same count of units, and the same sign, at another scale that is
    /// not negative: the value is the same when the two scales are.
    #[cfg_attr(creusot, requires(scale.scale_log() >= 0))]
    #[cfg_attr(creusot, ensures(result.unscaled_log() == self.unscaled_log()
        && result.negative_log() == (self.negative_log() && self.unscaled_log() != 0)
        && result.scale_value_log() == scale
        && (scale.scale_log() == self.scale_log() ==> result.value38() == self.value38())))]
    pub(crate) fn rescale_unscaled_at<T: Scale>(self, scale: T) -> FixedPoint<T, S> {
        let unscaled = self.unscaled();
        proof_assert!({
            self.lemma_invariant();
            true
        });
        FixedPoint::from_stored(
            unscaled,
            stored_exponent(scale.scale()),
            self.negative,
            scale,
        )
    }

    /// `self * k` at the same scale: the stored units times `k`, the sign
    /// kept. `Overflow` exactly when those units do not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() * k@
            && r.units_log() == self.units_log() * k@
            && r.exponent_log() == self.exponent_log()
            && r.scale_value_log() == self.scale_value_log(),
        Err(_) => self.units_log() * k@ > u128::MAX@,
    }))]
    pub(crate) fn mul_int(self, k: u128) -> Result<Self, Overflow> {
        match self.units.checked_mul(k) {
            Some(units) => {
                proof_assert!({
                    self.lemma_invariant();
                    -38 <= self.scale_log() && self.scale_log() <= 38
                        && self.exponent_log() == max_int(0, self.scale_log())
                        && self.exponent_log() <= 38
                        && (!S::signed_log() ==> !self.negative_log())
                        && (self.scale_log() < 0
                            ==> self.units_log() % pow10_spec(-self.scale_log()) == 0)
                });
                proof_assert!(units@ == self.units_log() * k@);
                proof_assert!({
                    lemma_pow10_multiple_mul(self.units_log(), k@, -self.scale_log());
                    self.scale_log() < 0 ==> units@ % pow10_spec(-self.scale_log()) == 0
                });
                let r = Self::from_stored(units, self.exponent, self.negative, self.scale);
                proof_assert!({
                    lemma_mul_swap(
                        self.units_log(),
                        k@,
                        pow10_spec(38 - self.exponent_log()),
                    );
                    r.mag38() == self.mag38() * k@
                });
                proof_assert!(r.units_log() == 0 ==> r.mag38() == 0);
                proof_assert!(!self.negative_log() ==> r.value38() == self.value38() * k@);
                proof_assert!(
                    self.negative_log() && r.units_log() != 0
                        ==> r.value38() == -(self.mag38() * k@)
                );
                proof_assert!(
                    self.negative_log() && r.units_log() == 0 ==> self.mag38() * k@ == 0
                );
                proof_assert!((-self.mag38()) * k@ == -(self.mag38() * k@));
                proof_assert!(r.value38() == self.value38() * k@);
                Ok(r)
            }
            None => Err(Overflow),
        }
    }

    /// `self * other` as a decimal at the sum of the two scales: the product
    /// of the two counts, which with that scale is the exact product.
    /// `ScaleOutOfRange` exactly when the summed scale is outside `-38..=38`;
    /// `Overflow` exactly when, at a scale in range, the units of the product
    /// do not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.scale_log() == self.scale_log() + other.scale_log()
            && r.unscaled_log() == self.unscaled_log() * other.unscaled_log()
            && r.negative_log()
                == (self.negative_log() != other.negative_log() && r.units_log() != 0),
        Err(ScaleRejection::ScaleOutOfRange(_)) =>
            self.scale_log() + other.scale_log() < -38
                || self.scale_log() + other.scale_log() > 38,
        Err(ScaleRejection::Overflow(_)) =>
            -38 <= self.scale_log() + other.scale_log()
                && self.scale_log() + other.scale_log() <= 38
                && (self.unscaled_log() * other.unscaled_log())
                    * pow10_spec(max_int(0, -(self.scale_log() + other.scale_log())))
                    > u128::MAX@,
    }))]
    pub(crate) fn mul_floating<Sc2: Scale>(
        self,
        other: FixedPoint<Sc2, S>,
    ) -> Result<FixedPoint<AnyScale, S>, ScaleRejection> {
        let s1 = self.scale.scale();
        let s2 = other.scale.scale();
        proof_assert!({
            self.lemma_invariant();
            other.lemma_invariant();
            -38 <= s1@ && s1@ <= 38 && -38 <= s2@ && s2@ <= 38
                && (!S::signed_log() ==> !self.negative_log() && !other.negative_log())
        });
        // Both scales lie in `-38..=38`, so the sum fits an `i8`.
        let sum = match s1.checked_add(s2) {
            Some(sum) => sum,
            None => {
                proof_assert!(false);
                return Err(ScaleRejection::ScaleOutOfRange(crate::ScaleOutOfRange));
            }
        };
        proof_assert!(sum@ == self.scale_log() + other.scale_log());
        let scale = match AnyScale::try_new(sum) {
            Ok(scale) => scale,
            Err(e) => {
                proof_assert!(
                    self.scale_log() + other.scale_log() < -38
                        || self.scale_log() + other.scale_log() > 38
                );
                return Err(ScaleRejection::ScaleOutOfRange(e));
            }
        };
        proof_assert!(scale.scale_log() == self.scale_log() + other.scale_log());
        let c1 = self.unscaled();
        let c2 = other.unscaled();
        let negative = self.negative != other.negative;
        match FixedPoint::<AnyScale, S>::from_unscaled_product(c1, c2, negative, scale) {
            Ok(r) => Ok(r),
            Err(e) => Err(ScaleRejection::Overflow(e)),
        }
    }

    /// `c1 * c2` counts of `10^-scale` at `scale`, negative when `negative`
    /// and not zero. `Overflow` exactly when the units of that count,
    /// `c1 * c2 * 10^max(0, -scale)`, do not fit. The second step of
    /// [`FixedPoint::mul_floating`].
    #[cfg_attr(creusot, requires(-38 <= scale.scale_log() && scale.scale_log() <= 38
        && (!S::signed_log() ==> !negative)))]
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.scale_value_log() == scale
            && r.unscaled_log() == c1@ * c2@
            && r.negative_log() == (negative && r.units_log() != 0),
        Err(_) => (c1@ * c2@) * pow10_spec(max_int(0, -scale.scale_log())) > u128::MAX@,
    }))]
    fn from_unscaled_product(
        c1: u128,
        c2: u128,
        negative: bool,
        scale: Sc,
    ) -> Result<Self, Overflow> {
        let unscaled = match c1.checked_mul(c2) {
            Some(unscaled) => unscaled,
            None => {
                proof_assert!({
                    lemma_pow10_pos(max_int(0, -scale.scale_log()));
                    lemma_mul_grows(c1@ * c2@, pow10_spec(max_int(0, -scale.scale_log())));
                    (c1@ * c2@) * pow10_spec(max_int(0, -scale.scale_log())) > u128::MAX@
                });
                return Err(Overflow);
            }
        };
        let magnitude = match Self::try_from_unscaled_in(unscaled, scale) {
            Ok(magnitude) => magnitude,
            Err(e) => {
                proof_assert!(max_int(0, -scale.scale_log()) == -scale.scale_log());
                return Err(e);
            }
        };
        proof_assert!({
            magnitude.lemma_invariant();
            magnitude.exponent_log() == max_int(0, scale.scale_log())
                && (scale.scale_log() < 0
                    ==> magnitude.units_log() % pow10_spec(-scale.scale_log()) == 0)
        });
        let r = Self::from_stored(magnitude.units, magnitude.exponent, negative, scale);
        proof_assert!(r.units_log() == magnitude.units_log());
        proof_assert!(r.unscaled_log() == magnitude.unscaled_log());
        Ok(r)
    }

    /// `unscaled` units of `10^-scale` at `scale`, not negative. `Overflow`
    /// exactly when the scale is negative and the whole units,
    /// `count * 10^-scale`, do not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unscaled_log() == unscaled@ && !r.negative_log() && r.scale_value_log() == scale,
        Err(_) => scale.scale_log() < 0 && unscaled@ * pow10_spec(-scale.scale_log()) > u128::MAX@,
    }))]
    pub fn try_from_unscaled_in(unscaled: u128, scale: Sc) -> Result<Self, Overflow> {
        let s = scale.scale();
        if s >= 0 {
            return Ok(Self::from_stored(
                unscaled,
                stored_exponent(s),
                false,
                scale,
            ));
        }
        match raw::widen(unscaled, s.unsigned_abs()) {
            Some(stored) => {
                proof_assert!({
                    lemma_mul_div_pow10(unscaled@, -s@);
                    true
                });
                Ok(Self::from_stored(stored, 0, false, scale))
            }
            None => Err(Overflow),
        }
    }

    /// The scale.
    #[cfg_attr(creusot, ensures(result@ == self.scale_log()))]
    pub fn scale(self) -> i8 {
        self.scale.scale()
    }

    /// The unscaled magnitude, without the sign: the integer `n` in
    /// `n * 10^-scale`. `150` for `1.50` at scale 2, and `7` for `7000` at
    /// scale -3 (thousands, not the 7000 whole units stored).
    #[cfg_attr(creusot, ensures(result@ == self.unscaled_log()))]
    pub fn unscaled(self) -> u128 {
        if self.exponent > 0 || self.scale.scale() >= 0 {
            return self.units;
        }
        let k = self.scale.scale().unsigned_abs();
        match raw::narrow(self.units, k) {
            Some((whole, _)) => whole,
            None => {
                proof_assert!(false);
                0
            }
        }
    }

    /// Whether the value is zero.
    #[cfg_attr(creusot, ensures(result == (self.value38() == 0)))]
    pub fn is_zero(self) -> bool {
        proof_assert!({
            lemma_pow10_pos(38 - self.exponent_log());
            true
        });
        self.units == 0
    }

    /// Whether the value is below zero. Never for an unsigned value.
    #[cfg_attr(creusot, ensures(result == (self.value38() < 0)))]
    pub fn is_negative(self) -> bool {
        proof_assert!({
            lemma_pow10_pos(38 - self.exponent_log());
            true
        });
        self.negative
    }

    /// The stored units: the magnitude is `units / 10^exponent`.
    #[cfg_attr(creusot, ensures(result@ == self.units_log()))]
    pub(crate) fn stored_units(self) -> u128 {
        self.units
    }

    /// The stored exponent, `max(0, scale)`.
    #[cfg_attr(creusot, ensures(result@ == self.exponent_log()))]
    pub(crate) fn stored_exponent(self) -> u8 {
        self.exponent
    }

    /// The stored sign.
    #[cfg_attr(creusot, ensures(result == self.negative_log()))]
    pub(crate) fn stored_negative(self) -> bool {
        self.negative
    }

    /// `self + other`, at the finer of the two scales ([`Join`]): two
    /// numbers at one static scale stay there, a floating operand makes the
    /// result floating at the finer scale, and two different static scales do
    /// not compile (widen one first with [`FixedPoint::rescale`]). `Overflow`
    /// exactly when `add_overflows` holds for the magnitudes aligned to the
    /// finer stored exponent: for two values at one scale, exactly when the
    /// result does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() + other.value38()
            && r.scale_log() == max_int(self.scale_log(), other.scale_log())
            && !add_overflows(
                self.negative_log(),
                aligned(self.units_log(), self.exponent_log(), other.exponent_log()),
                other.negative_log(),
                aligned(other.units_log(), other.exponent_log(), self.exponent_log())),
        Err(_) => add_overflows(
            self.negative_log(),
            aligned(self.units_log(), self.exponent_log(), other.exponent_log()),
            other.negative_log(),
            aligned(other.units_log(), other.exponent_log(), self.exponent_log())),
    }))]
    pub(crate) fn add_decimal<Sc2: Scale>(
        self,
        other: FixedPoint<Sc2, S>,
    ) -> Result<FixedPoint<<Sc as Join<Sc2>>::Out, S>, Overflow>
    where
        Sc: Join<Sc2>,
    {
        proof_assert!({
            self.lemma_invariant();
            other.lemma_invariant();
            true
        });
        let scale = self.scale.join(other.scale);
        let (units, exponent, negative) = match signed_add(
            self.negative,
            self.units,
            self.exponent,
            other.negative,
            other.units,
            other.exponent,
        ) {
            Ok(parts) => parts,
            Err(e) => return Err(e),
        };
        proof_assert!(exponent@ == max_int(0, scale.scale_log()));
        proof_assert!(scale.scale_log() == max_int(self.scale_log(), other.scale_log()));
        proof_assert!(scale.scale_log() < 0 ==> self.scale_log() < 0 && other.scale_log() < 0
            && self.exponent_log() == 0 && other.exponent_log() == 0);
        proof_assert!(scale.scale_log() < 0 ==> {
            lemma_pow10_divides(self.units_log(), -scale.scale_log(), -self.scale_log());
            lemma_pow10_divides(other.units_log(), -scale.scale_log(), -other.scale_log());
            lemma_pow10_multiple_sum(self.units_log(), other.units_log(), -scale.scale_log());
            lemma_pow10_multiple_sum(other.units_log(), self.units_log(), -scale.scale_log());
            units@ % pow10_spec(-scale.scale_log()) == 0
        });
        Ok(FixedPoint::from_stored(units, exponent, negative, scale))
    }

    /// The greater of two values, by value; `self` when they are equal.
    #[cfg_attr(creusot, ensures(result == if self.value38() >= other.value38() { self } else { other }))]
    // The proved core of `Ord::max` (callers use the std trait).
    #[allow(dead_code)]
    pub(crate) fn max_value(self, other: Self) -> Self {
        if self.cmp_value(other) == Ordering::Less {
            other
        } else {
            self
        }
    }

    /// The smaller of two values, by value; `self` when they are equal.
    #[cfg_attr(creusot, ensures(result == if self.value38() <= other.value38() { self } else { other }))]
    // The proved core of `Ord::min` (callers use the std trait).
    #[allow(dead_code)]
    pub(crate) fn min_value(self, other: Self) -> Self {
        if self.cmp_value(other) == Ordering::Greater {
            other
        } else {
            self
        }
    }

    /// Compares two values by value, whatever their scales. Never overflows.
    #[cfg_attr(creusot, ensures(result == self.value38().cmp_log(other.value38())))]
    pub(crate) fn cmp_value(self, other: Self) -> Ordering {
        proof_assert!({
            self.lemma_invariant();
            other.lemma_invariant();
            true
        });
        match (self.negative, other.negative) {
            (false, false) => {
                raw::cmp_scaled(self.units, self.exponent, other.units, other.exponent)
            }
            (true, true) => raw::cmp_scaled(other.units, other.exponent, self.units, self.exponent),
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
        }
    }

    /// The value at `target`, a finer or coarser scale. To a finer scale it is
    /// exact and the remainder is zero; to a coarser one the magnitude is
    /// rounded with `rounding` (for `Ceiling` and `Floor`, in the direction
    /// the sign gives) and the remainder, at this value's scale, is what
    /// rounding dropped: `self == rounded + remainder`, exactly.
    ///
    /// `Overflow` exactly when the rounded value does not fit at `target`, or
    /// the remainder does not fit at this value's scale.
    #[cfg_attr(creusot, ensures(match result {
        Ok((r, rest)) => r.scale_value_log() == target
            && r.value38() + rest.value38() == self.value38()
            && rest.scale_log() == self.scale_log()
            && (target.scale_log() >= self.scale_log() ==> rest.value38() == 0)
            && rescaled_magnitude(self.units_log(), self.exponent_log(), self.scale_log(),
                target.scale_log(), signed_rounding(rounding, self.negative_log()))
                == Some(r.units_log())
            && r.negative_log() == (self.negative_log() && r.units_log() != 0),
        Err(_) => rescale_overflows(self.units_log(), self.exponent_log(), self.scale_log(),
            target.scale_log(), signed_rounding(rounding, self.negative_log())),
    }))]
    pub(crate) fn rescale_parts<T: Scale>(
        self,
        target: T,
        rounding: Rounding,
    ) -> Result<Rounded<T, Sc, S>, Overflow> {
        let t = target.scale();
        let s = self.scale.scale();
        let rounding = rounding.for_sign(self.negative);
        let (units, rest, below) = match rescale_stored(self.units, self.exponent, s, t, rounding) {
            Some(parts) => parts,
            None => return Err(Overflow),
        };
        proof_assert!({
            lemma_pow10_pos(38 - self.exponent_log());
            lemma_pow10_pos(38 - max_int(0, t@));
            true
        });
        let rounded = FixedPoint::from_stored(units, stored_exponent(t), self.negative, target);
        let remainder =
            FixedPoint::from_stored(rest, self.exponent, self.negative != below, self.scale);
        Ok((rounded, remainder))
    }

    /// The same value at `target`. `Inexact` exactly when `target` is coarser
    /// and a non-zero digit would be dropped; `Overflow` exactly when the value
    /// rounded toward zero does not fit at `target` (for an exact result, when
    /// the value does not fit).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.scale_value_log() == target && r.value38() == self.value38(),
        Err(RescaleRejection::Overflow(_)) => rescaled_magnitude(self.units_log(),
            self.exponent_log(), self.scale_log(), target.scale_log(), Rounding::TowardZero) == None,
        Err(RescaleRejection::Inexact(_)) => rescaled_magnitude(self.units_log(),
            self.exponent_log(), self.scale_log(), target.scale_log(), Rounding::TowardZero) != None
            && target.scale_log() < self.scale_log()
            && self.units_log() % pow10_spec(self.exponent_log() - target.scale_log()) != 0,
    }))]
    pub(crate) fn rescale_in<T: Scale>(
        self,
        target: T,
    ) -> Result<FixedPoint<T, S>, RescaleRejection> {
        let t = target.scale();
        let s = self.scale.scale();
        match rescale_stored(self.units, self.exponent, s, t, Rounding::TowardZero) {
            None => Err(RescaleRejection::Overflow(Overflow)),
            Some((units, rest, _)) => {
                if rest != 0 {
                    return Err(RescaleRejection::Inexact(Inexact));
                }
                proof_assert!({
                    lemma_pow10_pos(38 - self.exponent_log());
                    lemma_pow10_pos(38 - max_int(0, t@));
                    true
                });
                Ok(FixedPoint::from_stored(
                    units,
                    stored_exponent(t),
                    self.negative,
                    target,
                ))
            }
        }
    }

    /// Two values at this scale and with this sign, of counts `part` and
    /// `rest` that add up to this value's count: they add up to this value.
    #[cfg_attr(creusot, requires(part@ + rest@ == self.unscaled_log()))]
    #[cfg_attr(creusot, ensures(
        result.0.unscaled_log() == part@ && result.1.unscaled_log() == rest@
            && result.0.value38() + result.1.value38() == self.value38()
            && result.0.scale_log() == self.scale_log()
            && result.1.scale_log() == self.scale_log()
            && result.0.negative_log() == (self.negative_log() && part@ != 0)
            && result.1.negative_log() == (self.negative_log() && rest@ != 0)
    ))]
    pub(crate) fn split_unscaled(self, part: u128, rest: u128) -> (Self, Self) {
        let s = self.scale.scale();
        proof_assert!({
            self.lemma_invariant();
            lemma_pow10_pos(38 - self.exponent_log());
            true
        });
        if s >= 0 {
            proof_assert!(
                v38(part@, self.exponent_log()) + v38(rest@, self.exponent_log())
                    == v38(self.units_log(), self.exponent_log())
            );
            return (
                Self::from_stored(part, self.exponent, self.negative, self.scale),
                Self::from_stored(rest, self.exponent, self.negative, self.scale),
            );
        }
        let k = s.unsigned_abs();
        proof_assert!(k@ == -s@ && 1 <= k@ && k@ <= 38);
        proof_assert!({
            lemma_pow10_pos(k@);
            lemma_div_exact(self.units_log(), pow10_spec(k@));
            lemma_mul_mono(part@, self.unscaled_log(), pow10_spec(k@));
            lemma_mul_mono(rest@, self.unscaled_log(), pow10_spec(k@));
            true
        });
        proof_assert!(self.units_log() == self.unscaled_log() * pow10_spec(k@));
        let (p, r) = match (raw::widen(part, k), raw::widen(rest, k)) {
            (Some(p), Some(r)) => (p, r),
            _ => {
                proof_assert!(false);
                return (self, self);
            }
        };
        proof_assert!({
            lemma_mul_div_pow10(part@, k@);
            lemma_mul_div_pow10(rest@, k@);
            true
        });
        proof_assert!(p@ + r@ == self.units_log());
        proof_assert!(
            v38(p@, self.exponent_log()) + v38(r@, self.exponent_log())
                == v38(self.units_log(), self.exponent_log())
        );
        (
            Self::from_stored(p, self.exponent, self.negative, self.scale),
            Self::from_stored(r, self.exponent, self.negative, self.scale),
        )
    }

    /// A value at this scale and with this sign whose count is `unscaled`, at
    /// most this value's count.
    #[cfg_attr(creusot, requires(unscaled@ <= self.unscaled_log()))]
    #[cfg_attr(creusot, ensures(result.unscaled_log() == unscaled@
        && result.scale_log() == self.scale_log()
        && (!self.negative_log() ==> !result.negative_log())))]
    pub(crate) fn with_unscaled(self, unscaled: u128) -> Self {
        let whole = self.unscaled();
        match raw::checked_sub(whole, unscaled) {
            Some(rest) => self.split_unscaled(unscaled, rest).0,
            None => {
                proof_assert!(false);
                self
            }
        }
    }

    /// The same value with trailing zeros removed, as a floating value: the
    /// scale is 0, or the last digit is not zero. A value at a negative scale
    /// comes out at scale 0.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.value38()
            && 0 <= result.scale_log()
            && (result.scale_log() == 0 || result.units_log() % 10 != 0)
    ))]
    pub fn normalize(self) -> FixedPoint<AnyScale, S> {
        proof_assert!({
            self.lemma_invariant();
            true
        });
        let (units, exponent) = raw::strip_zeros(self.units, self.exponent);
        proof_assert!({
            lemma_rescale_value(self.units_log(), self.exponent_log(), units@, exponent@);
            true
        });
        proof_assert!(units@ == 0 ==> self.units_log() == 0);
        proof_assert!(v38(self.units_log(), self.exponent_log()) == v38(units@, exponent@));
        let r = FixedPoint::from_stored(
            units,
            exponent,
            self.negative,
            AnyScale::from_exponent(exponent),
        );
        proof_assert!(r.mag38() == self.mag38());
        proof_assert!(r.negative_log() == self.negative_log());
        r
    }

    /// Whether the value has no non-zero digit finer than `scale`: it is a
    /// whole count of `10^-scale`. Always true when this value's scale is not
    /// finer than `scale`; otherwise true exactly when the stored units are a
    /// multiple of `10^(exponent - scale)`. A value that fits is representable
    /// at `scale`: its magnitude times `10^38` is a multiple of
    /// `10^(38 - scale)`. This is the account scale ceiling check: an entry is
    /// accepted exactly when it fits the ceiling.
    #[cfg_attr(creusot, requires(-38 <= scale@ && scale@ <= 38))]
    #[cfg_attr(creusot, ensures(result == (self.scale_log() <= scale@
        || self.units_log() % pow10_spec(self.exponent_log() - scale@) == 0)))]
    #[cfg_attr(creusot, ensures(result ==> self.mag38() % pow10_spec(38 - scale@) == 0))]
    pub fn fits_scale(self, scale: i8) -> bool {
        let fits = self.fits_digits(scale);
        proof_assert!({
            self.lemma_invariant();
            self.exponent_log() == max_int(0, self.scale_log()) && self.exponent_log() <= 38
                && (self.scale_log() < 0
                    ==> self.units_log() % pow10_spec(-self.scale_log()) == 0)
        });
        proof_assert!(fits ==> representable(
            self.units_log(),
            self.exponent_log(),
            self.scale_log(),
            scale@
        ));
        fits
    }

    /// The digit check behind [`FixedPoint::fits_scale`].
    #[cfg_attr(creusot, requires(-38 <= scale@ && scale@ <= 38))]
    #[cfg_attr(creusot, ensures(result == (self.scale_log() <= scale@
        || self.units_log() % pow10_spec(self.exponent_log() - scale@) == 0)))]
    fn fits_digits(self, scale: i8) -> bool {
        let own = self.scale.scale();
        if own <= scale {
            return true;
        }
        proof_assert!({
            self.lemma_invariant();
            self.exponent_log() >= self.scale_log() && self.exponent_log() <= 38
        });
        // `exponent >= own > scale`, so `k = exponent - scale` is 1 to 76.
        let k = match self.exponent.checked_add(scale.unsigned_abs()) {
            Some(sum) => {
                if scale >= 0 {
                    self.exponent.abs_diff(scale.unsigned_abs())
                } else {
                    sum
                }
            }
            None => {
                proof_assert!(false);
                return false;
            }
        };
        proof_assert!(k@ == self.exponent_log() - scale@ && 1 <= k@ && k@ <= 76);
        match raw::narrow(self.units, k) {
            Some((_, r)) => r == 0,
            None => {
                // `10^k` is above every `u128`: the units are their own
                // remainder, a multiple only when zero.
                raw::far_power(self.units, k);
                proof_assert!({
                    lemma_pow10_pos(k@);
                    lemma_div_unique(self.units_log(), pow10_spec(k@), 0, self.units_log());
                    self.units_log() % pow10_spec(k@) == self.units_log()
                });
                self.units == 0
            }
        }
    }

    /// The magnitude, unsigned, with its scale on the instance.
    #[cfg_attr(creusot, ensures(result.value38() == self.mag38()
        && result.scale_log() == self.scale_log()
        && result.units_log() == self.units_log()
        && result.exponent_log() == self.exponent_log()))]
    pub(crate) fn magnitude_floating(self) -> FixedPoint<AnyScale, Unsigned> {
        FixedPoint::from_stored(
            self.units,
            self.exponent,
            false,
            AnyScale::from_raw(self.scale.scale()),
        )
    }

    /// The same value as a decimal with its scale on the instance
    /// (`Decimal` or `SignedDecimal`).
    #[cfg_attr(creusot, ensures(result.value38() == self.value38() && result.scale_log() == self.scale_log()))]
    pub fn to_decimal(self) -> FixedPoint<AnyScale, S> {
        FixedPoint::from_stored(
            self.units,
            self.exponent,
            self.negative,
            AnyScale::from_raw(self.scale.scale()),
        )
    }
}

/// The stored exponent for a scale: `max(0, scale)`.
#[cfg_attr(creusot, requires(-38 <= scale@ && scale@ <= 38))]
#[cfg_attr(creusot, ensures(result@ == max_int(0, scale@)))]
// The scale is checked non-negative before the cast.
#[allow(clippy::cast_sign_loss)]
pub(crate) const fn stored_exponent(scale: i8) -> u8 {
    if scale < 0 { 0 } else { scale as u8 }
}

/// Signed addition on stored forms: sign and magnitude. As
/// `FixedPoint::checked_add`.
#[cfg_attr(creusot, requires(ae@ <= 38 && be@ <= 38))]
#[cfg_attr(creusot, requires(!(na && au@ == 0) && !(nb && bu@ == 0)))]
#[cfg_attr(creusot, ensures(match result {
    Ok((u, e, n)) => e@ == max_int(ae@, be@)
        && !add_overflows(na, aligned(au@, ae@, be@), nb, aligned(bu@, be@, ae@))
        && !(n && u@ == 0)
        && (if n { -v38(u@, e@) } else { v38(u@, e@) })
            == (if na { -v38(au@, ae@) } else { v38(au@, ae@) })
                + (if nb { -v38(bu@, be@) } else { v38(bu@, be@) })
        && (!na && !nb ==> !n)
        && (e@ == 0 && max_int(ae@, be@) == 0 ==>
            (u@ == au@ + bu@ || u@ == au@ - bu@ || u@ == bu@ - au@)),
    Err(_) => add_overflows(na, aligned(au@, ae@, be@), nb, aligned(bu@, be@, ae@)),
}))]
fn signed_add(
    na: bool,
    au: u128,
    ae: u8,
    nb: bool,
    bu: u128,
    be: u8,
) -> Result<(u128, u8, bool), Overflow> {
    proof_assert!({
        lemma_aligned_value(au@, ae@, be@);
        lemma_aligned_value(bu@, be@, ae@);
        lemma_pow10_pos(38 - ae@);
        lemma_pow10_pos(38 - be@);
        lemma_scale_cmp(
            aligned(au@, ae@, be@),
            aligned(bu@, be@, ae@),
            pow10_spec(38 - max_int(ae@, be@)),
        );
        true
    });
    proof_assert!(max_int(be@, ae@) == max_int(ae@, be@));
    if na == nb {
        match mag_add(au, ae, bu, be) {
            Ok((u, e)) => {
                proof_assert!(u@ == 0 ==> au@ == 0 && bu@ == 0);
                Ok((u, e, na && u != 0))
            }
            Err(e) => Err(e),
        }
    } else if raw::cmp_scaled(au, ae, bu, be) != Ordering::Less {
        match mag_sub(au, ae, bu, be) {
            Ok((u, e)) => Ok((u, e, na && u != 0)),
            Err(_) => Err(Overflow),
        }
    } else {
        match mag_sub(bu, be, au, ae) {
            Ok((u, e)) => Ok((u, e, nb && u != 0)),
            Err(_) => Err(Overflow),
        }
    }
}

/// The magnitude `units / 10^exponent` (a value at `scale`) moved to the scale
/// `t`, rounded with `rounding`, as stored units at `max(0, t)`. `None` when
/// it does not fit. Logic of [`rescale_stored`].
#[cfg(creusot)]
#[logic(open)]
pub fn rescaled_magnitude(
    units: Int,
    exponent: Int,
    scale: Int,
    t: Int,
    rounding: Rounding,
) -> Option<Int> {
    pearlite! {
        if t >= scale {
            // Finer: widen the stored units.
            if units * pow10_spec(max_int(0, t) - exponent) <= u128::MAX@ {
                Some(units * pow10_spec(max_int(0, t) - exponent))
            } else {
                None
            }
        } else {
            // Coarser: count of 10^-t, rounded, then stored.
            let unscaled = round_div(units, pow10_spec(exponent - t), rounding);
            if unscaled * pow10_spec(max_int(0, -t)) <= u128::MAX@ {
                Some(unscaled * pow10_spec(max_int(0, -t)))
            } else {
                None
            }
        }
    }
}

/// When [`rescale_stored`] returns `None`.
#[cfg(creusot)]
#[logic(open)]
pub fn rescale_overflows(
    units: Int,
    exponent: Int,
    scale: Int,
    t: Int,
    rounding: Rounding,
) -> bool {
    pearlite! {
        rescaled_magnitude(units, exponent, scale, t, rounding) == None
            || (t < scale && exponent - t > 38 && rounds_up(rounding) && units != 0)
    }
}

/// Moves the stored form `units / 10^exponent` of a value at `scale` to the
/// scale `t`, rounding the magnitude with `rounding`: `(u, rest, below)` with
/// `u` stored at `max(0, t)` and `rest`, stored at `exponent`, what was
/// dropped (below the rounded value when `below`). `None` exactly when
/// `rescale_overflows`.
#[cfg_attr(creusot, requires(-38 <= t@ && t@ <= 38 && -38 <= scale@ && scale@ <= 38))]
#[cfg_attr(creusot, requires(exponent@ == max_int(0, scale@)))]
#[cfg_attr(creusot, requires(scale@ < 0 ==> units@ % pow10_spec(-scale@) == 0))]
#[cfg_attr(creusot, ensures(match result {
    Some((u, rest, below)) =>
        rescaled_magnitude(units@, exponent@, scale@, t@, rounding) == Some(u@)
        && !rescale_overflows(units@, exponent@, scale@, t@, rounding)
        && v38(units@, exponent@) == v38(u@, max_int(0, t@))
            + (if below { -v38(rest@, exponent@) } else { v38(rest@, exponent@) })
        && (t@ < 0 ==> u@ % pow10_spec(-t@) == 0)
        && (scale@ < 0 ==> rest@ % pow10_spec(-scale@) == 0)
        && (rest@ == 0 ==> !below)
        && (t@ >= scale@ ==> rest@ == 0)
        && (t@ < scale@ ==> ((rest@ == 0) == (units@ % pow10_spec(exponent@ - t@) == 0))),
    None => rescale_overflows(units@, exponent@, scale@, t@, rounding),
}))]
fn rescale_stored(
    units: u128,
    exponent: u8,
    scale: i8,
    t: i8,
    rounding: Rounding,
) -> Option<(u128, u128, bool)> {
    let target = stored_exponent(t);
    proof_assert!({
        lemma_pow10_pos(38 - exponent@);
        lemma_pow10_pos(38 - target@);
        lemma_pow10_pos(-t@);
        lemma_pow10_pos(-scale@);
        true
    });
    if t >= scale {
        // Finer, or the same: exact, with nothing dropped.
        let k = target.abs_diff(exponent);
        proof_assert!(k@ == max_int(0, t@) - exponent@);
        return match raw::widen(units, k) {
            Some(u) => {
                proof_assert!({
                    lemma_rescale_value(u@, target@, units@, exponent@);
                    true
                });
                proof_assert!(pow10_spec(0) == 1);
                proof_assert!(t@ < 0 ==> k@ == 0 && u@ == units@);
                proof_assert!(t@ < 0 ==> {
                    lemma_pow10_divides(units@, -t@, -scale@);
                    true
                });
                proof_assert!(v38(0, exponent@) == 0);
                proof_assert!(v38(units@, exponent@) == v38(u@, max_int(0, t@)));
                Some((u, 0, false))
            }
            None => None,
        };
    }
    // Coarser: the count of 10^-t is the stored units over 10^k, with
    // k = exponent - t, from 1 to 76.
    let k = match exponent.checked_add(t.unsigned_abs()) {
        Some(sum) => {
            if t >= 0 {
                exponent.abs_diff(target)
            } else {
                sum
            }
        }
        None => {
            proof_assert!(false);
            return None;
        }
    };
    proof_assert!(k@ == exponent@ - t@ && 1 <= k@ && k@ <= 76);
    let (unscaled, rest, below) = match raw::narrow_round(units, k, rounding) {
        Some(parts) => parts,
        None => {
            proof_assert!(k@ > 38 && rounds_up(rounding) && units@ != 0);
            proof_assert!(t@ < scale@ && exponent@ - t@ > 38);
            proof_assert!(rescale_overflows(units@, exponent@, scale@, t@, rounding));
            return None;
        }
    };
    proof_assert!(unscaled@ == round_div(units@, pow10_spec(k@), rounding));
    proof_assert!(pow10_spec(0) == 1);
    proof_assert!(!(k@ > 38 && rounds_up(rounding) && units@ != 0));
    // What the split gives, restated for the postcondition.
    proof_assert!(units@ == unscaled@ * pow10_spec(k@) + (if below { -rest@ } else { rest@ }));
    proof_assert!((rest@ == 0) == (units@ % pow10_spec(k@) == 0));
    proof_assert!(rest@ == 0 ==> !below);
    proof_assert!(t@ < scale@ && k@ == exponent@ - t@);
    proof_assert!((rest@ == 0) == (units@ % pow10_spec(exponent@ - t@) == 0));
    proof_assert!(unscaled@ == round_div(units@, pow10_spec(exponent@ - t@), rounding));
    let u = if t >= 0 {
        proof_assert!(max_int(0, -t@) == 0);
        unscaled
    } else {
        match raw::widen(unscaled, t.unsigned_abs()) {
            Some(u) => u,
            None => {
                proof_assert!(unscaled@ * pow10_spec(max_int(0, -t@)) > u128::MAX@);
                proof_assert!(rescaled_magnitude(units@, exponent@, scale@, t@, rounding) == None);
                return None;
            }
        }
    };
    proof_assert!(u@ == unscaled@ * pow10_spec(max_int(0, -t@)));
    proof_assert!(unscaled@ * pow10_spec(max_int(0, -t@)) <= u128::MAX@);
    proof_assert!(
        rescaled_magnitude(units@, exponent@, scale@, t@, rounding)
            == Some(unscaled@ * pow10_spec(max_int(0, -t@)))
    );
    proof_assert!(rescaled_magnitude(units@, exponent@, scale@, t@, rounding) == Some(u@));
    proof_assert!(!(t@ < scale@ && exponent@ - t@ > 38 && rounds_up(rounding) && units@ != 0));
    proof_assert!(!rescale_overflows(units@, exponent@, scale@, t@, rounding));
    proof_assert!(t@ < 0 ==> {
        lemma_mul_div_pow10(unscaled@, -t@);
        max_int(0, -t@) == -t@ && (unscaled@ * pow10_spec(-t@)) % pow10_spec(-t@) == 0
    });
    proof_assert!(t@ < 0 ==> u@ % pow10_spec(-t@) == 0);
    proof_assert!(rescale_split(
        units@,
        exponent@,
        t@,
        k@,
        unscaled@,
        if below { -rest@ } else { rest@ },
    ));
    proof_assert!(
        v38(units@, exponent@)
            == v38(unscaled@ * pow10_spec(max_int(0, -t@)), max_int(0, t@))
                + v38(if below { -rest@ } else { rest@ }, exponent@)
    );
    proof_assert!(
        v38(if below { -rest@ } else { rest@ }, exponent@)
            == if below { -v38(rest@, exponent@) } else { v38(rest@, exponent@) }
    );
    proof_assert!(scale@ < 0 ==> rest_multiple(units@, unscaled@, rest@, below, k@, -scale@));
    proof_assert!(scale@ < 0 ==> rest@ % pow10_spec(-scale@) == 0);
    proof_assert!(
        v38(unscaled@ * pow10_spec(max_int(0, -t@)), max_int(0, t@)) == v38(u@, max_int(0, t@))
    );
    proof_assert!(
        v38(units@, exponent@)
            == v38(u@, max_int(0, t@))
                + (if below { -v38(rest@, exponent@) } else { v38(rest@, exponent@) })
    );
    Some((u, rest, below))
}

// ------------------------------------------------------------------ signs

impl<Sc: Scale> FixedPoint<Sc, Unsigned> {
    /// `self - other`, at the finer scale. `Negative` exactly when
    /// `other > self`; `Overflow` when `self` is the coarser operand and does
    /// not fit at the finer scale.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() - other.value38()
            && r.scale_log() == max_int(self.scale_log(), other.scale_log()),
        Err(SubRejection::Negative(_)) => other.value38() > self.value38(),
        Err(SubRejection::Overflow(_)) => other.value38() <= self.value38()
            && aligned(self.units_log(), self.exponent_log(), other.exponent_log()) > u128::MAX@,
    }))]
    pub(crate) fn sub_decimal<Sc2: Scale>(
        self,
        other: FixedPoint<Sc2, Unsigned>,
    ) -> Result<FixedPoint<<Sc as Join<Sc2>>::Out, Unsigned>, SubRejection>
    where
        Sc: Join<Sc2>,
    {
        proof_assert!({
            self.lemma_invariant();
            other.lemma_invariant();
            true
        });
        let scale = self.scale.join(other.scale);
        match mag_sub(self.units, self.exponent, other.units, other.exponent) {
            Ok((units, exponent)) => {
                proof_assert!(scale.scale_log() == max_int(self.scale_log(), other.scale_log()));
                proof_assert!(scale.scale_log() < 0 ==> self.scale_log() < 0 && other.scale_log() < 0
                    && self.exponent_log() == 0 && other.exponent_log() == 0);
                proof_assert!(pow10_spec(0) == 1);
                proof_assert!(scale.scale_log() < 0 ==>
                    units@ == self.units_log() - other.units_log()
                        && self.units_log() >= other.units_log());
                proof_assert!(scale.scale_log() < 0 ==> {
                    lemma_pow10_divides(self.units_log(), -scale.scale_log(), -self.scale_log());
                    lemma_pow10_divides(other.units_log(), -scale.scale_log(), -other.scale_log());
                    lemma_pow10_multiple_sum(self.units_log(), other.units_log(), -scale.scale_log());
                    units@ % pow10_spec(-scale.scale_log()) == 0
                });
                proof_assert!(exponent@ == max_int(0, scale.scale_log()));
                let r = FixedPoint::from_stored(units, exponent, false, scale);
                proof_assert!(
                    r.mag38()
                        == v38(self.units_log(), self.exponent_log())
                            - v38(other.units_log(), other.exponent_log())
                );
                proof_assert!(!self.negative_log() && !other.negative_log() && !r.negative_log());
                proof_assert!(r.value38() == self.value38() - other.value38());
                Ok(r)
            }
            Err(SubRejection::Negative(e)) => {
                proof_assert!(!self.negative_log() && !other.negative_log());
                proof_assert!(other.value38() > self.value38());
                Err(SubRejection::Negative(e))
            }
            Err(SubRejection::Overflow(e)) => {
                proof_assert!(!self.negative_log() && !other.negative_log());
                proof_assert!(other.value38() <= self.value38());
                Err(SubRejection::Overflow(e))
            }
        }
    }

    /// `self - other` as a signed value, at the finer scale. `Overflow`
    /// exactly when the coarser operand does not fit at the finer scale.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() - other.value38()
            && r.scale_log() == max_int(self.scale_log(), other.scale_log()),
        Err(_) => add_overflows(
            false,
            aligned(self.units_log(), self.exponent_log(), other.exponent_log()),
            other.units_log() != 0,
            aligned(other.units_log(), other.exponent_log(), self.exponent_log())),
    }))]
    pub fn signed_sub<Sc2: Scale>(
        self,
        other: FixedPoint<Sc2, Unsigned>,
    ) -> Result<FixedPoint<<Sc as Join<Sc2>>::Out, Signed>, Overflow>
    where
        Sc: Join<Sc2>,
    {
        FixedPoint::<Sc, Signed>::from(self)
            .sub_signed_decimal(FixedPoint::<Sc2, Signed>::from(other))
    }

    /// `self - other`, or zero when `other > self`, at the finer scale.
    /// `Overflow` exactly when `self` is the coarser operand, is the larger,
    /// and does not fit at the finer scale.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == if self.value38() >= other.value38() {
                self.value38() - other.value38()
            } else {
                0
            }
            && r.scale_log() == max_int(self.scale_log(), other.scale_log()),
        Err(_) => other.value38() <= self.value38()
            && aligned(self.units_log(), self.exponent_log(), other.exponent_log()) > u128::MAX@,
    }))]
    pub fn saturating_sub<Sc2: Scale>(
        self,
        other: FixedPoint<Sc2, Unsigned>,
    ) -> Result<FixedPoint<<Sc as Join<Sc2>>::Out, Unsigned>, Overflow>
    where
        Sc: Join<Sc2>,
    {
        match self.sub_decimal(other) {
            Ok(r) => {
                proof_assert!(r.value38() == self.value38() - other.value38());
                proof_assert!({
                    r.lemma_invariant();
                    r.value38() >= 0 && self.value38() >= other.value38()
                });
                Ok(r)
            }
            Err(SubRejection::Negative(_)) => {
                proof_assert!(other.value38() > self.value38());
                let scale = self.scale.join(other.scale);
                proof_assert!(scale.scale_log() == max_int(self.scale_log(), other.scale_log()));
                let zero = FixedPoint::zero_in(scale);
                proof_assert!(zero.value38() == 0 && zero.scale_log() == scale.scale_log());
                Ok(zero)
            }
            Err(SubRejection::Overflow(e)) => Err(e),
        }
    }
}

impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// The magnitude as a whole number, exactly: `Inexact` exactly when it
    /// has a fractional part (round first, with `round::<AtScale<0>>`),
    /// `Overflow` exactly when it does not fit in 128 bits (the conditions of
    /// `rescale_in` to scale 0).
    #[cfg_attr(creusot, ensures(match result {
        Ok(n) => n@ * pow10_spec(38) == self.mag38(),
        Err(RescaleRejection::Overflow(_)) => rescaled_magnitude(self.units_log(),
            self.exponent_log(), self.scale_log(), 0, Rounding::TowardZero) == None,
        Err(RescaleRejection::Inexact(_)) => rescaled_magnitude(self.units_log(),
            self.exponent_log(), self.scale_log(), 0, Rounding::TowardZero) != None
            && 0 < self.scale_log()
            && self.units_log() % pow10_spec(self.exponent_log()) != 0,
    }))]
    pub(crate) fn whole_magnitude(self) -> Result<u128, RescaleRejection> {
        let zero = AnyScale::from_raw(0);
        proof_assert!(zero.scale_log() == 0);
        match self.rescale_in(zero) {
            Ok(r) => {
                proof_assert!({
                    r.lemma_invariant();
                    r.exponent_log() == 0
                });
                proof_assert!(r.mag38() == r.units_log() * pow10_spec(38));
                proof_assert!(r.value38() == self.value38());
                proof_assert!(r.mag38() == self.mag38());
                Ok(r.units)
            }
            Err(e) => Err(e),
        }
    }
}

// `TryFrom<FixedPoint>` for every integer type is in `int.rs`, through
// `whole_magnitude`.

impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// The value rounded to the static scale `T`, named by the type the
    /// result is bound to. The rounding mode is always explicit; what was
    /// dropped is not returned (see [`FixedPoint::round_with_remainder`]).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.scale_value_log() == T::marker_log()
            && rescaled_magnitude(self.units_log(), self.exponent_log(), self.scale_log(),
                T::marker_log().scale_log(), signed_rounding(rounding, self.negative_log()))
                == Some(r.units_log())
            && r.negative_log() == (self.negative_log() && r.units_log() != 0),
        Err(_) => rescale_overflows(self.units_log(), self.exponent_log(), self.scale_log(),
            T::marker_log().scale_log(), signed_rounding(rounding, self.negative_log())),
    }))]
    pub fn round<T: StaticScale>(self, rounding: Rounding) -> Result<FixedPoint<T, S>, Overflow> {
        match self.rescale_parts(T::marker(), rounding) {
            Ok((r, _)) => Ok(r),
            Err(e) => Err(e),
        }
    }

    /// The value rounded to the static scale `T`, with the remainder at this
    /// value's scale: `self == rounded + remainder`, exactly.
    #[cfg_attr(creusot, ensures(match result {
        Ok((r, rest)) => r.scale_value_log() == T::marker_log()
            && r.value38() + rest.value38() == self.value38()
            && rest.scale_log() == self.scale_log(),
        Err(_) => rescale_overflows(self.units_log(), self.exponent_log(), self.scale_log(),
            T::marker_log().scale_log(), signed_rounding(rounding, self.negative_log())),
    }))]
    pub fn round_with_remainder<T: StaticScale>(
        self,
        rounding: Rounding,
    ) -> Result<Rounded<T, Sc, S>, Overflow> {
        self.rescale_parts(T::marker(), rounding)
    }

    /// The value rounded to a scale known only at run time; what was dropped
    /// is not returned.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.scale_value_log() == scale
            && rescaled_magnitude(self.units_log(), self.exponent_log(), self.scale_log(),
                scale.scale_log(), signed_rounding(rounding, self.negative_log()))
                == Some(r.units_log()),
        Err(_) => rescale_overflows(self.units_log(), self.exponent_log(), self.scale_log(),
            scale.scale_log(), signed_rounding(rounding, self.negative_log())),
    }))]
    pub fn round_to(
        self,
        scale: AnyScale,
        rounding: Rounding,
    ) -> Result<FixedPoint<AnyScale, S>, Overflow> {
        match self.rescale_parts(scale, rounding) {
            Ok((r, _)) => Ok(r),
            Err(e) => Err(e),
        }
    }

    /// The same value at the static scale `T`, exactly, the target named by
    /// the type the result is bound to: `let fine: DecimalAt<6> = cents.rescale()?`.
    /// `Inexact` exactly when a non-zero digit would be dropped, `Overflow`
    /// exactly when the value does not fit. The lossy counterpart is `round`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.scale_value_log() == T::marker_log() && r.value38() == self.value38(),
        Err(RescaleRejection::Overflow(_)) => rescaled_magnitude(self.units_log(),
            self.exponent_log(), self.scale_log(), T::marker_log().scale_log(),
            Rounding::TowardZero) == None,
        Err(RescaleRejection::Inexact(_)) => rescaled_magnitude(self.units_log(),
            self.exponent_log(), self.scale_log(), T::marker_log().scale_log(),
            Rounding::TowardZero) != None
            && T::marker_log().scale_log() < self.scale_log()
            && self.units_log() % pow10_spec(self.exponent_log() - T::marker_log().scale_log()) != 0,
    }))]
    pub fn rescale<T: StaticScale>(self) -> Result<FixedPoint<T, S>, RescaleRejection> {
        self.rescale_in(T::marker())
    }

    /// The same value at a scale known only at run time, exactly; as
    /// [`FixedPoint::rescale`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.scale_value_log() == scale && r.value38() == self.value38(),
        Err(RescaleRejection::Overflow(_)) => rescaled_magnitude(self.units_log(),
            self.exponent_log(), self.scale_log(), scale.scale_log(),
            Rounding::TowardZero) == None,
        Err(RescaleRejection::Inexact(_)) => rescaled_magnitude(self.units_log(),
            self.exponent_log(), self.scale_log(), scale.scale_log(),
            Rounding::TowardZero) != None
            && scale.scale_log() < self.scale_log()
            && self.units_log() % pow10_spec(self.exponent_log() - scale.scale_log()) != 0,
    }))]
    pub fn rescale_to(self, scale: AnyScale) -> Result<FixedPoint<AnyScale, S>, RescaleRejection> {
        self.rescale_in(scale)
    }

    /// The exact value as a fraction in lowest terms. Cannot fail.
    #[cfg_attr(creusot, ensures(
        result.snum_log() * pow10_spec(38) == self.value38() * result.den_log()
            && result.negative_log() == self.negative_log()
    ))]
    pub fn to_rational(self) -> crate::Rational<S> {
        crate::Rational::from(self)
    }
}

impl<Sc: Scale> FixedPoint<Sc, Signed> {
    /// `-self`. Cannot overflow. The proved core of the unary `-` operator
    /// (the `Neg` impl below), which is the public form.
    #[allow(clippy::should_implement_trait)]
    #[cfg_attr(creusot, ensures(result.value38() == -self.value38() && result.scale_log() == self.scale_log()
        && result.scale_value_log() == self.scale_value_log()
        && result.units_log() == self.units_log()
        && result.exponent_log() == self.exponent_log()
        && result.negative_log() == (!self.negative_log() && self.units_log() != 0)))]
    pub(crate) fn neg(self) -> Self {
        Self::from_stored(self.units, self.exponent, !self.negative, self.scale)
    }

    /// The signed count of `10^-scale`: minor units with their sign for
    /// money at its minor scale. `Overflow` exactly when the count is above
    /// `i128::MAX`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(n) => n@ == self.signed_unscaled_log(),
        Err(_) => self.unscaled_log() > i128::MAX@,
    }))]
    // The count is checked to fit an `i128` before the cast.
    #[allow(clippy::cast_possible_wrap)]
    pub fn signed_unscaled(self) -> Result<i128, Overflow> {
        let unscaled = self.unscaled();
        if unscaled > i128::MAX.unsigned_abs() {
            return Err(Overflow);
        }
        let magnitude = unscaled as i128;
        proof_assert!(magnitude@ == unscaled@ && 0 <= magnitude@);
        if self.negative {
            // `0 - magnitude` is at least `-i128::MAX`, so it fits.
            match 0i128.checked_sub(magnitude) {
                Some(n) => Ok(n),
                None => {
                    proof_assert!(false);
                    Err(Overflow)
                }
            }
        } else {
            Ok(magnitude)
        }
    }

    /// The absolute value.
    #[cfg_attr(creusot, ensures(result.value38() == self.mag38() && result.scale_log() == self.scale_log()))]
    pub fn abs(self) -> Self {
        Self::from_stored(self.units, self.exponent, false, self.scale)
    }

    /// `self - other`, at the finer scale. `Overflow` exactly when the sum
    /// with `-other` overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() - other.value38()
            && r.scale_log() == max_int(self.scale_log(), other.scale_log())
            && !add_overflows(
                self.negative_log(),
                aligned(self.units_log(), self.exponent_log(), other.exponent_log()),
                !other.negative_log() && other.units_log() != 0,
                aligned(other.units_log(), other.exponent_log(), self.exponent_log())),
        Err(_) => add_overflows(
            self.negative_log(),
            aligned(self.units_log(), self.exponent_log(), other.exponent_log()),
            !other.negative_log() && other.units_log() != 0,
            aligned(other.units_log(), other.exponent_log(), self.exponent_log())),
    }))]
    pub(crate) fn sub_signed_decimal<Sc2: Scale>(
        self,
        other: FixedPoint<Sc2, Signed>,
    ) -> Result<FixedPoint<<Sc as Join<Sc2>>::Out, Signed>, Overflow>
    where
        Sc: Join<Sc2>,
    {
        self.add_decimal(other.neg())
    }

    /// The sign and the unsigned magnitude.
    #[cfg_attr(creusot, ensures(
        result.1.value38() == self.mag38()
            && result.1.scale_log() == self.scale_log()
            && (result.0 == Polarity::Negative) == self.negative_log()
    ))]
    pub fn sign_and_magnitude(self) -> (Polarity, FixedPoint<Sc, Unsigned>) {
        let magnitude = FixedPoint::from_stored(self.units, self.exponent, false, self.scale);
        if self.negative {
            (Polarity::Negative, magnitude)
        } else {
            (Polarity::NonNegative, magnitude)
        }
    }

    /// The same value, unsigned. `Negative` exactly when it is below zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() && r.scale_log() == self.scale_log(),
        Err(_) => self.value38() < 0,
    }))]
    pub fn try_unsigned(self) -> Result<FixedPoint<Sc, Unsigned>, Negative> {
        proof_assert!({
            self.lemma_invariant();
            true
        });
        if self.negative {
            Err(Negative)
        } else {
            Ok(FixedPoint::from_stored(
                self.units,
                self.exponent,
                false,
                self.scale,
            ))
        }
    }
}

impl<Sc: Scale> From<FixedPoint<Sc, Unsigned>> for FixedPoint<Sc, Signed> {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()
        && result.scale_log() == value.scale_log()
        && result.units_log() == value.units_log()
        && result.exponent_log() == value.exponent_log()
        && result.negative_log() == false))]
    fn from(value: FixedPoint<Sc, Unsigned>) -> Self {
        Self::from_stored(value.units, value.exponent, false, value.scale)
    }
}

// `From<integer>` and `TryFrom<integer>` for the decimals are in `int.rs`.

impl<const N: i8, S: Sign> From<FixedPoint<AtScale<N>, S>> for FixedPoint<AnyScale, S> {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38() && result.scale_log() == value.scale_log()))]
    fn from(value: FixedPoint<AtScale<N>, S>) -> Self {
        value.to_decimal()
    }
}

// ------------------------------------------------------------------ static

impl<const N: i8, S: Sign> FixedPoint<AtScale<N>, S> {
    /// Zero.
    #[cfg_attr(creusot, ensures(result.value38() == 0))]
    pub fn zero() -> Self {
        let () = AtScale::<N>::VALID;
        Self::zero_in(AtScale)
    }

    /// `unscaled` units of `10^-N`, not negative. `Overflow` exactly when `N` is
    /// negative and the whole units do not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unscaled_log() == unscaled@ && !r.negative_log(),
        Err(_) => AtScale::<N>.scale_log() < 0
            && unscaled@ * pow10_spec(-AtScale::<N>.scale_log()) > u128::MAX@,
    }))]
    pub fn try_from_unscaled(unscaled: u128) -> Result<Self, Overflow> {
        let () = AtScale::<N>::VALID;
        Self::try_from_unscaled_in(unscaled, AtScale)
    }
}

impl<const N: i8> FixedPoint<AtScale<N>, Unsigned> {
    /// `unscaled` units of `10^-N`. `N` must not be negative (a build error
    /// otherwise; use [`FixedPoint::try_from_unscaled`]), so this cannot fail.
    ///
    /// The proof cannot see the build check, so the contract is stated for a
    /// non-negative scale; for a negative one the function does not build.
    #[cfg_attr(creusot, ensures(
        AtScale::<N>.scale_log() >= 0 ==> result.unscaled_log() == unscaled@
    ))]
    #[cfg_attr(creusot, ensures(!result.negative_log()))]
    pub const fn from_unscaled(unscaled: u128) -> Self {
        let () = AtScale::<N>::VALID;
        let () = NonNegativeScale::<N>::VALID;
        // Not taken in a built program: the check above rejects `N < 0`.
        let units = if AtScale::<N>::clamped() < 0 {
            0
        } else {
            unscaled
        };
        Self {
            units,
            exponent: stored_exponent(AtScale::<N>::clamped()),
            negative: false,
            scale: AtScale,
            sign: PhantomData,
        }
    }
}

impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// The value of a decimal literal at the scale of the type, or for a
    /// scale on the instance at the places written, for [`qty!`](crate::qty).
    /// `None` when `text` is not a decimal, has more places than the scale,
    /// does not fit, or is negative for an unsigned number.
    #[doc(hidden)]
    #[cfg_attr(creusot, trusted)]
    #[allow(clippy::indexing_slicing)]
    pub const fn parse_literal_at(text: &str) -> Option<Self> {
        let markers = match Sc::LITERAL_MARKERS {
            Some(markers) => markers,
            None => return None,
        };
        match crate::literal::parse_literal(text) {
            Some((negative, units, exponent)) => {
                #[allow(clippy::cast_possible_wrap)]
                let target = match Sc::STATIC {
                    Some(target) => target,
                    None => exponent as i8,
                };
                match crate::literal::literal_units_at(units, exponent, target) {
                    Some(units) if !(negative && units != 0 && !S::SIGNED) => {
                        let exponent = stored_exponent(target);
                        Some(Self {
                            units,
                            exponent,
                            negative: negative && units != 0,
                            scale: markers[exponent as usize],
                            sign: PhantomData,
                        })
                    }
                    _ => None,
                }
            }
            None => None,
        }
    }
}

impl<const N: i8> FixedPoint<AtScale<N>, Signed> {
    /// `-unscaled` units of `10^-N` when `negative`, else `unscaled`. `N` must not
    /// be negative (a build error otherwise).
    #[cfg_attr(creusot, ensures(AtScale::<N>.scale_log() >= 0 ==> result.unscaled_log() == unscaled@
        && result.negative_log() == (negative && unscaled@ != 0)))]
    pub const fn from_parts(negative: bool, unscaled: u128) -> Self {
        let () = AtScale::<N>::VALID;
        let () = NonNegativeScale::<N>::VALID;
        // Not taken in a built program, as in `from_unscaled`.
        let units = if AtScale::<N>::clamped() < 0 {
            0
        } else {
            unscaled
        };
        Self {
            units,
            exponent: stored_exponent(AtScale::<N>::clamped()),
            negative: negative && units != 0,
            scale: AtScale,
            sign: PhantomData,
        }
    }
}

/// Compile-time check for the infallible constructors at a static scale.
struct NonNegativeScale<const N: i8>;

impl<const N: i8> NonNegativeScale<N> {
    #[cfg_attr(creusot, trusted)]
    const VALID: () = assert!(
        N >= 0,
        "from_unscaled needs a non-negative scale; use try_from_unscaled"
    );
}

// ------------------------------------------------------------------ runtime

impl<S: Sign> FixedPoint<AnyScale, S> {
    /// `unscaled` units of `10^-scale`, not negative, for either sign.
    /// `ScaleOutOfRange` exactly when the scale is outside `-38..=38`,
    /// `Overflow` exactly when it is negative and the whole units do not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.scale_log() == scale@ && r.unscaled_log() == unscaled@ && !r.negative_log(),
        Err(ScaleRejection::ScaleOutOfRange(_)) => scale@ < -38 || scale@ > 38,
        Err(ScaleRejection::Overflow(_)) => -38 <= scale@ && scale@ < 0
            && unscaled@ * pow10_spec(-scale@) > u128::MAX@,
    }))]
    pub fn try_new(unscaled: u128, scale: i8) -> Result<Self, ScaleRejection> {
        let scale = match AnyScale::try_new(scale) {
            Ok(scale) => scale,
            Err(e) => return Err(ScaleRejection::ScaleOutOfRange(e)),
        };
        match Self::try_from_unscaled_in(unscaled, scale) {
            Ok(r) => Ok(r),
            Err(e) => Err(ScaleRejection::Overflow(e)),
        }
    }
}

impl<Sc: crate::OpenScale, S: Sign> FixedPoint<Sc, S> {
    /// The scale marker: [`AtScale`] or the [`AnyScale`] of this value. Not
    /// handed out for a [`UnitScale`](crate::UnitScale) number, whose scale
    /// only its unit may dictate.
    #[cfg_attr(creusot, ensures(result == self.scale_value_log()))]
    pub fn scale_marker(self) -> Sc {
        self.scale
    }
}

impl<S: Sign> FixedPoint<AnyScale, S> {
    /// Zero, at scale 0. Opaque to proofs (Creusot cannot expose a constant
    /// built from private fields); proofs use [`FixedPoint::zero`].
    #[cfg_attr(creusot, trusted)]
    pub const ZERO: Self = Self {
        units: 0,
        exponent: 0,
        negative: false,
        scale: AnyScale::from_exponent(0),
        sign: PhantomData,
    };

    /// One, at scale 0. Opaque to proofs, as [`FixedPoint::ZERO`].
    #[cfg_attr(creusot, trusted)]
    pub const ONE: Self = Self {
        units: 1,
        exponent: 0,
        negative: false,
        scale: AnyScale::from_exponent(0),
        sign: PhantomData,
    };

    /// One hundred, at scale 0. Opaque to proofs, as [`FixedPoint::ZERO`].
    #[cfg_attr(creusot, trusted)]
    pub const ONE_HUNDRED: Self = Self {
        units: 100,
        exponent: 0,
        negative: false,
        scale: AnyScale::from_exponent(0),
        sign: PhantomData,
    };

    /// Zero, at scale 0.
    #[cfg_attr(creusot, ensures(result.value38() == 0
        && result.exponent_log() == 0 && result.scale_log() == 0))]
    pub fn zero() -> Self {
        Self::zero_in(AnyScale::from_raw(0))
    }

    /// The value of a decimal literal, for [`dec!`](crate::dec) and
    /// [`sdec!`](crate::sdec). `None` when `text` is not a decimal of at most
    /// 38 places that fits, or is negative for an unsigned number.
    #[doc(hidden)]
    #[cfg_attr(creusot, trusted)]
    pub const fn parse_literal(text: &str) -> Option<Self> {
        match crate::literal::parse_literal(text) {
            Some((negative, units, exponent)) => {
                if exponent > raw::MAX_DIGITS || (negative && units != 0 && !S::SIGNED) {
                    None
                } else {
                    Some(Self {
                        units,
                        exponent,
                        negative: negative && units != 0,
                        scale: AnyScale::from_exponent(exponent),
                        sign: PhantomData,
                    })
                }
            }
            None => None,
        }
    }

    /// The value of a decimal literal at the scale `scale`, for the
    /// `scale =` form of [`dec!`](crate::dec) and [`sdec!`](crate::sdec).
    /// `None` when `text` is not a decimal, has more places than `scale`,
    /// does not fit, or is negative for an unsigned number.
    #[doc(hidden)]
    #[cfg_attr(creusot, trusted)]
    pub const fn parse_literal_scaled(text: &str, scale: i8) -> Option<Self> {
        match crate::literal::parse_literal(text) {
            Some((negative, units, exponent)) => {
                match crate::literal::literal_units_at(units, exponent, scale) {
                    Some(units) if !(negative && units != 0 && !S::SIGNED) => {
                        let exponent = stored_exponent(scale);
                        Some(Self {
                            units,
                            exponent,
                            negative: negative && units != 0,
                            scale: AnyScale::from_exponent(exponent),
                            sign: PhantomData,
                        })
                    }
                    _ => None,
                }
            }
            None => None,
        }
    }

    /// The parsed literal, or zero. The macros assert at build time that
    /// there is one.
    #[doc(hidden)]
    #[cfg_attr(creusot, trusted)]
    pub const fn literal_or_zero(parsed: Option<Self>) -> Self {
        match parsed {
            Some(value) => value,
            None => Self {
                units: 0,
                exponent: 0,
                negative: false,
                scale: AnyScale::from_exponent(0),
                sign: PhantomData,
            },
        }
    }
}

impl FixedPoint<AnyScale, Signed> {
    /// `-unscaled` units of `10^-scale` when `negative`, else `unscaled`; the
    /// rejections of [`SignedDecimal::try_new`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.scale_log() == scale@ && r.unscaled_log() == unscaled@
            && r.negative_log() == (negative && unscaled@ != 0),
        Err(ScaleRejection::ScaleOutOfRange(_)) => scale@ < -38 || scale@ > 38,
        Err(ScaleRejection::Overflow(_)) => -38 <= scale@ && scale@ < 0
            && unscaled@ * pow10_spec(-scale@) > u128::MAX@,
    }))]
    pub fn try_from_parts(
        negative: bool,
        unscaled: u128,
        scale: i8,
    ) -> Result<Self, ScaleRejection> {
        let value = match Self::try_new(unscaled, scale) {
            Ok(value) => value,
            Err(e) => return Err(e),
        };
        proof_assert!({
            value.lemma_invariant();
            value.lemma_unscaled_value();
            lemma_pow10_pos(38 - value.scale_log());
            (value.units_log() == 0) == (unscaled@ == 0)
        });
        Ok(if negative { value.neg() } else { value })
    }
}

impl<Sc: Scale, S: Sign> PartialEq for FixedPoint<Sc, S> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.cmp_value(*other) == Ordering::Equal
    }
}

impl<Sc: Scale, S: Sign> Eq for FixedPoint<Sc, S> {}

impl<Sc: Scale, S: Sign> PartialOrd for FixedPoint<Sc, S> {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().partial_cmp_log((*other).deep_model())))]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<Sc: Scale, S: Sign> Ord for FixedPoint<Sc, S> {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().cmp_log((*other).deep_model())))]
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_value(*other)
    }
}

/// Whether `(negative, count, scale)` is the normal form of the value
/// `value38`: the sign, and a count at a scale in `0..=38` with no trailing
/// zero (or at scale 0) whose value is the magnitude. A value has exactly one
/// (`lemma_hash_parts_unique`).
#[cfg(creusot)]
#[logic(open)]
pub fn normal_parts(value38: Int, negative: bool, count: Int, scale: Int) -> bool {
    pearlite! {
        negative == (value38 < 0)
            && v38(count, scale) == (if value38 < 0 { -value38 } else { value38 })
            && 0 <= count && 0 <= scale && scale <= 38
            && (scale == 0 || count % 10 != 0)
    }
}

/// A value has one normal form, so equal values hash alike.
#[cfg(creusot)]
#[logic]
#[requires(normal_parts(value38, n1, c1, s1) && normal_parts(value38, n2, c2, s2))]
#[ensures(n1 == n2 && c1 == c2 && s1 == s2)]
pub fn lemma_hash_parts_unique(
    value38: Int,
    n1: bool,
    c1: Int,
    s1: Int,
    n2: bool,
    c2: Int,
    s2: Int,
) {
    lemma_normal_unique(c1, s1, c2, s2)
}

impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// What `Hash` hashes: the sign, count and scale of the normal form
    /// ([`FixedPoint::normalize`]). They depend on the value only
    /// (`normal_parts`, `lemma_hash_parts_unique`), so `1.0` and `1` hash
    /// alike.
    #[cfg_attr(creusot, ensures(normal_parts(self.value38(), result.0, result.1@, result.2@)))]
    pub(crate) fn hash_parts(self) -> (bool, u128, i8) {
        let normal = self.normalize();
        proof_assert!({
            normal.lemma_invariant();
            normal.scale_log() >= 0
                && normal.unscaled_log() == normal.units_log()
                && normal.exponent_log() == normal.scale_log()
        });
        (normal.is_negative(), normal.unscaled(), normal.scale())
    }
}

// ------------------------------------------- negation, conversion, default
//
// One-line calls of the proved functions, with their contracts.

/// `-x`: the public negation.
impl<Sc: Scale> core::ops::Neg for FixedPoint<Sc, Signed> {
    type Output = Self;

    #[cfg_attr(creusot, ensures(result.value38() == -self.value38()
        && result.scale_value_log() == self.scale_value_log()))]
    fn neg(self) -> Self {
        FixedPoint::neg(self)
    }
}

/// The same value, unsigned ([`FixedPoint::try_unsigned`]).
impl<Sc: Scale> TryFrom<FixedPoint<Sc, Signed>> for FixedPoint<Sc, Unsigned> {
    type Error = Negative;

    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == value.value38() && r.scale_log() == value.scale_log(),
        Err(_) => value.value38() < 0,
    }))]
    fn try_from(value: FixedPoint<Sc, Signed>) -> Result<Self, Self::Error> {
        value.try_unsigned()
    }
}

impl<const N: i8, S: Sign> Default for FixedPoint<AtScale<N>, S> {
    #[cfg_attr(creusot, ensures(result.value38() == 0))]
    fn default() -> Self {
        Self::zero()
    }
}

/// Zero at scale 0.
impl<S: Sign> Default for FixedPoint<AnyScale, S> {
    #[cfg_attr(creusot, ensures(result.value38() == 0 && result.scale_log() == 0))]
    fn default() -> Self {
        Self::zero()
    }
}
