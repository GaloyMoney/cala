//! `Quantity<U, N>`: a number with a unit.
//!
//! The quantity layer adds no arithmetic of its own. Each operation checks or
//! computes the unit and delegates to the number, so its contract is the
//! number's contract plus a statement about the unit:
//!
//! - add, subtract and compare need the same unit; a runtime mismatch is
//!   [`UnitMismatch`];
//! - multiplying by a pure number keeps the unit;
//! - dividing by a quantity of a numeric unit ([`NumericUnit`](crate::NumericUnit))
//!   keeps the dividend's unit (`50 % / 50 %` is `100 %`); dividing two
//!   quantities of one other unit gives a pure [`Rational`] (`checked_div`);
//!   of any two units, a [`Per`](crate::Per) quantity (`rate_per`);
//! - a quantity turns into a pure number only by name (`number`, or
//!   `try_into_ratio` for a numeric unit), and a plain number takes a
//!   numeric quantity's value as an operand.

use core::cmp::Ordering;

use crate::{
    AnyScale, FixedPoint, Join, Negative, Overflow, Polarity, QuantityRejection,
    QuantitySubRejection, Rational, Remainder, RescaleRejection, Rounding, RoundingSpec, Scale,
    Sign, Signed, SubRejection, Unit, UnitMismatch, Unsigned,
};

#[cfg(creusot)]
use crate::{add_overflows, rounded_to, spec::*};
#[cfg(creusot)]
use creusot_std::{
    logic::{Int, ord::OrdLogic},
    macros::*,
    std::ops::FnExt,
};

/// A number `N` of the unit `U`. With no number named, a fixed-point number
/// at the unit's natural scale: `Quantity<Usd>` counts cents,
/// `Quantity<AnyCurrency>` minor units of the carried currency, and
/// `Quantity<Percent>` is floating.
#[derive(Debug)]
pub struct Quantity<U: Unit, N = FixedPoint<<U as Unit>::NaturalScale>> {
    number: N,
    unit: U,
}

impl<U: Unit, N: Copy> Clone for Quantity<U, N> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<U: Unit, N: Copy> Copy for Quantity<U, N> {}

#[cfg(creusot)]
impl<U: Unit, N> Quantity<U, N> {
    /// The number.
    #[logic]
    pub fn number_log(self) -> N {
        self.number
    }

    /// The unit.
    #[logic]
    pub fn unit_log(self) -> U {
        self.unit
    }
}

/// What `round_with_remainder` returns on a rational quantity: the quantity
/// rounded to the scale `T`, and what rounding dropped, as a fraction of one
/// unit of that scale.
pub type RoundedRationalQuantity<U, T, S> = (Quantity<U, FixedPoint<T, S>>, Remainder<T>);

/// What `round_with_remainder` returns on a decimal quantity: the quantity
/// rounded to the scale `T`, and the signed remainder at the scale `Sc` it
/// had (as [`Rounded`](crate::Rounded) for a decimal).
pub type RoundedQuantity<U, T, Sc, S> = (
    Quantity<U, FixedPoint<T, S>>,
    Quantity<U, FixedPoint<Sc, Signed>>,
);

// Not part of the public API: the module is private, so the trait cannot be
// named or implemented outside the crate. It exists so that `Quantity::new`
// is one function (two inherent `new`s, one per number type, would make
// `Quantity::new(number, unit)` ambiguous).
mod free {
    use crate::{FixedPoint, OpenScale, Rational, Sign};

    /// A number any unit can be paired with: a `Rational`, or a decimal at
    /// an `OpenScale`.
    pub trait FreeNumber: Copy {}

    impl<S: Sign> FreeNumber for Rational<S> {}
    impl<Sc: OpenScale, S: Sign> FreeNumber for FixedPoint<Sc, S> {}
}

