//! Multiplying and dividing: one name per operation, every result exact.
//!
//! - `checked_mul(factor)`, typed by the factor ([`Multiplier`]): a decimal
//!   times an integer stays the same decimal type; a decimal times a decimal
//!   is a `FixedPoint<AnyScale, S>` at the summed scale; anything with a
//!   [`Rational`] or a [`Share`] is a `Rational`. A quantity keeps its unit.
//! - `checked_div(divisor)`: always a `Rational`. On a quantity it is typed
//!   by its divisor ([`Divisor`]): by a pure number, or by a quantity of a
//!   numeric unit ([`NumericUnit`], whose value is a pure number), the unit
//!   is kept; by a quantity of the same other unit the result is a pure
//!   `Rational` (there is no "no unit" unit), `UnitMismatch` at run time
//!   when the units differ.
//! - A plain number takes the value of a numeric quantity as an operand
//!   ([`PureValue`]): `Rational::from(1u64).checked_add(spread)`. A quantity
//!   never takes a bare number in a sum:
//!
//! ```compile_fail
//! # use cala_units::{Percent, Rational};
//! let spread = Rational::from(1u64).of(Percent);
//! let _ = spread.checked_add(1u64);
//! ```
//! - `rate_per(base)`: the rate between two quantities of any units.
//! - `number.of(unit)`: a quantity, written in the order it is read.
//!
//! Nothing here rounds: a value that leaves a calculation is rounded in one
//! explicit step, with `round`.

// As in `rational`: `match` is written out so the proofs can attach to each arm.
#![allow(clippy::manual_map, clippy::question_mark)]

use crate::{
    AnyScale, DivRejection, DivisionByZero, FixedPoint, Join, NotNumeric, NumericUnit, OpenScale,
    Overflow, Per, PerOne, Quantity, QuantityDivRejection, QuantityRejection, QuantitySubRejection,
    Rational, Scale, ScaleRejection, Share, Sign, Signed, SubRejection, Unit, UnitMismatch,
    Unsigned,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::macros::*;

mod sealed {
    pub trait Sealed {}
    impl<S: crate::Sign> Sealed for crate::Rational<S> {}
    impl<Sc: crate::Scale, S: crate::Sign> Sealed for crate::FixedPoint<Sc, S> {}
    impl Sealed for crate::Share {}
    impl Sealed for u64 {}
    impl Sealed for i64 {}
}

/// A pure number: anything with an exact rational value and no unit. A
/// [`Rational`], a [`FixedPoint`], a [`Share`] and one integer type per sign
/// are pure numbers; its value is a [`Rational`] of the sign `S`. It is what
/// a rational is added to, multiplied by and divided by, and what a quantity
/// is multiplied by ([`Multiplier`]) and divided by ([`Divisor`]).
///
/// The integer of an unsigned value is `u64`, that of a signed value `i64`,
/// and there is no other, so an unsuffixed literal infers. A negative
/// literal needs a signed value: switch an unsigned amount with
/// `to_signed()` first. Another width is converted explicitly
/// (`u64::from(n)`, `i64::from(n)`, or `Rational::from(n)`).
///
/// ```
/// use cala_units::{currencies::Usd, Money};
/// let amount = Money::<Usd>::from_minor(100);
/// let tripled = amount.checked_mul(3).unwrap();
/// assert_eq!(tripled, Money::<Usd>::from_minor(300));
/// let third = amount.checked_div(3).unwrap();
/// assert_eq!(third.number().den(), 3);
/// let negative = amount.to_signed().checked_mul(-3).unwrap();
/// assert!(negative.number().is_negative());
/// let positive = amount.to_signed().checked_mul(3).unwrap();
/// assert!(!positive.number().is_negative());
/// ```
///
/// An unsigned amount does not take a negative integer:
///
/// ```compile_fail
/// use cala_units::{currencies::Usd, Money};
/// let _ = Money::<Usd>::from_minor(100).checked_mul(-3);
/// ```
///
/// nor an integer of another type:
///
/// ```compile_fail
/// use cala_units::{currencies::Usd, Money};
/// let _ = Money::<Usd>::from_minor(100).checked_mul(3u8);
/// ```
pub trait Number<S: Sign>: sealed::Sealed + Copy {
    /// Whether `e` is the exact value of this number, in logic.
    #[cfg(creusot)]
    #[logic]
    fn is_value_log(self, e: Rational<S>) -> bool;

    /// The exact value, in lowest terms. Cannot fail. (On a [`FixedPoint`] and
    /// a [`Share`] the inherent `to_rational` is the same value.)
    #[cfg_attr(creusot, ensures(self.is_value_log(result)))]
    fn to_rational(self) -> Rational<S>;
}

impl<S: Sign> Number<S> for Rational<S> {
    #[cfg(creusot)]
    #[logic(open)]
    fn is_value_log(self, e: Rational<S>) -> bool {
        e == self
    }

    #[cfg_attr(creusot, ensures(self.is_value_log(result)))]
    fn to_rational(self) -> Rational<S> {
        self
    }
}

impl<Sc: Scale, S: Sign> Number<S> for FixedPoint<Sc, S> {
    #[cfg(creusot)]
    #[logic(open)]
    fn is_value_log(self, e: Rational<S>) -> bool {
        pearlite! { e.snum_log() * pow10_spec(38) == self.value38() * e.den_log() }
    }

    #[cfg_attr(creusot, ensures(self.is_value_log(result)))]
    fn to_rational(self) -> Rational<S> {
        Rational::from(self)
    }
}

impl Number<Unsigned> for Share {
    #[cfg(creusot)]
    #[logic(open)]
    fn is_value_log(self, e: Rational<Unsigned>) -> bool {
        pearlite! { e.num_log() * self.den_log() == self.num_log() * e.den_log() }
    }

    #[cfg_attr(creusot, ensures(self.is_value_log(result)))]
    fn to_rational(self) -> Rational<Unsigned> {
        Rational::from(self)
    }
}

// The integers: `u64` for `Unsigned` only and `i64` for `Signed` only, so
// each sign has exactly one integer candidate and an unsuffixed literal
// infers. One proved core, `int::int_rational`.
macro_rules! integer_number {
    ($sign:ty, $g:tt, $($t:ty),*) => {$(
        integer_number!(@one $sign, $g, $t);
    )*};
    (@one $sign:ty, [$($generics:tt)*], $t:ty) => {
impl<$($generics)*> Number<$sign> for $t {
    #[cfg(creusot)]
    #[logic(open)]
    fn is_value_log(self, e: Rational<$sign>) -> bool {
        pearlite! { e.snum_log() == self@ && e.den_log() == 1 }
    }

    #[cfg_attr(creusot, ensures(self.is_value_log(result)))]
    fn to_rational(self) -> Rational<$sign> {
        crate::int::int_rational(self)
    }
}
    };
}

integer_number!(Unsigned, [], u64);
integer_number!(Signed, [], i64);

mod value_sealed {
    pub trait Sealed {}
    impl<T: super::sealed::Sealed> Sealed for T {}
    impl<V: crate::Unit, M> Sealed for crate::Quantity<V, M> {}
}

/// What a pure number is added to, subtracted from and divided by: any pure
/// [`Number`], or a quantity of a numeric unit ([`NumericUnit`]), which
/// stands for its value (80 % is 0.8). A number's value is always a
/// [`Rational`]; a numeric quantity's value is its count over
/// [`NumericUnit::PER_ONE`], which can overflow, so the value is fallible
/// (`try_value`) and every operation that takes a `PureValue` can fail with
/// `Overflow` for that reason too.
///
/// ```
/// use cala_units::{Percent, Rational};
/// let spread = Rational::from(1u64).checked_div(2u64).unwrap().of(Percent); // 0.5 %
/// let markup = Rational::from(1u64).checked_add(spread).unwrap();
/// assert_eq!(markup, Rational::try_new(201, 200).unwrap());
/// ```
pub trait PureValue<S: Sign>: value_sealed::Sealed + Copy {
    /// Whether `e` is the exact value of this operand, in logic.
    #[cfg(creusot)]
    #[logic]
    fn pure_value_log(self, e: Rational<S>) -> bool;

    /// Whether the exact value does not fit a [`Rational`] as computed, in
    /// logic. Never for a pure number.
    #[cfg(creusot)]
    #[logic]
    fn value_overflows_log(self) -> bool;

    /// The exact value, in lowest terms; `Overflow` for a numeric quantity
    /// whose count over `PER_ONE` does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(v) => self.pure_value_log(v),
        Err(_) => self.value_overflows_log(),
    }))]
    fn try_value(self) -> Result<Rational<S>, Overflow>;
}

impl<S: Sign, F: Number<S>> PureValue<S> for F {
    #[cfg(creusot)]
    #[logic(open)]
    fn pure_value_log(self, e: Rational<S>) -> bool {
        self.is_value_log(e)
    }

    #[cfg(creusot)]
    #[logic(open)]
    fn value_overflows_log(self) -> bool {
        false
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(v) => self.pure_value_log(v),
        Err(_) => self.value_overflows_log(),
    }))]
    fn try_value(self) -> Result<Rational<S>, Overflow> {
        Ok(self.to_rational())
    }
}

impl<S: Sign, V: NumericUnit, M: Number<S>> PureValue<S> for Quantity<V, M> {
    /// The value is the count over `PER_ONE`: `e * K == count`.
    #[cfg(creusot)]
    #[logic(open)]
    fn pure_value_log(self, e: Rational<S>) -> bool {
        pearlite! {
            exists<c: Rational<S>> self.number_log().is_value_log(c)
                && e.snum_log() * (c.den_log() * V::per_one_log()) == c.snum_log() * e.den_log()
        }
    }

