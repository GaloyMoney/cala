//! One `round`, with the target taken from the type (amendment 2, B2).
//!
//! ```
//! use cala_units::{currencies::Usd, Rational, Money, Rounding};
//! let third = Rational::<cala_units::Unsigned>::try_new(1, 3).unwrap().of(Usd);
//! let cents: Money<Usd> = third.round(Rounding::TowardZero).unwrap();
//! assert_eq!(cents.number().unscaled(), 33);
//! ```
//!
//! The target is a scale the unit can resolve with no value argument
//! ([`ScaleFor`]): a static scale `AtScale<N>`, the unit's natural scale, or
//! a sub-unit scale. The rounding mode is always an explicit argument; what
//! was dropped is returned only by `round_with_remainder`. The exact
//! counterpart is `rescale`, to the same targets.

// As in `rational`: `match` is written out so the proofs can attach to each arm.
#![allow(clippy::manual_map, clippy::question_mark)]

use crate::{
    AnyScale, AtScale, FixedPoint, GrainScale, Overflow, Quantity, Rational, RescaleRejection,
    RoundedQuantity, RoundedRationalQuantity, Rounding, Scale, Sign, SubUnitScale,
    SubUnitScaleRejection, SubUnitScaleRescaleRejection, Unit, UnitScale,
};

#[cfg(creusot)]
use crate::{Remainder, rounded_to, spec::*};
#[cfg(creusot)]
use creusot_std::macros::*;

/// A scale a quantity of the unit `U` can be rounded to with no value
/// argument: the unit resolves it. Implemented by `AtScale<N>` (any unit),
/// by `UnitScale` (a unit whose natural scale it is) and by
/// [`SubUnitScale<X>`](crate::SubUnitScale) (a unit with a grain).
pub trait ScaleFor<U: Unit>: Scale {
    /// Why a rounding to this scale can fail: `Overflow`, and for a sub-unit
    /// scale `ScaleOutOfRange` as well.
    type Rejection: From<Overflow>;

    /// Why an exact conversion to this scale can fail.
    type RescaleRejection: From<RescaleRejection>;

    /// Whether `marker` is this scale as `unit` resolves it, in logic.
    #[cfg(creusot)]
    #[logic]
    fn resolves_log(unit: U, marker: Self) -> bool;

    /// Whether `unit` resolves this scale at all (a sub-unit scale beyond 38
    /// does not), in logic.
    #[cfg(creusot)]
    #[logic]
    fn resolvable_log(unit: U) -> bool;

    /// This scale, as `unit` resolves it. Fails exactly when it does not.
    #[cfg_attr(creusot, ensures(match result {
        Ok(m) => Self::resolves_log(unit, m),
        Err(_) => !Self::resolvable_log(unit),
    }))]
    fn resolve(unit: U) -> Result<Self, Self::Rejection>;

    /// This scale, as `unit` resolves it, for an exact conversion. Fails
    /// exactly when it does not.
    #[cfg_attr(creusot, ensures(match result {
        Ok(m) => Self::resolves_log(unit, m),
        Err(_) => !Self::resolvable_log(unit),
    }))]
    fn resolve_rescale(unit: U) -> Result<Self, Self::RescaleRejection>;
}

impl<U: Unit, const N: i8> ScaleFor<U> for AtScale<N> {
    type Rejection = Overflow;
    type RescaleRejection = RescaleRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn resolves_log(unit: U, marker: Self) -> bool {
        let _ = (unit, marker);
        true
    }

    #[cfg(creusot)]
    #[logic(open)]
    fn resolvable_log(unit: U) -> bool {
        let _ = unit;
        true
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(m) => Self::resolves_log(unit, m),
        Err(_) => !Self::resolvable_log(unit),
    }))]
    fn resolve(unit: U) -> Result<Self, Overflow> {
        let _ = unit;
        let () = AtScale::<N>::VALID;
        Ok(AtScale)
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(m) => Self::resolves_log(unit, m),
        Err(_) => !Self::resolvable_log(unit),
    }))]
    fn resolve_rescale(unit: U) -> Result<Self, RescaleRejection> {
        let _ = unit;
        let () = AtScale::<N>::VALID;
        Ok(AtScale)
    }
}

