//! Units: what a [`Quantity`](crate::Quantity) counts.
//!
//! [`Unit`] is open: a crate can define its own. [`Percent`] and
//! [`BasisPoints`] are dimensionless units ([`Dimensionless`]), and [`Per`] is a
//! compound unit (`Per<Usd, Btc>` is dollars per bitcoin). There is no unit
//! for "no unit": a number without one is a pure number. A
//! compound unit cancels only against the identical unit. Currencies are units
//! too ([`Currency`](crate::Currency)); there is no factor between two of them.

#[cfg(creusot)]
use creusot_std::macros::*;

use crate::{Scale, ValueBounds};

/// A unit of measure.
///
/// Two values of a unit type are the same unit when `same_unit` says so. For a
/// unit fixed by its type (every unit here except a runtime currency) that is
/// always true; for a runtime currency it compares the codes.
pub trait Unit: Copy + 'static + ValueBounds {
    /// The natural scale of the unit: the scale a quantity of it has when no
    /// number is named (`Quantity<U>` is `Quantity<U, FixedPoint<U::NaturalScale>>`).
    /// [`AtScale`](crate::AtScale) for a static unit with a grain (cents,
    /// satoshis, a product's percentage at twelve places),
    /// [`UnitScale`](crate::UnitScale) for a unit chosen at run time with a
    /// grain (a runtime currency), [`AnyScale`](crate::AnyScale) for a unit
    /// with no grain.
    type NaturalScale: Scale;

    /// The natural scale marker of this unit, in logic.
    #[cfg(creusot)]
    #[logic]
    fn natural_scale_log(self) -> Self::NaturalScale;

    /// The natural scale marker of this unit. For a unit with no grain
    /// ([`AnyScale`](crate::AnyScale)) it is scale 0 and carries no meaning.
    #[cfg_attr(creusot, ensures(result == self.natural_scale_log()))]
    fn natural_scale(self) -> Self::NaturalScale;

    /// Whether two units are the same, in logic.
    #[cfg(creusot)]
    #[logic]
    fn same_log(self, other: Self) -> bool;

    /// Whether two units are the same.
    #[cfg_attr(creusot, ensures(result == self.same_log(other)))]
    fn same_unit(self, other: Self) -> bool;
}

/// Implements [`Unit`] for a unit fixed by its type: with no grain
/// (`AnyScale`, the default) or at the static scale `N`.
#[macro_export]
#[doc(hidden)]
macro_rules! __static_unit {
    ($ty:ty) => {
        impl $crate::Unit for $ty {
            type NaturalScale = $crate::AnyScale;

            #[cfg(creusot)]
            #[::creusot_std::macros::logic(open)]
            fn natural_scale_log(self) -> $crate::AnyScale {
                $crate::AnyScale::zero_log()
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(result == self.natural_scale_log()))]
            fn natural_scale(self) -> $crate::AnyScale {
                $crate::AnyScale::zero_scale()
            }

            #[cfg(creusot)]
            #[::creusot_std::macros::logic(open)]
            fn same_log(self, other: Self) -> bool {
                true
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(result == self.same_log(other)))]
            fn same_unit(self, other: Self) -> bool {
                let _ = (self, other);
                true
            }
        }
    };
    ($ty:ty, $scale:literal) => {
        impl $crate::Unit for $ty {
            type NaturalScale = $crate::AtScale<$scale>;

            #[cfg(creusot)]
            #[::creusot_std::macros::logic(open)]
            fn natural_scale_log(self) -> $crate::AtScale<$scale> {
                $crate::AtScale
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(result == self.natural_scale_log()))]
            fn natural_scale(self) -> $crate::AtScale<$scale> {
                $crate::AtScale
            }

            #[cfg(creusot)]
            #[::creusot_std::macros::logic(open)]
            fn same_log(self, other: Self) -> bool {
                true
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(result == self.same_log(other)))]
            fn same_unit(self, other: Self) -> bool {
                let _ = (self, other);
                true
            }
        }
    };
}

/// Hundredths: 80 percent is the number 0.8. Converted to and from a pure
/// number explicitly and exactly (`try_into_ratio`, `try_from_ratio`); never decays
/// to one.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct Percent;

/// Ten-thousandths: 25 basis points is 0.25 [`Percent`].
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct BasisPoints;

__static_unit!(Percent);
__static_unit!(BasisPoints);

/// A dimensionless unit that is a fixed number per one: 100 for [`Percent`],
/// 10 000 for [`BasisPoints`]. A unit declared outside this crate can
/// implement it and gets the exact conversions (`Quantity::try_into_unit` between
/// two such units, `Quantity::try_into_ratio` and `Quantity::try_from_ratio` to and
/// from a pure number) and the serde and schema forms (its number next to
/// its `NAME`).
pub trait Dimensionless: Unit {
    /// How many of this unit make one, in logic.
    #[cfg(creusot)]
    #[logic]
    fn per_one_log() -> creusot_std::logic::Int;

    /// How many of this unit make one. At least one.
    #[cfg_attr(creusot, ensures(result@ == Self::per_one_log() && result@ >= 1))]
    fn per_one() -> u128;

    /// The unit's value: a dimensionless unit is fixed by its type.
    fn unit() -> Self;

    /// The name of the unit, as it is written next to a number
    /// (`"percent"`): lowercase, with `_` between words.
    const NAME: &'static str;
}

impl Dimensionless for Percent {
    const NAME: &'static str = "percent";

    #[cfg(creusot)]
    #[logic(open)]
    fn per_one_log() -> creusot_std::logic::Int {
        pearlite! { 100 }
    }

    #[cfg_attr(creusot, ensures(result@ == Self::per_one_log() && result@ >= 1))]
    fn per_one() -> u128 {
        100
    }

    fn unit() -> Self {
        Percent
    }
}

impl Dimensionless for BasisPoints {
    const NAME: &'static str = "basis_points";

    #[cfg(creusot)]
    #[logic(open)]
    fn per_one_log() -> creusot_std::logic::Int {
        pearlite! { 10000 }
    }

    #[cfg_attr(creusot, ensures(result@ == Self::per_one_log() && result@ >= 1))]
    fn per_one() -> u128 {
        10000
    }

    fn unit() -> Self {
        BasisPoints
    }
}

/// The unit `N` per unit `D`: the unit of a rate.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct Per<N: Unit, D: Unit>(pub N, pub D);

impl<N: Unit, D: Unit> Unit for Per<N, D> {
    type NaturalScale = crate::AnyScale;

    #[cfg(creusot)]
    #[logic(open)]
    fn natural_scale_log(self) -> crate::AnyScale {
        crate::AnyScale::zero_log()
    }

    #[cfg_attr(creusot, ensures(result == self.natural_scale_log()))]
    fn natural_scale(self) -> crate::AnyScale {
        crate::AnyScale::zero_scale()
    }

    #[cfg(creusot)]
    #[logic(open)]
    fn same_log(self, other: Self) -> bool {
        pearlite! { self.0.same_log(other.0) && self.1.same_log(other.1) }
    }

    #[cfg_attr(creusot, ensures(result == self.same_log(other)))]
    fn same_unit(self, other: Self) -> bool {
        self.0.same_unit(other.0) && self.1.same_unit(other.1)
    }
}

impl<N: Unit, D: Unit> Per<N, D> {
    /// The unit `D` per unit `N`.
    #[cfg_attr(creusot, ensures(result.0 == self.1 && result.1 == self.0))]
    pub fn inverse(self) -> Per<D, N> {
        Per(self.1, self.0)
    }
}
