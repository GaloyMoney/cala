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

mod error;
mod fit;
mod legs;
mod primitives;
mod totals;

pub use error::*;
pub use legs::*;
pub use primitives::*;
pub use totals::{BalanceTotals, NetBalances};
