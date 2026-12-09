//! Money and currency types for cala.
//!
//! The arithmetic is proved correct for all inputs with the Creusot verifier;
//! see `VERIFICATION.md`.

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::unimplemented,
        clippy::todo,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
    )
)]

// A normal build erases proof steps. Under `cfg(creusot)` the real macro is
// imported where it is used.
#[cfg(not(creusot))]
macro_rules! proof_assert {
    ($($t:tt)*) => {};
}

mod raw;
/// Logic functions and lemmas, public so that the proofs of a dependent crate
/// (`cala-core`) can state and discharge goals in the same terms.
/// Exists only under `cfg(creusot)`.
#[cfg(creusot)]
pub mod spec;

pub mod aliases;
mod allocate;
mod amount;
mod any_rate;
mod currency;
mod currency_table;
mod decimal;
mod decimal_amount;
mod error;
mod format;
mod format_table;
mod interest;
mod literal;
mod non_zero;
mod rate;
mod ratio;
mod rounding_spec;
mod text;

#[cfg(not(creusot))]
mod std_traits;

#[cfg(any(feature = "sqlx", test))]
mod pg;
#[cfg(all(feature = "sqlx", feature = "serde"))]
mod pg_json;
#[cfg(feature = "sqlx")]
mod pg_units;
#[cfg(feature = "json-schema")]
mod schema;
#[cfg(feature = "json-schema")]
mod schema_calc;
#[cfg(feature = "serde")]
mod serde_calc;
#[cfg(feature = "serde")]
mod serde_impls;

#[cfg(feature = "serde")]
pub use serde_calc::{decimal_number, signed_decimal_number};

#[cfg(creusot)]
pub use allocate::{running_share, sum_units, total_weight};
pub use amount::*;
pub use any_rate::*;
pub use currency::*;
pub use decimal::*;
pub use decimal_amount::*;
pub use error::*;
pub use format::FormatMoney;
pub use interest::*;
pub use non_zero::*;
pub use rate::*;
pub use ratio::*;
pub use raw::Rounding;
pub use rounding_spec::*;
