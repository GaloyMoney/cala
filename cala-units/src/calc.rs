//! `Calc`: a calculation in progress, so a chain needs no `?` at every step.
//!
//! A [`Calc<T, E>`] holds a value or the first thing that went wrong. Every
//! step passes an error through untouched, and otherwise runs the plain
//! `checked_*` method on the value, so the carrier changes how errors are
//! handled and nothing else: the result type of each step is the one the
//! plain method has (an integer multiple of cents is still cents, a decimal
//! times a decimal is a `Decimal` or `SignedDecimal`, anything with a `Rational` is a
//! `Rational`, a quantity divided by one of its unit is a pure `Rational`).
//!
//! ```
//! use cala_units::{currencies::Usd, CalcError, Money, Rational, Rounding};
//!
//! fn fee(amount: Money<Usd>, surcharge: Money<Usd>) -> Result<Money<Usd>, CalcError> {
//!     let rate = Rational::<cala_units::Unsigned>::try_new(3, 200)?;
//!     Rounding::TowardZero.round(amount * rate / 3 + surcharge)
//! }
//!
//! let fee = fee(Money::<Usd>::from_minor(10_000), Money::<Usd>::from_minor(25))?;
//! assert_eq!(fee.number().unscaled(), 75);
//! # Ok::<(), CalcError>(())
//! ```
//!
//! The rules:
//!
//! - **In**: an operator on a plain value starts a calculation:
//!   `amount * rate` is `amount.calc() * rate`, on a [`Rational`], a
//!   [`FixedPoint`] or a [`Quantity`]. `value.calc()` starts one by hand, for
//!   a chain that begins with a method (`rate.calc().ratio()`). Errors
//!   collect in [`CalcError`].
//! - **Out**: [`Calc::done`], which gives the `Result<T, CalcError>`:
//!   `(amount * 3 + fee).done()?`. A calculation that ends in a rounding is
//!   written with the rounding first, [`Rounding::round`] or
//!   [`RoundingSpec::round`], which round and give the `Result` in one step:
//!   `Rounding::HalfAwayFromZero.round(amount * rate)?`. Every method on the carrier
//!   itself returns a carrier, `round` and `rescale` included.
//! - **Steps**: `*`, `/`, `+`, `-` and unary `-`, or the named methods
//!   [`mul`](Calc::mul), [`div`](Calc::div), [`add`](Calc::add),
//!   [`sub`](Calc::sub), [`neg`](Calc::neg), which the operators call. The
//!   right-hand side is a plain value or another calculation
//!   (`a * x + b * y`); with two calculations the left error wins.
//!   `round`, `round_to`, `rescale`, `rescale_to`, `convert`, `inverse`,
//!   `signed_sub` and `saturating_sub` are there wherever the value has
//!   them. Anything else goes through [`Calc::and_then`].
//! - **Errors**: a step compiles only when its rejection converts into the
//!   error of the calculation, which [`CalcError`] does for every rejection
//!   of the crate. The result of an operator is a `Calc`, never the value,
//!   so a failure cannot be skipped:
//!
//! ```compile_fail
//! use cala_units::{currencies::Usd, Money};
//! let amount = Money::<Usd>::from_minor(100);
//! // The product is a calculation in progress, not an amount.
//! let _: Money<Usd> = amount * 3;
//! ```
//!
//! What is proved: each named method is the plain operation lifted. If the
//! carrier holds an error, the result holds the same error; if it holds a
//! value, the result is what the plain method returns for it, with a
//! rejection converted by `E::from`. The operator impls are one-line calls
//! of the named methods with the named method's contract; an operator on a
//! plain value is the named method on `value.calc()`. [`Rounding::round`]
//! and [`RoundingSpec::round`] are the plain `round` and `round_to` lifted
//! the same way.

// `match` is written out so the proofs can attach to each arm.
#![allow(clippy::manual_map, clippy::question_mark)]

use crate::{
    Addend, AnyScale, CalcError, Currency, DivRejection, DivisionByZero, Divisor, FixedPoint, Join,
    Multiplier, NaturalQuantity, NotNumeric, Number, NumericUnit, Overflow, Per, PerOne, PureValue,
    Quantity, QuantityRejection, QuantitySubRejection, Rational, RescaleRejection, Rounding,
    RoundingSpec, Scale, ScaleFor, Share, Sign, Signed, StaticScale, StaticUnit, SubRejection,
    Subtrahend, Unit, UnitMismatch, Unsigned,
};

#[cfg(creusot)]
use creusot_std::{
    macros::*,
    std::ops::{FnExt, FnOnceExt},
};

/// A calculation in progress: a value, or the first thing that went wrong.
/// See the "Chaining with `Calc`" section of the crate README.
#[cfg_attr(not(creusot), derive(Debug, Clone, Copy))]
#[must_use = "a calculation does nothing until `done()` gives its result"]
pub struct Calc<T, E = CalcError>(Result<T, E>);

#[cfg(creusot)]
impl<T, E> Calc<T, E> {
    /// What the carrier holds, in logic.
    #[logic]
    pub fn result_log(self) -> Result<T, E> {
        self.0
    }
}

/// Whether the carrier `c` is the step result `r` lifted: the value kept, a
/// rejection converted by `E::from`.
#[cfg(creusot)]
#[logic(open, prophetic)]
pub fn lifted<T, R, E: From<R>>(r: Result<T, R>, c: Calc<T, E>) -> bool {
    pearlite! {
        match r {
            Ok(p) => c.result_log() == Ok(p),
            Err(rej) => exists<e: E> <E as From<R>>::from.postcondition((rej,), e)
                && c.result_log() == Err(e),
        }
    }
}

/// Whether `out` is the step result `r` lifted, for a result that has left
/// its carrier: the value kept, a rejection converted by `E::from`.
#[cfg(creusot)]
#[logic(open, prophetic)]
pub fn lifted_result<T, R, E: From<R>>(r: Result<T, R>, out: Result<T, E>) -> bool {
    pearlite! {
        match r {
            Ok(p) => out == Ok(p),
            Err(rej) => exists<e: E> <E as From<R>>::from.postcondition((rej,), e)
                && out == Err(e),
        }
    }
}

// ------------------------------------------------------------------ operands

/// The right-hand side of a step on a value of the sign `S`: a plain value,
/// or another calculation in progress. The sign is a parameter so that each
/// sign has exactly one integer operand (`u64` for `Unsigned`, `i64` for
/// `Signed`) and an unsuffixed literal infers.
pub trait Operand<E, S: Sign>: Sized {
    /// The value the step is run with.
    type Value;

    /// The value, or the error the operand already holds, in logic.
    #[cfg(creusot)]
    #[logic]
    fn value_log(self) -> Result<Self::Value, E>;

    /// The value, or the error the operand already holds.
    #[cfg_attr(creusot, ensures(result == self.value_log()))]
    fn into_value(self) -> Result<Self::Value, E>;
}

impl<T, E, Sg: Sign> Operand<E, Sg> for Calc<T, E> {
    type Value = T;

    #[cfg(creusot)]
    #[logic(open)]
    fn value_log(self) -> Result<T, E> {
        self.result_log()
    }

    #[cfg_attr(creusot, ensures(result == <Self as Operand<E, Sg>>::value_log(self)))]
    fn into_value(self) -> Result<T, E> {
        self.0
    }
}

macro_rules! plain_operand {
    ($ty:ty, $sign:ty, [$($generics:tt)*]) => {
impl<E, $($generics)*> Operand<E, $sign> for $ty {
    type Value = Self;

    #[cfg(creusot)]
    #[logic(open)]
    fn value_log(self) -> Result<Self, E> {
        Ok(self)
    }

    #[cfg_attr(creusot, ensures(result == <Self as Operand<E, $sign>>::value_log(self)))]
    fn into_value(self) -> Result<Self, E> {
        Ok(self)
    }
}
    };
}

plain_operand!(Rational<S>, Sg, [S: Sign, Sg: Sign]);
plain_operand!(FixedPoint<Sc, S>, Sg, [Sc: Scale, S: Sign, Sg: Sign]);
plain_operand!(Quantity<U, N>, Sg, [U: Unit, N, Sg: Sign]);
plain_operand!(Share, Sg, [Sg: Sign]);
plain_operand!(u64, Unsigned, []);
plain_operand!(i64, Signed, []);

// ------------------------------------------------- the plain steps, by type
//
// One trait per operator, implemented for each left-hand type by its plain
// `checked_*` method. The contract of each impl is the contract of that
// method, so the carrier's contract can name "the plain operation" for any
// value type.

/// `self * rhs` by the plain `checked_mul`.
pub trait CalcMul<Rhs>: Sized {
    /// The product: what `checked_mul` returns.
    type Output;
    /// Why `checked_mul` can fail.
    type Rejection;
    /// `self.checked_mul(rhs)`.
    fn calc_mul(self, rhs: Rhs) -> Result<Self::Output, Self::Rejection>;
}

/// `self / rhs` by the plain `checked_div`.
pub trait CalcDiv<Rhs>: Sized {
    /// The quotient: what `checked_div` returns.
    type Output;
    /// Why `checked_div` can fail.
    type Rejection;
    /// `self.checked_div(rhs)`.
    fn calc_div(self, rhs: Rhs) -> Result<Self::Output, Self::Rejection>;
}

