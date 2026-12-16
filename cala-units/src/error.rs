//! The rejection types of `cala-units`.
//!
//! Each way an operation can fail is one unit type, a *leaf*. An operation
//! that can fail in one way returns that leaf. An operation that can fail in
//! several returns an enum of exactly those leaves, so a return type never
//! names a failure the operation cannot produce. A leaf converts into every
//! enum that holds it, and a smaller enum lifts into a larger one, so `?`
//! composes them.
//!
//! `#[rejection(creusot)]` makes the derives mark the generated items Creusot
//! cannot translate as trusted, and state a contract on each generated
//! conversion, so this module is verified like any other.
//!
//! The leaves carry no values, so a rejection never leaks an amount.

/// The result does not fit.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_OVERFLOW")]
#[error("value overflow")]
pub struct Overflow;

/// An unsigned result would be below zero.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_NEGATIVE")]
#[error("value would be negative")]
pub struct Negative;

/// An exact conversion was requested, and a non-zero digit would be dropped.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_INEXACT")]
#[error("value cannot be represented exactly at the requested scale")]
pub struct Inexact;

/// A fraction has a zero denominator.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_DIVISION_BY_ZERO")]
#[error("ratio with a zero denominator")]
pub struct DivisionByZero;

/// A scale is outside `-38..=38`.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_SCALE_OUT_OF_RANGE")]
#[error("scale outside -38..=38")]
pub struct ScaleOutOfRange;

/// The scale is coarser than the currency's minor unit.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_SCALE_TOO_COARSE")]
#[error("the scale is coarser than the currency's minor unit")]
pub struct ScaleTooCoarse;

/// A year and a day of it, or a year, a month and a day of it, name no
/// calendar day.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_INVALID_DAY")]
#[error("no such calendar day")]
pub struct InvalidDay;

/// A period under a day count that follows the calendar year is longer than
/// 366 days.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_PERIOD_TOO_LONG")]
#[error("a period under a calendar-year day count is longer than 366 days")]
pub struct PeriodTooLong;

/// Two runtime units differ (for money: two currencies), or a runtime unit is
/// not the static one.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_UNIT_MISMATCH")]
#[error("values have different units")]
pub struct UnitMismatch;

/// A share is above the whole: its numerator exceeds its denominator.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "UNITS_SHARE_ABOVE_WHOLE")]
#[error("a share cannot be more than the whole")]
pub struct AboveWhole;

/// Why a fixed-point value could not be made at a scale: from a count and a
/// scale, or as the product of two decimals at the sum of their scales.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum ScaleRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    ScaleOutOfRange(ScaleOutOfRange),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why a share was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum ShareRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    DivisionByZero(DivisionByZero),
    #[error("{0}")]
    #[rejection(delegate, from)]
    AboveWhole(AboveWhole),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Negative(Negative),
}

/// Why a numeric quantity was rejected as a share: its value is below zero
/// or above one, or does not fit a [`Rational`](crate::Rational).
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum ShareValueRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    Negative(Negative),
    #[error("{0}")]
    #[rejection(delegate, from)]
    AboveWhole(AboveWhole),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why an allocation was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum AllocateRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
    #[error("{0}")]
    #[rejection(delegate, from)]
    DivisionByZero(DivisionByZero),
}

/// Why an unsigned subtraction was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum SubRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    Negative(Negative),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why a rounding to a sub-unit scale was rejected: the natural scale plus
/// the offset is outside `-38..=38`, or the rounded value does not fit.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum SubUnitScaleRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    ScaleOutOfRange(ScaleOutOfRange),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why an exact conversion (`rescale`) to a sub-unit scale was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum SubUnitScaleRescaleRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    ScaleOutOfRange(ScaleOutOfRange),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Inexact(Inexact),
}

impl From<RescaleRejection> for SubUnitScaleRescaleRejection {
    #[cfg_attr(creusot, ::creusot_std::macros::ensures(match e {
        RescaleRejection::Overflow(leaf) => result == Self::Overflow(leaf),
        RescaleRejection::Inexact(leaf) => result == Self::Inexact(leaf),
    }))]
    fn from(e: RescaleRejection) -> Self {
        match e {
            RescaleRejection::Overflow(e) => Self::Overflow(e),
            RescaleRejection::Inexact(e) => Self::Inexact(e),
        }
    }
}

/// Why an exact conversion to a scale (`rescale`) was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum RescaleRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Inexact(Inexact),
}

/// Why a division was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum DivRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    DivisionByZero(DivisionByZero),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why an addition, or a signed subtraction, of two quantities was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum QuantityRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    UnitMismatch(UnitMismatch),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why an unsigned subtraction of two quantities was rejected.
#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[rejection(creusot)]
#[lift(SubRejection)]
pub enum QuantitySubRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    UnitMismatch(UnitMismatch),
    #[error("{0}")]
    #[rejection(delegate, from)]
    #[lift(SubRejection::Negative)]
    Negative(Negative),
    #[error("{0}")]
    #[rejection(delegate, from)]
    #[lift(SubRejection::Overflow)]
    Overflow(Overflow),
}