    #[cfg(creusot)]
    #[logic(open)]
    fn value_overflows_log(self) -> bool {
        pearlite! {
            exists<c: Rational<S>> self.number_log().is_value_log(c)
                && crate::mul_overflows(c.num_log(), c.den_log(), 1, V::per_one_log())
        }
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(v) => self.pure_value_log(v),
        Err(_) => self.value_overflows_log(),
    }))]
    fn try_value(self) -> Result<Rational<S>, Overflow> {
        self.try_into_ratio::<S>()
    }
}

/// What a quantity `Quantity<U, N>` can be divided by, and what that gives:
/// a pure number (a [`Rational`], a [`FixedPoint`] or an integer) or a
/// quantity of a numeric unit keeps the unit, a quantity of the same other
/// unit gives a [`Rational`] with no unit. The result is always exact.
pub trait Divisor<U: Unit, N, S: Sign>: Copy {
    /// The quotient.
    type Output;
    /// Why the division can fail.
    type Rejection;

    /// Whether `result` is the outcome of `dividend / self`, in logic.
    #[cfg(creusot)]
    #[logic]
    fn quotient_log(
        self,
        dividend: Quantity<U, N>,
        result: Result<Self::Output, Self::Rejection>,
    ) -> bool;

    /// `dividend / self`.
    #[cfg_attr(creusot, ensures(self.quotient_log(dividend, result)))]
    fn divide(self, dividend: Quantity<U, N>) -> Result<Self::Output, Self::Rejection>;
}

macro_rules! number_divisor {
    ($ty:ty, $sign:ty, [$($generics:tt)*]) => {
impl<U: Unit, N: Number<$sign>, $($generics)*> Divisor<U, N, $sign> for $ty {
    type Output = Quantity<U, Rational<$sign>>;
    type Rejection = DivRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn quotient_log(
        self,
        dividend: Quantity<U, N>,
        result: Result<Quantity<U, Rational<$sign>>, DivRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => r.unit_log() == dividend.unit_log()
                    && exists<a: Rational<$sign>, b: Rational<$sign>>
                        dividend.number_log().is_value_log(a)
                        && self.is_value_log(b)
                        && r.number_log().snum_log() * (a.den_log() * b.snum_log())
                            == (a.snum_log() * b.den_log()) * r.number_log().den_log(),
                Err(DivRejection::DivisionByZero(_)) =>
                    exists<b: Rational<$sign>> self.is_value_log(b) && b.num_log() == 0,
                Err(DivRejection::Overflow(_)) =>
                    exists<b: Rational<$sign>> self.is_value_log(b) && b.num_log() != 0,
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.quotient_log(dividend, result)))]
    fn divide(
        self,
        dividend: Quantity<U, N>,
    ) -> Result<Quantity<U, Rational<$sign>>, DivRejection> {
        let a = dividend.number().to_rational();
        // By the trait: a decimal's inherent `to_rational` has the same value.
        let b = Number::<$sign>::to_rational(self);
        match a.div_core(b) {
            Ok(number) => Ok(Quantity::pair(number, dividend.unit())),
            Err(e) => Err(e),
        }
    }
}
    };
}

number_divisor!(Rational<S>, S, [S: Sign]);
number_divisor!(FixedPoint<Sc, S>, S, [Sc: Scale, S: Sign]);
// `u64` divides an unsigned quantity, `i64` a signed one.
number_divisor!(u64, Unsigned, []);
number_divisor!(i64, Signed, []);

/// Dividing a quantity of the unit `Self` by a quantity of the unit `V`,
/// keyed on `V`'s [`Unit::Numeric`] marker (`Marker`). It is the one place
/// the two rules live, so that [`Divisor`] has a single impl for a quantity
/// divisor; the marker keeps the two impls here disjoint, which two blanket
/// impls on `V` itself could not be on stable Rust.
///
/// - `V` not numeric: only `V` itself divides, and the units cancel to a
///   pure [`Rational`] (`UnitMismatch` at run time when they differ).
/// - `V` numeric (`PerOne<K>`): any unit divides. The divisor contributes its
///   value (the count over `K`), the dividend's unit is kept, and the number
///   is a [`Rational`] whatever the operand numbers are.
///
/// Not implemented outside the crate.
#[doc(hidden)]
pub trait DividedBy<V: Unit, Marker, N, M, S: Sign>: Unit {
    /// The quotient.
    type Output;
    /// Why the division can fail.
    type Rejection;

    /// Whether `result` is the outcome of `dividend / divisor`, in logic.
    #[cfg(creusot)]
    #[logic]
    fn quotient_log(
        dividend: Quantity<Self, N>,
        divisor: Quantity<V, M>,
        result: Result<Self::Output, Self::Rejection>,
    ) -> bool;

    /// `dividend / divisor`.
    #[cfg_attr(creusot, ensures(Self::quotient_log(dividend, divisor, result)))]
    fn divide_by(
        dividend: Quantity<Self, N>,
        divisor: Quantity<V, M>,
    ) -> Result<Self::Output, Self::Rejection>;
}

// `V` is not numeric: only `V` divides `V`, and the units cancel.
impl<V: Unit<Numeric = NotNumeric>, S: Sign, N: Number<S>, M: Number<S>>
    DividedBy<V, NotNumeric, N, M, S> for V
{
    type Output = Rational<S>;
    type Rejection = QuantityDivRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn quotient_log(
        dividend: Quantity<V, N>,
        divisor: Quantity<V, M>,
        result: Result<Rational<S>, QuantityDivRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => dividend.unit_log().same_log(divisor.unit_log())
                    && exists<a: Rational<S>, b: Rational<S>> dividend.number_log().is_value_log(a)
                        && divisor.number_log().is_value_log(b)
                        && r.snum_log() * (a.den_log() * b.snum_log())
                            == (a.snum_log() * b.den_log()) * r.den_log(),
                Err(QuantityDivRejection::UnitMismatch(_)) =>
                    !dividend.unit_log().same_log(divisor.unit_log()),
                Err(QuantityDivRejection::DivisionByZero(_)) =>
                    dividend.unit_log().same_log(divisor.unit_log())
                    && exists<b: Rational<S>> divisor.number_log().is_value_log(b)
                        && b.num_log() == 0,
                Err(QuantityDivRejection::Overflow(_)) =>
                    dividend.unit_log().same_log(divisor.unit_log())
                    && exists<b: Rational<S>> divisor.number_log().is_value_log(b)
                        && b.num_log() != 0,
            }
        }
    }

    #[cfg_attr(creusot, ensures(Self::quotient_log(dividend, divisor, result)))]
    fn divide_by(
        dividend: Quantity<V, N>,
        divisor: Quantity<V, M>,
    ) -> Result<Rational<S>, QuantityDivRejection> {
        if !dividend.unit().same_unit(divisor.unit()) {
            return Err(QuantityDivRejection::UnitMismatch(UnitMismatch));
        }
        let a = dividend.number().to_rational();
        let b = divisor.number().to_rational();
        match a.div_core(b) {
            Ok(number) => Ok(number),
            Err(DivRejection::DivisionByZero(e)) => Err(QuantityDivRejection::DivisionByZero(e)),
            Err(DivRejection::Overflow(e)) => Err(QuantityDivRejection::Overflow(e)),
        }
    }
}

// `V` is numeric: any unit divides. The value of the divisor is its count
// over `K`, so `a / (b / K)` is `a * K / b`.
impl<U: Unit, V: Unit<Numeric = PerOne<K>>, const K: u128, S: Sign, N: Number<S>, M: Number<S>>
    DividedBy<V, PerOne<K>, N, M, S> for U
{
    type Output = Quantity<U, Rational<S>>;
    type Rejection = DivRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn quotient_log(
        dividend: Quantity<U, N>,
        divisor: Quantity<V, M>,
        result: Result<Quantity<U, Rational<S>>, DivRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => r.unit_log() == dividend.unit_log()
                    && exists<a: Rational<S>, b: Rational<S>> dividend.number_log().is_value_log(a)
                        && divisor.number_log().is_value_log(b)
                        && r.number_log().snum_log() * (a.den_log() * b.snum_log())
                            == (a.snum_log() * V::per_one_log() * b.den_log())
                                * r.number_log().den_log(),
                Err(DivRejection::DivisionByZero(_)) =>
                    exists<b: Rational<S>> divisor.number_log().is_value_log(b)
                        && b.num_log() == 0,
                Err(DivRejection::Overflow(_)) =>
                    exists<b: Rational<S>> divisor.number_log().is_value_log(b)
                        && b.num_log() != 0,
            }
        }
    }

    #[cfg_attr(creusot, ensures(Self::quotient_log(dividend, divisor, result)))]
    fn divide_by(
        dividend: Quantity<U, N>,
        divisor: Quantity<V, M>,
    ) -> Result<Quantity<U, Rational<S>>, DivRejection> {
        let a = dividend.number().to_rational();
        let b = divisor.number().to_rational();
        // Zero first: a zero divisor is `DivisionByZero`, never the overflow
        // of the scaled dividend.
        if b.is_zero() {
            return Err(DivRejection::DivisionByZero(DivisionByZero));
        }
        let k = Rational::<S>::from(V::per_one());
        match a.mul_core(k) {
            Ok(scaled) => match scaled.div_core(b) {
                Ok(number) => {
                    // `scaled = a * K`, `number = scaled / b`, so
                    // `number * (a * b.snum) == a.snum * K * b.den * number.den`:
                    // multiply the goal by `scaled.den` and cancel it.
                    proof_assert!({
                        scaled.lemma_invariant();
                        scaled.den_log() >= 1
                    });
                    proof_assert!(k.snum_log() == V::per_one_log() && k.den_log() == 1);
                    proof_assert!(
                        scaled.snum_log() * a.den_log()
                            == (a.snum_log() * V::per_one_log()) * scaled.den_log()
                    );
                    proof_assert!(
                        (number.snum_log() * (a.den_log() * b.snum_log())) * scaled.den_log()
                            == ((scaled.snum_log() * b.den_log()) * number.den_log()) * a.den_log()
                    );
                    proof_assert!(
                        ((scaled.snum_log() * b.den_log()) * number.den_log()) * a.den_log()
                            == (((a.snum_log() * V::per_one_log()) * b.den_log())
                                * number.den_log())
                                * scaled.den_log()
                    );
                    proof_assert!({
                        lemma_scale_cmp(
                            number.snum_log() * (a.den_log() * b.snum_log()),
                            ((a.snum_log() * V::per_one_log()) * b.den_log()) * number.den_log(),
                            scaled.den_log(),
                        );
                        number.snum_log() * (a.den_log() * b.snum_log())
                            == (a.snum_log() * V::per_one_log() * b.den_log()) * number.den_log()
                    });
                    Ok(Quantity::pair(number, dividend.unit()))
                }
                Err(e) => Err(e),
            },
            Err(e) => Err(DivRejection::Overflow(e)),
        }
    }
}

