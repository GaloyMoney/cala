//! The rejection types of `cala-money`.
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

/// The result does not fit in 128 bits.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "MONEY_OVERFLOW")]
#[error("money value overflow")]
pub struct Overflow;

/// An unsigned result would be below zero.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "MONEY_NEGATIVE")]
#[error("money value would be negative")]
pub struct Negative;

/// An exact narrowing was requested, and digits would be lost.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "MONEY_INEXACT")]
#[error("money value cannot be represented exactly at the requested precision")]
pub struct Inexact;

/// A ratio has a zero denominator.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "MONEY_DIVISION_BY_ZERO")]
#[error("money ratio with a zero denominator")]
pub struct DivisionByZero;

/// More than 38 decimal places.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "MONEY_PRECISION_TOO_FINE")]
#[error("money value has more than 38 decimal places")]
pub struct PrecisionTooFine;

/// Two runtime currencies differ, or a runtime currency is not the static one.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "MONEY_CURRENCY_MISMATCH")]
#[error("money values have different currencies")]
pub struct CurrencyMismatch;

/// A share is above the whole: its numerator exceeds its denominator.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot, code = "MONEY_SHARE_ABOVE_WHOLE")]
#[error("a share cannot be more than the whole")]
pub struct AboveWhole;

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
}

/// Why a share given as a percentage was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum PercentShareRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    PrecisionTooFine(PrecisionTooFine),
    #[error("{0}")]
    #[rejection(delegate, from)]
    AboveWhole(AboveWhole),
}

/// Why an annual interest rate was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum AnnualRateRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    PrecisionTooFine(PrecisionTooFine),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why the interest still to post was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum InterestDueRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Negative(Negative),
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

/// Why a multiplication was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum MulRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    PrecisionTooFine(PrecisionTooFine),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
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
    PrecisionTooFine(PrecisionTooFine),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why a rounding change of exponent was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum RescaleRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    PrecisionTooFine(PrecisionTooFine),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why an exact change of exponent was rejected.
#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[rejection(creusot)]
#[lift(RescaleRejection)]
pub enum RescaleExactRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    #[lift(RescaleRejection::PrecisionTooFine)]
    PrecisionTooFine(PrecisionTooFine),
    #[error("{0}")]
    #[rejection(delegate, from)]
    #[lift(RescaleRejection::Overflow)]
    Overflow(Overflow),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Inexact(Inexact),
}

/// Why an exact conversion to a fixed precision was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum ExactRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Inexact(Inexact),
}

/// Why a multiplication by a ratio was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum RatioRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    DivisionByZero(DivisionByZero),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why an addition, or a signed subtraction, of two amounts was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum AmountRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    CurrencyMismatch(CurrencyMismatch),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why an unsigned subtraction of two amounts was rejected.
#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[rejection(creusot)]
#[lift(SubRejection)]
pub enum AmountSubRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    CurrencyMismatch(CurrencyMismatch),
    #[error("{0}")]
    #[rejection(delegate, from)]
    #[lift(SubRejection::Negative)]
    Negative(Negative),
    #[error("{0}")]
    #[rejection(delegate, from)]
    #[lift(SubRejection::Overflow)]
    Overflow(Overflow),
}

/// Why a period could not be added to an interest accrual.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum AccrualRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    CurrencyMismatch(CurrencyMismatch),
    #[error("{0}")]
    #[rejection(delegate, from)]
    PrecisionTooFine(PrecisionTooFine),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

/// Why a subtraction of two unit amounts was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum UnitSubRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    CurrencyMismatch(CurrencyMismatch),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Negative(Negative),
}

/// Why a text input could not be read as a money value.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum ParseMoneyRejection {
    /// Not a plain decimal, more than 38 fractional digits, or too large.
    #[rejection(code = "MONEY_INVALID_DECIMAL")]
    #[error("invalid decimal")]
    InvalidDecimal,
    /// Not 3 to 8 ASCII uppercase letters or digits.
    #[rejection(code = "MONEY_INVALID_CURRENCY_CODE")]
    #[error("invalid currency code")]
    InvalidCurrencyCode,
}