/// `self + rhs` by the plain `checked_add`.
pub trait CalcAdd<Rhs>: Sized {
    /// The sum: what `checked_add` returns.
    type Output;
    /// Why `checked_add` can fail.
    type Rejection;
    /// `self.checked_add(rhs)`.
    fn calc_add(self, rhs: Rhs) -> Result<Self::Output, Self::Rejection>;
}

/// `self - rhs` by the plain `checked_sub`.
pub trait CalcSub<Rhs>: Sized {
    /// The difference: what `checked_sub` returns.
    type Output;
    /// Why `checked_sub` can fail.
    type Rejection;
    /// `self.checked_sub(rhs)`.
    fn calc_sub(self, rhs: Rhs) -> Result<Self::Output, Self::Rejection>;
}

/// `-self`, for the signed values.
pub trait CalcNeg: Sized {
    /// `-self`.
    fn calc_neg(self) -> Self;
}

/// The sign of a value type: what a quantity's division names, and which
/// integer a step takes ([`Operand`]).
pub trait Signedness {
    /// The sign.
    type Sign: Sign;
}

impl<U: Unit, N: Signedness> Signedness for Quantity<U, N> {
    type Sign = N::Sign;
}

impl<S: Sign> Signedness for Rational<S> {
    type Sign = S;
}

impl<Sc: Scale, S: Sign> Signedness for FixedPoint<Sc, S> {
    type Sign = S;
}

// Multiplication.

impl<S: Sign, F: Multiplier<Rational<S>>> CalcMul<F> for Rational<S> {
    type Output = F::Product;
    type Rejection = F::Rejection;

    #[cfg_attr(creusot, ensures(rhs.product_log(self, result)))]
    fn calc_mul(self, rhs: F) -> Result<F::Product, F::Rejection> {
        self.checked_mul(rhs)
    }
}

impl<Sc: Scale, S: Sign, F: Multiplier<FixedPoint<Sc, S>>> CalcMul<F> for FixedPoint<Sc, S> {
    type Output = F::Product;
    type Rejection = F::Rejection;

    #[cfg_attr(creusot, ensures(rhs.product_log(self, result)))]
    fn calc_mul(self, rhs: F) -> Result<F::Product, F::Rejection> {
        self.checked_mul(rhs)
    }
}

// A quantity times a pure number keeps its unit. The right-hand side is
// listed by type so that a quantity on the right can dispatch on its unit
// (`QuantityTimes`): a numeric quantity is a number, a rate converts.
macro_rules! quantity_times_number {
    ($rhs:ty, [$($generics:tt)*]) => {
impl<U: Unit, N: Copy, $($generics)*> CalcMul<$rhs> for Quantity<U, N>
where
    $rhs: Multiplier<N>,
{
    type Output = Quantity<U, <$rhs as Multiplier<N>>::Product>;
    type Rejection = <$rhs as Multiplier<N>>::Rejection;

    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && rhs.product_log(self.number_log(), Ok(r.number_log())),
        Err(e) => rhs.product_log(self.number_log(), Err(e)),
    }))]
    fn calc_mul(self, rhs: $rhs) -> Result<Self::Output, Self::Rejection> {
        self.checked_mul(rhs)
    }
}
    };
}

quantity_times_number!(Rational<S2>, [S2: Sign]);
quantity_times_number!(FixedPoint<Sc2, S2>, [Sc2: Scale, S2: Sign]);
quantity_times_number!(Share, []);
quantity_times_number!(u64, []);
quantity_times_number!(i64, []);

impl<U: Unit, N: Copy, V: Unit, M> CalcMul<Quantity<V, M>> for Quantity<U, N>
where
    Quantity<U, N>: QuantityTimes<V, <V as Unit>::Numeric, M>,
{
    type Output = <Quantity<U, N> as QuantityTimes<V, <V as Unit>::Numeric, M>>::Output;
    type Rejection = <Quantity<U, N> as QuantityTimes<V, <V as Unit>::Numeric, M>>::Rejection;

    #[cfg_attr(creusot, ensures(self.times_log(rhs, result)))]
    fn calc_mul(self, rhs: Quantity<V, M>) -> Result<Self::Output, Self::Rejection> {
        self.times(rhs)
    }
}

/// A quantity times a quantity of the unit `V`, by what `V` is (`Marker`
/// is `V::Numeric`): a numeric quantity is a number and the unit is kept; a
/// rate, so much `D` per this unit, converts the amount into `D`.
///
/// Not implemented outside the crate.
#[doc(hidden)]
pub trait QuantityTimes<V: Unit, Marker, M>: Sized {
    /// The product.
    type Output;
    /// Why the product can fail.
    type Rejection;

    /// Whether `result` is the outcome of `self * rhs`, in logic.
    #[cfg(creusot)]
    #[logic]
    fn times_log(self, rhs: Quantity<V, M>, result: Result<Self::Output, Self::Rejection>) -> bool;

    /// `self * rhs`.
    #[cfg_attr(creusot, ensures(self.times_log(rhs, result)))]
    fn times(self, rhs: Quantity<V, M>) -> Result<Self::Output, Self::Rejection>;
}

impl<U: Unit, N: Copy, V: Unit<Numeric = PerOne<K>>, const K: u128, M>
    QuantityTimes<V, PerOne<K>, M> for Quantity<U, N>
where
    Quantity<V, M>: Multiplier<N>,
{
    type Output = Quantity<U, <Quantity<V, M> as Multiplier<N>>::Product>;
    type Rejection = <Quantity<V, M> as Multiplier<N>>::Rejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn times_log(self, rhs: Quantity<V, M>, result: Result<Self::Output, Self::Rejection>) -> bool {
        pearlite! {
            match result {
                Ok(r) => r.unit_log() == self.unit_log()
                    && rhs.product_log(self.number_log(), Ok(r.number_log())),
                Err(e) => rhs.product_log(self.number_log(), Err(e)),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.times_log(rhs, result)))]
    fn times(self, rhs: Quantity<V, M>) -> Result<Self::Output, Self::Rejection> {
        self.checked_mul(rhs)
    }
}

// An amount times a rate, so much `D` per `C`: the amount in `D`, exact,
// as the plain `convert`. The rate's base must be the amount's unit
// (`UnitMismatch` at run time otherwise).
impl<C: Unit, D: Unit, S: Sign, N: Number<S>> QuantityTimes<Per<D, C>, NotNumeric, Rational<S>>
    for Quantity<C, N>
{
    type Output = Quantity<D, Rational<S>>;
    type Rejection = QuantityRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn times_log(
        self,
        rhs: Quantity<Per<D, C>, Rational<S>>,
        result: Result<Quantity<D, Rational<S>>, QuantityRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => rhs.unit_log().1.same_log(self.unit_log())
                    && r.unit_log() == rhs.unit_log().0
                    && exists<a: Rational<S>> self.number_log().is_value_log(a)
                        && r.number_log().snum_log()
                            * (a.den_log() * rhs.number_log().den_log())
                            == (a.snum_log() * rhs.number_log().snum_log())
                                * r.number_log().den_log(),
                Err(QuantityRejection::UnitMismatch(_)) =>
                    !rhs.unit_log().1.same_log(self.unit_log()),
                Err(QuantityRejection::Overflow(_)) => rhs.unit_log().1.same_log(self.unit_log()),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.times_log(rhs, result)))]
    fn times(
        self,
        rhs: Quantity<Per<D, C>, Rational<S>>,
    ) -> Result<Quantity<D, Rational<S>>, QuantityRejection> {
        let unit = rhs.unit();
        if !unit.1.same_unit(self.unit()) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number().to_rational().mul_core(rhs.number()) {
            Ok(number) => Ok(Quantity::pair(number, unit.0)),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }
}

// An amount times a rate whose number is a decimal, as a stored rate is:
// the same conversion on the exact value of the rate.
impl<C: Unit, D: Unit, S: Sign, N: Number<S>, Sc: Scale>
    QuantityTimes<Per<D, C>, NotNumeric, FixedPoint<Sc, S>> for Quantity<C, N>
{
    type Output = Quantity<D, Rational<S>>;
    type Rejection = QuantityRejection;

    #[cfg(creusot)]
    #[logic(open)]
    fn times_log(
        self,
        rhs: Quantity<Per<D, C>, FixedPoint<Sc, S>>,
        result: Result<Quantity<D, Rational<S>>, QuantityRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => rhs.unit_log().1.same_log(self.unit_log())
                    && r.unit_log() == rhs.unit_log().0
                    && exists<a: Rational<S>, b: Rational<S>> self.number_log().is_value_log(a)
                        && rhs.number_log().is_value_log(b)
                        && r.number_log().snum_log() * (a.den_log() * b.den_log())
                            == (a.snum_log() * b.snum_log()) * r.number_log().den_log(),
                Err(QuantityRejection::UnitMismatch(_)) =>
                    !rhs.unit_log().1.same_log(self.unit_log()),
                Err(QuantityRejection::Overflow(_)) => rhs.unit_log().1.same_log(self.unit_log()),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.times_log(rhs, result)))]
    fn times(
        self,
        rhs: Quantity<Per<D, C>, FixedPoint<Sc, S>>,
    ) -> Result<Quantity<D, Rational<S>>, QuantityRejection> {
        let rate = rhs.with_rational_number();
        proof_assert!(rate.unit_log() == rhs.unit_log());
        proof_assert!(rhs.number_log().is_value_log(rate.number_log()));
        <Self as QuantityTimes<Per<D, C>, NotNumeric, Rational<S>>>::times(self, rate)
    }
}

