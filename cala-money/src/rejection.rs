//! The rejection types of `cala-money`. `#[rejection(creusot)]` makes the
//! derive mark the generated items Creusot cannot translate as trusted itself,
//! so this module is verified like any other.
//!
//! The variants carry no fields, so contracts can name them, and no values, so
//! a rejection never leaks an amount.

/// Why an arithmetic operation on a money value was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum MoneyRejection {
    /// The result does not fit in 128 bits.
    #[rejection(code = "MONEY_OVERFLOW")]
    #[error("money value overflow")]
    Overflow,
    /// An unsigned result would be below zero.
    #[rejection(code = "MONEY_NEGATIVE")]
    #[error("money value would be negative")]
    Negative,
    /// An exact narrowing was requested, and digits would be lost.
    #[rejection(code = "MONEY_INEXACT")]
    #[error("money value cannot be represented exactly at the requested precision")]
    Inexact,
    /// A ratio has a zero denominator.
    #[rejection(code = "MONEY_DIVISION_BY_ZERO")]
    #[error("money ratio with a zero denominator")]
    DivisionByZero,
    /// More than 38 decimal places.
    #[rejection(code = "MONEY_PRECISION_TOO_FINE")]
    #[error("money value has more than 38 decimal places")]
    PrecisionTooFine,
    /// Two runtime currencies differ, or a runtime currency is not the static one.
    #[rejection(code = "MONEY_CURRENCY_MISMATCH")]
    #[error("money values have different currencies")]
    CurrencyMismatch,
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