// The divisor is a rate, so much `Q` per `B`: an amount of `Q` divided by it
// is the amount of `B` it buys. The rate's quote must be the dividend's unit
// (`UnitMismatch` at run time otherwise).
impl<Q: Unit, B: Unit, S: Sign, N: Number<S>> DividedBy<Per<Q, B>, NotNumeric, N, Rational<S>, S>
    for Q
{
    type Output = Quantity<B, Rational<S>>;
    type Rejection = QuantityDivRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn quotient_log(
        dividend: Quantity<Q, N>,
        divisor: Quantity<Per<Q, B>, Rational<S>>,
        result: Result<Quantity<B, Rational<S>>, QuantityDivRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => divisor.unit_log().0.same_log(dividend.unit_log())
                    && r.unit_log() == divisor.unit_log().1
                    && exists<a: Rational<S>> dividend.number_log().is_value_log(a)
                        && r.number_log().snum_log()
                            * (a.den_log() * divisor.number_log().snum_log())
                            == (a.snum_log() * divisor.number_log().den_log())
                                * r.number_log().den_log(),
                Err(QuantityDivRejection::UnitMismatch(_)) =>
                    !divisor.unit_log().0.same_log(dividend.unit_log()),
                Err(QuantityDivRejection::DivisionByZero(_)) =>
                    divisor.unit_log().0.same_log(dividend.unit_log())
                    && divisor.number_log().num_log() == 0,
                Err(QuantityDivRejection::Overflow(_)) =>
                    divisor.unit_log().0.same_log(dividend.unit_log())
                    && divisor.number_log().num_log() != 0,
            }
        }
    }

    #[cfg_attr(creusot, ensures(Self::quotient_log(dividend, divisor, result)))]
    fn divide_by(
        dividend: Quantity<Q, N>,
        divisor: Quantity<Per<Q, B>, Rational<S>>,
    ) -> Result<Quantity<B, Rational<S>>, QuantityDivRejection> {
        let unit = divisor.unit();
        if !unit.0.same_unit(dividend.unit()) {
            return Err(QuantityDivRejection::UnitMismatch(UnitMismatch));
        }
        let a = dividend.number().to_rational();
        match a.div_core(divisor.number()) {
            Ok(number) => Ok(Quantity::pair(number, unit.1)),
            Err(DivRejection::DivisionByZero(e)) => Err(QuantityDivRejection::DivisionByZero(e)),
            Err(DivRejection::Overflow(e)) => Err(QuantityDivRejection::Overflow(e)),
        }
    }
}

// The divisor is a rate whose number is a decimal, as a stored rate is: the
// same division on the exact value of the rate.
impl<Q: Unit, B: Unit, S: Sign, N: Number<S>, Sc: Scale>
    DividedBy<Per<Q, B>, NotNumeric, N, FixedPoint<Sc, S>, S> for Q
{
    type Output = Quantity<B, Rational<S>>;
    type Rejection = QuantityDivRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn quotient_log(
        dividend: Quantity<Q, N>,
        divisor: Quantity<Per<Q, B>, FixedPoint<Sc, S>>,
        result: Result<Quantity<B, Rational<S>>, QuantityDivRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => divisor.unit_log().0.same_log(dividend.unit_log())
                    && r.unit_log() == divisor.unit_log().1
                    && exists<a: Rational<S>, b: Rational<S>>
                        dividend.number_log().is_value_log(a)
                        && divisor.number_log().is_value_log(b)
                        && r.number_log().snum_log() * (a.den_log() * b.snum_log())
                            == (a.snum_log() * b.den_log()) * r.number_log().den_log(),
                Err(QuantityDivRejection::UnitMismatch(_)) =>
                    !divisor.unit_log().0.same_log(dividend.unit_log()),
                Err(QuantityDivRejection::DivisionByZero(_)) =>
                    divisor.unit_log().0.same_log(dividend.unit_log())
                    && divisor.number_log().value38() == 0,
                Err(QuantityDivRejection::Overflow(_)) =>
                    divisor.unit_log().0.same_log(dividend.unit_log())
                    && divisor.number_log().value38() != 0,
            }
        }
    }

    #[cfg_attr(creusot, ensures(Self::quotient_log(dividend, divisor, result)))]
    fn divide_by(
        dividend: Quantity<Q, N>,
        divisor: Quantity<Per<Q, B>, FixedPoint<Sc, S>>,
    ) -> Result<Quantity<B, Rational<S>>, QuantityDivRejection> {
        let rate = divisor.with_rational_number();
        proof_assert!(rate.unit_log() == divisor.unit_log());
        proof_assert!(divisor.number_log().is_value_log(rate.number_log()));
        // The rate is zero exactly when its decimal is.
        #[cfg(creusot)]
        let b = rate.number();
        proof_assert!({
            b.lemma_invariant();
            b == rate.number_log() && b.den_log() >= 1
        });
        proof_assert!(pow10_spec(38) > 0);
        proof_assert!((rate.number_log().num_log() == 0) == (divisor.number_log().value38() == 0));
        <Q as DividedBy<Per<Q, B>, NotNumeric, N, Rational<S>, S>>::divide_by(dividend, rate)
    }
}

impl<U, V, S: Sign, N: Number<S>, M: Number<S>> Divisor<U, N, S> for Quantity<V, M>
where
    U: Unit + DividedBy<V, <V as Unit>::Numeric, N, M, S>,
    V: Unit,
{
    type Output = <U as DividedBy<V, <V as Unit>::Numeric, N, M, S>>::Output;
    type Rejection = <U as DividedBy<V, <V as Unit>::Numeric, N, M, S>>::Rejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn quotient_log(
        self,
        dividend: Quantity<U, N>,
        result: Result<Self::Output, Self::Rejection>,
    ) -> bool {
        U::quotient_log(dividend, self, result)
    }

    #[cfg_attr(creusot, ensures(self.quotient_log(dividend, result)))]
    fn divide(self, dividend: Quantity<U, N>) -> Result<Self::Output, Self::Rejection> {
        U::divide_by(dividend, self)
    }
}

// ----------------------------------------------------------- pure numbers
//
// The same operations on numbers with no unit. Each takes any pure number
// ([`Number`]) and composes the proved cores of `rational.rs`; the result is a
// `Rational`, lossless, and the only failure is `Overflow` (plus division by
// zero, and `Negative` for an unsigned difference).

impl<S: Sign> Rational<S> {
    /// `self * factor`, exact, in lowest terms, for any pure number; common
    /// factors are cancelled first. `Overflow` exactly when the cancelled
    /// product does not fit (`Multiplier::product_log`).
    #[cfg_attr(creusot, ensures(factor.product_log(self, result)))]
    pub fn checked_mul<F: Multiplier<Rational<S>>>(
        self,
        factor: F,
    ) -> Result<F::Product, F::Rejection> {
        factor.mul_into(self)
    }

    /// This number of `unit`: `Rational::try_new(1, 3)?.of(Usd)`.
    #[cfg_attr(creusot, ensures(result.number_log() == self && result.unit_log() == unit))]
    pub fn of<U: Unit>(self, unit: U) -> Quantity<U, Self> {
        Quantity::new(self, unit)
    }

