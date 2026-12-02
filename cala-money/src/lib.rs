//! Reference crate for the money prover spike.
//!
//! - [`raw`]: the raw core, total functions on integers. This is the code under
//!   verification; copies live in `verification/`.
//! - [`amount`]: the typed shell, `Amount<C, SUB>` with precision in the type.
//! - [`template`]: a toy static template with a compile-time balance check.
//!
//! # Compile-time experiments
//!
//! E1: a coarser amount is accepted where a finer one is wanted.
//!
//! ```
//! use cala_money::{Amount, Btc, WidenInto};
//! fn wants_millisats(a: impl WidenInto<Amount<Btc, 3>>) -> u128 {
//!     a.widen_into().unwrap().units()
//! }
//! assert_eq!(wants_millisats(Amount::<Btc>::from_units(1)), 1000);
//! ```
//!
//! E2: a finer amount is rejected where a coarser one is wanted.
//!
//! ```compile_fail,E0277
//! use cala_money::{Amount, Btc, WidenInto};
//! fn wants_sats(a: impl WidenInto<Amount<Btc>>) -> u128 {
//!     a.widen_into().unwrap().units()
//! }
//! wants_sats(Amount::<Btc, 3>::from_units(1000));
//! ```
//!
//! E3a: amounts of different currencies cannot be added.
//!
//! ```compile_fail,E0308
//! use cala_money::{Amount, Btc, Usd};
//! let _ = Amount::<Btc>::from_units(1).checked_add(Amount::<Usd>::from_units(1));
//! ```
//!
//! E3b: amounts of different precisions cannot be added.
//!
//! ```compile_fail,E0308
//! use cala_money::{Amount, Btc};
//! let _ = Amount::<Btc>::from_units(1).checked_add(Amount::<Btc, 3>::from_units(1));
//! ```
//!
//! E4: an unbalanced leg table fails behind the same `const _` assertion.
//!
//! ```compile_fail,E0080
//! use cala_money::raw::Direction;
//! use cala_money::template::{is_balanced_table, Layer, LegDef};
//! const LEGS: [LegDef; 1] = [LegDef {
//!     account_slot: 0,
//!     amount_slot: 0,
//!     direction: Direction::Debit,
//!     layer: Layer::Settled,
//! }];
//! const _: () = assert!(is_balanced_table(&LEGS));
//! ```
//!
//! E5: the `Transfer` template, whose amount is `Amount<Btc, 3>`, is rejected by the
//! `Onchain` journal, which only accepts whole sats.
//!
//! ```compile_fail,E0080
//! use cala_money::Btc;
//! use cala_money::template::{JournalCurrency, Onchain, TransferAmount};
//! const _: () = assert!(TransferAmount::SUB <= <Onchain as JournalCurrency<Btc>>::MAX_SUB);
//! ```
//!
//! There is no implicit way to narrow: no `From` from a finer to a coarser amount.
//!
//! ```compile_fail,E0277
//! use cala_money::{Amount, Btc};
//! let _: Amount<Btc> = Amount::<Btc, 3>::from_units(1000).into();
//! ```
#![no_std]

pub mod amount;
pub mod raw;
pub mod template;

pub use amount::{Amount, Btc, NarrowInto, Overflow, StaticCurrency, Usd, WidenInto};