// Division.

// A pure number divided by a pure number. Listed by type, as for `*`.
macro_rules! number_over_number {
    ($lhs:ty, [$($lg:tt)*], $rhs:ty, [$($rg:tt)*]) => {
impl<S: Sign, $($lg)* $($rg)*> CalcDiv<$rhs> for $lhs
where
    $rhs: PureValue<S>,
{
    type Output = Rational<S>;
    type Rejection = DivRejection;

    #[cfg_attr(creusot, ensures(
        <$lhs>::checked_div::<$rhs>.postcondition((self, rhs), result)
    ))]
    fn calc_div(self, rhs: $rhs) -> Result<Rational<S>, DivRejection> {
        self.checked_div(rhs)
    }
}
    };
}

macro_rules! number_over {
    ($lhs:ty, [$($lg:tt)*]) => {
        number_over_number!($lhs, [$($lg)*], Rational<S2>, [S2: Sign]);
        number_over_number!($lhs, [$($lg)*], FixedPoint<Sc2, S2>, [Sc2: Scale, S2: Sign]);
        number_over_number!($lhs, [$($lg)*], Share, []);
        number_over_number!($lhs, [$($lg)*], u64, []);
        number_over_number!($lhs, [$($lg)*], i64, []);

impl<S: Sign, V: Unit, M, $($lg)*> CalcDiv<Quantity<V, M>> for $lhs
where
    $lhs: NumberOver<V, <V as Unit>::Numeric, M, S>,
{
    type Output = <$lhs as NumberOver<V, <V as Unit>::Numeric, M, S>>::Output;
    type Rejection = DivRejection;

    #[cfg_attr(creusot, ensures(self.over_log(rhs, result)))]
    fn calc_div(self, rhs: Quantity<V, M>) -> Result<Self::Output, DivRejection> {
        self.over(rhs)
    }
}

impl<S: Sign, V: Unit<Numeric = PerOne<K>>, const K: u128, M, $($lg)*>
    NumberOver<V, PerOne<K>, M, S> for $lhs
where
    Quantity<V, M>: PureValue<S>,
{
    type Output = Rational<S>;

    #[cfg(creusot)]
    #[logic(open, prophetic)]
    fn over_log(self, rhs: Quantity<V, M>, result: Result<Rational<S>, DivRejection>) -> bool {
        pearlite! { <$lhs>::checked_div::<Quantity<V, M>>.postcondition((self, rhs), result) }
    }

    #[cfg_attr(creusot, ensures(self.over_log(rhs, result)))]
    fn over(self, rhs: Quantity<V, M>) -> Result<Rational<S>, DivRejection> {
        self.checked_div(rhs)
    }
}

// A pure number divided by a rate: the reciprocal rate, scaled.
impl<S: Sign, Q: Unit, B: Unit, $($lg)*> NumberOver<Per<Q, B>, NotNumeric, Rational<S>, S>
    for $lhs
{
    type Output = Quantity<Per<B, Q>, Rational<S>>;

    #[cfg(creusot)]
    #[logic(open, prophetic)]
    fn over_log(
        self,
        rhs: Quantity<Per<Q, B>, Rational<S>>,
        result: Result<Quantity<Per<B, Q>, Rational<S>>, DivRejection>,
    ) -> bool {
        pearlite! {
            match result {
                Ok(r) => r.unit_log() == Per(rhs.unit_log().1, rhs.unit_log().0)
                    && exists<a: Rational<S>> self.is_value_log(a)
                        && r.number_log().snum_log()
                            * (a.den_log() * rhs.number_log().snum_log())
                            == (a.snum_log() * rhs.number_log().den_log())
                                * r.number_log().den_log(),
                Err(DivRejection::DivisionByZero(_)) => rhs.number_log().num_log() == 0,
                Err(DivRejection::Overflow(_)) => rhs.number_log().num_log() != 0,
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.over_log(rhs, result)))]
    fn over(
        self,
        rhs: Quantity<Per<Q, B>, Rational<S>>,
    ) -> Result<Quantity<Per<B, Q>, Rational<S>>, DivRejection> {
        let unit = rhs.unit();
        match Number::<S>::to_rational(self).div_core(rhs.number()) {
            Ok(number) => Ok(Quantity::pair(number, Per(unit.1, unit.0))),
            Err(e) => Err(e),
        }
    }
}
    };
}

number_over!(Rational<S>, []);
number_over!(FixedPoint<Sc, S>, [Sc: Scale,]);

/// A pure number divided by a quantity of the unit `V`, by what `V` is
/// (`Marker` is `V::Numeric`): a numeric quantity is a number, and a rate
/// gives the reciprocal rate.
///
/// Not implemented outside the crate.
#[doc(hidden)]
pub trait NumberOver<V: Unit, Marker, M, S: Sign>: Sized {
    /// The quotient.
    type Output;

    /// Whether `result` is the outcome of `self / rhs`, in logic.
    #[cfg(creusot)]
    #[logic(prophetic)]
    fn over_log(self, rhs: Quantity<V, M>, result: Result<Self::Output, DivRejection>) -> bool;

    /// `self / rhs`.
    #[cfg_attr(creusot, ensures(self.over_log(rhs, result)))]
    fn over(self, rhs: Quantity<V, M>) -> Result<Self::Output, DivRejection>;
}

impl<U: Unit, N: Copy + Signedness, D: Divisor<U, N, N::Sign>> CalcDiv<D> for Quantity<U, N> {
    type Output = D::Output;
    type Rejection = D::Rejection;

    #[cfg_attr(creusot, ensures(rhs.quotient_log(self, result)))]
    fn calc_div(self, rhs: D) -> Result<D::Output, D::Rejection> {
        self.checked_div::<N::Sign, D>(rhs)
    }
}

// Addition.

impl<S: Sign, A: PureValue<S>> CalcAdd<A> for Rational<S> {
    type Output = Rational<S>;
    type Rejection = Overflow;

    #[cfg_attr(creusot, ensures(
        Rational::<S>::checked_add::<A>.postcondition((self, rhs), result)
    ))]
    fn calc_add(self, rhs: A) -> Result<Rational<S>, Overflow> {
        self.checked_add(rhs)
    }
}

impl<Sc: Scale, S: Sign, A: Addend<Sc, S>> CalcAdd<A> for FixedPoint<Sc, S> {
    type Output = A::Sum;
    type Rejection = Overflow;

    #[cfg_attr(creusot, ensures(rhs.sum_log(self, result)))]
    fn calc_add(self, rhs: A) -> Result<A::Sum, Overflow> {
        self.checked_add(rhs)
    }
}

impl<U: Unit, S: Sign, M: Number<S>> CalcAdd<Quantity<U, M>> for Quantity<U, Rational<S>> {
    type Output = Quantity<U, Rational<S>>;
    type Rejection = QuantityRejection;

    #[cfg_attr(creusot, ensures(
        Quantity::<U, Rational<S>>::checked_add::<M>.postcondition((self, rhs), result)
    ))]
    fn calc_add(self, rhs: Quantity<U, M>) -> Result<Self, QuantityRejection> {
        self.checked_add(rhs)
    }
}

impl<U: Unit, Sc: Scale, S: Sign, M: Addend<Sc, S>> CalcAdd<Quantity<U, M>>
    for Quantity<U, FixedPoint<Sc, S>>
{
    type Output = Quantity<U, M::Sum>;
    type Rejection = QuantityRejection;

    #[cfg_attr(creusot, ensures(
        Quantity::<U, FixedPoint<Sc, S>>::checked_add::<M>.postcondition((self, rhs), result)
    ))]
    fn calc_add(self, rhs: Quantity<U, M>) -> Result<Quantity<U, M::Sum>, QuantityRejection> {
        self.checked_add(rhs)
    }
}

// Subtraction.

impl<A: PureValue<Unsigned>> CalcSub<A> for Rational<Unsigned> {
    type Output = Rational<Unsigned>;
    type Rejection = SubRejection;

    #[cfg_attr(creusot, ensures(
        Rational::<Unsigned>::checked_sub::<A>.postcondition((self, rhs), result)
    ))]
    fn calc_sub(self, rhs: A) -> Result<Rational<Unsigned>, SubRejection> {
        self.checked_sub(rhs)
    }
}

impl<A: PureValue<Signed>> CalcSub<A> for Rational<Signed> {
    type Output = Rational<Signed>;
    type Rejection = Overflow;

    #[cfg_attr(creusot, ensures(
        Rational::<Signed>::checked_sub::<A>.postcondition((self, rhs), result)
    ))]
    fn calc_sub(self, rhs: A) -> Result<Rational<Signed>, Overflow> {
        self.checked_sub(rhs)
    }
}

impl<Sc: Scale, S: Sign, A: Subtrahend<Sc, S>> CalcSub<A> for FixedPoint<Sc, S> {
    type Output = A::Difference;
    type Rejection = A::Rejection;

    #[cfg_attr(creusot, ensures(rhs.difference_log(self, result)))]
    fn calc_sub(self, rhs: A) -> Result<A::Difference, A::Rejection> {
        self.checked_sub(rhs)
    }
}