    /// `self / divisor`, exact, in lowest terms, for any pure number or
    /// numeric quantity ([`PureValue`]). `DivisionByZero` exactly when the
    /// divisor is zero, `Overflow` when the quotient overflows (or a numeric
    /// divisor's value does).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<b: Rational<S>> divisor.pure_value_log(b)
            && r.snum_log() * (self.den_log() * b.snum_log())
                == (self.snum_log() * b.den_log()) * r.den_log(),
        Err(DivRejection::DivisionByZero(_)) =>
            exists<b: Rational<S>> divisor.pure_value_log(b) && b.num_log() == 0,
        Err(DivRejection::Overflow(_)) => divisor.value_overflows_log()
            || exists<b: Rational<S>> divisor.pure_value_log(b) && b.num_log() != 0,
    }))]
    pub fn checked_div<F: PureValue<S>>(self, divisor: F) -> Result<Rational<S>, DivRejection> {
        match divisor.try_value() {
            Ok(b) => self.div_core(b),
            Err(e) => Err(DivRejection::Overflow(e)),
        }
    }

    /// `self + other`, exact, in lowest terms, for any pure number (a
    /// decimal, a rational or an integer) or numeric quantity (`1 + 0.5 %`
    /// is `201/200`). `Overflow` exactly when `sum_overflows` for the two
    /// exact values, or a numeric operand's value overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<b: Rational<S>> other.pure_value_log(b)
            && r.snum_log() * (self.den_log() * b.den_log())
                == (self.snum_log() * b.den_log() + b.snum_log() * self.den_log()) * r.den_log(),
        Err(_) => other.value_overflows_log()
            || exists<b: Rational<S>> other.pure_value_log(b)
                && crate::sum_overflows(self.num_log(), self.den_log(), b.num_log(), b.den_log(),
                    self.negative_log() == b.negative_log()),
    }))]
    pub fn checked_add<F: PureValue<S>>(self, other: F) -> Result<Rational<S>, Overflow> {
        match other.try_value() {
            Ok(b) => self.add_core(b),
            Err(e) => Err(e),
        }
    }
}

impl Rational<Unsigned> {
    /// `self - other`, exact, for any pure number or numeric quantity.
    /// `Negative` exactly when `other > self` (and nothing overflows),
    /// `Overflow` exactly when `sum_overflows` or a numeric operand's value
    /// overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<b: Rational<Unsigned>> other.pure_value_log(b)
            && r.num_log() * (self.den_log() * b.den_log())
                == (self.num_log() * b.den_log() - b.num_log() * self.den_log()) * r.den_log(),
        Err(SubRejection::Overflow(_)) => other.value_overflows_log()
            || exists<b: Rational<Unsigned>> other.pure_value_log(b)
                && crate::sum_overflows(self.num_log(), self.den_log(), b.num_log(), b.den_log(),
                    false),
        Err(SubRejection::Negative(_)) => exists<b: Rational<Unsigned>> other.pure_value_log(b)
            && self.num_log() * b.den_log() < b.num_log() * self.den_log(),
    }))]
    pub fn checked_sub<F: PureValue<Unsigned>>(
        self,
        other: F,
    ) -> Result<Rational<Unsigned>, SubRejection> {
        match other.try_value() {
            Ok(b) => self.sub_core(b),
            Err(e) => Err(SubRejection::Overflow(e)),
        }
    }

    /// `self - other` as a signed value, exact, for any pure number or
    /// numeric quantity.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<b: Rational<Unsigned>> other.pure_value_log(b)
            && r.snum_log() * (self.den_log() * b.den_log())
                == (self.num_log() * b.den_log() - b.num_log() * self.den_log()) * r.den_log(),
        // Subtracting zero adds magnitudes; anything else takes the
        // difference.
        Err(_) => other.value_overflows_log()
            || exists<b: Rational<Unsigned>> other.pure_value_log(b)
                && crate::sum_overflows(self.num_log(), self.den_log(), b.num_log(), b.den_log(),
                    b.num_log() == 0),
    }))]
    // Takes the unsigned numbers only (`u64` among the integers): to
    // subtract a signed integer, `Rational::<Signed>::from(self)` first.
    pub fn signed_sub<F: PureValue<Unsigned>>(
        self,
        other: F,
    ) -> Result<Rational<Signed>, Overflow> {
        let b = match other.try_value() {
            Ok(b) => b,
            Err(e) => return Err(e),
        };
        let (sa, sb) = (Rational::<Signed>::from(self), Rational::<Signed>::from(b));
        proof_assert!(sa.snum_log() == self.num_log() && sb.snum_log() == b.num_log());
        proof_assert!({
            sa.lemma_invariant();
            sb.lemma_invariant();
            !sa.negative_log() && !sb.negative_log()
        });
        sa.sub_signed_core(sb)
    }

    /// `self - other`, or zero when `other` is larger, exact, for any pure
    /// number or numeric quantity.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<b: Rational<Unsigned>> other.pure_value_log(b)
            && if self.num_log() * b.den_log() >= b.num_log() * self.den_log() {
                r.num_log() * (self.den_log() * b.den_log())
                    == (self.num_log() * b.den_log() - b.num_log() * self.den_log()) * r.den_log()
            } else {
                r.num_log() == 0
            },
        Err(_) => other.value_overflows_log()
            || exists<b: Rational<Unsigned>> other.pure_value_log(b)
                && crate::sum_overflows(self.num_log(), self.den_log(), b.num_log(), b.den_log(),
                    false),
    }))]
    pub fn saturating_sub<F: PureValue<Unsigned>>(
        self,
        other: F,
    ) -> Result<Rational<Unsigned>, Overflow> {
        let b = match other.try_value() {
            Ok(b) => b,
            Err(e) => return Err(e),
        };
        match self.sub_core(b) {
            Ok(r) => Ok(r),
            Err(SubRejection::Negative(_)) => Ok(Rational::from(0u128)),
            Err(SubRejection::Overflow(e)) => Err(e),
        }
    }
}

impl Rational<Signed> {
    /// `self - other`, exact, for any pure number or numeric quantity: the
    /// sum with `-other`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<b: Rational<Signed>> other.pure_value_log(b)
            && r.snum_log() * (self.den_log() * b.den_log())
                == (self.snum_log() * b.den_log() - b.snum_log() * self.den_log()) * r.den_log(),
        // The magnitudes add when `self` and `-other` have the same sign.
        Err(_) => other.value_overflows_log()
            || exists<b: Rational<Signed>> other.pure_value_log(b)
                && crate::sum_overflows(self.num_log(), self.den_log(), b.num_log(), b.den_log(),
                    self.negative_log() == (!b.negative_log() && b.num_log() != 0)),
    }))]
    pub fn checked_sub<F: PureValue<Signed>>(self, other: F) -> Result<Rational<Signed>, Overflow> {
        match other.try_value() {
            Ok(b) => self.sub_signed_core(b),
            Err(e) => Err(e),
        }
    }
}

impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// `self * factor`, exact, typed by the factor ([`Multiplier`]): by an
    /// integer the same decimal type; by a decimal a
    /// `FixedPoint<AnyScale, S>` at the summed scale; by a [`Rational`]
    /// or a [`Share`] a `Rational`.
    #[cfg_attr(creusot, ensures(factor.product_log(self, result)))]
    pub fn checked_mul<F: Multiplier<FixedPoint<Sc, S>>>(
        self,
        factor: F,
    ) -> Result<F::Product, F::Rejection> {
        factor.mul_into(self)
    }

    /// `self / divisor`, exact, in lowest terms, for any pure number or
    /// numeric quantity. `DivisionByZero` exactly when the divisor is zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<a: Rational<S>, b: Rational<S>> self.is_value_log(a)
            && divisor.pure_value_log(b)
            && r.snum_log() * (a.den_log() * b.snum_log())
                == (a.snum_log() * b.den_log()) * r.den_log(),
        Err(DivRejection::DivisionByZero(_)) =>
            exists<b: Rational<S>> divisor.pure_value_log(b) && b.num_log() == 0,
        Err(DivRejection::Overflow(_)) => divisor.value_overflows_log()
            || exists<b: Rational<S>> divisor.pure_value_log(b) && b.num_log() != 0,
    }))]
    pub fn checked_div<F: PureValue<S>>(self, divisor: F) -> Result<Rational<S>, DivRejection> {
        match divisor.try_value() {
            Ok(b) => Rational::from(self).div_core(b),
            Err(e) => Err(DivRejection::Overflow(e)),
        }
    }
}

// ------------------------------------------------- exact quantities: sums
//
// An exact quantity plus or minus a quantity of the same unit in any number
// form (decimal or rational) is exact. `UnitMismatch` exactly when the units
// differ.

