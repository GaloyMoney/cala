//! Level 2 of the Creusot composition test: the typed shell over the raw core
//! in `money-creusot`, with contracts stated in terms of [`Amount::value`].
//! See `verification/REPORT.md`, "Addendum: Creusot follow-up".

#![no_std]

mod amount;
mod any;

pub use amount::*;
pub use any::*;

/// Re-exported so downstream crates can state specifications without depending
/// on `money-creusot` directly.
pub use money_creusot::raw::Rounding;
/// Logic functions are removed entirely on stable, so re-exporting them needs a cfg.
#[cfg(creusot)]
pub use money_creusot::raw::{ceil_div, pow10_spec};