impl<U: Unit, M: Number<Unsigned>> CalcSub<Quantity<U, M>> for Quantity<U, Rational<Unsigned>> {
    type Output = Quantity<U, Rational<Unsigned>>;
    type Rejection = QuantitySubRejection;

    #[cfg_attr(creusot, ensures(
        Quantity::<U, Rational<Unsigned>>::checked_sub::<M>.postcondition((self, rhs), result)
    ))]
    fn calc_sub(self, rhs: Quantity<U, M>) -> Result<Self, QuantitySubRejection> {
        self.checked_sub(rhs)
    }
}

impl<U: Unit, M: Number<Signed>> CalcSub<Quantity<U, M>> for Quantity<U, Rational<Signed>> {
    type Output = Quantity<U, Rational<Signed>>;
    type Rejection = QuantityRejection;

    #[cfg_attr(creusot, ensures(
        Quantity::<U, Rational<Signed>>::checked_sub::<M>.postcondition((self, rhs), result)
    ))]
    fn calc_sub(self, rhs: Quantity<U, M>) -> Result<Self, QuantityRejection> {
        self.checked_sub(rhs)
    }
}

impl<U: Unit, Sc: Scale, M: Subtrahend<Sc, Unsigned, Rejection = SubRejection>>
    CalcSub<Quantity<U, M>> for Quantity<U, FixedPoint<Sc, Unsigned>>
{
    type Output = Quantity<U, M::Difference>;
    type Rejection = QuantitySubRejection;

    #[cfg_attr(creusot, ensures(
        Quantity::<U, FixedPoint<Sc, Unsigned>>::checked_sub::<M>
            .postcondition((self, rhs), result)
    ))]
    fn calc_sub(
        self,
        rhs: Quantity<U, M>,
    ) -> Result<Quantity<U, M::Difference>, QuantitySubRejection> {
        self.checked_sub(rhs)
    }
}

impl<U: Unit, Sc: Scale, M: Subtrahend<Sc, Signed, Rejection = Overflow>> CalcSub<Quantity<U, M>>
    for Quantity<U, FixedPoint<Sc, Signed>>
{
    type Output = Quantity<U, M::Difference>;
    type Rejection = QuantityRejection;

    #[cfg_attr(creusot, ensures(
        Quantity::<U, FixedPoint<Sc, Signed>>::checked_sub::<M>.postcondition((self, rhs), result)
    ))]
    fn calc_sub(
        self,
        rhs: Quantity<U, M>,
    ) -> Result<Quantity<U, M::Difference>, QuantityRejection> {
        self.checked_sub(rhs)
    }
}

// Negation.

impl<Sc: Scale> CalcNeg for FixedPoint<Sc, Signed> {
    #[cfg_attr(creusot, ensures(FixedPoint::<Sc, Signed>::neg.postcondition((self,), result)))]
    fn calc_neg(self) -> Self {
        FixedPoint::neg(self)
    }
}

impl CalcNeg for Rational<Signed> {
    #[cfg_attr(creusot, ensures(Rational::<Signed>::neg.postcondition((self,), result)))]
    fn calc_neg(self) -> Self {
        Rational::neg(self)
    }
}

impl<U: Unit, Sc: Scale> CalcNeg for Quantity<U, FixedPoint<Sc, Signed>> {
    #[cfg_attr(creusot, ensures(
        Quantity::<U, FixedPoint<Sc, Signed>>::neg.postcondition((self,), result)
    ))]
    fn calc_neg(self) -> Self {
        Quantity::neg(self)
    }
}

// Rounding.

/// `self` rounded to the type `O` by the plain `round`: the scale is the
/// one `O` has.
pub trait CalcRound<O>: Sized {
    /// Why `round` can fail.
    type Rejection;
    /// `self.round(rounding)`.
    fn calc_round(self, rounding: Rounding) -> Result<O, Self::Rejection>;
}

impl<S: Sign, T: StaticScale> CalcRound<FixedPoint<T, S>> for Rational<S> {
    type Rejection = Overflow;

    #[cfg_attr(creusot, ensures(
        Rational::<S>::round::<T>.postcondition((self, rounding), result)
    ))]
    fn calc_round(self, rounding: Rounding) -> Result<FixedPoint<T, S>, Overflow> {
        self.round(rounding)
    }
}

impl<Sc: Scale, S: Sign, T: StaticScale> CalcRound<FixedPoint<T, S>> for FixedPoint<Sc, S> {
    type Rejection = Overflow;

    #[cfg_attr(creusot, ensures(
        FixedPoint::<Sc, S>::round::<T>.postcondition((self, rounding), result)
    ))]
    fn calc_round(self, rounding: Rounding) -> Result<FixedPoint<T, S>, Overflow> {
        self.round(rounding)
    }
}

impl<U: Unit, S: Sign, T: ScaleFor<U>> CalcRound<Quantity<U, FixedPoint<T, S>>>
    for Quantity<U, Rational<S>>
{
    type Rejection = T::Rejection;

    #[cfg_attr(creusot, ensures(
        Quantity::<U, Rational<S>>::round::<T>.postcondition((self, rounding), result)
    ))]
    fn calc_round(self, rounding: Rounding) -> Result<Quantity<U, FixedPoint<T, S>>, T::Rejection> {
        self.round(rounding)
    }
}

impl<U: Unit, Sc: Scale, S: Sign, T: ScaleFor<U>> CalcRound<Quantity<U, FixedPoint<T, S>>>
    for Quantity<U, FixedPoint<Sc, S>>
{
    type Rejection = T::Rejection;

    #[cfg_attr(creusot, ensures(
        Quantity::<U, FixedPoint<Sc, S>>::round::<T>.postcondition((self, rounding), result)
    ))]
    fn calc_round(self, rounding: Rounding) -> Result<Quantity<U, FixedPoint<T, S>>, T::Rejection> {
        self.round(rounding)
    }
}

// A pure number rounded straight into a numeric unit: the value kept (`0.8`
// is `80 %`), then rounded to the scale of `O`.
macro_rules! round_into_numeric {
    ($ty:ty, [$($generics:tt)*]) => {
impl<V: NumericUnit + StaticUnit, T: ScaleFor<V>, $($generics)*>
    CalcRound<Quantity<V, FixedPoint<T, S>>> for $ty
{
    type Rejection = T::Rejection;

    #[cfg_attr(creusot, ensures(match result {
        Err(_) => true,
        Ok(r) => exists<q: Quantity<V, Rational<S>>>
            <$ty>::try_with_unit::<V>.postcondition((self,), Ok(q))
                && Quantity::<V, Rational<S>>::round::<T>.postcondition((q, rounding), Ok(r)),
    }))]
    fn calc_round(self, rounding: Rounding) -> Result<Quantity<V, FixedPoint<T, S>>, T::Rejection> {
        match self.try_with_unit::<V>() {
            Ok(q) => q.round(rounding),
            Err(e) => Err(T::Rejection::from(e)),
        }
    }
}
    };
}

round_into_numeric!(Rational<S>, [S: Sign]);
round_into_numeric!(FixedPoint<Sc, S>, [Sc: Scale, S: Sign]);

/// `self` rounded to a scale known at run time by the plain `round_to`.
pub trait CalcRoundTo: Sized {
    /// The rounded value: what `round_to` returns.
    type Output;
    /// `self.round_to(scale, rounding)`.
    fn calc_round_to(self, scale: AnyScale, rounding: Rounding) -> Result<Self::Output, Overflow>;
}

macro_rules! calc_round_to {
    ($ty:ty, $out:ty, [$($generics:tt)*]) => {
impl<$($generics)*> CalcRoundTo for $ty {
    type Output = $out;

    #[cfg_attr(creusot, ensures(
        <$ty>::round_to.postcondition((self, scale, rounding), result)
    ))]
    fn calc_round_to(self, scale: AnyScale, rounding: Rounding) -> Result<$out, Overflow> {
        self.round_to(scale, rounding)
    }
}
    };
}

calc_round_to!(Rational<S>, FixedPoint<AnyScale, S>, [S: Sign]);
calc_round_to!(FixedPoint<Sc, S>, FixedPoint<AnyScale, S>, [Sc: Scale, S: Sign]);
calc_round_to!(Quantity<U, Rational<S>>, Quantity<U, FixedPoint<AnyScale, S>>, [U: Unit, S: Sign]);
calc_round_to!(
    Quantity<U, FixedPoint<Sc, S>>,
    Quantity<U, FixedPoint<AnyScale, S>>,
    [U: Unit, Sc: Scale, S: Sign]
);

// ------------------------------------------------------------------- entries

macro_rules! calc_entry {
    ($ty:ty, [$($generics:tt)*]) => {
impl<$($generics)*> $ty {
    /// Starts a calculation with this value; errors collect in
    /// [`CalcError`]. An operator on the value does the same
    /// (`value * x` is `value.calc() * x`). See [`Calc`].
    #[cfg_attr(creusot, ensures(result.result_log() == Ok(self)))]
    pub fn calc(self) -> Calc<Self> {
        Calc(Ok(self))
    }
}
    };
}

calc_entry!(Rational<S>, [S: Sign]);
calc_entry!(FixedPoint<Sc, S>, [Sc: Scale, S: Sign]);
calc_entry!(Quantity<U, N>, [U: Unit, N]);