impl<U: Unit, S: Sign> Quantity<U, Rational<S>> {
    /// `self + other`, exact; `other` in any number form. `UnitMismatch`
    /// exactly when the units differ, otherwise as [`Rational::checked_add`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log()) && r.unit_log() == self.unit_log()
            && exists<b: Rational<S>> other.number_log().is_value_log(b)
            && r.number_log().snum_log() * (self.number_log().den_log() * b.den_log())
                == (self.number_log().snum_log() * b.den_log()
                    + b.snum_log() * self.number_log().den_log()) * r.number_log().den_log(),
        Err(QuantityRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(QuantityRejection::Overflow(_)) => self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn checked_add<M: Number<S>>(
        self,
        other: Quantity<U, M>,
    ) -> Result<Self, QuantityRejection> {
        if !self.unit().same_unit(other.unit()) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number().add_core(other.number().to_rational()) {
            Ok(number) => Ok(Quantity::pair(number, self.unit())),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }
}

impl<U: Unit> Quantity<U, Rational<Unsigned>> {
    /// `self - other`, exact; `other` in any number form. `UnitMismatch`
    /// exactly when the units differ; `Negative` when `other` is larger.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log()) && r.unit_log() == self.unit_log()
            && exists<b: Rational<Unsigned>> other.number_log().is_value_log(b)
            && r.number_log().num_log() * (self.number_log().den_log() * b.den_log())
                == (self.number_log().num_log() * b.den_log()
                    - b.num_log() * self.number_log().den_log()) * r.number_log().den_log(),
        Err(QuantitySubRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(_) => self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn checked_sub<M: Number<Unsigned>>(
        self,
        other: Quantity<U, M>,
    ) -> Result<Self, QuantitySubRejection> {
        if !self.unit().same_unit(other.unit()) {
            return Err(QuantitySubRejection::UnitMismatch(UnitMismatch));
        }
        match self.number().sub_core(other.number().to_rational()) {
            Ok(number) => Ok(Quantity::pair(number, self.unit())),
            Err(SubRejection::Negative(e)) => Err(QuantitySubRejection::Negative(e)),
            Err(SubRejection::Overflow(e)) => Err(QuantitySubRejection::Overflow(e)),
        }
    }

    /// `self - other` as a signed exact quantity; `other` in any number form.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log()) && r.unit_log() == self.unit_log(),
        Err(QuantityRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(QuantityRejection::Overflow(_)) => self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn signed_sub<M: Number<Unsigned>>(
        self,
        other: Quantity<U, M>,
    ) -> Result<Quantity<U, Rational<Signed>>, QuantityRejection> {
        if !self.unit().same_unit(other.unit()) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number().signed_sub(other.number()) {
            Ok(number) => Ok(Quantity::pair(number, self.unit())),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }

    /// `self - other`, or zero when `other` is larger, exact; `other` in any
    /// number form.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log()) && r.unit_log() == self.unit_log(),
        Err(QuantityRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(QuantityRejection::Overflow(_)) => self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn saturating_sub<M: Number<Unsigned>>(
        self,
        other: Quantity<U, M>,
    ) -> Result<Self, QuantityRejection> {
        if !self.unit().same_unit(other.unit()) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number().saturating_sub(other.number()) {
            Ok(number) => Ok(Quantity::pair(number, self.unit())),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }
}

impl<U: Unit> Quantity<U, Rational<Signed>> {
    /// `self - other`, exact; `other` in any number form.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log()) && r.unit_log() == self.unit_log()
            && exists<b: Rational<Signed>> other.number_log().is_value_log(b)
            && r.number_log().snum_log() * (self.number_log().den_log() * b.den_log())
                == (self.number_log().snum_log() * b.den_log()
                    - b.snum_log() * self.number_log().den_log()) * r.number_log().den_log(),
        Err(QuantityRejection::UnitMismatch(_)) => !self.unit_log().same_log(other.unit_log()),
        Err(QuantityRejection::Overflow(_)) => self.unit_log().same_log(other.unit_log()),
    }))]
    pub fn checked_sub<M: Number<Signed>>(
        self,
        other: Quantity<U, M>,
    ) -> Result<Self, QuantityRejection> {
        if !self.unit().same_unit(other.unit()) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number().sub_signed_core(other.number().to_rational()) {
            Ok(number) => Ok(Quantity::pair(number, self.unit())),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }
}

impl<U: Unit, N: Copy> Quantity<U, N> {
    /// `self * factor`, exact, the unit kept: the number's own `checked_mul`,
    /// typed by the factor ([`Multiplier`]). By an integer the same decimal
    /// type; by a decimal a `FixedPoint<AnyScale, S>` at the summed
    /// scale; with a [`Rational`] or a [`Share`] on either side a `Rational`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && factor.product_log(self.number_log(), Ok(r.number_log())),
        Err(e) => factor.product_log(self.number_log(), Err(e)),
    }))]
    pub fn checked_mul<F: Multiplier<N>>(
        self,
        factor: F,
    ) -> Result<Quantity<U, F::Product>, F::Rejection> {
        match factor.mul_into(self.number()) {
            Ok(number) => Ok(Quantity::pair(number, self.unit())),
            Err(e) => Err(e),
        }
    }

    /// `self / divisor`, exact, typed by the divisor ([`Divisor`]): by a pure
    /// number (a [`Rational`], a [`FixedPoint`], an integer) or a quantity of
    /// a numeric unit the unit is kept; by a quantity of the same other unit
    /// the result is a pure [`Rational`], and `UnitMismatch` when a runtime
    /// unit differs.
    #[cfg_attr(creusot, ensures(divisor.quotient_log(self, result)))]
    pub fn checked_div<S: Sign, D: Divisor<U, N, S>>(
        self,
        divisor: D,
    ) -> Result<D::Output, D::Rejection> {
        divisor.divide(self)
    }

    /// The rate `self` per `base`: so much `U` per `V`, exact, both units
    /// kept (equal units are not rejected). `DivisionByZero` exactly when the
    /// base is zero; `Overflow` when the quotient overflows. No bound: a rate
    /// in `0..=1` is a [`Share`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == Per(self.unit_log(), base.unit_log())
            && exists<a: Rational<S>, b: Rational<S>> self.number_log().is_value_log(a)
                && base.number_log().is_value_log(b)
                && r.number_log().snum_log() * (a.den_log() * b.snum_log())
                    == (a.snum_log() * b.den_log()) * r.number_log().den_log(),
        Err(DivRejection::DivisionByZero(_)) =>
            exists<b: Rational<S>> base.number_log().is_value_log(b) && b.num_log() == 0,
        Err(DivRejection::Overflow(_)) =>
            exists<b: Rational<S>> base.number_log().is_value_log(b) && b.num_log() != 0,
    }))]
    #[allow(clippy::type_complexity)]
    pub fn rate_per<S: Sign, V: Unit, M: Number<S>>(
        self,
        base: Quantity<V, M>,
    ) -> Result<Quantity<Per<U, V>, Rational<S>>, DivRejection>
    where
        N: Number<S>,
    {
        let a = self.number().to_rational();
        let b = base.number().to_rational();
        match a.div_core(b) {
            Ok(number) => Ok(Quantity::pair(number, Per(self.unit(), base.unit()))),
            Err(e) => Err(e),
        }
    }
}

impl<Sc: OpenScale, S: Sign> FixedPoint<Sc, S> {
    /// This number of `unit`: `dec!(12.5).of(Percent)`. For the decimals a
    /// quantity can be built from with [`Quantity::new`].
    #[cfg_attr(creusot, ensures(result.number_log() == self && result.unit_log() == unit))]
    pub fn of<U: Unit>(self, unit: U) -> Quantity<U, Self> {
        Quantity::new(self, unit)
    }
}

// ------------------------------------------------ products, by the factor
//
// `checked_mul` is typed by its factor, as `checked_add` is by its addend:
// what comes out is the narrowest type that holds every exact product.

/// What a number `N` can be multiplied by, and what the product is:
///
/// | `N` | factor | product |
/// |---|---|---|
/// | an unsigned decimal | `u64` | the same decimal type |
/// | a signed decimal | `i64` | the same decimal type |
/// | a decimal | a decimal | `FixedPoint<AnyScale, S>` at the summed scale |
/// | a decimal | [`Rational`], [`Share`] | `Rational` |
/// | a `Rational` | any pure number | `Rational` |
///
/// Every product is exact.
pub trait Multiplier<N>: Copy {
    /// The product.
    type Product: Copy;
    /// Why the multiplication can fail.
    type Rejection;

    /// Whether `result` is the outcome of `number * self`, in logic.
    #[cfg(creusot)]
    #[logic]
    fn product_log(self, number: N, result: Result<Self::Product, Self::Rejection>) -> bool;

    /// `number * self`.
    #[cfg_attr(creusot, ensures(self.product_log(number, result)))]
    fn mul_into(self, number: N) -> Result<Self::Product, Self::Rejection>;
}

// A rational times any pure number: the cancelled product, in lowest terms.
impl<S: Sign, F: Number<S>> Multiplier<Rational<S>> for F {
    type Product = Rational<S>;
    type Rejection = Overflow;

    #[cfg(creusot)]
    #[logic(open)]
    fn product_log(self, number: Rational<S>, result: Result<Rational<S>, Overflow>) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<b: Rational<S>> self.is_value_log(b)
                    && r.snum_log() * (number.den_log() * b.den_log())
                        == (number.snum_log() * b.snum_log()) * r.den_log(),
                Err(_) => exists<b: Rational<S>> self.is_value_log(b)
                    && crate::mul_overflows(
                        number.num_log(), number.den_log(), b.num_log(), b.den_log()),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.product_log(number, result)))]
    fn mul_into(self, number: Rational<S>) -> Result<Rational<S>, Overflow> {
        number.mul_core(self.to_rational())
    }
}

// A decimal times a rational or a share: the cancelled product of the two
// exact values, in lowest terms.
macro_rules! rational_multiplier {
    ($ty:ty, $sign:ty, [$($generics:tt)*]) => {
impl<Sc: Scale, $($generics)*> Multiplier<FixedPoint<Sc, $sign>> for $ty {
    type Product = Rational<$sign>;
    type Rejection = Overflow;

    #[cfg(creusot)]
    #[logic(open)]
    fn product_log(
        self,
        number: FixedPoint<Sc, $sign>,
        result: Result<Rational<$sign>, Overflow>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<$sign>, b: Rational<$sign>> number.is_value_log(a)
                    && self.is_value_log(b)
                    && r.snum_log() * (a.den_log() * b.den_log())
                        == (a.snum_log() * b.snum_log()) * r.den_log(),
                Err(_) => exists<a: Rational<$sign>, b: Rational<$sign>> number.is_value_log(a)
                    && self.is_value_log(b)
                    && crate::mul_overflows(a.num_log(), a.den_log(), b.num_log(), b.den_log()),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.product_log(number, result)))]
    fn mul_into(self, number: FixedPoint<Sc, $sign>) -> Result<Rational<$sign>, Overflow> {
        Rational::from(number).mul_core(Number::<$sign>::to_rational(self))
    }
}
    };
}

rational_multiplier!(Rational<S>, S, [S: Sign]);
rational_multiplier!(Share, Unsigned, []);

