//! Kani harnesses for the raw core. `raw.rs` is a byte-identical copy of
//! `cala-money/src/raw.rs`; `make -C verification check-copies` enforces it.
#![no_std]

pub mod raw;

/// Experiment X1: `raw::checked_add` delegating to the standard library. Kept
/// out of `raw.rs` so that copy stays identical to the reference.
pub fn checked_add_std(a: u128, b: u128) -> Option<u128> {
    a.checked_add(b)
}

#[cfg(kani)]
mod proofs;
