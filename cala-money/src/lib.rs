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
/// (`cala-ledger-kernel`) can state and discharge goals in the same terms.
/// Exists only under `cfg(creusot)`.
#[cfg(creusot)]
pub mod spec;

mod amount;
mod any;
mod currency;
mod currency_table;
mod decimal;
mod decimal_amount;
mod rejection;
mod text;

#[cfg(any(feature = "sqlx", test))]
mod pg;
#[cfg(feature = "json-schema")]
mod schema;
#[cfg(feature = "serde")]
mod serde_impls;

pub use amount::*;
pub use any::*;
pub use currency::*;
pub use decimal::*;
pub use decimal_amount::*;
pub use raw::Rounding;
pub use rejection::*;
