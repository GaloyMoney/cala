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
//! use cala_units::{currencies::Usd, CalcError, Money, Percent, Rational, Rounding};
//!
//! fn fee(amount: Money<Usd>, surcharge: Money<Usd>) -> Result<Money<Usd>, CalcError> {
//!     let rate = Rational::<cala_units::Unsigned>::try_new(3, 200)?;
//!     (amount.calc() * rate / 3 + surcharge)
//!         .round(Rounding::TowardZero)
//!         .done()
//! }
//!
//! let fee = fee(Money::<Usd>::from_minor(10_000), Money::<Usd>::from_minor(25))?;
//! assert_eq!(fee.number().unscaled(), 75);
//! # let _ = Percent;
//! # Ok::<(), CalcError>(())
//! ```
//!
//! The rules:
//!
//! - **In**: `value.calc()` (errors collect in [`CalcError`]) or
//!   `value.calc_as::<E>()` (errors collect in an `E` the caller names), on a
//!   [`Rational`], a [`FixedPoint`] or a [`Quantity`].
//! - **Out**: [`Calc::done`], which gives the `Result<T, E>`. It is the one
//!   way out: every other method on the carrier returns a carrier, `round`
//!   and `rescale` included.
//! - **Steps**: `*`, `/`, `+`, `-` and unary `-`, or the named methods
//!   [`mul`](Calc::mul), [`div`](Calc::div), [`add`](Calc::add),
//!   [`sub`](Calc::sub), [`neg`](Calc::neg), which the operators call. The
//!   right-hand side is a plain value or another carrier
//!   (`a.calc() * x + b.calc() * y`); with two carriers the left error wins.
//!   `round`, `round_to`, `rescale`, `rescale_to`, `convert`, `inverse`,
//!   `signed_sub` and `saturating_sub` are there wherever the value has
//!   them. Anything else goes through [`Calc::and_then`].
//! - **Errors**: a step compiles only when its rejection converts into `E`
//!   (`E: From<rejection>`). With `calc_as::<E>()` a chain that could fail in
//!   a way `E` cannot say does not compile:
//!
//! ```compile_fail
//! use cala_units::{currencies::Usd, Money, QuantityRejection};
//! let amount = Money::<Usd>::from_minor(100);
//! // A division can fail with `DivisionByZero`, which `QuantityRejection`
//! // has no variant for.
//! let _ = (amount.calc_as::<QuantityRejection>() / 3).done();
//! ```
//!
//! What is proved: each named method is the plain operation lifted. If the
//! carrier holds an error, the result holds the same error; if it holds a
//! value, the result is what the plain method returns for it, with a
//! rejection converted by `E::from`. The operator impls are one-line calls
//! of the named methods and are not themselves verified (operator impls are
//! outside the verified build, as for `-x`).

// `match` is written out so the proofs can attach to each arm.
#![allow(clippy::manual_map, clippy::question_mark)]

use crate::{
    Addend, AnyScale, CalcError, Currency, DivRejection, DivisionByZero, Divisor, FixedPoint, Join,
    Multiplier, Number, NumericUnit, Overflow, Per, PureValue, Quantity, QuantityRejection,
    QuantitySubRejection, Rational, RescaleRejection, Rounding, Scale, ScaleFor, Share, Sign,
    Signed, StaticScale, StaticUnit, SubRejection, Subtrahend, Unit, Unsigned,
};

#[cfg(creusot)]
use creusot_std::{
    macros::*,
    std::ops::{FnExt, FnOnceExt},
};

/// A calculation in progress: a value, or the first thing that went wrong.
/// See the [module docs](self).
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

impl<U: Unit, N: Copy, F: Multiplier<N>> CalcMul<F> for Quantity<U, N> {
    type Output = Quantity<U, F::Product>;
    type Rejection = F::Rejection;

    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && rhs.product_log(self.number_log(), Ok(r.number_log())),
        Err(e) => rhs.product_log(self.number_log(), Err(e)),
    }))]
    fn calc_mul(self, rhs: F) -> Result<Quantity<U, F::Product>, F::Rejection> {
        self.checked_mul(rhs)
    }
}

