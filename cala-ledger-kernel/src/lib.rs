//! Double-entry and balance rules for cala.
//!
//! The rules are proved correct for all inputs with the Creusot verifier; see
//! `VERIFICATION.md`.

// A normal build erases proof steps. Under `cfg(creusot)` the real macro is
// imported where it is used.
#[cfg(not(creusot))]
macro_rules! proof_assert {
    ($($t:tt)*) => {};
}

/// Logic functions and lemmas of the contracts. Exists only under
/// `cfg(creusot)`.
#[cfg(creusot)]
pub mod spec;

mod balance;
mod fit;
mod legs;
mod primitives;

pub use balance::Balance;
pub use legs::*;
pub use primitives::*;