// A decimal times an integer: the same decimal type, the units multiplied.
// `u64` multiplies an unsigned decimal and `i64` a signed one: one integer
// type per sign, so an unsuffixed literal infers.
macro_rules! integer_multiplier {
    ($($ty:ty),*) => {$(
        impl<Sc: Scale> Multiplier<FixedPoint<Sc, Unsigned>> for $ty {
            type Product = FixedPoint<Sc, Unsigned>;
            type Rejection = Overflow;

            #[cfg(creusot)]
            #[logic(open)]
            fn product_log(
                self,
                number: FixedPoint<Sc, Unsigned>,
                result: Result<FixedPoint<Sc, Unsigned>, Overflow>,
            ) -> bool {
                pearlite! {
                    match result {
                        Ok(r) => r.value38() == number.value38() * self@
                            && r.units_log() == number.units_log() * self@
                            && r.scale_value_log() == number.scale_value_log(),
                        Err(_) => number.units_log() * self@ > u128::MAX@,
                    }
                }
            }

            #[cfg_attr(creusot, ensures(self.product_log(number, result)))]
            fn mul_into(
                self,
                number: FixedPoint<Sc, Unsigned>,
            ) -> Result<FixedPoint<Sc, Unsigned>, Overflow> {
                let (_, magnitude) = crate::Integer::sign_magnitude(self);
                number.mul_int(magnitude)
            }
        }
    )*};
}

integer_multiplier!(u64);

macro_rules! signed_integer_multiplier {
    ($($ty:ty),*) => {$(
        impl<Sc: Scale> Multiplier<FixedPoint<Sc, Signed>> for $ty {
            type Product = FixedPoint<Sc, Signed>;
            type Rejection = Overflow;

            #[cfg(creusot)]
            #[logic(open)]
            fn product_log(
                self,
                number: FixedPoint<Sc, Signed>,
                result: Result<FixedPoint<Sc, Signed>, Overflow>,
            ) -> bool {
                pearlite! {
                    match result {
                        Ok(r) => r.value38() == number.value38() * self@
                            && r.units_log()
                                == number.units_log() * (if self@ < 0 { -self@ } else { self@ })
                            && r.scale_value_log() == number.scale_value_log(),
                        Err(_) => number.units_log() * (if self@ < 0 { -self@ } else { self@ })
                            > u128::MAX@,
                    }
                }
            }

            #[cfg_attr(creusot, ensures(self.product_log(number, result)))]
            fn mul_into(
                self,
                number: FixedPoint<Sc, Signed>,
            ) -> Result<FixedPoint<Sc, Signed>, Overflow> {
                crate::int::mul_signed_int(number, self)
            }
        }
    )*};
}

signed_integer_multiplier!(i64);

// A decimal times a decimal: a decimal at the summed scale, which is carried
// on the value (the sum of two scales is not known to the type).
impl<Sc: Scale, Sc2: Scale, S: Sign> Multiplier<FixedPoint<Sc, S>> for FixedPoint<Sc2, S> {
    type Product = FixedPoint<AnyScale, S>;
    type Rejection = ScaleRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn product_log(
        self,
        number: FixedPoint<Sc, S>,
        result: Result<FixedPoint<AnyScale, S>, ScaleRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => r.scale_log() == number.scale_log() + self.scale_log()
                    && r.unscaled_log() == number.unscaled_log() * self.unscaled_log()
                    && r.negative_log()
                        == (number.negative_log() != self.negative_log() && r.units_log() != 0),
                Err(ScaleRejection::ScaleOutOfRange(_)) =>
                    number.scale_log() + self.scale_log() < -38
                        || number.scale_log() + self.scale_log() > 38,
                Err(ScaleRejection::Overflow(_)) =>
                    -38 <= number.scale_log() + self.scale_log()
                        && number.scale_log() + self.scale_log() <= 38
                        && (number.unscaled_log() * self.unscaled_log())
                            * pow10_spec(max_int(0, -(number.scale_log() + self.scale_log())))
                            > u128::MAX@,
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.product_log(number, result)))]
    fn mul_into(
        self,
        number: FixedPoint<Sc, S>,
    ) -> Result<FixedPoint<AnyScale, S>, ScaleRejection> {
        number.mul_floating(self)
    }
}

// ------------------------------------------------- decimals: sums by type
//
// `checked_add` and `checked_sub` on a decimal are typed by the right-hand
// side, as `checked_div` is by its divisor: another decimal gives a decimal
// at the finer scale (`Join`), a rational gives a rational. Lossless.

/// What can be added to a `FixedPoint<Sc, S>`, and what the sum is: a decimal
/// whose scale joins (`FixedPoint` at the finer scale), a [`Rational`] or an
/// integer (`Rational`; `i64` on a signed decimal, `u64` on an unsigned
/// one).
pub trait Addend<Sc: Scale, S: Sign>: Copy {
    /// The sum.
    type Sum: Copy;

    /// Whether `result` is the outcome of `lhs + self`, in logic.
    #[cfg(creusot)]
    #[logic]
    fn sum_log(self, lhs: FixedPoint<Sc, S>, result: Result<Self::Sum, Overflow>) -> bool;

    /// `lhs + self`.
    #[cfg_attr(creusot, ensures(self.sum_log(lhs, result)))]
    fn add_to(self, lhs: FixedPoint<Sc, S>) -> Result<Self::Sum, Overflow>;
}

impl<Sc: Join<Sc2>, Sc2: Scale, S: Sign> Addend<Sc, S> for FixedPoint<Sc2, S> {
    type Sum = FixedPoint<<Sc as Join<Sc2>>::Out, S>;

    #[cfg(creusot)]
    #[logic(open)]
    fn sum_log(self, lhs: FixedPoint<Sc, S>, result: Result<Self::Sum, Overflow>) -> bool {
        pearlite! {
            match result {
                Ok(r) => r.value38() == lhs.value38() + self.value38()
                    && r.scale_log() == max_int(lhs.scale_log(), self.scale_log())
                    && !crate::add_overflows(
                        lhs.negative_log(),
                        aligned(lhs.units_log(), lhs.exponent_log(), self.exponent_log()),
                        self.negative_log(),
                        aligned(self.units_log(), self.exponent_log(), lhs.exponent_log())),
                Err(_) => crate::add_overflows(
                    lhs.negative_log(),
                    aligned(lhs.units_log(), lhs.exponent_log(), self.exponent_log()),
                    self.negative_log(),
                    aligned(self.units_log(), self.exponent_log(), lhs.exponent_log())),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.sum_log(lhs, result)))]
    fn add_to(self, lhs: FixedPoint<Sc, S>) -> Result<Self::Sum, Overflow> {
        lhs.add_decimal(self)
    }
}

impl<Sc: Scale, S: Sign> Addend<Sc, S> for Rational<S> {
    type Sum = Rational<S>;

    #[cfg(creusot)]
    #[logic(open)]
    fn sum_log(self, lhs: FixedPoint<Sc, S>, result: Result<Rational<S>, Overflow>) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<S>> lhs.is_value_log(a)
                    && r.snum_log() * (a.den_log() * self.den_log())
                        == (a.snum_log() * self.den_log() + self.snum_log() * a.den_log())
                            * r.den_log(),
                Err(_) => exists<a: Rational<S>> lhs.is_value_log(a)
                    && crate::sum_overflows(a.num_log(), a.den_log(), self.num_log(),
                        self.den_log(), a.negative_log() == self.negative_log()),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.sum_log(lhs, result)))]
    fn add_to(self, lhs: FixedPoint<Sc, S>) -> Result<Rational<S>, Overflow> {
        Rational::from(lhs).add_core(self)
    }
}

/// What can be subtracted from a `FixedPoint<Sc, S>`, what the difference is,
/// and how it can fail (`SubRejection` for an unsigned value, which may come
/// out negative; `Overflow` for a signed one).
pub trait Subtrahend<Sc: Scale, S: Sign>: Copy {
    /// The difference.
    type Difference: Copy;
    /// Why the subtraction can fail.
    type Rejection;

    /// Whether `result` is the outcome of `lhs - self`, in logic.
    #[cfg(creusot)]
    #[logic]
    fn difference_log(
        self,
        lhs: FixedPoint<Sc, S>,
        result: Result<Self::Difference, Self::Rejection>,
    ) -> bool;

    /// `lhs - self`.
    #[cfg_attr(creusot, ensures(self.difference_log(lhs, result)))]
    fn sub_from(self, lhs: FixedPoint<Sc, S>) -> Result<Self::Difference, Self::Rejection>;
}

impl<Sc: Join<Sc2>, Sc2: Scale> Subtrahend<Sc, Unsigned> for FixedPoint<Sc2, Unsigned> {
    type Difference = FixedPoint<<Sc as Join<Sc2>>::Out, Unsigned>;
    type Rejection = SubRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn difference_log(
        self,
        lhs: FixedPoint<Sc, Unsigned>,
        result: Result<Self::Difference, SubRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => r.value38() == lhs.value38() - self.value38()
                    && r.scale_log() == max_int(lhs.scale_log(), self.scale_log()),
                Err(SubRejection::Negative(_)) => self.value38() > lhs.value38(),
                Err(SubRejection::Overflow(_)) => self.value38() <= lhs.value38()
                    && aligned(lhs.units_log(), lhs.exponent_log(), self.exponent_log())
                        > u128::MAX@,
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.difference_log(lhs, result)))]
    fn sub_from(self, lhs: FixedPoint<Sc, Unsigned>) -> Result<Self::Difference, SubRejection> {
        lhs.sub_decimal(self)
    }
}

