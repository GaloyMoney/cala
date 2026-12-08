//! Per-`(series, effective date)` deltas.
//!
//! A batch of entries is folded in the application into one [`DateDelta`]
//! per `(series, effective date)`. Only these deltas — never any stored
//! balance row — cross the wire to Postgres, which adds them to the
//! affected rows in a single set-based statement (each table's
//! `apply_deltas_in_op`).

use cala_money::AmountRejection;
use chrono::NaiveDate;
use es_entity::errlanes::{Fail, Fatal, FatalKind};

use std::{collections::HashMap, hash::Hash};

use cala_types::{
    balance::{BalanceTotals, EntryInAnotherCurrency},
    entry::EntryValues,
    primitives::{AccountId, Currency, EntryId, Layer},
};

use crate::balance::{FoldFail, UNASSIGNED_ENTRY_ID};

/// Position of an entry in the batch: transaction landing order, then the
/// entry's sequence within its transaction. The greatest position is the
/// "last" entry.
type EntryPosition = (usize, u32);

/// The last entry of one layer within a [`DateDelta`].
#[derive(Debug, Clone)]
struct LayerLast {
    /// The nil UUID when no entry touched the layer.
    entry_id: EntryId,
    position: Option<EntryPosition>,
}

impl LayerLast {
    fn new() -> Self {
        Self {
            entry_id: EntryId::from(UNASSIGNED_ENTRY_ID),
            position: None,
        }
    }

    fn push(&mut self, position: EntryPosition, entry_id: EntryId) {
        if self.position.is_none_or(|last| position >= last) {
            self.position = Some(position);
            self.entry_id = entry_id;
        }
    }
}

/// Everything one batch adds to one series on one effective date.
///
/// A series is identified by `(series, account_id, currency)`. `series` is
/// the part of that key beyond the account and currency: `()` for the
/// account table, which has exactly one series per pair, and
/// `(CalculationId, Window)` for the calculation table.
#[derive(Debug, Clone)]
pub(crate) struct DateDelta<K = ()> {
    pub series: K,
    pub account_id: AccountId,
    pub effective: NaiveDate,
    /// Number of entries folded.
    pub entries: u32,
    /// Last entry folded, over all layers.
    pub last_entry_id: EntryId,
    last_position: EntryPosition,
    /// The sum of the entries folded, per layer and side. Each entry is added
    /// by the kernel's `try_apply`, so the sums satisfy its invariant.
    pub totals: BalanceTotals,
    settled: LayerLast,
    pending: LayerLast,
    encumbrance: LayerLast,
}

impl<K> DateDelta<K> {
    pub fn currency(&self) -> Currency {
        self.totals.currency()
    }

    /// The last entry folded into `layer`; the nil UUID when there is none.
    pub fn layer_entry_id(&self, layer: Layer) -> EntryId {
        match layer {
            Layer::Settled => self.settled.entry_id,
            Layer::Pending => self.pending.entry_id,
            Layer::Encumbrance => self.encumbrance.entry_id,
        }
    }
}

/// Accumulates a batch's entries into [`DateDelta`]s, one per
/// `(series, account, currency, effective date)`.
#[derive(Debug)]
pub(crate) struct DeltaAccumulator<K = ()> {
    deltas: HashMap<(K, AccountId, Currency, NaiveDate), DateDelta<K>>,
}

impl<K> Default for DeltaAccumulator<K> {
    fn default() -> Self {
        Self {
            deltas: HashMap::new(),
        }
    }
}

impl DeltaAccumulator<()> {
    /// Fold `entry`, belonging to the `tx_index`-th transaction of the batch
    /// and dated `effective`, into the delta of `account_id` (the entry's own
    /// account or one of its ancestor sets). Fails when a layer total does
    /// not fit; the accumulator must then be discarded.
    pub fn push(
        &mut self,
        account_id: AccountId,
        effective: NaiveDate,
        tx_index: usize,
        entry: &EntryValues,
    ) -> Result<(), FoldFail> {
        self.push_keyed((), account_id, effective, tx_index, entry)
    }
}

