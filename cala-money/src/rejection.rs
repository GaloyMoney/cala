//! The rejection type of `cala-money`. `#[rejection(creusot)]` makes the derive
//! mark the generated items Creusot cannot translate as trusted itself, so this
//! module is verified like any other.

#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum MoneyRejection {
    /// The result does not fit in 128 bits.
    #[rejection(code = "MONEY_OVERFLOW")]
    #[error("money value overflow")]
    Overflow,
}