impl<Sc: Join<Sc2>, Sc2: Scale> Subtrahend<Sc, Signed> for FixedPoint<Sc2, Signed> {
    type Difference = FixedPoint<<Sc as Join<Sc2>>::Out, Signed>;
    type Rejection = Overflow;

    #[cfg(creusot)]
    #[logic(open)]
    fn difference_log(
        self,
        lhs: FixedPoint<Sc, Signed>,
        result: Result<Self::Difference, Overflow>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => r.value38() == lhs.value38() - self.value38()
                    && r.scale_log() == max_int(lhs.scale_log(), self.scale_log())
                    && !crate::add_overflows(
                        lhs.negative_log(),
                        aligned(lhs.units_log(), lhs.exponent_log(), self.exponent_log()),
                        !self.negative_log() && self.units_log() != 0,
                        aligned(self.units_log(), self.exponent_log(), lhs.exponent_log())),
                Err(_) => crate::add_overflows(
                    lhs.negative_log(),
                    aligned(lhs.units_log(), lhs.exponent_log(), self.exponent_log()),
                    !self.negative_log() && self.units_log() != 0,
                    aligned(self.units_log(), self.exponent_log(), lhs.exponent_log())),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.difference_log(lhs, result)))]
    fn sub_from(self, lhs: FixedPoint<Sc, Signed>) -> Result<Self::Difference, Overflow> {
        lhs.sub_signed_decimal(self)
    }
}

impl<Sc: Scale> Subtrahend<Sc, Unsigned> for Rational<Unsigned> {
    type Difference = Rational<Unsigned>;
    type Rejection = SubRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn difference_log(
        self,
        lhs: FixedPoint<Sc, Unsigned>,
        result: Result<Rational<Unsigned>, SubRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<Unsigned>> lhs.is_value_log(a)
                    && r.num_log() * (a.den_log() * self.den_log())
                        == (a.num_log() * self.den_log() - self.num_log() * a.den_log())
                            * r.den_log(),
                Err(SubRejection::Overflow(_)) => exists<a: Rational<Unsigned>> lhs.is_value_log(a)
                    && crate::sum_overflows(a.num_log(), a.den_log(), self.num_log(),
                        self.den_log(), false),
                Err(SubRejection::Negative(_)) => exists<a: Rational<Unsigned>> lhs.is_value_log(a)
                    && a.num_log() * self.den_log() < self.num_log() * a.den_log(),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.difference_log(lhs, result)))]
    fn sub_from(self, lhs: FixedPoint<Sc, Unsigned>) -> Result<Rational<Unsigned>, SubRejection> {
        Rational::from(lhs).sub_core(self)
    }
}

impl<Sc: Scale> Subtrahend<Sc, Signed> for Rational<Signed> {
    type Difference = Rational<Signed>;
    type Rejection = Overflow;

    #[cfg(creusot)]
    #[logic(open)]
    fn difference_log(
        self,
        lhs: FixedPoint<Sc, Signed>,
        result: Result<Rational<Signed>, Overflow>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<Signed>> lhs.is_value_log(a)
                    && r.snum_log() * (a.den_log() * self.den_log())
                        == (a.snum_log() * self.den_log() - self.snum_log() * a.den_log())
                            * r.den_log(),
                Err(_) => exists<a: Rational<Signed>> lhs.is_value_log(a)
                    && crate::sum_overflows(a.num_log(), a.den_log(), self.num_log(),
                        self.den_log(),
                        a.negative_log() == (!self.negative_log() && self.num_log() != 0)),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.difference_log(lhs, result)))]
    fn sub_from(self, lhs: FixedPoint<Sc, Signed>) -> Result<Rational<Signed>, Overflow> {
        Rational::from(lhs).sub_signed_core(self)
    }
}

// A decimal plus or minus an integer: a `Rational`, as with a rational.
// `u64` for an unsigned decimal, `i64` for a signed one. (A quantity takes no
// bare integer in a sum: units must match.)
macro_rules! integer_addend {
    ($sign:ty, $g:tt, $($t:ty),*) => {$(
        integer_addend!(@one $sign, $g, $t);
    )*};
    (@one $sign:ty, [$($generics:tt)*], $t:ty) => {
impl<Sc: Scale, $($generics)*> Addend<Sc, $sign> for $t {
    type Sum = Rational<$sign>;

    #[cfg(creusot)]
    #[logic(open)]
    fn sum_log(
        self,
        lhs: FixedPoint<Sc, $sign>,
        result: Result<Rational<$sign>, Overflow>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<$sign>, b: Rational<$sign>> lhs.is_value_log(a)
                    && self.is_value_log(b)
                    && r.snum_log() * (a.den_log() * b.den_log())
                        == (a.snum_log() * b.den_log() + b.snum_log() * a.den_log())
                            * r.den_log(),
                Err(_) => exists<a: Rational<$sign>, b: Rational<$sign>> lhs.is_value_log(a)
                    && self.is_value_log(b)
                    && crate::sum_overflows(a.num_log(), a.den_log(), b.num_log(),
                        b.den_log(), a.negative_log() == b.negative_log()),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.sum_log(lhs, result)))]
    fn add_to(self, lhs: FixedPoint<Sc, $sign>) -> Result<Rational<$sign>, Overflow> {
        Rational::from(lhs).add_core(Number::<$sign>::to_rational(self))
    }
}
    };
}

integer_addend!(Unsigned, [], u64);
integer_addend!(Signed, [], i64);

macro_rules! unsigned_integer_subtrahend {
    ($($t:ty),*) => {$(
impl<Sc: Scale> Subtrahend<Sc, Unsigned> for $t {
    type Difference = Rational<Unsigned>;
    type Rejection = SubRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn difference_log(
        self,
        lhs: FixedPoint<Sc, Unsigned>,
        result: Result<Rational<Unsigned>, SubRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<Unsigned>, b: Rational<Unsigned>> lhs.is_value_log(a)
                    && self.is_value_log(b)
                    && r.num_log() * (a.den_log() * b.den_log())
                        == (a.num_log() * b.den_log() - b.num_log() * a.den_log())
                            * r.den_log(),
                Err(SubRejection::Overflow(_)) =>
                    exists<a: Rational<Unsigned>, b: Rational<Unsigned>> lhs.is_value_log(a)
                    && self.is_value_log(b)
                    && crate::sum_overflows(a.num_log(), a.den_log(), b.num_log(),
                        b.den_log(), false),
                Err(SubRejection::Negative(_)) =>
                    exists<a: Rational<Unsigned>, b: Rational<Unsigned>> lhs.is_value_log(a)
                    && self.is_value_log(b)
                    && a.num_log() * b.den_log() < b.num_log() * a.den_log(),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.difference_log(lhs, result)))]
    fn sub_from(self, lhs: FixedPoint<Sc, Unsigned>) -> Result<Rational<Unsigned>, SubRejection> {
        Rational::from(lhs).sub_core(Number::<Unsigned>::to_rational(self))
    }
}
    )*};
}

unsigned_integer_subtrahend!(u64);

macro_rules! signed_integer_subtrahend {
    ($($t:ty),*) => {$(
impl<Sc: Scale> Subtrahend<Sc, Signed> for $t {
    type Difference = Rational<Signed>;
    type Rejection = Overflow;

    #[cfg(creusot)]
    #[logic(open)]
    fn difference_log(
        self,
        lhs: FixedPoint<Sc, Signed>,
        result: Result<Rational<Signed>, Overflow>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<Signed>, b: Rational<Signed>> lhs.is_value_log(a)
                    && self.is_value_log(b)
                    && r.snum_log() * (a.den_log() * b.den_log())
                        == (a.snum_log() * b.den_log() - b.snum_log() * a.den_log())
                            * r.den_log(),
                Err(_) => exists<a: Rational<Signed>, b: Rational<Signed>> lhs.is_value_log(a)
                    && self.is_value_log(b)
                    && crate::sum_overflows(a.num_log(), a.den_log(), b.num_log(), b.den_log(),
                        a.negative_log() == (!b.negative_log() && b.num_log() != 0)),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.difference_log(lhs, result)))]
    fn sub_from(self, lhs: FixedPoint<Sc, Signed>) -> Result<Rational<Signed>, Overflow> {
        Rational::from(lhs).sub_signed_core(Number::<Signed>::to_rational(self))
    }
}
    )*};
}

// `i64` is subtracted from a signed decimal.
signed_integer_subtrahend!(i64);

// ------------------------------------------- a numeric quantity as a number
//
// A quantity of a numeric unit stands wherever a pure number may: it
// contributes its value (the count over `PER_ONE`, `PureValue::try_value`),
// and the result is a `Rational`, as with a rational operand. Computing the
// value can overflow, which is one more way to get `Overflow`
// (`value_overflows_log`).

// A rational times a numeric quantity.
impl<S: Sign, V: NumericUnit, M: Number<S>> Multiplier<Rational<S>> for Quantity<V, M> {
    type Product = Rational<S>;
    type Rejection = Overflow;

    #[cfg(creusot)]
    #[logic(open)]
    fn product_log(self, number: Rational<S>, result: Result<Rational<S>, Overflow>) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<b: Rational<S>> self.pure_value_log(b)
                    && r.snum_log() * (number.den_log() * b.den_log())
                        == (number.snum_log() * b.snum_log()) * r.den_log(),
                Err(_) => self.value_overflows_log()
                    || exists<b: Rational<S>> self.pure_value_log(b)
                        && crate::mul_overflows(
                            number.num_log(), number.den_log(), b.num_log(), b.den_log()),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.product_log(number, result)))]
    fn mul_into(self, number: Rational<S>) -> Result<Rational<S>, Overflow> {
        match self.try_value() {
            Ok(b) => number.mul_core(b),
            Err(e) => Err(e),
        }
    }
}