impl<U: Unit, N: free::FreeNumber> Quantity<U, N> {
    /// `number` of `unit`, for a [`Rational`] or a [`FixedPoint`] at an
    /// [`OpenScale`](crate::OpenScale) (as `number.of(unit)`). A number at
    /// [`UnitScale`](crate::UnitScale) or
    /// [`SubUnitScale`](crate::SubUnitScale) cannot be paired with an
    /// arbitrary unit: its scale was dictated by a unit, and only the
    /// operations that read it from that unit pair it.
    ///
    /// ```compile_fail
    /// use cala_units::{AnyCurrency, CurrencyCode, Money, Quantity};
    /// let jpy = Money::<AnyCurrency>::of_minor(CurrencyCode::Jpy, 5);
    /// // A number at the yen's scale cannot be attached to the dollar.
    /// let _ = Quantity::new(jpy.number(), CurrencyCode::Usd);
    /// ```
    #[cfg_attr(creusot, ensures(result.number_log() == number && result.unit_log() == unit))]
    pub fn new(number: N, unit: U) -> Self {
        Self { number, unit }
    }
}

impl<U: Unit, N: Copy> Quantity<U, N> {
    /// `number` of `unit`, for any number: the scale of a [`UnitScale`]
    /// number is the caller's to have read from `unit`.
    ///
    /// [`UnitScale`]: crate::UnitScale
    #[cfg_attr(creusot, ensures(result.number_log() == number && result.unit_log() == unit))]
    pub(crate) fn pair(number: N, unit: U) -> Self {
        Self { number, unit }
    }

    /// The number, without its unit. Explicit by name: a quantity never turns
    /// into a pure number by conversion.
    ///
    /// For a numeric unit this is the count of the unit, not the value:
    /// `25 %` gives `25`. The value, `0.25`, is `value_at` (a decimal) or
    /// `try_into_ratio` (a ratio).
    #[cfg_attr(creusot, ensures(result == self.number_log()))]
    pub fn number(self) -> N {
        self.number
    }

    /// The unit.
    #[cfg_attr(creusot, ensures(result == self.unit_log()))]
    pub fn unit(self) -> U {
        self.unit
    }

    /// Whether `self` and `other` have the same unit.
    #[cfg_attr(creusot, ensures(result == self.unit_log().same_log(other.unit_log())))]
    pub fn same_unit(self, other: Self) -> bool {
        self.unit.same_unit(other.unit)
    }
}

// ------------------------------------------------------------------ fixed

impl<U: Unit, Sc: Scale, S: Sign> Quantity<U, FixedPoint<Sc, S>> {
    /// A quantity from a literal, for [`qty!`](crate::qty).
    #[doc(hidden)]
    #[cfg_attr(creusot, ensures(result.number_log() == number && result.unit_log() == unit))]
    pub const fn from_literal(number: FixedPoint<Sc, S>, unit: U) -> Self {
        Self { number, unit }
    }

