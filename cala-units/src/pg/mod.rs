//! Postgres forms of the number and money types.
//!
//! - `NUMERIC` for [`Decimal`](crate::Decimal) and
//!   [`SignedDecimal`](crate::SignedDecimal) (`numeric.rs`);
//! - `BIGINT` for money in a static currency at a static scale (`units.rs`),
//!   through the count conversions in `bigint.rs`;
//! - `JSONB` for the runtime-currency forms (`json.rs`).
//!
//! Only `bigint.rs` is compiled without the `sqlx` feature: its conversions
//! are pure, so `cargo creusot` (which enables no features) proves them. The
//! rest is sqlx glue and is not part of the Creusot run.

mod bigint;
#[cfg(all(feature = "sqlx", feature = "serde"))]
mod json;
#[cfg(any(feature = "sqlx", test))]
mod numeric;
#[cfg(feature = "sqlx")]
mod units;
