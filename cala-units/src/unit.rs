//! Units: what a [`Quantity`](crate::Quantity) counts.
//!
//! [`Unit`] is open: a crate can define its own. [`Percent`] and
//! [`BasisPoints`] are numeric units (`Numeric = PerOne<N>`, [`NumericUnit`]),
//! and [`Per`] is a compound unit (`Per<Usd, Btc>` is dollars per bitcoin).
//! There is no unit for "no unit": a number without one is a pure number. A
//! numeric quantity may stand wherever a pure number may, contributing its
//! value (80 % is 0.8); every other unit cancels only against the identical
//! unit. Currencies are units too ([`Currency`](crate::Currency)); there is no
//! factor between two of them.

#[cfg(creusot)]
use creusot_std::macros::*;

use crate::{Scale, ValueBounds};

/// The marker of a unit that is a fixed number per one: `N` of the unit make
/// one. `PerOne<100>` is [`Percent`], `PerOne<10_000>` is [`BasisPoints`],
/// `PerOne<1>` a plain factor. `N` is at least one: `PerOne<0>` is rejected at
/// compile time, where a unit that uses it is first used.
#[derive(Clone, Copy, Debug)]
pub struct PerOne<const N: u128>;

impl<const N: u128> PerOne<N> {
    /// Compile-time check, evaluated where [`NumericUnit::per_one`] is.
    #[cfg_attr(creusot, trusted)]
    pub(crate) const VALID: () = assert!(N >= 1, "a unit cannot be zero per one");
}

/// The marker of a unit that is not a number: a currency, a rate, a count of
/// days.
#[derive(Clone, Copy, Debug)]
pub struct NotNumeric;

/// A unit of measure.
///
/// Two values of a unit type are the same unit when `same_unit` says so. For a
/// unit fixed by its type (every unit here except a runtime currency) that is
/// always true; for a runtime currency it compares the codes.
pub trait Unit: Copy + 'static + ValueBounds {
    /// Whether the unit is a number: [`PerOne<N>`](PerOne) for a unit that is
    /// `N` per one ([`Percent`], [`BasisPoints`]), [`NotNumeric`] for every
    /// other (a currency, a rate, a count). A numeric quantity may stand
    /// wherever a pure number may.
    type Numeric;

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