    /// Zero of `unit` at `scale`.
    #[cfg_attr(creusot, ensures(result.number_log().value38() == 0
        && result.number_log().scale_value_log() == scale && result.unit_log() == unit))]
    pub fn zero_in(unit: U, scale: Sc) -> Self {
        Self::pair(FixedPoint::zero_in(scale), unit)
    }

    /// Whether the value is zero.
    #[cfg_attr(creusot, ensures(result == (self.number_log().value38() == 0)))]
    pub fn is_zero(self) -> bool {
        self.number.is_zero()
    }

    /// Whether the value is below zero.
    #[cfg_attr(creusot, ensures(result == (self.number_log().value38() < 0)))]
    pub fn is_negative(self) -> bool {
        self.number.is_negative()
    }

    /// The scale.
    #[cfg_attr(creusot, ensures(result@ == self.number_log().scale_log()))]
    pub fn scale(self) -> i8 {
        self.number.scale()
    }

    /// `self + other`, for a quantity of the same unit in any number form
    /// ([`Addend`](crate::Addend)): a decimal gives a decimal at the finer
    /// scale, a rational gives a rational. `UnitMismatch` exactly when the
    /// units differ; otherwise the outcome of [`FixedPoint::checked_add`]
    /// (`Addend::sum_log`).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log())
            && r.unit_log() == self.unit_log()
            && other.number_log().sum_log(self.number_log(), Ok(r.number_log())),
        Err(QuantityRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(QuantityRejection::Overflow(e)) => self.unit_log().same_log(other.unit_log())
            && other.number_log().sum_log(self.number_log(), Err(e)),
    }))]
    #[allow(clippy::type_complexity)]
    pub fn checked_add<M: crate::Addend<Sc, S>>(
        self,
        other: Quantity<U, M>,
    ) -> Result<Quantity<U, M::Sum>, QuantityRejection> {
        if !self.unit.same_unit(other.unit) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number.checked_add(other.number) {
            Ok(number) => Ok(Quantity::pair(number, self.unit)),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }

    /// Compares two values of the same unit, by value. `UnitMismatch` exactly
    /// when the units differ.
    #[cfg_attr(creusot, ensures(match result {
        Ok(o) => self.unit_log().same_log(other.unit_log())
            && o == self.number_log().value38().cmp_log(other.number_log().value38()),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_cmp(&self, other: &Self) -> Result<Ordering, UnitMismatch> {
        if !self.unit.same_unit(other.unit) {
            return Err(UnitMismatch);
        }
        Ok(self.number.cmp_value(other.number))
    }

    /// `self < other` for two values of the same unit; `UnitMismatch`
    /// exactly when the units differ, as [`try_cmp`](Self::try_cmp).
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => exists<o: Ordering> Self::try_cmp.postcondition((&self, &other), Ok(o))
            && b == (o == Ordering::Less),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_lt(self, other: Self) -> Result<bool, UnitMismatch> {
        match self.try_cmp(&other) {
            Ok(o) => Ok(o == Ordering::Less),
            Err(e) => Err(e),
        }
    }

    /// `self <= other`, as [`try_lt`](Self::try_lt).
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => exists<o: Ordering> Self::try_cmp.postcondition((&self, &other), Ok(o))
            && b == (o != Ordering::Greater),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_le(self, other: Self) -> Result<bool, UnitMismatch> {
        match self.try_cmp(&other) {
            Ok(o) => Ok(o != Ordering::Greater),
            Err(e) => Err(e),
        }
    }

    /// `self > other`, as [`try_lt`](Self::try_lt).
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => exists<o: Ordering> Self::try_cmp.postcondition((&self, &other), Ok(o))
            && b == (o == Ordering::Greater),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_gt(self, other: Self) -> Result<bool, UnitMismatch> {
        match self.try_cmp(&other) {
            Ok(o) => Ok(o == Ordering::Greater),
            Err(e) => Err(e),
        }
    }

    /// `self >= other`, as [`try_lt`](Self::try_lt).
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => exists<o: Ordering> Self::try_cmp.postcondition((&self, &other), Ok(o))
            && b == (o != Ordering::Less),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_ge(self, other: Self) -> Result<bool, UnitMismatch> {
        match self.try_cmp(&other) {
            Ok(o) => Ok(o != Ordering::Less),
            Err(e) => Err(e),
        }
    }

    /// The smaller of two values of the same unit; `self` when equal.
    /// `UnitMismatch` exactly when the units differ.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log())
            && r == if self.number_log().value38() <= other.number_log().value38() { self } else { other },
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_min(self, other: Self) -> Result<Self, UnitMismatch> {
        if !self.unit.same_unit(other.unit) {
            return Err(UnitMismatch);
        }
        if self.number.cmp_value(other.number) == Ordering::Greater {
            Ok(other)
        } else {
            Ok(self)
        }
    }

    /// The greater of two values of the same unit; `self` when equal.
    /// `UnitMismatch` exactly when the units differ.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log())
            && r == if self.number_log().value38() >= other.number_log().value38() { self } else { other },
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_max(self, other: Self) -> Result<Self, UnitMismatch> {
        if !self.unit.same_unit(other.unit) {
            return Err(UnitMismatch);
        }
        if self.number.cmp_value(other.number) == Ordering::Less {
            Ok(other)
        } else {
            Ok(self)
        }
    }

    /// The value rounded to `target`, with the remainder at this scale, as
    /// [`FixedPoint::round_with_remainder`]. The unit is kept.
    #[cfg_attr(creusot, ensures(match result {
        Ok((r, rest)) => r.unit_log() == self.unit_log() && rest.unit_log() == self.unit_log()
            && r.number_log().scale_value_log() == target
            && r.number_log().value38() + rest.number_log().value38() == self.number_log().value38(),
        Err(_) => crate::rescale_overflows(self.number_log().units_log(),
            self.number_log().exponent_log(), self.number_log().scale_log(),
            target.scale_log(), signed_rounding(rounding, self.number_log().negative_log())),
    }))]
    pub(crate) fn rescale_parts<T: Scale>(
        self,
        target: T,
        rounding: Rounding,
    ) -> Result<RoundedQuantity<U, T, Sc, S>, Overflow> {
        match self.number.rescale_parts(target, rounding) {
            Ok((r, rest)) => {
                proof_assert!(r.scale_value_log() == target);
                proof_assert!(r.value38() + rest.value38() == self.number.value38());
                let q = Quantity::pair(r, self.unit);
                let q_rest = Quantity::pair(rest, self.unit);
                proof_assert!(q.number_log() == r && q_rest.number_log() == rest);
                proof_assert!(
                    q.unit_log() == self.unit_log() && q_rest.unit_log() == self.unit_log()
                );
                Ok((q, q_rest))
            }
            Err(e) => {
                proof_assert!(crate::rescale_overflows(
                    self.number.units_log(),
                    self.number.exponent_log(),
                    self.number.scale_log(),
                    target.scale_log(),
                    signed_rounding(rounding, self.number.negative_log())
                ));
                Err(e)
            }
        }
    }

    /// The same value at `target`, exactly, as [`FixedPoint::rescale`]. The
    /// unit is kept.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && r.number_log().scale_value_log() == target
            && r.number_log().value38() == self.number_log().value38(),
        Err(RescaleRejection::Overflow(_)) => crate::rescaled_magnitude(
            self.number_log().units_log(), self.number_log().exponent_log(),
            self.number_log().scale_log(), target.scale_log(), Rounding::TowardZero) == None,
        Err(RescaleRejection::Inexact(_)) => crate::rescaled_magnitude(
            self.number_log().units_log(), self.number_log().exponent_log(),
            self.number_log().scale_log(), target.scale_log(), Rounding::TowardZero) != None
            && target.scale_log() < self.number_log().scale_log()
            && self.number_log().units_log()
                % pow10_spec(self.number_log().exponent_log() - target.scale_log()) != 0,
    }))]
    pub(crate) fn rescale_in<T: Scale>(
        self,
        target: T,
    ) -> Result<Quantity<U, FixedPoint<T, S>>, RescaleRejection> {
        match self.number.rescale_in(target) {
            Ok(r) => Ok(Quantity::pair(r, self.unit)),
            Err(e) => Err(e),
        }
    }

    /// The same quantity with its number as a decimal whose scale is on the
    /// instance: the unit and the value kept.
    #[cfg_attr(creusot, ensures(result.unit_log() == self.unit_log()
        && result.number_log().value38() == self.number_log().value38()
        && result.number_log().scale_log() == self.number_log().scale_log()))]
    pub fn with_decimal_number(self) -> Quantity<U, FixedPoint<AnyScale, S>> {
        Quantity::pair(self.number.to_decimal(), self.unit)
    }

    /// The same quantity with its number as the exact `Rational`: the unit
    /// and the value kept.
    #[cfg_attr(creusot, ensures(result.unit_log() == self.unit_log()
        && result.number_log().snum_log() * pow10_spec(38)
            == self.number_log().value38() * result.number_log().den_log()))]
    pub fn with_rational_number(self) -> Quantity<U, Rational<S>> {
        Quantity::pair(Rational::from(self.number), self.unit)
    }
}

