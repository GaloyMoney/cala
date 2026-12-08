//! Double-entry and balance rules for cala.
//!
//! Everything in this crate is proved by Creusot; nothing unproved belongs
//! here. The rules are proved correct for all inputs; see `VERIFICATION.md`.

// The assumed `HashMap` and `HashSet` contracts (`std_spec`) must name the
// allocator parameter. Only the Creusot toolchain sees this.
#![cfg_attr(creusot, feature(allocator_api))]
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

/// Logic functions and lemmas of the contracts. Exists only under
/// `cfg(creusot)`.
#[cfg(creusot)]
pub mod spec;

#[cfg(creusot)]
mod std_spec;

mod error;
mod fit;
pub mod graph;
mod legs;
mod primitives;
mod totals;

pub use error::*;
pub use legs::*;
pub use primitives::*;
pub use totals::{BalanceTotals, LayerTotals, NetBalances};
