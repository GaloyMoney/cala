//! Numbers, quantities and money for cala, in three layers.
//!
//! - **Numbers** carry no unit: [`Rational`] fractions and [`FixedPoint`]
//!   values whose scale is in the type ([`DecimalAt`]) or on the instance
//!   ([`Decimal`], [`SignedDecimal`]). The sign is a type parameter ([`Unsigned`],
//!   [`Signed`]).
//! - **Quantities** are a number with a unit.
//! - **Money** is a quantity whose unit is a currency.
//!
//! Conventions:
//!
//! - Arithmetic is exact, by named method (`checked_add`, `checked_sub`,
//!   `checked_mul`, `checked_div`) or by operator, and the result type
//!   follows the operands:
//!   decimals add to a decimal at the finer scale; a decimal times an integer
//!   is the same decimal type; a decimal times a decimal is a [`Decimal`] or [`SignedDecimal`] at
//!   the summed scale; anything with a [`Rational`] or a [`Share`], and every
//!   division, gives a `Rational`. A pure number ([`Number`]) is anything
//!   with an exact rational value and no unit: a `Rational`, a `FixedPoint`, a
//!   `Share` or an integer. A named method returns a `Result`. An
//!   operator (`*`, `/`, `+`, `-`) runs the same method and returns a
//!   calculation in progress, a [`Calc`], never the bare value; unary `-`
//!   negates a signed value and cannot fail. An integer on the left starts
//!   one too (`1 - target`, `1 / rate`).
//! - Arithmetic takes one integer type per sign: `u64` on an unsigned value,
//!   `i64` on a signed one. So an unsuffixed literal works on both
//!   (`amount.checked_mul(3)`, `amount / 3`), and a negative literal
//!   on a signed value only: switch an unsigned amount with `to_signed()`
//!   first. Another width is converted explicitly (`u64::from(n)`,
//!   `i64::from(n)`, or `Rational::from(n)`, which takes every integer type
//!   ([`Integer`])). A quantity is multiplied and divided by an integer, but
//!   takes no bare integer in a sum: units must match. A number has no
//!   equality or order with a primitive integer: compare numbers.
//! - A value leaves a calculation through one explicit step: `round` (lossy,
//!   with a [`Rounding`]) or `rescale` (exact, an error if a digit would be
//!   lost). Both take the target from the type; `round_to` and `rescale_to`
//!   take a scale known only at run time. A decimal is `unscaled()` units of
//!   `10^-scale` (`from_unscaled`, `try_from_unscaled`); `unit()` is always the
//!   unit of a quantity.
//! - A quantity is written `number.of(unit)`, or `qty!(5, Percent)` for a
//!   constant. There is no unit for "no
//!   unit": dividing two quantities of one unit gives a pure `Rational`. An
//!   amount times a rate ([`Rate`], so much `D` per its unit) is an amount in
//!   `D`, and an amount divided by a rate is in the rate's base. A
//!   numeric unit ([`NumericUnit`]: [`Percent`], [`BasisPoints`], or one
//!   declared with [`define_unit!`]) is a fixed count per one: its quantity
//!   is a pure number, which a plain number takes as an operand, and which
//!   divides any unit without cancelling it. It converts with
//!   `try_with_unit::<V>` (from a ratio or another numeric unit) and
//!   `try_into_ratio`. A ratio known to lie in `0..=1` is a [`Share`]
//!   (`Share::try_from(ratio)`).
//! - A conversion that can fail (overflow included) is `try_`: `try_into_*`,
//!   `try_from_*`, or std `TryFrom` (`u64::try_from(decimal)`). `to_*` never
//!   fails (`to_rational`, `to_decimal`, `to_any`, `to_signed`). A
//!   `to_X` / `try_into_X` returns an `X`; a method that keeps the outer type
//!   and changes one part of it is `with_<part>` (`with_decimal_number`,
//!   `with_rational_number`, `with_any_currency`).
//! - A chain of steps is written with a [`Calc`]: an operator on a plain
//!   value starts one (`amount * rate`, or `value.calc()` by hand), `*`,
//!   `/`, `+`, `-`, `round` and the rest continue it with the same result
//!   types as the plain methods, and `done()` gives the value or the first
//!   error ([`CalcError`]). A calculation that ends in a rounding is written
//!   with the rounding first: `Rounding::HalfAwayFromZero.round(amount * rate)?`
//!   ([`Rounding::round`], [`RoundingSpec::round`]).
//! - Comparison is by the std traits (`Ord`, `Eq`) on numbers and on
//!   quantities whose unit is in the type ([`StaticUnit`]), and by `try_cmp`,
//!   `try_min`, `try_max`, `try_lt` and the rest on quantities whose unit is
//!   known only at run time.
//! - Constructor suffixes: `zero()` when the type fixes everything (a static
//!   scale, a static currency), `zero_in(scale)` when a scale is given, and
//!   `zero_of(unit)` when the unit dictates it; likewise `from_minor` and
//!   `of_minor`.
//!
//! The arithmetic is proved correct for all inputs with the Creusot verifier;
//! see `VERIFICATION.md`.

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::unimplemented,
        clippy::todo,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
    )
)]

