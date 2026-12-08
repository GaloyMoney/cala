//! Postgres `JSONB` for an amount whose currency is carried at run time
//! (features `sqlx` and `serde` together): [`Amount<AnyCurrency, SUB>`] and
//! [`SignedAmount<AnyCurrency, SUB>`], stored in their serde form,
//! `{"units": <unit count>, "currency": "<code>"}`.
//!
//! An amount in a static currency is a `BIGINT` instead (`pg_units.rs`): its
//! currency is in the type and is not stored.
//!
//! This module has no arithmetic and is not part of the Creusot run.

use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueRef, Postgres};
use sqlx::types::Json;
use sqlx::{Decode, Encode, Type};

use crate::{Amount, AnyCurrency, SignedAmount};

macro_rules! jsonb {
    ($amount:ident) => {
        impl<const SUB: u8> Type<Postgres> for $amount<AnyCurrency, SUB> {
            fn type_info() -> PgTypeInfo {
                <Json<Self> as Type<Postgres>>::type_info()
            }

            fn compatible(ty: &PgTypeInfo) -> bool {
                <Json<Self> as Type<Postgres>>::compatible(ty)
            }
        }

        impl<const SUB: u8> PgHasArrayType for $amount<AnyCurrency, SUB> {
            fn array_type_info() -> PgTypeInfo {
                <Json<Self> as PgHasArrayType>::array_type_info()
            }
        }

        impl<const SUB: u8> Encode<'_, Postgres> for $amount<AnyCurrency, SUB> {
            fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
                <Json<&Self> as Encode<'_, Postgres>>::encode(Json(self), buf)
            }
        }

        impl<'r, const SUB: u8> Decode<'r, Postgres> for $amount<AnyCurrency, SUB> {
            fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
                Ok(<Json<Self> as Decode<'r, Postgres>>::decode(value)?.0)
            }
        }
    };
}

jsonb!(Amount);
jsonb!(SignedAmount);
