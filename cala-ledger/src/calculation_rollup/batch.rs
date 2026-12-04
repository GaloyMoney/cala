//! The accumulator the tip and the catch-ups land. A transaction's event
//! group may straddle landings (see [`crate::ec_rollup`]); entries are
//! applied straight from the stream when the whole group landed in the
//! batch, and read back through the flush op otherwise.

use std::collections::{HashMap, HashSet};

use obix::{out::EventDelivery, EventSequence};

use cala_types::{entry::EntryValues, transaction::TransactionValues};

use crate::{
    calculation::{CalculationRollupStats, CalculationRollupTxn, Calculations, RollupScope},
    entry::{Entries, Entry},
    error::CalaFault,
    outbox::OutboxEventPayload,
    primitives::{EntryId, JournalId, TransactionId},
};

/// What the rollup folds from one outbox event: the values matched out of
/// it when it was collected, so nothing downstream matches on the event.
pub(super) enum Collected {
    Tx(PendingTx),
    Entry(EntryValues),
}

impl Collected {
    /// `None` for an event the rollup does not fold.
    pub(super) fn from_event(event: &EventDelivery<OutboxEventPayload>) -> Option<Self> {
        match &event.payload {
            Some(OutboxEventPayload::TransactionCreated { transaction }) => {
                Some(Self::Tx(PendingTx {
                    sequence: event.sequence,
                    transaction: transaction.clone(),
                }))
            }
            Some(OutboxEventPayload::EntryCreated { entry }) => Some(Self::Entry(entry.clone())),
            _ => None,
        }
    }

    pub(super) fn journal_id(&self) -> JournalId {
        match self {
            Self::Tx(tx) => tx.transaction.journal_id,
            Self::Entry(entry) => entry.journal_id,
        }
    }
}

/// A transaction pulled from a `TransactionCreated` event, with its outbox
/// sequence.
pub(super) struct PendingTx {
    sequence: EventSequence,
    transaction: TransactionValues,
}

impl PendingTx {
    fn entry_ids(&self) -> &[EntryId] {
        &self.transaction.entry_ids
    }
}

#[derive(Default)]
pub(crate) struct CalculationRollupBatch {
    txns: Vec<PendingTx>,
    entries: HashMap<TransactionId, Vec<EntryValues>>,
}

impl CalculationRollupBatch {
    pub(super) fn push(&mut self, collected: Collected) {
        match collected {
            Collected::Tx(tx) => self.txns.push(tx),
            Collected::Entry(entry) => self
                .entries
                .entry(entry.transaction_id)
                .or_default()
                .push(entry),
        }
    }

    pub(super) fn txns_count(&self) -> usize {
        self.txns.len()
    }

    /// Apply the batch under `scope`, reading the entries of split groups
    /// through `op`.
    pub(super) async fn fold_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        entries: &Entries,
        calculations: &Calculations,
        scope: RollupScope<'_>,
    ) -> Result<CalculationRollupStats, CalaFault> {
        let missing_ids = self.missing_entry_ids();
        let fetched = if missing_ids.is_empty() {
            HashMap::new()
        } else {
            entries.find_all_in_op(&mut *op, &missing_ids).await?
        };
        calculations
            .apply_rollup_in_op(op, self.rollup_txns(&fetched), scope)
            .await
    }

    /// Entry ids that were *not* collected from the stream in this landing.
    fn missing_entry_ids(&self) -> Vec<EntryId> {
        self.txns
            .iter()
            .flat_map(|tx| {
                let collected: HashSet<EntryId> = self
                    .entries
                    .get(&tx.transaction.id)
                    .map(|entries| entries.iter().map(|e| e.id).collect())
                    .unwrap_or_default();
                tx.entry_ids()
                    .iter()
                    .copied()
                    .filter(move |id| !collected.contains(id))
            })
            .collect()
    }

    /// The applier's input in landing order, each transaction's entries
    /// topped up from `fetched` and sorted by entry sequence.
    fn rollup_txns<'a>(
        &'a self,
        fetched: &'a HashMap<EntryId, Entry>,
    ) -> Vec<CalculationRollupTxn<'a>> {
        self.txns
            .iter()
            .map(|tx| {
                let entry_ids = tx.entry_ids();
                let mut entry_values: Vec<&EntryValues> = self
                    .entries
                    .get(&tx.transaction.id)
                    .map(|entries| entries.iter().collect())
                    .unwrap_or_default();
                if entry_values.len() != entry_ids.len() {
                    entry_values.extend(
                        entry_ids
                            .iter()
                            .filter_map(|id| fetched.get(id))
                            .map(Entry::values),
                    );
                }
                entry_values.sort_by_key(|e| e.sequence);

                CalculationRollupTxn {
                    sequence: u64::from(tx.sequence),
                    transaction: &tx.transaction,
                    entries: entry_values,
                }
            })
            .collect()
    }
}
