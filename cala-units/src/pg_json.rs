//! Postgres `JSONB` for the runtime-currency forms (features `sqlx` and
//! `serde` together), each stored in its serde form:
//!
//! - `Money<AnyCurrency, N>`: `{"number", "unit", "currency"}`, the number as
//!   its decimal text, which casts to `numeric`;
//! - [`CurrencyInfo`]: `{"code", "minor_units_per_major", "is_iso"}`.
//!
//! Money in a static currency at a static scale is a `BIGINT` instead
//! (`pg_units.rs`): its currency and scale are in the type and are not stored.
//!
//! This module has no arithmetic and is not part of the Creusot run.

use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueRef, Postgres};
use sqlx::types::Json;
use sqlx::{Decode, Encode, Type};

use crate::{AnyCurrency, CurrencyInfo, NumberWire, Quantity};

impl<N: Copy> Type<Postgres> for Quantity<AnyCurrency, N> {
    fn type_info() -> PgTypeInfo {
        <Json<()> as Type<Postgres>>::type_info()
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        <Json<()> as Type<Postgres>>::compatible(ty)
    }
}

impl<N: Copy> PgHasArrayType for Quantity<AnyCurrency, N> {
    fn array_type_info() -> PgTypeInfo {
        <Json<()> as PgHasArrayType>::array_type_info()
    }
}

impl<N: NumberWire> Encode<'_, Postgres> for Quantity<AnyCurrency, N> {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <Json<&Self> as Encode<'_, Postgres>>::encode(Json(self), buf)
    }
}

impl<'r, N: NumberWire + 'r> Decode<'r, Postgres> for Quantity<AnyCurrency, N> {
    fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
        Ok(<Json<Self> as Decode<'r, Postgres>>::decode(value)?.0)
    }
}

impl Type<Postgres> for CurrencyInfo {
    fn type_info() -> PgTypeInfo {
        <Json<()> as Type<Postgres>>::type_info()
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        <Json<()> as Type<Postgres>>::compatible(ty)
    }
}

impl PgHasArrayType for CurrencyInfo {
    fn array_type_info() -> PgTypeInfo {
        <Json<()> as PgHasArrayType>::array_type_info()
    }
}

impl Encode<'_, Postgres> for CurrencyInfo {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <Json<&Self> as Encode<'_, Postgres>>::encode(Json(self), buf)
    }
}

impl<'r> Decode<'r, Postgres> for CurrencyInfo {
    fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
        Ok(<Json<Self> as Decode<'r, Postgres>>::decode(value)?.0)
    }
}