// A normal build erases proof steps. Under `cfg(creusot)` the real macro is
// imported where it is used.
#[cfg(not(creusot))]
macro_rules! proof_assert {
    ($($t:tt)*) => {};
}

mod raw;
/// Logic functions and lemmas, public so that the proofs of a dependent crate
/// (`cala-core`) can state and discharge goals in the same terms.
/// Exists only under `cfg(creusot)`.
#[cfg(creusot)]
pub mod spec;

pub mod aliases;
mod allocate;
mod calc;
mod calendar;
mod currency;
// No arithmetic, and the derives it needs are not in the Creusot build.
#[cfg(not(creusot))]
mod currency_info;
mod currency_table;
mod decimal;
mod error;
mod format;
mod format_table;
mod int;
mod interest;
mod literal;
mod money;
mod non_zero;
mod ops;
mod quantity;
mod rational;
mod round;
mod rounding_spec;
mod scale;
mod share;
mod sign;
mod text;
mod unit;

#[cfg(not(creusot))]
mod std_traits;

// Postgres forms; each submodule carries its own feature gate.
#[cfg(feature = "graphql")]
pub mod graphql;
mod pg;
#[cfg(all(feature = "json-schema", feature = "serde"))]
mod schema;
#[cfg(all(feature = "json-schema", feature = "serde"))]
mod schema_calc;
#[cfg(feature = "serde")]
mod serde_calc;
#[cfg(feature = "serde")]
mod serde_impls;

pub use format::FormatMoney;
#[cfg(not(creusot))]
pub use format::{DisplayPlaces, FormatOptions, NegativeStyle};
#[cfg(feature = "serde")]
pub use serde_calc::{decimal_number, signed_decimal_number};
#[cfg(feature = "serde")]
pub use serde_impls::{NumberWire, UnitWire, currency_of as __currency_of};

pub use allocate::Leftover;
#[cfg(creusot)]
pub use allocate::{is_last_weight, running_share, sum_units, total_weight};
pub use calc::*;
pub use calendar::Day;
#[cfg(creusot)]
pub use calendar::{days_before_month_log, leap_year_log, month_length_log, year_length_log};
pub use currency::*;
#[cfg(not(creusot))]
pub use currency_info::CurrencyInfo;
pub use decimal::{Decimal, DecimalAt, FixedPoint, Rounded, SignedDecimal};
#[cfg(creusot)]
pub use decimal::{add_overflows, rescale_overflows, rescaled_magnitude};
pub use error::*;
pub use int::Integer;
pub use interest::*;
pub use money::*;
pub use non_zero::*;
#[doc(hidden)]
pub use ops::DividedBy;
pub use ops::{Addend, Divisor, Multiplier, Number, PureValue, Subtrahend};
pub use quantity::*;
pub use rational::{Rational, Remainder};
#[cfg(creusot)]
pub use rational::{
    cross_unscaled, mul_overflows, round_overflows, rounded_exactly, rounded_to, sum_overflows,
};
pub use raw::Rounding;
pub use round::ScaleFor;
pub use rounding_spec::*;
pub use scale::*;
pub use share::*;
pub use sign::*;
pub use unit::*;
