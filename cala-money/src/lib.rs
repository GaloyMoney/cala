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

// The kernel is used by the typed layers added on top of it.
#[allow(dead_code)]
mod raw;
#[cfg(creusot)]
mod spec;

mod currency;
mod rejection;
mod scaled;

pub use currency::*;
pub use raw::Rounding;
pub use rejection::*;
pub use scaled::*;