impl<U: Unit<NaturalScale = UnitScale>> ScaleFor<U> for UnitScale {
    type Rejection = Overflow;
    type RescaleRejection = RescaleRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn resolves_log(unit: U, marker: Self) -> bool {
        marker == unit.natural_scale_log()
    }

    #[cfg(creusot)]
    #[logic(open)]
    fn resolvable_log(unit: U) -> bool {
        let _ = unit;
        true
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(m) => Self::resolves_log(unit, m),
        Err(_) => !Self::resolvable_log(unit),
    }))]
    fn resolve(unit: U) -> Result<Self, Overflow> {
        Ok(unit.natural_scale())
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(m) => Self::resolves_log(unit, m),
        Err(_) => !Self::resolvable_log(unit),
    }))]
    fn resolve_rescale(unit: U) -> Result<Self, RescaleRejection> {
        Ok(unit.natural_scale())
    }
}

impl<U: Unit<NaturalScale: GrainScale>, const X: u8> ScaleFor<U> for SubUnitScale<X> {
    type Rejection = SubUnitScaleRejection;
    type RescaleRejection = SubUnitScaleRescaleRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn resolves_log(unit: U, marker: Self) -> bool {
        pearlite! { marker.scale_log() == unit.natural_scale_log().scale_log() + X@ }
    }

    #[cfg(creusot)]
    #[logic(open)]
    fn resolvable_log(unit: U) -> bool {
        pearlite! { unit.natural_scale_log().scale_log() + X@ <= 38 }
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(m) => Self::resolves_log(unit, m),
        Err(_) => !Self::resolvable_log(unit),
    }))]
    fn resolve(unit: U) -> Result<Self, SubUnitScaleRejection> {
        match SubUnitScale::resolve_from(unit.natural_scale().scale()) {
            Ok(scale) => Ok(scale),
            Err(e) => Err(SubUnitScaleRejection::ScaleOutOfRange(e)),
        }
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(m) => Self::resolves_log(unit, m),
        Err(_) => !Self::resolvable_log(unit),
    }))]
    fn resolve_rescale(unit: U) -> Result<Self, SubUnitScaleRescaleRejection> {
        match SubUnitScale::resolve_from(unit.natural_scale().scale()) {
            Ok(scale) => Ok(scale),
            Err(e) => Err(SubUnitScaleRescaleRejection::ScaleOutOfRange(e)),
        }
    }
}