impl<U: Unit, Sc: Scale> Quantity<U, FixedPoint<Sc, Unsigned>> {
    /// `self - other`, for a quantity of the same unit in any number form
    /// ([`Subtrahend`](crate::Subtrahend)): a decimal gives a decimal at the
    /// finer scale, a rational gives a rational. `UnitMismatch` exactly when
    /// the units differ; otherwise the outcome of [`FixedPoint::checked_sub`]
    /// (`Subtrahend::difference_log`).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log())
            && r.unit_log() == self.unit_log()
            && other.number_log().difference_log(self.number_log(), Ok(r.number_log())),
        Err(QuantitySubRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(QuantitySubRejection::Negative(e)) => self.unit_log().same_log(other.unit_log())
            && other.number_log().difference_log(self.number_log(), Err(SubRejection::Negative(e))),
        Err(QuantitySubRejection::Overflow(e)) => self.unit_log().same_log(other.unit_log())
            && other.number_log().difference_log(self.number_log(), Err(SubRejection::Overflow(e))),
    }))]
    #[allow(clippy::type_complexity)]
    pub fn checked_sub<M: crate::Subtrahend<Sc, Unsigned, Rejection = SubRejection>>(
        self,
        other: Quantity<U, M>,
    ) -> Result<Quantity<U, M::Difference>, QuantitySubRejection> {
        if !self.unit.same_unit(other.unit) {
            return Err(QuantitySubRejection::UnitMismatch(UnitMismatch));
        }
        match self.number.checked_sub(other.number) {
            Ok(number) => Ok(Quantity::pair(number, self.unit)),
            Err(SubRejection::Negative(e)) => Err(QuantitySubRejection::Negative(e)),
            Err(SubRejection::Overflow(e)) => Err(QuantitySubRejection::Overflow(e)),
        }
    }

    /// `self - other` as a signed value. `UnitMismatch` exactly when the
    /// units differ; otherwise the rejection of [`FixedPoint::signed_sub`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log())
            && r.unit_log() == self.unit_log()
            && r.number_log().value38() == self.number_log().value38() - other.number_log().value38(),
        Err(QuantityRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(QuantityRejection::Overflow(_)) => self.unit_log().same_log(other.unit_log())
            && add_overflows(
                false,
                aligned(self.number_log().units_log(), self.number_log().exponent_log(),
                    other.number_log().exponent_log()),
                other.number_log().units_log() != 0,
                aligned(other.number_log().units_log(), other.number_log().exponent_log(),
                    self.number_log().exponent_log())),
    }))]
    #[allow(clippy::type_complexity)]
    pub fn signed_sub<Sc2: Scale>(
        self,
        other: Quantity<U, FixedPoint<Sc2, Unsigned>>,
    ) -> Result<Quantity<U, FixedPoint<<Sc as Join<Sc2>>::Out, Signed>>, QuantityRejection>
    where
        Sc: Join<Sc2>,
    {
        if !self.unit.same_unit(other.unit) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number.signed_sub(other.number) {
            Ok(number) => Ok(Quantity::pair(number, self.unit)),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }

    /// `self - other`, or zero when `other` is larger. `UnitMismatch`
    /// exactly when the units differ; otherwise the rejection of
    /// [`FixedPoint::saturating_sub`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log())
            && r.unit_log() == self.unit_log()
            && r.number_log().value38() == if self.number_log().value38() >= other.number_log().value38() {
                self.number_log().value38() - other.number_log().value38()
            } else {
                0
            },
        Err(QuantityRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(QuantityRejection::Overflow(_)) => self.unit_log().same_log(other.unit_log())
            && other.number_log().value38() <= self.number_log().value38(),
    }))]
    #[allow(clippy::type_complexity)]
    pub fn saturating_sub<Sc2: Scale>(
        self,
        other: Quantity<U, FixedPoint<Sc2, Unsigned>>,
    ) -> Result<Quantity<U, FixedPoint<<Sc as Join<Sc2>>::Out, Unsigned>>, QuantityRejection>
    where
        Sc: Join<Sc2>,
    {
        if !self.unit.same_unit(other.unit) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number.saturating_sub(other.number) {
            Ok(number) => Ok(Quantity::pair(number, self.unit)),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }

    /// The same value, signed.
    #[cfg_attr(creusot, ensures(result.unit_log() == self.unit_log()
        && result.number_log().value38() == self.number_log().value38()))]
    pub fn to_signed(self) -> Quantity<U, FixedPoint<Sc, Signed>> {
        Quantity::pair(FixedPoint::from(self.number), self.unit)
    }
}