/// Why a division of two quantities was rejected.
#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[rejection(creusot)]
#[lift(DivRejection)]
pub enum QuantityDivRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    UnitMismatch(UnitMismatch),
    #[error("{0}")]
    #[rejection(delegate, from)]
    #[lift(DivRejection::DivisionByZero)]
    DivisionByZero(DivisionByZero),
    #[error("{0}")]
    #[rejection(delegate, from)]
    #[lift(DivRejection::Overflow)]
    Overflow(Overflow),
}

/// Why an annual interest rate was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum AnnualRateRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    ScaleOutOfRange(ScaleOutOfRange),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
    /// A rate in another numeric unit whose value is not a decimal percent
    /// of at most 36 places.
    #[error("{0}")]
    #[rejection(delegate, from)]
    Inexact(Inexact),
}

/// Why the interest of a period could not be computed.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum InterestRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    PeriodTooLong(PeriodTooLong),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why a period could not be added to an interest accrual.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum AccrualRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    UnitMismatch(UnitMismatch),
    #[error("{0}")]
    #[rejection(delegate, from)]
    ScaleTooCoarse(ScaleTooCoarse),
    #[error("{0}")]
    #[rejection(delegate, from)]
    PeriodTooLong(PeriodTooLong),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why a text input could not be read: as a decimal, or as a currency code.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum ParseRejection {
    /// Not a plain decimal, more than 38 fractional digits, or too large.
    #[rejection(code = "UNITS_INVALID_DECIMAL")]
    #[error("invalid decimal")]
    InvalidDecimal,
    /// Not 3 to 8 ASCII uppercase letters or digits.
    #[rejection(code = "MONEY_INVALID_CURRENCY_CODE")]
    #[error("invalid currency code")]
    InvalidCurrencyCode,
}

/// Anything a calculation can fail with: the union of the leaves. The
/// default error of a [`Calc`](crate::Calc) chain; every leaf and every
/// rejection of an arithmetic operation converts into it, and it keeps the
/// leaf's code.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum CalcError {
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
    #[error("{0}")]
    #[rejection(delegate, from)]
    UnitMismatch(UnitMismatch),
    #[error("{0}")]
    #[rejection(delegate, from)]
    DivisionByZero(DivisionByZero),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Negative(Negative),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Inexact(Inexact),
    #[error("{0}")]
    #[rejection(delegate, from)]
    ScaleOutOfRange(ScaleOutOfRange),
    #[error("{0}")]
    #[rejection(delegate, from)]
    AboveWhole(AboveWhole),
    #[error("{0}")]
    #[rejection(delegate, from)]
    ScaleTooCoarse(ScaleTooCoarse),
    #[error("{0}")]
    #[rejection(delegate, from)]
    InvalidDay(InvalidDay),
    #[error("{0}")]
    #[rejection(delegate, from)]
    PeriodTooLong(PeriodTooLong),
}

// Every rejection made of those leaves widens into `CalcError`, variant by
// variant.
macro_rules! calc_error_from {
    ($from:ident { $($variant:ident),+ }) => {
        impl From<$from> for CalcError {
            #[cfg_attr(creusot, ::creusot_std::macros::ensures(match value {
                $($from::$variant(leaf) => result == CalcError::$variant(leaf),)+
            }))]
            fn from(value: $from) -> Self {
                match value {
                    $($from::$variant(leaf) => CalcError::$variant(leaf),)+
                }
            }
        }
    };
}

calc_error_from!(ScaleRejection {
    ScaleOutOfRange,
    Overflow
});
calc_error_from!(ShareRejection {
    DivisionByZero,
    AboveWhole,
    Negative
});
calc_error_from!(ShareValueRejection {
    Negative,
    AboveWhole,
    Overflow
});
calc_error_from!(AllocateRejection {
    Overflow,
    DivisionByZero
});
calc_error_from!(SubRejection { Negative, Overflow });
calc_error_from!(SubUnitScaleRejection {
    ScaleOutOfRange,
    Overflow
});
calc_error_from!(SubUnitScaleRescaleRejection {
    ScaleOutOfRange,
    Overflow,
    Inexact
});
calc_error_from!(RescaleRejection { Overflow, Inexact });
calc_error_from!(DivRejection {
    DivisionByZero,
    Overflow
});
calc_error_from!(QuantityRejection {
    UnitMismatch,
    Overflow
});
calc_error_from!(QuantitySubRejection {
    UnitMismatch,
    Negative,
    Overflow
});
calc_error_from!(QuantityDivRejection {
    UnitMismatch,
    DivisionByZero,
    Overflow
});
calc_error_from!(AnnualRateRejection {
    ScaleOutOfRange,
    Overflow,
    Inexact
});
calc_error_from!(InterestRejection {
    PeriodTooLong,
    Overflow
});
calc_error_from!(AccrualRejection {
    UnitMismatch,
    ScaleTooCoarse,
    PeriodTooLong,
    Overflow
});