impl<K: Clone + Eq + Hash> DeltaAccumulator<K> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Like `push`, within the `series` of `account_id`.
    pub fn push_keyed(
        &mut self,
        series: K,
        account_id: AccountId,
        effective: NaiveDate,
        tx_index: usize,
        entry: &EntryValues,
    ) -> Result<(), FoldFail> {
        let position = (tx_index, entry.sequence);
        let delta = self
            .deltas
            .entry((series.clone(), account_id, entry.currency, effective))
            .or_insert_with(|| DateDelta {
                series,
                account_id,
                effective,
                entries: 0,
                last_entry_id: entry.id,
                last_position: position,
                totals: BalanceTotals::zero(entry.currency),
                settled: LayerLast::new(),
                pending: LayerLast::new(),
                encumbrance: LayerLast::new(),
            });
        delta.totals = match delta
            .totals
            .try_apply(entry.layer, entry.direction, entry.amount())
        {
            Ok(totals) => totals,
            Err(AmountRejection::Overflow(overflow)) => return Err(Fail::Rejected(overflow)),
            // The delta is keyed by the entry's currency.
            Err(AmountRejection::CurrencyMismatch(mismatch)) => {
                return Err(EntryInAnotherCurrency::from(mismatch).into());
            }
        };
        match entry.layer {
            Layer::Settled => delta.settled.push(position, entry.id),
            Layer::Pending => delta.pending.push(position, entry.id),
            Layer::Encumbrance => delta.encumbrance.push(position, entry.id),
        }
        // A batch holds far fewer entries than the counter can count.
        let Some(entries) = delta.entries.checked_add(1) else {
            return Err(Fatal::new(FatalKind::Invariant)
                .with_context("the entry count of a balance delta cannot be incremented")
                .into());
        };
        delta.entries = entries;
        if position >= delta.last_position {
            delta.last_position = position;
            delta.last_entry_id = entry.id;
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.deltas.is_empty()
    }

    pub fn into_deltas(self) -> Vec<DateDelta<K>> {
        self.deltas.into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cala_money::SignedDecimal;
    use cala_types::primitives::DebitOrCredit;

    fn settled_cr(delta: &DateDelta<impl Clone>) -> SignedDecimal {
        delta.totals.cr(Layer::Settled).value()
    }

    fn entry(account_id: AccountId, sequence: u32, units: i64) -> EntryValues {
        EntryValues {
            id: EntryId::new(),
            version: 1,
            transaction_id: cala_types::primitives::TransactionId::new(),
            journal_id: cala_types::primitives::JournalId::new(),
            account_id,
            entry_type: "TEST".to_string(),
            sequence,
            layer: Layer::Settled,
            currency: "USD".parse().unwrap(),
            direction: DebitOrCredit::Credit,
            units: SignedDecimal::from(units),
            description: None,
            metadata: None,
        }
    }

    #[test]
    fn push_keyed_with_distinct_keys_yields_two_deltas() {
        let account_id = AccountId::new();
        let date = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        let mut deltas = DeltaAccumulator::<&str>::new();
        deltas
            .push_keyed("a", account_id, date, 0, &entry(account_id, 1, 10))
            .unwrap();
        deltas
            .push_keyed("b", account_id, date, 0, &entry(account_id, 2, 5))
            .unwrap();
        deltas
            .push_keyed("a", account_id, date, 0, &entry(account_id, 3, 7))
            .unwrap();

        let mut deltas = deltas.into_deltas();
        deltas.sort_by_key(|d| d.series);
        assert_eq!(deltas.len(), 2);
        assert_eq!(deltas[0].series, "a");
        assert_eq!(deltas[0].entries, 2);
        assert_eq!(settled_cr(&deltas[0]), SignedDecimal::from(17));
        assert_eq!(deltas[1].series, "b");
        assert_eq!(deltas[1].entries, 1);
        assert_eq!(settled_cr(&deltas[1]), SignedDecimal::from(5));
    }

    #[test]
    fn push_on_unkeyed_accumulator_folds_into_one_delta() {
        let account_id = AccountId::new();
        let date = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        let first = entry(account_id, 1, 10);
        let second = entry(account_id, 2, 5);
        let mut deltas = DeltaAccumulator::new();
        deltas.push(account_id, date, 0, &first).unwrap();
        deltas.push(account_id, date, 0, &second).unwrap();

        let deltas = deltas.into_deltas();
        assert_eq!(deltas.len(), 1);
        assert_eq!(deltas[0].entries, 2);
        assert_eq!(settled_cr(&deltas[0]), SignedDecimal::from(15));
        assert_eq!(deltas[0].last_entry_id, second.id);
        assert_eq!(deltas[0].layer_entry_id(Layer::Settled), second.id);
        assert_eq!(deltas[0].currency(), first.currency);
    }
}
