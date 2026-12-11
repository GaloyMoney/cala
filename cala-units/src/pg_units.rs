//! Postgres `BIGINT` for money in a static currency at a static scale
//! (feature `sqlx`): the count of `10^-N` in a 64-bit column. Also for
//! [`NonZero`] of such money.
//!
//! A count above `i64::MAX` does not fit the column: writing one is an error,
//! never a wrapped value. Reading a negative value into unsigned money, zero
//! into a non-zero value, or a count that does not fit at the scale, is an
//! error.
//!
//! This module is not part of the Creusot run: `cargo creusot` does not
//! enable the `sqlx` feature. The conversions are pure functions, unit-tested
//! directly.

use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueRef, Postgres};
use sqlx::{Decode, Encode, Type};

use crate::{
    AnyScale, AtScale, FixedPoint, Negative, NonZero, Overflow, Quantity, Scale, Sign, Signed,
    StaticCurrency, SubUnitScale, Unsigned,
};

/// Zero was read where a non-zero value is required.
#[derive(Debug)]
pub struct ZeroAmount;

impl core::fmt::Display for ZeroAmount {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("expected a value that is not zero")
    }
}

impl std::error::Error for ZeroAmount {}

/// The count as a `BIGINT`. `Overflow` when it is above `i64::MAX`.
fn unscaled_to_bigint(units: u128) -> Result<i64, Overflow> {
    i64::try_from(units).map_err(|_| Overflow)
}

/// The signed count as a `BIGINT`. `Overflow` when the magnitude is above
/// `i64::MAX`.
fn signed_unscaled_to_bigint(negative: bool, units: u128) -> Result<i64, Overflow> {
    let magnitude = unscaled_to_bigint(units)?;
    if negative {
        magnitude.checked_neg().ok_or(Overflow)
    } else {
        Ok(magnitude)
    }
}

/// The count in a `BIGINT`. `Negative` when it is below zero.
fn bigint_to_unscaled(value: i64) -> Result<u128, Negative> {
    u128::try_from(value).map_err(|_| Negative)
}

/// The sign and magnitude in a `BIGINT`.
fn bigint_to_signed_unscaled(value: i64) -> (bool, u128) {
    (value < 0, u128::from(value.unsigned_abs()))
}

macro_rules! bigint_type {
    ($ty:ty, [$($generics:tt)*]) => {
        impl<$($generics)*> Type<Postgres> for $ty {
            fn type_info() -> PgTypeInfo {
                <i64 as Type<Postgres>>::type_info()
            }

            fn compatible(ty: &PgTypeInfo) -> bool {
                <i64 as Type<Postgres>>::compatible(ty)
            }
        }

        impl<$($generics)*> PgHasArrayType for $ty {
            fn array_type_info() -> PgTypeInfo {
                <i64 as PgHasArrayType>::array_type_info()
            }
        }
    };
}

bigint_type!(Quantity<C, FixedPoint<AtScale<N>, Unsigned>>, [C: StaticCurrency, const N: i8]);
bigint_type!(Quantity<C, FixedPoint<AtScale<N>, Signed>>, [C: StaticCurrency, const N: i8]);
bigint_type!(NonZero<Quantity<C, FixedPoint<AtScale<N>, Unsigned>>>, [C: StaticCurrency, const N: i8]);

impl<C: StaticCurrency, const N: i8> Encode<'_, Postgres>
    for Quantity<C, FixedPoint<AtScale<N>, Unsigned>>
{
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <i64 as Encode<'_, Postgres>>::encode(unscaled_to_bigint(self.number().unscaled())?, buf)
    }
}

impl<C: StaticCurrency, const N: i8> Decode<'_, Postgres>
    for Quantity<C, FixedPoint<AtScale<N>, Unsigned>>
{
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        let stored = <i64 as Decode<'_, Postgres>>::decode(value)?;
        let number = FixedPoint::try_from_unscaled(bigint_to_unscaled(stored)?)?;
        Ok(Quantity::new(number, C::INSTANCE))
    }
}

impl<C: StaticCurrency, const N: i8> Encode<'_, Postgres>
    for Quantity<C, FixedPoint<AtScale<N>, Signed>>
{
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        let stored = signed_unscaled_to_bigint(self.is_negative(), self.number().unscaled())?;
        <i64 as Encode<'_, Postgres>>::encode(stored, buf)
    }
}

