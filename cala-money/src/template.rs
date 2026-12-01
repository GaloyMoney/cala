//! A toy static template with a compile-time balance check.
//!
//! The leg table of a template is plain data, so a `const fn` can inspect it and a
//! `const _: () = assert!(..)` rejects an unbalanced template when the crate is
//! checked. Journal maximum precisions are expressed the same way.

use crate::amount::{Amount, Btc, StaticCurrency};
use crate::raw::Direction;

/// The balance layer an entry is posted to.
#[derive(Clone, Copy)]
pub enum Layer {
    Settled,
    Pending,
    Encumbrance,
}

/// One leg of a template, as plain data so a `const fn` can inspect it.
pub struct LegDef {
    pub account_slot: u8,
    pub amount_slot: u8,
    pub direction: Direction,
    pub layer: Layer,
}

const fn same_layer(a: Layer, b: Layer) -> bool {
    matches!(
        (a, b),
        (Layer::Settled, Layer::Settled)
            | (Layer::Pending, Layer::Pending)
            | (Layer::Encumbrance, Layer::Encumbrance)
    )
}

/// True when, for every `(amount_slot, layer)`, the number of debit legs equals the
/// number of credit legs.
pub const fn is_balanced_table(legs: &[LegDef]) -> bool {
    let mut i = 0;
    while i < legs.len() {
        let mut debits = 0usize;
        let mut credits = 0usize;
        let mut j = 0;
        while j < legs.len() {
            if legs[j].amount_slot == legs[i].amount_slot
                && same_layer(legs[j].layer, legs[i].layer)
            {
                if matches!(legs[j].direction, Direction::Debit) {
                    debits += 1;
                } else {
                    credits += 1;
                }
            }
            j += 1;
        }
        if debits != credits {
            return false;
        }
        i += 1;
    }
    true
}

/// An entry produced by a template, before it is posted.
pub struct ProposedEntry {
    /// Stand-in for an account id.
    pub account: u128,
    pub currency: &'static str,
    /// `MINOR_EXPONENT + SUB` of the amount.
    pub exponent: u8,
    pub units: u128,
    pub direction: Direction,
    pub layer: Layer,
}

/// The maximum precision a journal accepts for currency `C`.
pub trait JournalCurrency<C: StaticCurrency> {
    const MAX_SUB: u8;
}

/// A journal that only accepts whole sats.
pub struct Onchain;
/// A journal that accepts milli-sats.
pub struct Lightning;

impl JournalCurrency<Btc> for Onchain {
    const MAX_SUB: u8 = 0;
}

impl JournalCurrency<Btc> for Lightning {
    const MAX_SUB: u8 = 3;
}

/// The amount type of the `Transfer` template's `amount` field.
pub type TransferAmount = Amount<Btc, 3>;

/// Parameters of the `Transfer` template: move `amount` from `from` to `to`.
pub struct Transfer {
    pub from: u128,
    pub to: u128,
    pub amount: TransferAmount,
}

impl Transfer {
    /// Slot 0 is `from`, slot 1 is `to`. Both legs use amount slot 0.
    pub const LEGS: [LegDef; 2] = [
        LegDef {
            account_slot: 0,
            amount_slot: 0,
            direction: Direction::Debit,
            layer: Layer::Settled,
        },
        LegDef {
            account_slot: 1,
            amount_slot: 0,
            direction: Direction::Credit,
            layer: Layer::Settled,
        },
    ];

    /// The entries this template posts, built field by field from `LEGS`.
    pub fn entries(&self) -> [ProposedEntry; 2] {
        [
            ProposedEntry {
                account: self.from,
                currency: Btc::CODE,
                exponent: TransferAmount::EXPONENT,
                units: self.amount.units(),
                direction: Self::LEGS[0].direction,
                layer: Self::LEGS[0].layer,
            },
            ProposedEntry {
                account: self.to,
                currency: Btc::CODE,
                exponent: TransferAmount::EXPONENT,
                units: self.amount.units(),
                direction: Self::LEGS[1].direction,
                layer: Self::LEGS[1].layer,
            },
        ]
    }
}

// The leg table is balanced; an unbalanced table fails `cargo check`.
const _: () = assert!(is_balanced_table(&Transfer::LEGS));

// The Lightning journal accepts the template's amount precision.
const _: () = assert!(TransferAmount::SUB <= <Lightning as JournalCurrency<Btc>>::MAX_SUB);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw::{self, RawEntry};

    #[test]
    fn transfer_entries_balance() {
        let t = Transfer {
            from: 1,
            to: 2,
            amount: TransferAmount::from_units(1_500),
        };
        let entries = t.entries();
        assert_eq!(entries[0].account, 1);
        assert_eq!(entries[1].account, 2);
        assert_eq!(entries[0].currency, "BTC");
        assert_eq!(entries[0].exponent, 11);
        let raw_entries = [
            RawEntry {
                direction: entries[0].direction,
                units: entries[0].units,
            },
            RawEntry {
                direction: entries[1].direction,
                units: entries[1].units,
            },
        ];
        assert_eq!(raw::is_balanced(&raw_entries), Some(true));
    }

    #[test]
    fn balance_table_checks() {
        const ONE_SIDED: [LegDef; 1] = [LegDef {
            account_slot: 0,
            amount_slot: 0,
            direction: Direction::Debit,
            layer: Layer::Settled,
        }];
        const WRONG_LAYER: [LegDef; 2] = [
            LegDef {
                account_slot: 0,
                amount_slot: 0,
                direction: Direction::Debit,
                layer: Layer::Settled,
            },
            LegDef {
                account_slot: 1,
                amount_slot: 0,
                direction: Direction::Credit,
                layer: Layer::Pending,
            },
        ];
        assert!(is_balanced_table(&Transfer::LEGS));
        assert!(is_balanced_table(&[]));
        assert!(!is_balanced_table(&ONE_SIDED));
        assert!(!is_balanced_table(&WRONG_LAYER));
    }
}