// --------------------------------------------------------------- the carrier

impl<T, E> Calc<T, E> {
    /// The result: the value, or the first error. The one way out of a
    /// calculation.
    #[cfg_attr(creusot, ensures(result == self.result_log()))]
    pub fn done(self) -> Result<T, E> {
        self.0
    }

    /// The outcome of one plain step as a carrier: the value kept, a
    /// rejection converted by `E::from`.
    #[cfg_attr(creusot, ensures(lifted(step, result)))]
    pub(crate) fn lift<R>(step: Result<T, R>) -> Self
    where
        E: From<R>,
    {
        match step {
            Ok(value) => Calc(Ok(value)),
            Err(rejection) => Calc(Err(E::from(rejection))),
        }
    }

    /// Runs any fallible step on the value: an error is passed through, and
    /// otherwise the result is `step(value)` with a rejection converted by
    /// `E::from`. For what the carrier has no method for.
    #[cfg_attr(creusot, requires(match self.result_log() {
        Ok(v) => step.precondition((v,)),
        Err(_) => true,
    }))]
    #[cfg_attr(creusot, ensures(match self.result_log() {
        Err(e) => result.result_log() == Err(e),
        Ok(v) => exists<r: Result<T2, R>> step.postcondition_once((v,), r) && lifted(r, result),
    }))]
    pub fn and_then<T2, R, F: FnOnce(T) -> Result<T2, R>>(self, step: F) -> Calc<T2, E>
    where
        E: From<R>,
    {
        match self.0 {
            Err(e) => Calc(Err(e)),
            Ok(v) => Calc::lift(step(v)),
        }
    }

    /// `self * rhs`: the plain `checked_mul` lifted. An error on the left is
    /// passed through, then one on the right; otherwise the result is what
    /// `checked_mul` returns, a rejection converted by `E::from`.
    #[cfg_attr(creusot, ensures(match self.result_log() {
        Err(e) => result.result_log() == Err(e),
        Ok(v) => match rhs.value_log() {
            Err(e) => result.result_log() == Err(e),
            Ok(f) => exists<r: Result<<T as CalcMul<R::Value>>::Output,
                    <T as CalcMul<R::Value>>::Rejection>>
                <T as CalcMul<R::Value>>::calc_mul.postcondition((v, f), r) && lifted(r, result),
        },
    }))]
    #[allow(clippy::should_implement_trait)]
    pub fn mul<R: Operand<E, <T as Signedness>::Sign>>(self, rhs: R) -> Calc<T::Output, E>
    where
        T: Signedness + CalcMul<R::Value>,
        E: From<T::Rejection>,
    {
        let v = match self.0 {
            Ok(v) => v,
            Err(e) => return Calc(Err(e)),
        };
        let f = match rhs.into_value() {
            Ok(f) => f,
            Err(e) => return Calc(Err(e)),
        };
        let step = v.calc_mul(f);
        #[cfg(creusot)]
        let witness = snapshot!(step);
        let out = Calc::lift(step);
        proof_assert!(lifted(*witness, out));
        out
    }

    /// `self / rhs`: the plain `checked_div` lifted, as [`Calc::mul`].
    #[cfg_attr(creusot, ensures(match self.result_log() {
        Err(e) => result.result_log() == Err(e),
        Ok(v) => match rhs.value_log() {
            Err(e) => result.result_log() == Err(e),
            Ok(f) => exists<r: Result<<T as CalcDiv<R::Value>>::Output,
                    <T as CalcDiv<R::Value>>::Rejection>>
                <T as CalcDiv<R::Value>>::calc_div.postcondition((v, f), r) && lifted(r, result),
        },
    }))]
    #[allow(clippy::should_implement_trait)]
    pub fn div<R: Operand<E, <T as Signedness>::Sign>>(self, rhs: R) -> Calc<T::Output, E>
    where
        T: Signedness + CalcDiv<R::Value>,
        E: From<T::Rejection>,
    {
        let v = match self.0 {
            Ok(v) => v,
            Err(e) => return Calc(Err(e)),
        };
        let f = match rhs.into_value() {
            Ok(f) => f,
            Err(e) => return Calc(Err(e)),
        };
        let step = v.calc_div(f);
        #[cfg(creusot)]
        let witness = snapshot!(step);
        let out = Calc::lift(step);
        proof_assert!(lifted(*witness, out));
        out
    }

    /// `self + rhs`: the plain `checked_add` lifted, as [`Calc::mul`].
    #[cfg_attr(creusot, ensures(match self.result_log() {
        Err(e) => result.result_log() == Err(e),
        Ok(v) => match rhs.value_log() {
            Err(e) => result.result_log() == Err(e),
            Ok(f) => exists<r: Result<<T as CalcAdd<R::Value>>::Output,
                    <T as CalcAdd<R::Value>>::Rejection>>
                <T as CalcAdd<R::Value>>::calc_add.postcondition((v, f), r) && lifted(r, result),
        },
    }))]
    #[allow(clippy::should_implement_trait)]
    pub fn add<R: Operand<E, <T as Signedness>::Sign>>(self, rhs: R) -> Calc<T::Output, E>
    where
        T: Signedness + CalcAdd<R::Value>,
        E: From<T::Rejection>,
    {
        let v = match self.0 {
            Ok(v) => v,
            Err(e) => return Calc(Err(e)),
        };
        let f = match rhs.into_value() {
            Ok(f) => f,
            Err(e) => return Calc(Err(e)),
        };
        let step = v.calc_add(f);
        #[cfg(creusot)]
        let witness = snapshot!(step);
        let out = Calc::lift(step);
        proof_assert!(lifted(*witness, out));
        out
    }

    /// `self - rhs`: the plain `checked_sub` lifted, as [`Calc::mul`].
    #[cfg_attr(creusot, ensures(match self.result_log() {
        Err(e) => result.result_log() == Err(e),
        Ok(v) => match rhs.value_log() {
            Err(e) => result.result_log() == Err(e),
            Ok(f) => exists<r: Result<<T as CalcSub<R::Value>>::Output,
                    <T as CalcSub<R::Value>>::Rejection>>
                <T as CalcSub<R::Value>>::calc_sub.postcondition((v, f), r) && lifted(r, result),
        },
    }))]
    #[allow(clippy::should_implement_trait)]
    pub fn sub<R: Operand<E, <T as Signedness>::Sign>>(self, rhs: R) -> Calc<T::Output, E>
    where
        T: Signedness + CalcSub<R::Value>,
        E: From<T::Rejection>,
    {
        let v = match self.0 {
            Ok(v) => v,
            Err(e) => return Calc(Err(e)),
        };
        let f = match rhs.into_value() {
            Ok(f) => f,
            Err(e) => return Calc(Err(e)),
        };
        let step = v.calc_sub(f);
        #[cfg(creusot)]
        let witness = snapshot!(step);
        let out = Calc::lift(step);
        proof_assert!(lifted(*witness, out));
        out
    }

    /// `-self`, for a signed value: an error is passed through, a value is
    /// negated. Cannot fail.
    #[cfg_attr(creusot, ensures(match self.result_log() {
        Err(e) => result.result_log() == Err(e),
        Ok(v) => exists<r: T> <T as CalcNeg>::calc_neg.postcondition((v,), r)
            && result.result_log() == Ok(r),
    }))]
    #[allow(clippy::should_implement_trait)]
    pub fn neg(self) -> Self
    where
        T: CalcNeg,
    {
        match self.0 {
            Err(e) => Calc(Err(e)),
            Ok(v) => Calc(Ok(v.calc_neg())),
        }
    }
}

// ------------------------------------------- the other methods, where present
//
// Each is the plain method of the same name lifted: an error is passed
// through, and otherwise the result is what the plain method returns, a
// rejection converted by `E::from`.

macro_rules! lifted_method {
    (
        impl[$($generics:tt)*] $inner:ty;
        $(#[$doc:meta])*
        fn $name:ident[$($method_generics:tt)*]($($arg:ident: $arg_ty:ty),*) -> $out:ty, $rejection:ty;
        call[$($turbofish:tt)*]
        where[$($bounds:tt)*]
    ) => {
        lifted_method! {
            impl[$($generics)*] $inner;
            $(#[$doc])*
            fn $name = $name[$($method_generics)*]($($arg: $arg_ty),*) -> $out, $rejection;
            call[$($turbofish)*]
            where[$($bounds)*]
        }
    };
    (
        impl[$($generics:tt)*] $inner:ty;
        $(#[$doc:meta])*
        fn $name:ident = $plain:ident[$($method_generics:tt)*]($($arg:ident: $arg_ty:ty),*)
            -> $out:ty, $rejection:ty;
        call[$($turbofish:tt)*]
        where[$($bounds:tt)*]
    ) => {
impl<E, $($generics)*> Calc<$inner, E> {
    $(#[$doc])*
    #[cfg_attr(creusot, ensures(match self.result_log() {
        Err(e) => result.result_log() == Err(e),
        Ok(v) => exists<r: Result<$out, $rejection>>
            <$inner>::$plain::<$($turbofish)*>.postcondition((v, $($arg),*), r)
                && lifted(r, result),
    }))]
    pub fn $name<$($method_generics)*>(self, $($arg: $arg_ty),*) -> Calc<$out, E>
    where
        E: From<$rejection>,
        $($bounds)*
    {
        match self.0 {
            Err(e) => Calc(Err(e)),
            Ok(v) => {
                // The step's own result is the witness of the contract.
                let step = v.$plain::<$($turbofish)*>($($arg),*);
                #[cfg(creusot)]
                let witness = snapshot!(step);
                let out = Calc::lift(step);
                proof_assert!(lifted(*witness, out));
                out
            }
        }
    }
}
    };
}