impl<U: Unit, S: Sign> Quantity<U, Rational<S>> {
    /// The value rounded to the scale `T`, normally inferred from the
    /// binding, field or return type: `let cents: Money<Usd> =
    /// exact.round(Rounding::HalfAwayFromZero)?`. The rounding mode is always
    /// explicit. Returns the value only; see
    /// [`Quantity::round_with_remainder`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && T::resolves_log(self.unit_log(), r.number_log().scale_value_log())
            && exists<rest: Remainder<T>> rounded_to(self.number_log().negative_log(),
                self.number_log().num_log(), self.number_log().den_log(),
                r.number_log().scale_value_log(), rounding, r.number_log(), rest),
        // The unit does not resolve `T`, or the rounding to it overflows.
        Err(_) => !T::resolvable_log(self.unit_log())
            || exists<m: T> T::resolves_log(self.unit_log(), m)
                && crate::round_overflows(self.number_log().num_log(),
                    self.number_log().den_log(), m.scale_log(),
                    signed_rounding(rounding, self.number_log().negative_log())),
    }))]
    pub fn round<T: ScaleFor<U>>(
        self,
        rounding: Rounding,
    ) -> Result<Quantity<U, FixedPoint<T, S>>, T::Rejection> {
        let target = match T::resolve(self.unit()) {
            Ok(target) => target,
            Err(e) => return Err(e),
        };
        match self.round_parts(target, rounding) {
            Ok((r, _)) => Ok(r),
            Err(e) => Err(T::Rejection::from(e)),
        }
    }

    /// The value rounded to the scale `T`, with what rounding dropped: the
    /// rounded value plus the remainder is the value, exactly.
    #[cfg_attr(creusot, ensures(match result {
        Ok((r, rest)) => r.unit_log() == self.unit_log()
            && T::resolves_log(self.unit_log(), r.number_log().scale_value_log())
            && rounded_to(self.number_log().negative_log(), self.number_log().num_log(),
                self.number_log().den_log(), r.number_log().scale_value_log(), rounding,
                r.number_log(), rest),
        Err(_) => !T::resolvable_log(self.unit_log())
            || exists<m: T> T::resolves_log(self.unit_log(), m)
                && crate::round_overflows(self.number_log().num_log(),
                    self.number_log().den_log(), m.scale_log(),
                    signed_rounding(rounding, self.number_log().negative_log())),
    }))]
    pub fn round_with_remainder<T: ScaleFor<U>>(
        self,
        rounding: Rounding,
    ) -> Result<RoundedRationalQuantity<U, T, S>, T::Rejection> {
        let target = match T::resolve(self.unit()) {
            Ok(target) => target,
            Err(e) => return Err(e),
        };
        match self.round_parts(target, rounding) {
            Ok(parts) => Ok(parts),
            Err(e) => Err(T::Rejection::from(e)),
        }
    }

    /// The value at the scale `T`, exactly (no rounding): `Inexact` when a
    /// non-zero digit would be dropped.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && T::resolves_log(self.unit_log(), r.number_log().scale_value_log())
            && crate::rounded_exactly(self.number_log().negative_log(), self.number_log().num_log(),
                self.number_log().den_log(), r.number_log().scale_value_log(), r.number_log()),
        Err(_) => true,
    }))]
    pub fn rescale<T: ScaleFor<U>>(
        self,
    ) -> Result<Quantity<U, FixedPoint<T, S>>, T::RescaleRejection> {
        let target = match T::resolve_rescale(self.unit()) {
            Ok(target) => target,
            Err(e) => return Err(e),
        };
        match self.rescale_in(target) {
            Ok(r) => Ok(r),
            Err(e) => Err(T::RescaleRejection::from(e)),
        }
    }

    /// The value at a scale known only at run time, exactly; the unit is
    /// kept.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && crate::rounded_exactly(self.number_log().negative_log(), self.number_log().num_log(),
                self.number_log().den_log(), scale, r.number_log()),
        Err(_) => true,
    }))]
    pub fn rescale_to(
        self,
        scale: AnyScale,
    ) -> Result<Quantity<U, FixedPoint<AnyScale, S>>, RescaleRejection> {
        self.rescale_in(scale)
    }
}

