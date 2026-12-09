//! Opt-in names for common amounts in whole minor units.
//!
//! Each is a plain alias of [`Amount`] or [`SignedAmount`], not a separate
//! type: `UsdCents` and `Amount<Usd>` are the same type. They live under this
//! path, not at the crate root, so a reader sees the name is only a name.

use crate::{
    Amount, AnyCurrency, SignedAmount,
    currencies::{Btc, Eur, Gbp, Usd},
};

/// US dollars in cents: `Amount<Usd>`.
pub type UsdCents = Amount<Usd>;
/// Euros in cents: `Amount<Eur>`.
pub type EurCents = Amount<Eur>;
/// Pounds sterling in pence: `Amount<Gbp>`.
pub type GbpPence = Amount<Gbp>;
/// Bitcoin in satoshis: `Amount<Btc>`.
pub type Satoshis = Amount<Btc>;
/// Whole minor units of a currency known at run time: `Amount<AnyCurrency>`.
pub type AnyMinorUnits = Amount<AnyCurrency>;
/// Signed whole minor units of a currency known at run time:
/// `SignedAmount<AnyCurrency>`.
pub type SignedAnyMinorUnits = SignedAmount<AnyCurrency>;
