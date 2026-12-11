//! Opt-in names for common money types.
//!
//! Each is a plain alias of [`Money`], not a separate type: `UsdCents` and
//! `Money<Usd>` are the same type. They live under this path, not at the crate
//! root, so a reader sees the name is only a name.

use crate::{
    AnyCurrency, FixedPoint, Money, Signed, UnitScale,
    currencies::{Btc, Eur, Gbp, Usd},
};

/// US dollars in cents: `Money<Usd>`.
pub type UsdCents = Money<Usd>;
/// Euros in cents: `Money<Eur>`.
pub type EurCents = Money<Eur>;
/// Pounds sterling in pence: `Money<Gbp>`.
pub type GbpPence = Money<Gbp>;
/// Bitcoin in satoshis: `Money<Btc>`.
pub type Satoshis = Money<Btc>;
/// Integer minor units of a currency known at run time: `Money<AnyCurrency>`,
/// which is `Quantity<AnyCurrency, FixedPoint<UnitScale>>`. A value finer than the
/// currency's minor scale is not representable.
pub type AnyMinorUnits = Money<AnyCurrency>;
/// Signed integer minor units of a currency known at run time:
/// `Money<AnyCurrency, FixedPoint<UnitScale, Signed>>`.
pub type SignedAnyMinorUnits = Money<AnyCurrency, FixedPoint<UnitScale, Signed>>;