impl<U: Unit, Sc: Scale> From<Quantity<U, FixedPoint<Sc, Unsigned>>>
    for Quantity<U, FixedPoint<Sc, Signed>>
{
    #[cfg_attr(creusot, ensures(result.unit_log() == value.unit_log()
        && result.number_log().value38() == value.number_log().value38()))]
    fn from(value: Quantity<U, FixedPoint<Sc, Unsigned>>) -> Self {
        value.to_signed()
    }
}

impl<U: Unit, Sc: Scale> Quantity<U, FixedPoint<Sc, Signed>> {
    /// `self - other`, for a quantity of the same unit in any number form
    /// ([`Subtrahend`](crate::Subtrahend)). `UnitMismatch` exactly when the
    /// units differ; otherwise the outcome of the signed
    /// [`FixedPoint::checked_sub`] (`Subtrahend::difference_log`).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log())
            && r.unit_log() == self.unit_log()
            && other.number_log().difference_log(self.number_log(), Ok(r.number_log())),
        Err(QuantityRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(QuantityRejection::Overflow(e)) => self.unit_log().same_log(other.unit_log())
            && other.number_log().difference_log(self.number_log(), Err(e)),
    }))]
    #[allow(clippy::type_complexity)]
    pub fn checked_sub<M: crate::Subtrahend<Sc, Signed, Rejection = Overflow>>(
        self,
        other: Quantity<U, M>,
    ) -> Result<Quantity<U, M::Difference>, QuantityRejection> {
        if !self.unit.same_unit(other.unit) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number.checked_sub(other.number) {
            Ok(number) => Ok(Quantity::pair(number, self.unit)),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }

    /// `-self`, in the same unit. The proved core of the unary `-` operator
    /// (below), which is the public form and its only caller.
    #[allow(clippy::should_implement_trait)]
    #[cfg_attr(creusot, ensures(result.unit_log() == self.unit_log()
        && result.number_log().value38() == -self.number_log().value38()))]
    pub(crate) fn neg(self) -> Self {
        Self::pair(self.number.neg(), self.unit)
    }

    /// The absolute value, in the same unit.
    #[cfg_attr(creusot, ensures(result.unit_log() == self.unit_log()
        && result.number_log().value38() == self.number_log().mag38()))]
    pub fn abs(self) -> Self {
        Self::pair(self.number.abs(), self.unit)
    }

    /// The sign and the unsigned magnitude, in the same unit: how a signed
    /// value reaches a ledger posting.
    #[cfg_attr(creusot, ensures(result.1.unit_log() == self.unit_log()
        && result.1.number_log().value38() == self.number_log().mag38()
        && (result.0 == Polarity::Negative) == self.number_log().negative_log()))]
    pub fn sign_and_magnitude(self) -> (Polarity, Quantity<U, FixedPoint<Sc, Unsigned>>) {
        let (polarity, magnitude) = self.number.sign_and_magnitude();
        (polarity, Quantity::pair(magnitude, self.unit))
    }

    /// The same value, unsigned. `Negative` exactly when it is below zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && r.number_log().value38() == self.number_log().value38(),
        Err(_) => self.number_log().value38() < 0,
    }))]
    pub fn try_unsigned(self) -> Result<Quantity<U, FixedPoint<Sc, Unsigned>>, Negative> {
        match self.number.try_unsigned() {
            Ok(number) => Ok(Quantity::pair(number, self.unit)),
            Err(e) => Err(e),
        }
    }
}