// As `lifted_method!`, for a method whose one argument may itself be a
// calculation in progress: an error on the left is passed through, then one
// on the right, as for the operators.
macro_rules! lifted_operand_method {
    (
        impl[$($generics:tt)*] $inner:ty;
        $(#[$doc:meta])*
        fn $name:ident[$($method_generics:tt)*]($arg:ident: $arg_ty:ty, sign $sg:ty)
            -> $out:ty, $rejection:ty;
        call[$($turbofish:tt)*]
        where[$($bounds:tt)*]
    ) => {
impl<E, $($generics)*> Calc<$inner, E> {
    $(#[$doc])*
    #[cfg_attr(creusot, ensures(match self.result_log() {
        Err(e) => result.result_log() == Err(e),
        Ok(v) => match $arg.value_log() {
            Err(e) => result.result_log() == Err(e),
            Ok(f) => exists<r: Result<$out, $rejection>>
                <$inner>::$name::<$($turbofish)*>.postcondition((v, f), r) && lifted(r, result),
        },
    }))]
    pub fn $name<$($method_generics)*>(
        self,
        $arg: impl Operand<E, $sg, Value = $arg_ty>,
    ) -> Calc<$out, E>
    where
        E: From<$rejection>,
        $($bounds)*
    {
        let v = match self.0 {
            Ok(v) => v,
            Err(e) => return Calc(Err(e)),
        };
        let f = match $arg.into_value() {
            Ok(f) => f,
            Err(e) => return Calc(Err(e)),
        };
        let step = v.$name::<$($turbofish)*>(f);
        #[cfg(creusot)]
        let witness = snapshot!(step);
        let out = Calc::lift(step);
        proof_assert!(lifted(*witness, out));
        out
    }
}
    };
}

// A rational quantity.

lifted_method! {
    impl[U: Unit, S: Sign] Quantity<U, Rational<S>>;
    /// The value rounded to the scale `T`; the calculation goes on.
    fn round[T: ScaleFor<U>](rounding: Rounding) -> Quantity<U, FixedPoint<T, S>>, T::Rejection;
    call[T]
    where[]
}

lifted_method! {
    impl[U: Unit, S: Sign] Quantity<U, Rational<S>>;
    /// The same value at the scale `T`, exactly.
    fn rescale[T: ScaleFor<U>]() -> Quantity<U, FixedPoint<T, S>>, T::RescaleRejection;
    call[T]
    where[]
}

lifted_method! {
    impl[U: Unit, S: Sign] Quantity<U, Rational<S>>;
    /// The value rounded to a scale known at run time.
    fn round_to[](scale: AnyScale, rounding: Rounding) -> Quantity<U, FixedPoint<AnyScale, S>>, Overflow;
    call[]
    where[]
}

lifted_method! {
    impl[U: Unit, S: Sign] Quantity<U, Rational<S>>;
    /// The same value at a scale known at run time, exactly.
    fn rescale_to[](scale: AnyScale) -> Quantity<U, FixedPoint<AnyScale, S>>, RescaleRejection;
    call[]
    where[]
}

lifted_operand_method! {
    impl[U: Unit] Quantity<U, Rational<Unsigned>>;
    /// `self - other` as a signed quantity.
    fn signed_sub[M: Number<Unsigned>](other: Quantity<U, M>, sign Unsigned) -> Quantity<U, Rational<Signed>>, QuantityRejection;
    call[M]
    where[]
}

lifted_operand_method! {
    impl[U: Unit] Quantity<U, Rational<Unsigned>>;
    /// `self - other`, or zero when `other` is larger.
    fn saturating_sub[M: Number<Unsigned>](other: Quantity<U, M>, sign Unsigned) -> Quantity<U, Rational<Unsigned>>, QuantityRejection;
    call[M]
    where[]
}

lifted_method! {
    impl[Q: Unit, B: Unit, S: Sign] Quantity<Per<Q, B>, Rational<S>>;
    /// The inverse rate.
    fn inverse[]() -> Quantity<Per<B, Q>, Rational<S>>, DivisionByZero;
    call[]
    where[]
}

// A decimal quantity.

lifted_method! {
    impl[U: Unit, Sc: Scale, S: Sign] Quantity<U, FixedPoint<Sc, S>>;
    /// The value rounded to the scale `T`; the calculation goes on.
    fn round[T: ScaleFor<U>](rounding: Rounding) -> Quantity<U, FixedPoint<T, S>>, T::Rejection;
    call[T]
    where[]
}

lifted_method! {
    impl[U: Unit, Sc: Scale, S: Sign] Quantity<U, FixedPoint<Sc, S>>;
    /// The same value at the scale `T`, exactly.
    fn rescale[T: ScaleFor<U>]() -> Quantity<U, FixedPoint<T, S>>, T::RescaleRejection;
    call[T]
    where[]
}

lifted_method! {
    impl[U: Unit, Sc: Scale, S: Sign] Quantity<U, FixedPoint<Sc, S>>;
    /// The value rounded to a scale known at run time.
    fn round_to[](scale: AnyScale, rounding: Rounding) -> Quantity<U, FixedPoint<AnyScale, S>>, Overflow;
    call[]
    where[]
}

lifted_method! {
    impl[U: Unit, Sc: Scale, S: Sign] Quantity<U, FixedPoint<Sc, S>>;
    /// The same value at a scale known at run time, exactly.
    fn rescale_to[](scale: AnyScale) -> Quantity<U, FixedPoint<AnyScale, S>>, RescaleRejection;
    call[]
    where[]
}

lifted_operand_method! {
    impl[U: Unit, Sc: Scale] Quantity<U, FixedPoint<Sc, Unsigned>>;
    /// `self - other` as a signed quantity, at the finer scale.
    fn signed_sub[Sc2: Scale](other: Quantity<U, FixedPoint<Sc2, Unsigned>>, sign Unsigned) -> Quantity<U, FixedPoint<<Sc as Join<Sc2>>::Out, Signed>>, QuantityRejection;
    call[Sc2]
    where[Sc: Join<Sc2>,]
}

lifted_operand_method! {
    impl[U: Unit, Sc: Scale] Quantity<U, FixedPoint<Sc, Unsigned>>;
    /// `self - other`, or zero when `other` is larger, at the finer scale.
    fn saturating_sub[Sc2: Scale](other: Quantity<U, FixedPoint<Sc2, Unsigned>>, sign Unsigned) -> Quantity<U, FixedPoint<<Sc as Join<Sc2>>::Out, Unsigned>>, QuantityRejection;
    call[Sc2]
    where[Sc: Join<Sc2>,]
}

lifted_operand_method! {
    impl[C: Currency, Sc: Scale, S: Sign] Quantity<C, FixedPoint<Sc, S>>;
    /// The amount converted by `rate`, exact.
    fn convert[D: Unit](rate: Quantity<Per<D, C>, Rational<S>>, sign S) -> Quantity<D, Rational<S>>, QuantityRejection;
    call[D]
    where[]
}

lifted_operand_method! {
    impl[U: Unit, N: Copy] Quantity<U, N>;
    /// The rate `self` per `base`: so much `U` per `V`, exact.
    fn rate_per[S: Sign, V: Unit, M: Number<S>](base: Quantity<V, M>, sign S) -> Quantity<Per<U, V>, Rational<S>>, DivRejection;
    call[S, V, M]
    where[N: Number<S>,]
}

// Rounding to the unit's own scale, in the middle of a chain: `round` with
// the scale named by the unit, where nothing downstream names it.

impl<E, U: Unit, S: Sign> Calc<Quantity<U, Rational<S>>, E>
where
    U::NaturalScale: ScaleFor<U>,
{
    /// The value rounded to the unit's natural scale; the calculation goes
    /// on. `round::<U::NaturalScale>(rounding)`.
    #[cfg_attr(creusot, ensures(
        Calc::<Quantity<U, Rational<S>>, E>::round::<U::NaturalScale>
            .postcondition((self, rounding), result)
    ))]
    pub fn round_natural(self, rounding: Rounding) -> Calc<NaturalQuantity<U, S>, E>
    where
        E: From<<U::NaturalScale as ScaleFor<U>>::Rejection>,
    {
        self.round::<U::NaturalScale>(rounding)
    }
}

impl<E, U: Unit, Sc: Scale, S: Sign> Calc<Quantity<U, FixedPoint<Sc, S>>, E>
where
    U::NaturalScale: ScaleFor<U>,
{
    /// The value rounded to the unit's natural scale; the calculation goes
    /// on. `round::<U::NaturalScale>(rounding)`.
    #[cfg_attr(creusot, ensures(
        Calc::<Quantity<U, FixedPoint<Sc, S>>, E>::round::<U::NaturalScale>
            .postcondition((self, rounding), result)
    ))]
    pub fn round_natural(self, rounding: Rounding) -> Calc<NaturalQuantity<U, S>, E>
    where
        E: From<<U::NaturalScale as ScaleFor<U>>::Rejection>,
    {
        self.round::<U::NaturalScale>(rounding)
    }
}