// Division.

impl<S: Sign, D: PureValue<S>> CalcDiv<D> for Rational<S> {
    type Output = Rational<S>;
    type Rejection = DivRejection;

    #[cfg_attr(creusot, ensures(
        Rational::<S>::checked_div::<D>.postcondition((self, rhs), result)
    ))]
    fn calc_div(self, rhs: D) -> Result<Rational<S>, DivRejection> {
        self.checked_div(rhs)
    }
}

impl<Sc: Scale, S: Sign, D: PureValue<S>> CalcDiv<D> for FixedPoint<Sc, S> {
    type Output = Rational<S>;
    type Rejection = DivRejection;

    #[cfg_attr(creusot, ensures(
        FixedPoint::<Sc, S>::checked_div::<D>.postcondition((self, rhs), result)
    ))]
    fn calc_div(self, rhs: D) -> Result<Rational<S>, DivRejection> {
        self.checked_div(rhs)
    }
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

// ------------------------------------------------------------------- entries

macro_rules! calc_entry {
    ($ty:ty, [$($generics:tt)*]) => {
impl<$($generics)*> $ty {
    /// Starts a calculation with this value; errors collect in
    /// [`CalcError`]. See [`Calc`].
    #[cfg_attr(creusot, ensures(result.result_log() == Ok(self)))]
    pub fn calc(self) -> Calc<Self> {
        Calc(Ok(self))
    }

    /// Starts a calculation with this value; errors collect in `E`, so a
    /// step whose failure `E` cannot say does not compile. See [`Calc`].
    #[cfg_attr(creusot, ensures(result.result_log() == Ok(self)))]
    pub fn calc_as<E>(self) -> Calc<Self, E> {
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

lifted_method! {
    impl[U: Unit] Quantity<U, Rational<Unsigned>>;
    /// `self - other` as a signed quantity.
    fn signed_sub[M: Number<Unsigned>](other: Quantity<U, M>) -> Quantity<U, Rational<Signed>>, QuantityRejection;
    call[M]
    where[]
}

lifted_method! {
    impl[U: Unit] Quantity<U, Rational<Unsigned>>;
    /// `self - other`, or zero when `other` is larger.
    fn saturating_sub[M: Number<Unsigned>](other: Quantity<U, M>) -> Quantity<U, Rational<Unsigned>>, QuantityRejection;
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

lifted_method! {
    impl[U: Unit, Sc: Scale] Quantity<U, FixedPoint<Sc, Unsigned>>;
    /// `self - other` as a signed quantity, at the finer scale.
    fn signed_sub[Sc2: Scale](other: Quantity<U, FixedPoint<Sc2, Unsigned>>) -> Quantity<U, FixedPoint<<Sc as Join<Sc2>>::Out, Signed>>, QuantityRejection;
    call[Sc2]
    where[Sc: Join<Sc2>,]
}

lifted_method! {
    impl[U: Unit, Sc: Scale] Quantity<U, FixedPoint<Sc, Unsigned>>;
    /// `self - other`, or zero when `other` is larger, at the finer scale.
    fn saturating_sub[Sc2: Scale](other: Quantity<U, FixedPoint<Sc2, Unsigned>>) -> Quantity<U, FixedPoint<<Sc as Join<Sc2>>::Out, Unsigned>>, QuantityRejection;
    call[Sc2]
    where[Sc: Join<Sc2>,]
}

lifted_method! {
    impl[C: Currency, Sc: Scale, S: Sign] Quantity<C, FixedPoint<Sc, S>>;
    /// The amount converted by `rate`, exact.
    fn convert[D: Unit](rate: Quantity<Per<D, C>, Rational<S>>) -> Quantity<D, Rational<S>>, QuantityRejection;
    call[D]
    where[]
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

// ----------------------------------------------------------------- operators
//
// One-line calls of the named methods, each with the contract of the method
// it calls.

mod operators {
    use super::{Calc, CalcAdd, CalcDiv, CalcMul, CalcNeg, CalcSub, Operand, Signedness};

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
}