// ------------------------------------------------------------------ exact

impl<U: Unit, S: Sign> Quantity<U, Rational<S>> {
    /// Whether the value is zero.
    #[cfg_attr(creusot, ensures(result == (self.number_log().num_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.number.is_zero()
    }

    /// The value rounded to `target`, with what rounding dropped. The unit is
    /// kept. The crossing behind every public rounding of an exact quantity.
    #[cfg_attr(creusot, ensures(match result {
        Ok((r, rest)) => r.unit_log() == self.unit_log()
            && rounded_to(self.number_log().negative_log(), self.number_log().num_log(),
                self.number_log().den_log(), target, rounding, r.number_log(), rest),
        Err(_) => crate::round_overflows(self.number_log().num_log(), self.number_log().den_log(),
            target.scale_log(), signed_rounding(rounding, self.number_log().negative_log())),
    }))]
    pub(crate) fn round_parts<T: Scale>(
        self,
        target: T,
        rounding: Rounding,
    ) -> Result<RoundedRationalQuantity<U, T, S>, Overflow> {
        match self.number.round_parts(target, rounding) {
            Ok((r, rest)) => Ok((Quantity::pair(r, self.unit), rest)),
            Err(e) => Err(e),
        }
    }

    /// The value rounded to a scale known only at run time. The unit is kept;
    /// what rounding dropped is not returned.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && exists<rest: Remainder<AnyScale>> rounded_to(self.number_log().negative_log(),
                self.number_log().num_log(), self.number_log().den_log(), scale, rounding,
                r.number_log(), rest),
        Err(_) => crate::round_overflows(self.number_log().num_log(), self.number_log().den_log(),
            scale.scale_log(), signed_rounding(rounding, self.number_log().negative_log())),
    }))]
    pub fn round_to(
        self,
        scale: AnyScale,
        rounding: Rounding,
    ) -> Result<Quantity<U, FixedPoint<AnyScale, S>>, Overflow> {
        match self.round_parts(scale, rounding) {
            Ok((r, _)) => Ok(r),
            Err(e) => Err(e),
        }
    }

    /// The value rounded as `spec` says: to its scale, with its rounding. The
    /// unit is kept; what rounding dropped is not returned.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && exists<rest: Remainder<AnyScale>> rounded_to(self.number_log().negative_log(),
                self.number_log().num_log(), self.number_log().den_log(),
                spec.scale_marker_log(), spec.rounding_log(), r.number_log(), rest),
        Err(_) => crate::round_overflows(self.number_log().num_log(), self.number_log().den_log(),
            spec.scale_marker_log().scale_log(),
            signed_rounding(spec.rounding_log(), self.number_log().negative_log())),
    }))]
    pub fn round_with(
        self,
        spec: RoundingSpec,
    ) -> Result<Quantity<U, FixedPoint<AnyScale, S>>, Overflow> {
        self.round_to(spec.scale_marker(), spec.rounding())
    }

    /// The value at `target`, exactly. The unit is kept. The crossing behind
    /// every public exact conversion of an exact quantity.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && crate::rounded_exactly(self.number_log().negative_log(), self.number_log().num_log(),
                self.number_log().den_log(), target, r.number_log()),
        Err(RescaleRejection::Overflow(_)) => crate::round_overflows(self.number_log().num_log(),
            self.number_log().den_log(), target.scale_log(), Rounding::TowardZero),
        Err(RescaleRejection::Inexact(_)) => !crate::round_overflows(self.number_log().num_log(),
            self.number_log().den_log(), target.scale_log(), Rounding::TowardZero),
    }))]
    pub(crate) fn rescale_in<T: Scale>(
        self,
        target: T,
    ) -> Result<Quantity<U, FixedPoint<T, S>>, RescaleRejection> {
        match self.number.rescale_in(target) {
            Ok(r) => Ok(Quantity::pair(r, self.unit)),
            Err(e) => Err(e),
        }
    }

    /// Compares two exact values of the same unit, by cross-multiplication.
    /// `UnitMismatch` exactly when the units differ.
    #[cfg_attr(creusot, ensures(match result {
        Ok(o) => self.unit_log().same_log(other.unit_log())
            && o == (self.number_log().snum_log() * other.number_log().den_log())
                .cmp_log(other.number_log().snum_log() * self.number_log().den_log()),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_cmp(&self, other: &Self) -> Result<Ordering, UnitMismatch> {
        if !self.unit.same_unit(other.unit) {
            return Err(UnitMismatch);
        }
        Ok(self.number.cmp_exact(other.number))
    }

    /// `self < other` for two values of the same unit; `UnitMismatch`
    /// exactly when the units differ, as [`try_cmp`](Self::try_cmp).
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => exists<o: Ordering> Self::try_cmp.postcondition((&self, &other), Ok(o))
            && b == (o == Ordering::Less),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_lt(self, other: Self) -> Result<bool, UnitMismatch> {
        match self.try_cmp(&other) {
            Ok(o) => Ok(o == Ordering::Less),
            Err(e) => Err(e),
        }
    }

    /// `self <= other`, as [`try_lt`](Self::try_lt).
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => exists<o: Ordering> Self::try_cmp.postcondition((&self, &other), Ok(o))
            && b == (o != Ordering::Greater),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_le(self, other: Self) -> Result<bool, UnitMismatch> {
        match self.try_cmp(&other) {
            Ok(o) => Ok(o != Ordering::Greater),
            Err(e) => Err(e),
        }
    }

    /// `self > other`, as [`try_lt`](Self::try_lt).
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => exists<o: Ordering> Self::try_cmp.postcondition((&self, &other), Ok(o))
            && b == (o == Ordering::Greater),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_gt(self, other: Self) -> Result<bool, UnitMismatch> {
        match self.try_cmp(&other) {
            Ok(o) => Ok(o == Ordering::Greater),
            Err(e) => Err(e),
        }
    }

    /// `self >= other`, as [`try_lt`](Self::try_lt).
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => exists<o: Ordering> Self::try_cmp.postcondition((&self, &other), Ok(o))
            && b == (o != Ordering::Less),
        Err(_) => !self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn try_ge(self, other: Self) -> Result<bool, UnitMismatch> {
        match self.try_cmp(&other) {
            Ok(o) => Ok(o != Ordering::Less),
            Err(e) => Err(e),
        }
    }
}