// A pure rational.

lifted_method! {
    impl[S: Sign] Rational<S>;
    /// The value rounded to the scale `T`; the calculation goes on.
    fn round[T: StaticScale](rounding: Rounding) -> FixedPoint<T, S>, Overflow;
    call[T]
    where[]
}

lifted_method! {
    impl[S: Sign] Rational<S>;
    /// The same value at the scale `T`, exactly.
    fn rescale[T: StaticScale]() -> FixedPoint<T, S>, RescaleRejection;
    call[T]
    where[]
}

lifted_method! {
    impl[S: Sign] Rational<S>;
    /// The value rounded to a scale known at run time.
    fn round_to[](scale: AnyScale, rounding: Rounding) -> FixedPoint<AnyScale, S>, Overflow;
    call[]
    where[]
}

lifted_method! {
    impl[S: Sign] Rational<S>;
    /// The same value at a scale known at run time, exactly.
    fn rescale_to[](scale: AnyScale) -> FixedPoint<AnyScale, S>, RescaleRejection;
    call[]
    where[]
}

lifted_method! {
    impl[S: Sign] Rational<S>;
    /// `1 / self`.
    fn inverse[]() -> Rational<S>, DivisionByZero;
    call[]
    where[]
}

// A pure decimal.

lifted_method! {
    impl[Sc: Scale, S: Sign] FixedPoint<Sc, S>;
    /// The value rounded to the scale `T`; the calculation goes on.
    fn round[T: StaticScale](rounding: Rounding) -> FixedPoint<T, S>, Overflow;
    call[T]
    where[]
}

lifted_method! {
    impl[Sc: Scale, S: Sign] FixedPoint<Sc, S>;
    /// The same value at the scale `T`, exactly.
    fn rescale[T: StaticScale]() -> FixedPoint<T, S>, RescaleRejection;
    call[T]
    where[]
}

lifted_method! {
    impl[Sc: Scale, S: Sign] FixedPoint<Sc, S>;
    /// The value rounded to a scale known at run time.
    fn round_to[](scale: AnyScale, rounding: Rounding) -> FixedPoint<AnyScale, S>, Overflow;
    call[]
    where[]
}

lifted_method! {
    impl[Sc: Scale, S: Sign] FixedPoint<Sc, S>;
    /// The same value at a scale known at run time, exactly.
    fn rescale_to[](scale: AnyScale) -> FixedPoint<AnyScale, S>, RescaleRejection;
    call[]
    where[]
}

// Numeric units: the value into a numeric unit (`with_unit`, the chain form
// of `try_with_unit`) and a numeric quantity into its pure value (`ratio`,
// the chain form of `try_into_ratio`).

lifted_method! {
    impl[S: Sign] Rational<S>;
    /// This ratio as a quantity of the numeric unit `V`, the value kept
    /// (`0.8` is `80 %`).
    fn with_unit = try_with_unit[V: NumericUnit + StaticUnit]() -> Quantity<V, Rational<S>>, Overflow;
    call[V]
    where[]
}

lifted_method! {
    impl[Sc: Scale, S: Sign] FixedPoint<Sc, S>;
    /// This decimal as a quantity of the numeric unit `V`, the value kept.
    fn with_unit = try_with_unit[V: NumericUnit + StaticUnit]() -> Quantity<V, Rational<S>>, Overflow;
    call[V]
    where[]
}

lifted_method! {
    impl[U: NumericUnit, S: Sign] Quantity<U, Rational<S>>;
    /// The same value in the numeric unit `V` (`80 %` is `8000 bp`).
    fn with_unit = try_with_unit[V: NumericUnit + StaticUnit]() -> Quantity<V, Rational<S>>, Overflow;
    call[V]
    where[]
}

lifted_method! {
    impl[U: NumericUnit, Sc: Scale, S: Sign] Quantity<U, FixedPoint<Sc, S>>;
    /// The same value in the numeric unit `V` (`80 %` is `8000 bp`).
    fn with_unit = try_with_unit[V: NumericUnit + StaticUnit]() -> Quantity<V, Rational<S>>, Overflow;
    call[V]
    where[]
}

lifted_method! {
    impl[U: NumericUnit, S: Sign] Quantity<U, Rational<S>>;
    /// The value as a pure ratio (`80 %` is `4/5`).
    fn ratio = try_into_ratio[]() -> Rational<S>, Overflow;
    call[S]
    where[]
}

lifted_method! {
    impl[U: NumericUnit, Sc: Scale, S: Sign] Quantity<U, FixedPoint<Sc, S>>;
    /// The value as a pure ratio (`80 %` is `4/5`).
    fn ratio = try_into_ratio[]() -> Rational<S>, Overflow;
    call[S]
    where[]
}

lifted_method! {
    impl[U: NumericUnit, S: Sign] Quantity<U, Rational<S>>;
    /// The value as a decimal with `P` decimal places, exactly (`25 %` is
    /// `0.25` at two places).
    fn value_at[const P: i8]() -> FixedPoint<crate::AtScale<P>, S>, RescaleRejection;
    call[P]
    where[]
}

lifted_method! {
    impl[U: NumericUnit, Sc: Scale, S: Sign] Quantity<U, FixedPoint<Sc, S>>;
    /// The value as a decimal with `P` decimal places, exactly (`25 %` is
    /// `0.25` at two places).
    fn value_at[const P: i8]() -> FixedPoint<crate::AtScale<P>, S>, RescaleRejection;
    call[P]
    where[]
}

lifted_method! {
    impl[U: NumericUnit, S: Sign] Quantity<U, Rational<S>>;
    /// The value as a decimal at a scale known only at run time, exactly.
    fn value_to[](scale: AnyScale) -> FixedPoint<AnyScale, S>, RescaleRejection;
    call[]
    where[]
}

lifted_method! {
    impl[U: NumericUnit, Sc: Scale, S: Sign] Quantity<U, FixedPoint<Sc, S>>;
    /// The value as a decimal at a scale known only at run time, exactly.
    fn value_to[](scale: AnyScale) -> FixedPoint<AnyScale, S>, RescaleRejection;
    call[]
    where[]
}

// ------------------------------------------------- rounding, written first
//
// A calculation usually ends in one rounding. `Rounding::round` and
// `RoundingSpec::round` take the calculation (or a plain value), round it and
// give the `Result`: the carrier's `round` (or `round_to`) and `done` in one
// call, with the rounding in front of the expression.

/// What [`Rounding::round`] takes to give an `O`: a value that rounds to
/// `O`, or a calculation of one.
pub trait RoundOperand<O>: Sized {
    /// Whether `result` is the outcome of rounding `self`, in logic: an
    /// error already held, or the plain `round` lifted.
    #[cfg(creusot)]
    #[logic(prophetic)]
    fn rounded_log(self, rounding: Rounding, result: Result<O, CalcError>) -> bool;

    /// `self` rounded, or the error it already holds.
    #[cfg_attr(creusot, ensures(self.rounded_log(rounding, result)))]
    fn round_operand(self, rounding: Rounding) -> Result<O, CalcError>;
}

impl<O, X> RoundOperand<O> for X
where
    X: Operand<CalcError, Unsigned>,
    X::Value: CalcRound<O>,
    CalcError: From<<X::Value as CalcRound<O>>::Rejection>,
{
    #[cfg(creusot)]
    #[logic(open, prophetic)]
    fn rounded_log(self, rounding: Rounding, result: Result<O, CalcError>) -> bool {
        pearlite! {
            match self.value_log() {
                Err(e) => result == Err(e),
                Ok(v) => exists<r: Result<O, <X::Value as CalcRound<O>>::Rejection>>
                    <X::Value as CalcRound<O>>::calc_round.postcondition((v, rounding), r)
                        && lifted_result(r, result),
            }
        }
    }

    #[cfg_attr(creusot, ensures(self.rounded_log(rounding, result)))]
    fn round_operand(self, rounding: Rounding) -> Result<O, CalcError> {
        let v = match self.into_value() {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        let step = v.calc_round(rounding);
        #[cfg(creusot)]
        let witness = snapshot!(step);
        let out = Calc::lift(step);
        proof_assert!(lifted(*witness, out));
        out.done()
    }
}

impl Rounding {
    /// `value` rounded with this rounding, to the scale of the type the
    /// result is bound to: the end of a calculation, written first.
    /// `value` is a calculation in progress or a plain value; an error it
    /// holds is passed through, and otherwise the result is what the plain
    /// `round` returns, a rejection converted into [`CalcError`].
    ///
    /// ```
    /// use cala_units::{currencies::Usd, CalcError, Money, Rational, Rounding, Unsigned};
    ///
    /// let amount = Money::<Usd>::from_minor(10_000);
    /// let rate = Rational::<Unsigned>::try_new(1, 300)?;
    /// let interest: Money<Usd> = Rounding::TowardZero.round(amount * rate)?;
    /// assert_eq!(interest.number().unscaled(), 33);
    ///
    /// // Mid-expression, the type names the scale.
    /// let owed = (Rounding::TowardZero.round::<Money<Usd>>(amount * rate)? + amount).done()?;
    /// assert_eq!(owed.number().unscaled(), 10_033);
    /// # Ok::<(), CalcError>(())
    /// ```
    #[cfg_attr(creusot, ensures(value.rounded_log(self, result)))]
    pub fn round<O>(self, value: impl RoundOperand<O>) -> Result<O, CalcError> {
        value.round_operand(self)
    }
}

impl RoundingSpec {
    /// `value` rounded to this scale with this rounding: the end of a
    /// calculation whose scale is known at run time, written first.
    /// `value` is a calculation in progress or a plain value; an error it
    /// holds is passed through, and otherwise the result is what the plain
    /// `round_to` returns, an overflow converted into [`CalcError`].
    ///
    /// ```
    /// use cala_units::{currencies::Usd, Money, Rational, Rounding, RoundingSpec, Unsigned};
    ///
    /// let amount = Money::<Usd>::from_minor(10_000);
    /// let rate = Rational::<Unsigned>::try_new(1, 300)?;
    /// let spec = RoundingSpec::try_new(4, Rounding::HalfAwayFromZero)?;
    /// let interest = spec.round(amount * rate)?;
    /// assert_eq!(interest.number().to_string(), "0.3333");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[cfg_attr(creusot, ensures(match value.value_log() {
        Err(e) => result == Err(e),
        Ok(v) => exists<r: Result<<X::Value as CalcRoundTo>::Output, Overflow>>
            <X::Value as CalcRoundTo>::calc_round_to
                .postcondition((v, self.scale_marker_log(), self.rounding_log()), r)
                && lifted_result(r, result),
    }))]
    pub fn round<X>(self, value: X) -> Result<<X::Value as CalcRoundTo>::Output, CalcError>
    where
        X: Operand<CalcError, Unsigned>,
        X::Value: CalcRoundTo,
    {
        let v = match value.into_value() {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        let step = v.calc_round_to(self.scale_marker(), self.rounding());
        #[cfg(creusot)]
        let witness = snapshot!(step);
        let out = Calc::lift(step);
        proof_assert!(lifted(*witness, out));
        out.done()
    }
}