// A decimal times a numeric quantity.
impl<Sc: Scale, S: Sign, V: NumericUnit, M: Number<S>> Multiplier<FixedPoint<Sc, S>>
    for Quantity<V, M>
{
    type Product = Rational<S>;
    type Rejection = Overflow;

    #[cfg(creusot)]
    #[logic(open)]
    fn product_log(self, number: FixedPoint<Sc, S>, result: Result<Rational<S>, Overflow>) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<S>, b: Rational<S>> number.is_value_log(a)
                    && self.pure_value_log(b)
                    && r.snum_log() * (a.den_log() * b.den_log())
                        == (a.snum_log() * b.snum_log()) * r.den_log(),
                Err(_) => self.value_overflows_log()
                    || exists<a: Rational<S>, b: Rational<S>> number.is_value_log(a)
                        && self.pure_value_log(b)
                        && crate::mul_overflows(a.num_log(), a.den_log(), b.num_log(), b.den_log()),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.product_log(number, result)))]
    fn mul_into(self, number: FixedPoint<Sc, S>) -> Result<Rational<S>, Overflow> {
        match self.try_value() {
            Ok(b) => {
                let a = Number::<S>::to_rational(number);
                let product = a.mul_core(b);
                // The two values are the witnesses of `product_log`.
                proof_assert!(number.is_value_log(a) && self.pure_value_log(b));
                proof_assert!(match product {
                    Ok(r) =>
                        r.snum_log() * (a.den_log() * b.den_log())
                            == (a.snum_log() * b.snum_log()) * r.den_log(),
                    Err(_) =>
                        crate::mul_overflows(a.num_log(), a.den_log(), b.num_log(), b.den_log()),
                });
                product
            }
            Err(e) => Err(e),
        }
    }
}

// A decimal plus a numeric quantity.
impl<Sc: Scale, S: Sign, V: NumericUnit, M: Number<S>> Addend<Sc, S> for Quantity<V, M> {
    type Sum = Rational<S>;

    #[cfg(creusot)]
    #[logic(open)]
    fn sum_log(self, lhs: FixedPoint<Sc, S>, result: Result<Rational<S>, Overflow>) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<S>, b: Rational<S>> lhs.is_value_log(a)
                    && self.pure_value_log(b)
                    && r.snum_log() * (a.den_log() * b.den_log())
                        == (a.snum_log() * b.den_log() + b.snum_log() * a.den_log())
                            * r.den_log(),
                Err(_) => self.value_overflows_log()
                    || exists<a: Rational<S>, b: Rational<S>> lhs.is_value_log(a)
                        && self.pure_value_log(b)
                        && crate::sum_overflows(a.num_log(), a.den_log(), b.num_log(),
                            b.den_log(), a.negative_log() == b.negative_log()),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.sum_log(lhs, result)))]
    fn add_to(self, lhs: FixedPoint<Sc, S>) -> Result<Rational<S>, Overflow> {
        match self.try_value() {
            Ok(b) => {
                let a = Rational::from(lhs);
                let sum = a.add_core(b);
                // The two values are the witnesses of `sum_log`.
                proof_assert!(lhs.is_value_log(a) && self.pure_value_log(b));
                proof_assert!(match sum {
                    Ok(r) =>
                        r.snum_log() * (a.den_log() * b.den_log())
                            == (a.snum_log() * b.den_log() + b.snum_log() * a.den_log())
                                * r.den_log(),
                    Err(_) => crate::sum_overflows(
                        a.num_log(),
                        a.den_log(),
                        b.num_log(),
                        b.den_log(),
                        a.negative_log() == b.negative_log()
                    ),
                });
                sum
            }
            Err(e) => Err(e),
        }
    }
}

// An unsigned decimal minus a numeric quantity.
impl<Sc: Scale, V: NumericUnit, M: Number<Unsigned>> Subtrahend<Sc, Unsigned> for Quantity<V, M> {
    type Difference = Rational<Unsigned>;
    type Rejection = SubRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn difference_log(
        self,
        lhs: FixedPoint<Sc, Unsigned>,
        result: Result<Rational<Unsigned>, SubRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<Unsigned>, b: Rational<Unsigned>> lhs.is_value_log(a)
                    && self.pure_value_log(b)
                    && r.num_log() * (a.den_log() * b.den_log())
                        == (a.num_log() * b.den_log() - b.num_log() * a.den_log())
                            * r.den_log(),
                Err(SubRejection::Overflow(_)) => self.value_overflows_log()
                    || exists<a: Rational<Unsigned>, b: Rational<Unsigned>> lhs.is_value_log(a)
                        && self.pure_value_log(b)
                        && crate::sum_overflows(a.num_log(), a.den_log(), b.num_log(),
                            b.den_log(), false),
                Err(SubRejection::Negative(_)) =>
                    exists<a: Rational<Unsigned>, b: Rational<Unsigned>> lhs.is_value_log(a)
                    && self.pure_value_log(b)
                    && a.num_log() * b.den_log() < b.num_log() * a.den_log(),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.difference_log(lhs, result)))]
    fn sub_from(self, lhs: FixedPoint<Sc, Unsigned>) -> Result<Rational<Unsigned>, SubRejection> {
        match self.try_value() {
            Ok(b) => {
                let a = Rational::from(lhs);
                let difference = a.sub_core(b);
                // The two values are the witnesses of `difference_log`.
                proof_assert!(lhs.is_value_log(a) && self.pure_value_log(b));
                proof_assert!(match difference {
                    Ok(r) =>
                        r.num_log() * (a.den_log() * b.den_log())
                            == (a.num_log() * b.den_log() - b.num_log() * a.den_log()) * r.den_log(),
                    Err(SubRejection::Overflow(_)) => crate::sum_overflows(
                        a.num_log(),
                        a.den_log(),
                        b.num_log(),
                        b.den_log(),
                        false
                    ),
                    Err(SubRejection::Negative(_)) =>
                        a.num_log() * b.den_log() < b.num_log() * a.den_log(),
                });
                difference
            }
            Err(e) => Err(SubRejection::Overflow(e)),
        }
    }
}

// A signed decimal minus a numeric quantity.
impl<Sc: Scale, V: NumericUnit, M: Number<Signed>> Subtrahend<Sc, Signed> for Quantity<V, M> {
    type Difference = Rational<Signed>;
    type Rejection = Overflow;

    #[cfg(creusot)]
    #[logic(open)]
    fn difference_log(
        self,
        lhs: FixedPoint<Sc, Signed>,
        result: Result<Rational<Signed>, Overflow>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => exists<a: Rational<Signed>, b: Rational<Signed>> lhs.is_value_log(a)
                    && self.pure_value_log(b)
                    && r.snum_log() * (a.den_log() * b.den_log())
                        == (a.snum_log() * b.den_log() - b.snum_log() * a.den_log())
                            * r.den_log(),
                Err(_) => self.value_overflows_log()
                    || exists<a: Rational<Signed>, b: Rational<Signed>> lhs.is_value_log(a)
                        && self.pure_value_log(b)
                        && crate::sum_overflows(a.num_log(), a.den_log(), b.num_log(),
                            b.den_log(),
                            a.negative_log() == (!b.negative_log() && b.num_log() != 0)),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.difference_log(lhs, result)))]
    fn sub_from(self, lhs: FixedPoint<Sc, Signed>) -> Result<Rational<Signed>, Overflow> {
        match self.try_value() {
            Ok(b) => {
                let a = Rational::from(lhs);
                let difference = a.sub_signed_core(b);
                // The two values are the witnesses of `difference_log`.
                proof_assert!(lhs.is_value_log(a) && self.pure_value_log(b));
                proof_assert!(match difference {
                    Ok(r) =>
                        r.snum_log() * (a.den_log() * b.den_log())
                            == (a.snum_log() * b.den_log() - b.snum_log() * a.den_log())
                                * r.den_log(),
                    Err(_) => crate::sum_overflows(
                        a.num_log(),
                        a.den_log(),
                        b.num_log(),
                        b.den_log(),
                        a.negative_log() == (!b.negative_log() && b.num_log() != 0)
                    ),
                });
                difference
            }
            Err(e) => Err(e),
        }
    }
}

impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// `self + other`, typed by `other` ([`Addend`]): a decimal whose scale
    /// joins gives a decimal at the finer scale (two different static scales
    /// do not compile: widen one first with [`FixedPoint::rescale`]); a
    /// [`Rational`] gives a `Rational`. Lossless; `Overflow` exactly as
    /// `Addend::sum_log` states (for two decimals: `add_overflows` of the
    /// magnitudes aligned to the finer exponent).
    #[cfg_attr(creusot, ensures(other.sum_log(self, result)))]
    pub fn checked_add<A: Addend<Sc, S>>(self, other: A) -> Result<A::Sum, Overflow> {
        other.add_to(self)
    }

    /// `self - other`, typed by `other` ([`Subtrahend`]), as
    /// [`FixedPoint::checked_add`]. For an unsigned value `Negative` exactly
    /// when `other > self`.
    #[cfg_attr(creusot, ensures(other.difference_log(self, result)))]
    pub fn checked_sub<A: Subtrahend<Sc, S>>(
        self,
        other: A,
    ) -> Result<A::Difference, A::Rejection> {
        other.sub_from(self)
    }
}