// ------------------------------------------------------------ natural scale

/// A quantity at the natural scale of its unit: what `round` and `rescale`
/// give when the target is the unit's natural scale
/// (`let cents: NaturalQuantity<Usd, Unsigned> = exact.round(rounding)?`).
pub type NaturalQuantity<U, S> = Quantity<U, FixedPoint<<U as Unit>::NaturalScale, S>>;

// -------------------------------------------------- negation, conversion

/// `-x`: the public negation, of the number; the unit is kept.
impl<U: Unit, Sc: Scale> core::ops::Neg for Quantity<U, FixedPoint<Sc, Signed>> {
    type Output = Self;

    #[cfg_attr(creusot, ensures(result.unit_log() == self.unit_log()
        && result.number_log().value38() == -self.number_log().value38()))]
    fn neg(self) -> Self {
        Quantity::neg(self)
    }
}

/// The same quantity, unsigned ([`Quantity::try_unsigned`]).
impl<U: Unit, Sc: Scale> TryFrom<Quantity<U, FixedPoint<Sc, Signed>>>
    for Quantity<U, FixedPoint<Sc, Unsigned>>
{
    type Error = Negative;

    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == value.unit_log()
            && r.number_log().value38() == value.number_log().value38(),
        Err(_) => value.number_log().value38() < 0,
    }))]
    fn try_from(value: Quantity<U, FixedPoint<Sc, Signed>>) -> Result<Self, Self::Error> {
        value.try_unsigned()
    }
}