// ----------------------------------------------------------------- operators
//
// One-line calls of the named methods, each with the contract of the method
// it calls. An operator on a plain value starts the calculation: it is the
// named method on `value.calc()`, so errors collect in `CalcError`.

mod operators {
    use super::{Calc, CalcAdd, CalcDiv, CalcMul, CalcNeg, CalcSub, Operand, Signedness};
    use crate::{
        CalcError, FixedPoint, Quantity, Rational, Scale, Share, Sign, Signed, Unit, Unsigned,
    };

    #[cfg(creusot)]
    use super::lifted;
    #[cfg(creusot)]
    use creusot_std::{macros::*, std::ops::FnExt};

    impl<T, R, E> core::ops::Mul<R> for Calc<T, E>
    where
        R: Operand<E, <T as Signedness>::Sign>,
        T: Signedness + CalcMul<R::Value>,
        E: From<T::Rejection>,
    {
        type Output = Calc<T::Output, E>;

        #[cfg_attr(creusot, ensures(Calc::<T, E>::mul::<R>.postcondition((self, rhs), result)))]
        fn mul(self, rhs: R) -> Self::Output {
            Calc::mul(self, rhs)
        }
    }

    impl<T, R, E> core::ops::Div<R> for Calc<T, E>
    where
        R: Operand<E, <T as Signedness>::Sign>,
        T: Signedness + CalcDiv<R::Value>,
        E: From<T::Rejection>,
    {
        type Output = Calc<T::Output, E>;

        #[cfg_attr(creusot, ensures(Calc::<T, E>::div::<R>.postcondition((self, rhs), result)))]
        fn div(self, rhs: R) -> Self::Output {
            Calc::div(self, rhs)
        }
    }

    impl<T, R, E> core::ops::Add<R> for Calc<T, E>
    where
        R: Operand<E, <T as Signedness>::Sign>,
        T: Signedness + CalcAdd<R::Value>,
        E: From<T::Rejection>,
    {
        type Output = Calc<T::Output, E>;

        #[cfg_attr(creusot, ensures(Calc::<T, E>::add::<R>.postcondition((self, rhs), result)))]
        fn add(self, rhs: R) -> Self::Output {
            Calc::add(self, rhs)
        }
    }

    impl<T, R, E> core::ops::Sub<R> for Calc<T, E>
    where
        R: Operand<E, <T as Signedness>::Sign>,
        T: Signedness + CalcSub<R::Value>,
        E: From<T::Rejection>,
    {
        type Output = Calc<T::Output, E>;

        #[cfg_attr(creusot, ensures(Calc::<T, E>::sub::<R>.postcondition((self, rhs), result)))]
        fn sub(self, rhs: R) -> Self::Output {
            Calc::sub(self, rhs)
        }
    }

    impl<T: CalcNeg, E> core::ops::Neg for Calc<T, E> {
        type Output = Self;

        #[cfg_attr(creusot, ensures(Calc::<T, E>::neg.postcondition((self,), result)))]
        fn neg(self) -> Self {
            Calc::neg(self)
        }
    }

    macro_rules! plain_operator {
        ($ty:ty, [$($generics:tt)*], $op:ident, $method:ident, $step:ident, $calc_method:ident) => {
    impl<R, $($generics)*> core::ops::$op<R> for $ty
    where
        R: Operand<CalcError, <$ty as Signedness>::Sign>,
        $ty: Signedness + $step<R::Value>,
        CalcError: From<<$ty as $step<R::Value>>::Rejection>,
    {
        type Output = Calc<<$ty as $step<R::Value>>::Output>;

        #[cfg_attr(creusot, ensures(match rhs.value_log() {
            Err(e) => result.result_log() == Err(e),
            Ok(f) => exists<r: Result<<$ty as $step<R::Value>>::Output,
                    <$ty as $step<R::Value>>::Rejection>>
                <$ty as $step<R::Value>>::$calc_method.postcondition((self, f), r)
                    && lifted(r, result),
        }))]
        fn $method(self, rhs: R) -> Self::Output {
            Calc::$method(self.calc(), rhs)
        }
    }
        };
    }

    macro_rules! plain_operators {
        ($ty:ty, [$($generics:tt)*]) => {
            plain_operator!($ty, [$($generics)*], Mul, mul, CalcMul, calc_mul);
            plain_operator!($ty, [$($generics)*], Div, div, CalcDiv, calc_div);
            plain_operator!($ty, [$($generics)*], Add, add, CalcAdd, calc_add);
            plain_operator!($ty, [$($generics)*], Sub, sub, CalcSub, calc_sub);
        };
    }

    plain_operators!(Rational<S>, [S: Sign]);
    plain_operators!(FixedPoint<Sc, S>, [Sc: Scale, S: Sign]);
    plain_operators!(Quantity<U, N>, [U: Unit, N]);

    // An integer on the left (`1 - target`, `1 / rate`): the whole number as
    // a `Rational` of the integer's sign, then the operator on it. One
    // integer type per sign, as everywhere: `u64` and `i64`.
    macro_rules! integer_left_operator {
        ($int:ty, $sign:ty, $rhs:ty, [$($generics:tt)*], $op:ident, $method:ident, $step:ident) => {
    impl<$($generics)*> core::ops::$op<$rhs> for $int
    where
        $rhs: Operand<CalcError, $sign>,
        Rational<$sign>: $step<<$rhs as Operand<CalcError, $sign>>::Value>,
        CalcError: From<
            <Rational<$sign> as $step<<$rhs as Operand<CalcError, $sign>>::Value>>::Rejection,
        >,
    {
        type Output =
            Calc<<Rational<$sign> as $step<<$rhs as Operand<CalcError, $sign>>::Value>>::Output>;

        #[cfg_attr(creusot, ensures(exists<l: Rational<$sign>>
            <Rational<$sign> as From<$int>>::from.postcondition((self,), l)
                && Calc::<Rational<$sign>>::$method::<$rhs>.postcondition((Calc(Ok(l)), rhs), result)))]
        fn $method(self, rhs: $rhs) -> Self::Output {
            Calc::$method(Rational::<$sign>::from(self).calc(), rhs)
        }
    }
        };
    }

    macro_rules! integer_left_operators {
        ($int:ty, $sign:ty, $rhs:ty, [$($generics:tt)*]) => {
            integer_left_operator!($int, $sign, $rhs, [$($generics)*], Mul, mul, CalcMul);
            integer_left_operator!($int, $sign, $rhs, [$($generics)*], Div, div, CalcDiv);
            integer_left_operator!($int, $sign, $rhs, [$($generics)*], Add, add, CalcAdd);
            integer_left_operator!($int, $sign, $rhs, [$($generics)*], Sub, sub, CalcSub);
        };
    }

    macro_rules! integer_left {
        ($int:ty, $sign:ty) => {
            integer_left_operators!($int, $sign, Rational<S>, [S: Sign]);
            integer_left_operators!($int, $sign, FixedPoint<Sc, S>, [Sc: Scale, S: Sign]);
            integer_left_operators!($int, $sign, Quantity<U, N>, [U: Unit, N]);
            integer_left_operators!($int, $sign, Calc<T>, [T]);
        };
    }

    integer_left!(u64, Unsigned);
    integer_left_operators!(u64, Unsigned, Share, []);
    integer_left!(i64, Signed);
}
