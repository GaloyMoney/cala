//! The sign parameter of every number: [`Unsigned`] or [`Signed`].
//!
//! A signed number is sign and magnitude, and zero is never negative. An
//! unsigned number becomes signed through `From`; a signed one becomes
//! unsigned through `try_unsigned` (rejected when negative) or
//! `sign_and_magnitude`, which returns the [`Polarity`] and the unsigned
//! magnitude.

#[cfg(creusot)]
use creusot_std::macros::*;

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::Unsigned {}
    impl Sealed for super::Signed {}
}

/// Whether a number type can hold values below zero. Implemented by
/// [`Unsigned`] and [`Signed`] only.
pub trait Sign: sealed::Sealed + Copy + 'static + crate::ValueBounds {
    /// `true` for [`Signed`].
    const SIGNED: bool;

    /// `true` for [`Signed`], in logic.
    #[cfg(creusot)]
    #[logic]
    fn signed_log() -> bool;
}

/// Never below zero. The default sign of every number type.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct Unsigned;

/// Any sign, held as sign and magnitude.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct Signed;

impl Sign for Unsigned {
    const SIGNED: bool = false;

    #[cfg(creusot)]
    #[logic(open)]
    fn signed_log() -> bool {
        false
    }
}

impl Sign for Signed {
    const SIGNED: bool = true;

    #[cfg(creusot)]
    #[logic(open)]
    fn signed_log() -> bool {
        true
    }
}

/// The sign of a signed value, beside its magnitude: what a ledger posting
/// needs, since it carries an unsigned amount and a direction.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash))]
pub enum Polarity {
    /// Zero or above.
    NonNegative,
    /// Below zero.
    Negative,
}
