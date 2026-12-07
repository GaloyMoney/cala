//! Postgres `BIGINT` for [`Amount`], [`SignedAmount`] and [`NonZeroAmount`]
//! (feature `sqlx`): the unit count in a 64-bit column.
//!
//! A unit count above `i64::MAX` does not fit the column: writing one is an
//! error, never a wrapped value. Reading a negative value into an unsigned
//! amount, or zero into a non-zero one, is an error.
//!
//! This module is not part of the Creusot run: `cargo creusot` does not
//! enable the `sqlx` feature. The conversions are pure functions, unit-tested
//! directly.

use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueRef, Postgres};
use sqlx::{Decode, Encode, Type};

use crate::{Amount, Negative, NonZeroAmount, Overflow, SignedAmount, StaticCurrency};

/// Why a `BIGINT` could not be read as a non-zero amount. Carries no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ZeroAmount;

impl core::fmt::Display for ZeroAmount {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("a non-zero amount is stored as zero")
    }
}

impl std::error::Error for ZeroAmount {}

/// The units as a `BIGINT`. `Overflow` when they are above `i64::MAX`.
fn units_to_bigint(units: u128) -> Result<i64, Overflow> {
    i64::try_from(units).map_err(|_| Overflow)
}

/// The signed units as a `BIGINT`. `Overflow` when the magnitude is above
/// `i64::MAX`.
fn signed_units_to_bigint(negative: bool, units: u128) -> Result<i64, Overflow> {
    let magnitude = units_to_bigint(units)?;
    if negative {
        magnitude.checked_neg().ok_or(Overflow)
    } else {
        Ok(magnitude)
    }
}

/// The units in a `BIGINT`. `Negative` when it is below zero.
fn bigint_to_units(value: i64) -> Result<u128, Negative> {
    u128::try_from(value).map_err(|_| Negative)
}

/// The sign and magnitude in a `BIGINT`.
fn bigint_to_signed_units(value: i64) -> (bool, u128) {
    (value < 0, u128::from(value.unsigned_abs()))
}

impl<C: StaticCurrency, const SUB: u8> Type<Postgres> for Amount<C, SUB> {
    fn type_info() -> PgTypeInfo {
        <i64 as Type<Postgres>>::type_info()
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        <i64 as Type<Postgres>>::compatible(ty)
    }
}

impl<C: StaticCurrency, const SUB: u8> PgHasArrayType for Amount<C, SUB> {
    fn array_type_info() -> PgTypeInfo {
        <i64 as PgHasArrayType>::array_type_info()
    }
}

impl<C: StaticCurrency, const SUB: u8> Encode<'_, Postgres> for Amount<C, SUB> {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <i64 as Encode<'_, Postgres>>::encode(units_to_bigint(self.units())?, buf)
    }
}

impl<C: StaticCurrency, const SUB: u8> Decode<'_, Postgres> for Amount<C, SUB> {
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        let stored = <i64 as Decode<'_, Postgres>>::decode(value)?;
        Ok(Amount::from_units(bigint_to_units(stored)?))
    }
}

impl<C: StaticCurrency, const SUB: u8> Type<Postgres> for SignedAmount<C, SUB> {
    fn type_info() -> PgTypeInfo {
        <i64 as Type<Postgres>>::type_info()
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        <i64 as Type<Postgres>>::compatible(ty)
    }
}

impl<C: StaticCurrency, const SUB: u8> PgHasArrayType for SignedAmount<C, SUB> {
    fn array_type_info() -> PgTypeInfo {
        <i64 as PgHasArrayType>::array_type_info()
    }
}

impl<C: StaticCurrency, const SUB: u8> Encode<'_, Postgres> for SignedAmount<C, SUB> {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        let stored = signed_units_to_bigint(self.is_negative(), self.units())?;
        <i64 as Encode<'_, Postgres>>::encode(stored, buf)
    }
}

impl<C: StaticCurrency, const SUB: u8> Decode<'_, Postgres> for SignedAmount<C, SUB> {
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        let stored = <i64 as Decode<'_, Postgres>>::decode(value)?;
        let (negative, units) = bigint_to_signed_units(stored);
        Ok(SignedAmount::new(negative, units))
    }
}

impl<C: StaticCurrency, const SUB: u8> Type<Postgres> for NonZeroAmount<C, SUB> {
    fn type_info() -> PgTypeInfo {
        <i64 as Type<Postgres>>::type_info()
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        <i64 as Type<Postgres>>::compatible(ty)
    }
}

impl<C: StaticCurrency, const SUB: u8> PgHasArrayType for NonZeroAmount<C, SUB> {
    fn array_type_info() -> PgTypeInfo {
        <i64 as PgHasArrayType>::array_type_info()
    }
}

impl<C: StaticCurrency, const SUB: u8> Encode<'_, Postgres> for NonZeroAmount<C, SUB> {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <i64 as Encode<'_, Postgres>>::encode(units_to_bigint(self.get().units())?, buf)
    }
}

impl<C: StaticCurrency, const SUB: u8> Decode<'_, Postgres> for NonZeroAmount<C, SUB> {
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        let amount = <Amount<C, SUB> as Decode<'_, Postgres>>::decode(value)?;
        Ok(NonZeroAmount::new(amount).ok_or(ZeroAmount)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_fit_a_bigint_or_are_rejected() {
        assert_eq!(units_to_bigint(0).unwrap(), 0);
        assert_eq!(units_to_bigint(1050).unwrap(), 1050);
        assert_eq!(units_to_bigint(i64::MAX as u128).unwrap(), i64::MAX);
        assert!(units_to_bigint(i64::MAX as u128 + 1).is_err());
        assert!(units_to_bigint(u128::MAX).is_err());
    }

    #[test]
    fn signed_units_keep_their_sign() {
        assert_eq!(signed_units_to_bigint(false, 25).unwrap(), 25);
        assert_eq!(signed_units_to_bigint(true, 25).unwrap(), -25);
        assert_eq!(signed_units_to_bigint(true, 0).unwrap(), 0);
        assert_eq!(
            signed_units_to_bigint(true, i64::MAX as u128).unwrap(),
            -i64::MAX
        );
        assert!(signed_units_to_bigint(true, i64::MAX as u128 + 1).is_err());
        assert!(signed_units_to_bigint(false, i64::MAX as u128 + 1).is_err());
    }

    #[test]
    fn a_bigint_reads_back() {
        assert_eq!(bigint_to_units(1050).unwrap(), 1050);
        assert_eq!(bigint_to_units(i64::MAX).unwrap(), i64::MAX as u128);
        assert!(bigint_to_units(-1).is_err());
        assert_eq!(bigint_to_signed_units(-25), (true, 25));
        assert_eq!(bigint_to_signed_units(25), (false, 25));
        assert_eq!(bigint_to_signed_units(0), (false, 0));
        // `i64::MIN` has no positive counterpart in an `i64`; it reads as its
        // magnitude.
        assert_eq!(bigint_to_signed_units(i64::MIN), (true, 1u128 << 63));
    }
}