/// Implements [`Unit`] for a unit fixed by its type, with the given
/// [`Unit::Numeric`] marker: with no grain (`AnyScale`) or at the static scale
/// `N` (`AtScale<N>`). Used by [`define_unit!`] and `define_currency!`.
#[macro_export]
#[doc(hidden)]
macro_rules! __static_unit {
    ($ty:ty, $numeric:ty, $scale:literal) => {
        impl $crate::Unit for $ty {
            type Numeric = $numeric;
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
    ($ty:ty, $numeric:ty) => {
        impl $crate::Unit for $ty {
            type Numeric = $numeric;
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
}

/// A unit fixed by its type: the type has exactly one value. Every unit from
/// [`define_unit!`](crate::define_unit) and every currency from `define_currency!` is one; a
/// runtime currency ([`AnyCurrency`](crate::AnyCurrency)) is not.
pub trait StaticUnit: Unit {
    /// The one value.
    const INSTANCE: Self;

    /// The one value, in logic.
    #[cfg(creusot)]
    #[logic]
    fn instance_log() -> Self;

    /// The one value.
    #[cfg_attr(creusot, ensures(result == Self::instance_log()))]
    fn instance() -> Self;
}

/// Declares a unit fixed by its type: the marker struct and its [`Unit`],
/// [`StaticUnit`] and [`NamedUnit`] impls. Attributes and doc comments pass
/// through to the struct.
///
/// ```
/// cala_units::define_unit! {
///     /// Loan-to-value, in percent.
///     pub struct LtvPercent;
///     name = "ltv_percent";
///     per_one = 100;
///     scale = 12;
/// }
/// cala_units::define_unit! { pub struct Days;    name = "days";                   scale = 0; }
/// cala_units::define_unit! { pub struct Spread;  name = "spread"; per_one = 100;  scale = any; }
/// cala_units::define_unit! { pub struct Pieces;  name = "pieces";                 scale = any; }
/// ```
///
/// | Field | Sets | When omitted |
/// |---|---|---|
/// | `name` | [`NamedUnit::NAME`] | required |
/// | `per_one = N` | `type Numeric = PerOne<N>` ([`NumericUnit`]) | `type Numeric = NotNumeric` |
/// | `scale = N` (an integer literal) | `type NaturalScale = AtScale<N>` | required |
/// | `scale = any` | `type NaturalScale = AnyScale` | required |
///
/// The fields come in this order. `name` is what is written next to the
/// number when the quantity is stored (`{"number": "80", "unit":
/// "ltv_percent"}`): lowercase, with `_` between words (not checked). With
/// the `graphql` feature the name is also the GraphQL scalar of the unit, in
/// `PascalCase` (`LtvPercent`), so it must be unique within a schema.
/// `per_one = 0` does not compile, nor does a `scale` outside `-38..=38`:
///
/// ```compile_fail
/// cala_units::define_unit! { pub struct Zero; name = "zero"; per_one = 0; scale = any; }
/// ```
///
/// ```compile_fail
/// cala_units::define_unit! { pub struct Fine; name = "fine"; scale = 39; }
/// ```
///
/// A missing `scale`, or any word but `any` in its place, is a compile error
/// that names both forms:
///
/// ```compile_fail
/// cala_units::define_unit! { pub struct Pieces; name = "pieces"; }
/// ```
///
/// ```compile_fail
/// cala_units::define_unit! { pub struct Pieces; name = "pieces"; scale = floating; }
/// ```
///
/// Two numeric units are not added together, nor is a numeric quantity
/// multiplied by money (multiply the money by it), nor money by money:
///
/// ```compile_fail
/// # use cala_units::{Percent, BasisPoints, Rational};
/// let ltv = Rational::from(80u64).of(Percent);
/// let fee = Rational::from(200u64).of(BasisPoints);
/// let _ = ltv.checked_add(fee);
/// ```
///
/// ```compile_fail
/// # use cala_units::{Money, Percent, Rational, currencies::Usd};
/// let fee = Rational::from(2u64).of(Percent);
/// let amount = Money::<Usd>::from_minor(1_000);
/// let _ = fee.checked_mul(amount);
/// ```
///
/// ```compile_fail
/// # use cala_units::{Money, currencies::Usd};
/// let amount = Money::<Usd>::from_minor(1_000);
/// let _ = amount.checked_mul(amount);
/// ```
///
/// A currency and a unit that is not numeric are never a ratio:
///
/// ```compile_fail
/// # use cala_units::{Money, Rational, currencies::Usd};
/// let amount = Money::<Usd>::from_minor(1_000);
/// let _: Rational = amount.try_into_ratio().unwrap();
/// ```
///
/// ```compile_fail
/// # use cala_units::{Rational, currencies::Usd};
/// let _ = Rational::from(1u64).try_with_unit::<Usd>();
/// ```
///
/// ```compile_fail
/// cala_units::define_unit! { pub struct Days; name = "days"; scale = 0; }
/// let days = cala_units::Rational::from(30u64).of(Days);
/// let _ = days.checked_mul(days);
/// ```
///
/// **`scale` is the resolution at which values of the unit are recorded**: a
/// day (0), a cent (2), a loan-to-value (12). It counts decimal places of the
/// number **as written in the unit**, not of the pure ratio:
///
/// | Declared | 2/3 stored as | Places of the pure ratio |
/// |---|---|---|
/// | `per_one = 100`, `scale = 12` | `66.666666666666` | 14 |
/// | `per_one = 10_000`, `scale = 12` | `6666.666666666666` | 16 |
/// | `per_one = 1`, `scale = 12` | `0.666666666666` | 12 |
///
/// It is a default, not a hard limit, exactly as for money:
/// `Quantity<Days>` is `Quantity<Days, DecimalAt<0>>` and cannot hold 1.5
/// days, but `Quantity<Days, Rational>` is writable for an intermediate, and
/// `round` and `rescale` cross from one to the other, with the natural scale
/// as the target when the type asks for it. A finer scale relative to the
/// natural one is `SubUnitScale<X>` (the form for code generic over units;
/// concrete code can write `DecimalAt<N>`). A unit declared `scale = any` has
/// no natural target: `Quantity<Percent>` is a floating decimal, and rounding
/// it takes an explicit scale. The scale does not interact with the algebra:
/// scaling by a numeric quantity always gives a `Rational`.
///
/// A currency is declared with `define_currency!`, never with this macro:
/// a currency must not implement [`NamedUnit`].
#[macro_export]
macro_rules! define_unit {
    (
        $(#[$attr:meta])*
        $vis:vis struct $name:ident;
        name = $unit_name:literal;
        $(per_one = $per_one:literal;)?
        scale = any;
    ) => {
        $crate::__define_unit_body! {
            $(#[$attr])*
            $vis struct $name;
            name = $unit_name;
            $(per_one = $per_one;)?
            scale = ();
        }
    };
    (
        $(#[$attr:meta])*
        $vis:vis struct $name:ident;
        name = $unit_name:literal;
        $(per_one = $per_one:literal;)?
        scale = $scale:literal;
    ) => {
        $crate::__define_unit_body! {
            $(#[$attr])*
            $vis struct $name;
            name = $unit_name;
            $(per_one = $per_one;)?
            scale = ($scale);
        }
    };
    ($($rest:tt)*) => {
        compile_error!("define_unit!: `scale` is required: `scale = <places>;` or `scale = any;`");
    };
}

/// The expansion of [`define_unit!`], once `scale` is read: `()` for
/// `scale = any`, `(N)` for `scale = N`.
#[macro_export]
#[doc(hidden)]
macro_rules! __define_unit_body {
    (
        $(#[$attr:meta])*
        $vis:vis struct $name:ident;
        name = $unit_name:literal;
        $(per_one = $per_one:literal;)?
        scale = ($($scale:literal)?);
    ) => {
        $(#[$attr])*
        #[derive(Clone, Copy, Debug)]
        #[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
        $vis struct $name;

        $crate::__static_unit!(
            $name,
            $crate::__define_unit_numeric!($($per_one)?)
            $(, $scale)?
        );

        impl $crate::StaticUnit for $name {
            const INSTANCE: Self = $name;

            #[cfg(creusot)]
            #[::creusot_std::macros::logic(open)]
            fn instance_log() -> Self {
                $name
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(result == Self::instance_log()))]
            fn instance() -> Self {
                $name
            }
        }

        impl $crate::NamedUnit for $name {
            const NAME: &'static str = $unit_name;
        }

        $(
            const _: () = assert!($per_one >= 1, "a unit cannot be zero per one");
        )?
        $(
            const _: () = assert!(
                $scale >= -38 && $scale <= 38,
                "a scale must lie in -38..=38"
            );
        )?
    };
}

/// The [`Unit::Numeric`] marker of [`define_unit!`]: `PerOne<N>` for
/// `per_one = N`, `NotNumeric` without it.
#[macro_export]
#[doc(hidden)]
macro_rules! __define_unit_numeric {
    () => {
        $crate::NotNumeric
    };
    ($per_one:literal) => {
        $crate::PerOne<$per_one>
    };
}

define_unit! {
    /// Hundredths: 80 percent is the number 0.8. A numeric unit
    /// (`PerOne<100>`): it contributes its value, 0.8, wherever a pure number
    /// does, and converts to and from a pure number explicitly and exactly
    /// (`try_into_ratio`, `try_with_unit`).
    pub struct Percent;
    name = "percent";
    per_one = 100;
    scale = any;
}

define_unit! {
    /// Ten-thousandths: 25 basis points is 0.25 [`Percent`].
    pub struct BasisPoints;
    name = "basis_points";
    per_one = 10_000;
    scale = any;
}

/// A unit that is a fixed number per one: `Unit::Numeric = PerOne<K>`, so
/// `PER_ONE` is `K` (100 for [`Percent`], 10 000 for [`BasisPoints`]).
/// It is a bound for signatures: cala implements it for every such unit, and
/// nobody implements it by hand. A numeric quantity may stand wherever a pure
/// number may, and has the exact conversions (`Quantity::try_with_unit`,
/// `Quantity::try_into_ratio`).
pub trait NumericUnit: Unit {
    /// How many of this unit make one. At least one: a `PerOne<0>` unit does
    /// not compile where it is used.
    const PER_ONE: u128;

    /// How many of this unit make one, in logic.
    #[cfg(creusot)]
    #[logic]
    fn per_one_log() -> creusot_std::logic::Int;

    /// [`PER_ONE`](NumericUnit::PER_ONE), as a function with a contract: the
    /// proofs read it here, since Creusot cannot expose a constant.
    #[cfg_attr(creusot, ensures(result@ == Self::per_one_log() && result@ >= 1))]
    fn per_one() -> u128;
}

impl<U: Unit<Numeric = PerOne<K>>, const K: u128> NumericUnit for U {
    // Opaque to proofs, as every constant with a compile-time check is; proofs
    // use `per_one`.
    #[cfg_attr(creusot, trusted)]
    const PER_ONE: u128 = {
        let () = PerOne::<K>::VALID;
        K
    };

    #[cfg(creusot)]
    #[logic(open)]
    fn per_one_log() -> creusot_std::logic::Int {
        pearlite! { if K@ < 1 { 1 } else { K@ } }
    }

    // As `AtScale::clamped`: the compile-time check makes the clamp
    // unreachable in a built program; proofs rely on the range.
    #[cfg_attr(creusot, ensures(result@ == Self::per_one_log() && result@ >= 1))]
    fn per_one() -> u128 {
        let () = PerOne::<K>::VALID;
        if K < 1 { 1 } else { K }
    }
}

/// A unit with a stored name: what serde and the schema write next to a
/// number (`{"number": "12.5", "unit": "percent"}`). Independent of
/// [`Unit::Numeric`]: a unit that is not numeric (a count of days) can
/// implement it and gets a stored form without gaining ratio arithmetic.
/// Declared with [`define_unit!`](crate::define_unit). Currencies and [`Per`] do not implement
/// it; they are written by code. **A currency must never implement it**: the
/// serde impl over `NamedUnit` would overlap the currency's own.
pub trait NamedUnit: StaticUnit {
    /// The name of the unit, as it is written next to a number
    /// (`"percent"`): lowercase, with `_` between words.
    const NAME: &'static str;
}

/// The unit `N` per unit `D`: the unit of a rate.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct Per<N: Unit, D: Unit>(pub N, pub D);

impl<N: Unit, D: Unit> Unit for Per<N, D> {
    type Numeric = NotNumeric;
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
