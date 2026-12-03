//! Money and currency types for cala.
//!
//! The arithmetic is proved correct for all inputs with the Creusot verifier;
//! see `VERIFICATION.md`.

// A normal build erases proof steps. Under `cfg(creusot)` the real macro is
// imported where it is used.
#[cfg(not(creusot))]
macro_rules! proof_assert {
    ($($t:tt)*) => {};
}

mod raw;
#[cfg(creusot)]
mod spec;

mod amount;
mod any;
mod currency;
mod rejection;
mod scaled;
mod scaled_amount;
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
pub use raw::Rounding;
pub use rejection::*;
pub use scaled::*;
pub use scaled_amount::*;