impl<C: StaticCurrency, const N: i8> Decode<'_, Postgres>
    for Quantity<C, FixedPoint<AtScale<N>, Signed>>
{
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        let stored = <i64 as Decode<'_, Postgres>>::decode(value)?;
        let (negative, units) = bigint_to_signed_unscaled(stored);
        let magnitude = FixedPoint::<AtScale<N>, Unsigned>::try_from_unscaled(units)?;
        let number = FixedPoint::<AtScale<N>, Signed>::from(magnitude);
        Ok(Quantity::new(
            if negative { number.neg() } else { number },
            C::INSTANCE,
        ))
    }
}

impl<C: StaticCurrency, const N: i8> Encode<'_, Postgres>
    for NonZero<Quantity<C, FixedPoint<AtScale<N>, Unsigned>>>
{
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <i64 as Encode<'_, Postgres>>::encode(
            unscaled_to_bigint(self.get().number().unscaled())?,
            buf,
        )
    }
}

impl<C: StaticCurrency, const N: i8> Decode<'_, Postgres>
    for NonZero<Quantity<C, FixedPoint<AtScale<N>, Unsigned>>>
{
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        let amount =
            <Quantity<C, FixedPoint<AtScale<N>, Unsigned>> as Decode<'_, Postgres>>::decode(value)?;
        Ok(NonZero::new(amount).ok_or(ZeroAmount)?)
    }
}

// Money in a static currency at a sub-unit scale: `NUMERIC`, as the other
// decimal forms, written at the full resolved scale and read exactly at it.
// (A runtime currency at a sub-unit scale is `JSONB`, `pg_json.rs`.)

impl<C: StaticCurrency, const X: u8, S: Sign> Type<Postgres>
    for Quantity<C, FixedPoint<SubUnitScale<X>, S>>
{
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_name("numeric")
    }
}

impl<C: StaticCurrency, const X: u8, S: Sign> Encode<'_, Postgres>
    for Quantity<C, FixedPoint<SubUnitScale<X>, S>>
{
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <FixedPoint<AnyScale, S> as Encode<'_, Postgres>>::encode_by_ref(
            &self.number().to_decimal(),
            buf,
        )
    }
}

impl<C: StaticCurrency, const X: u8, S: Sign> Decode<'_, Postgres>
    for Quantity<C, FixedPoint<SubUnitScale<X>, S>>
{
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        let stored = <FixedPoint<AnyScale, S> as Decode<'_, Postgres>>::decode(value)?;
        let currency = C::INSTANCE;
        let scale = SubUnitScale::<X>::resolve_from(currency.natural_scale().scale())?;
        let number = stored.rescale_in(scale)?;
        Ok(Quantity::pair(number, currency))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_fit_a_bigint_or_are_rejected() {
        assert_eq!(unscaled_to_bigint(0).unwrap(), 0);
        assert_eq!(unscaled_to_bigint(1050).unwrap(), 1050);
        assert_eq!(unscaled_to_bigint(i64::MAX as u128).unwrap(), i64::MAX);
        assert!(unscaled_to_bigint(i64::MAX as u128 + 1).is_err());
        assert!(unscaled_to_bigint(u128::MAX).is_err());
    }

    #[test]
    fn signed_units_keep_their_sign() {
        assert_eq!(signed_unscaled_to_bigint(false, 25).unwrap(), 25);
        assert_eq!(signed_unscaled_to_bigint(true, 25).unwrap(), -25);
        assert_eq!(signed_unscaled_to_bigint(true, 0).unwrap(), 0);
        assert_eq!(
            signed_unscaled_to_bigint(true, i64::MAX as u128).unwrap(),
            -i64::MAX
        );
        assert!(signed_unscaled_to_bigint(true, i64::MAX as u128 + 1).is_err());
        assert!(signed_unscaled_to_bigint(false, i64::MAX as u128 + 1).is_err());
    }

    #[test]
    fn a_bigint_reads_back() {
        assert_eq!(bigint_to_unscaled(1050).unwrap(), 1050);
        assert_eq!(bigint_to_unscaled(i64::MAX).unwrap(), i64::MAX as u128);
        assert!(bigint_to_unscaled(-1).is_err());
        assert_eq!(bigint_to_signed_unscaled(-25), (true, 25));
        assert_eq!(bigint_to_signed_unscaled(25), (false, 25));
        assert_eq!(bigint_to_signed_unscaled(0), (false, 0));
        // `i64::MIN` has no positive counterpart in an `i64`; it reads as its
        // magnitude.
        assert_eq!(bigint_to_signed_unscaled(i64::MIN), (true, 1u128 << 63));
    }
}