impl<U: Unit, Sc: Scale, S: Sign> Quantity<U, FixedPoint<Sc, S>> {
    /// The value rounded to the scale `T`, normally inferred from the
    /// binding, field or return type. The rounding mode is always explicit.
    /// Returns the value only; see [`Quantity::round_with_remainder`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && T::resolves_log(self.unit_log(), r.number_log().scale_value_log())
            && crate::rescaled_magnitude(self.number_log().units_log(),
                self.number_log().exponent_log(), self.number_log().scale_log(),
                r.number_log().scale_log(),
                signed_rounding(rounding, self.number_log().negative_log()))
                == Some(r.number_log().units_log()),
        // The unit does not resolve `T`, or the rounding to it overflows.
        Err(_) => !T::resolvable_log(self.unit_log())
            || exists<m: T> T::resolves_log(self.unit_log(), m)
                && crate::rescale_overflows(self.number_log().units_log(),
                    self.number_log().exponent_log(), self.number_log().scale_log(),
                    m.scale_log(), signed_rounding(rounding, self.number_log().negative_log())),
    }))]
    pub fn round<T: ScaleFor<U>>(
        self,
        rounding: Rounding,
    ) -> Result<Quantity<U, FixedPoint<T, S>>, T::Rejection> {
        let target = match T::resolve(self.unit()) {
            Ok(target) => target,
            Err(e) => return Err(e),
        };
        match self.number().rescale_parts(target, rounding) {
            Ok((r, _)) => Ok(Quantity::pair(r, self.unit())),
            Err(e) => Err(T::Rejection::from(e)),
        }
    }

    /// The value rounded to the scale `T`, with the remainder at this
    /// value's scale: `self == rounded + remainder`, exactly.
    #[cfg_attr(creusot, ensures(match result {
        Ok((r, rest)) => r.unit_log() == self.unit_log() && rest.unit_log() == self.unit_log()
            && T::resolves_log(self.unit_log(), r.number_log().scale_value_log())
            && r.number_log().value38() + rest.number_log().value38()
                == self.number_log().value38(),
        Err(_) => !T::resolvable_log(self.unit_log())
            || exists<m: T> T::resolves_log(self.unit_log(), m)
                && crate::rescale_overflows(self.number_log().units_log(),
                    self.number_log().exponent_log(), self.number_log().scale_log(),
                    m.scale_log(), signed_rounding(rounding, self.number_log().negative_log())),
    }))]
    pub fn round_with_remainder<T: ScaleFor<U>>(
        self,
        rounding: Rounding,
    ) -> Result<RoundedQuantity<U, T, Sc, S>, T::Rejection> {
        let target = match T::resolve(self.unit()) {
            Ok(target) => target,
            Err(e) => return Err(e),
        };
        match self.rescale_parts(target, rounding) {
            Ok(parts) => Ok(parts),
            Err(e) => Err(T::Rejection::from(e)),
        }
    }

    /// The value rounded to a scale known only at run time; the unit is
    /// kept, what was dropped is not returned.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log() && r.number_log().scale_value_log() == scale,
        Err(_) => crate::rescale_overflows(self.number_log().units_log(),
            self.number_log().exponent_log(), self.number_log().scale_log(),
            scale.scale_log(), signed_rounding(rounding, self.number_log().negative_log())),
    }))]
    pub fn round_to(
        self,
        scale: AnyScale,
        rounding: Rounding,
    ) -> Result<Quantity<U, FixedPoint<AnyScale, S>>, Overflow> {
        match self.rescale_parts(scale, rounding) {
            Ok((r, _)) => Ok(r),
            Err(e) => Err(e),
        }
    }

    /// The same value at the scale `T`, exactly (no rounding): `Inexact`
    /// when a non-zero digit would be dropped.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && T::resolves_log(self.unit_log(), r.number_log().scale_value_log())
            && r.number_log().value38() == self.number_log().value38(),
        // The unit does not resolve `T`, or the value does not fit at it, or
        // a non-zero digit would be dropped.
        Err(_) => !T::resolvable_log(self.unit_log())
            || exists<m: T> T::resolves_log(self.unit_log(), m)
                && (crate::rescaled_magnitude(self.number_log().units_log(),
                    self.number_log().exponent_log(), self.number_log().scale_log(),
                    m.scale_log(), Rounding::TowardZero) == None
                    || (m.scale_log() < self.number_log().scale_log()
                        && self.number_log().units_log()
                            % pow10_spec(self.number_log().exponent_log() - m.scale_log())
                            != 0)),
    }))]
    pub fn rescale<T: ScaleFor<U>>(
        self,
    ) -> Result<Quantity<U, FixedPoint<T, S>>, T::RescaleRejection> {
        let target = match T::resolve_rescale(self.unit()) {
            Ok(target) => target,
            Err(e) => return Err(e),
        };
        match self.number().rescale_in(target) {
            Ok(r) => Ok(Quantity::pair(r, self.unit())),
            Err(e) => Err(T::RescaleRejection::from(e)),
        }
    }

    /// The same value at a scale known only at run time, exactly; the unit
    /// is kept.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log() && r.number_log().scale_value_log() == scale
            && r.number_log().value38() == self.number_log().value38(),
        Err(RescaleRejection::Overflow(_)) => crate::rescaled_magnitude(
            self.number_log().units_log(), self.number_log().exponent_log(),
            self.number_log().scale_log(), scale.scale_log(), Rounding::TowardZero) == None,
        Err(RescaleRejection::Inexact(_)) => crate::rescaled_magnitude(
            self.number_log().units_log(), self.number_log().exponent_log(),
            self.number_log().scale_log(), scale.scale_log(), Rounding::TowardZero) != None
            && scale.scale_log() < self.number_log().scale_log()
            && self.number_log().units_log()
                % pow10_spec(self.number_log().exponent_log() - scale.scale_log()) != 0,
    }))]
    pub fn rescale_to(
        self,
        scale: AnyScale,
    ) -> Result<Quantity<U, FixedPoint<AnyScale, S>>, RescaleRejection> {
        self.rescale_in(scale)
    }
}
