use cala_money::{AmountRejection, AnySignedAmount, CurrencyMismatch, Overflow};
use chrono::{DateTime, NaiveDate, Utc};
use es_entity::errlanes::{self, lanes, Fail, Fatal, FatalKind};
use serde::{Deserialize, Serialize};

use crate::primitives::*;

pub use cala_core::{BalanceTotals, NetBalances};

/// An entry was applied to a balance in another currency. Balances are kept
/// per currency, so the caller chose the wrong balance.
#[derive(Debug, errlanes::Classify)]
#[classify(fatal(Invariant), from)]
#[error("an entry was applied to a balance in another currency")]
pub struct EntryInAnotherCurrency(#[source] CurrencyMismatch);

/// The entry that last changed something, and when.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    pub entry_id: EntryId,
    pub modified_at: DateTime<Utc>,
}

impl Stamp {
    pub fn new(entry_id: EntryId, modified_at: DateTime<Utc>) -> Self {
        Self {
            entry_id,
            modified_at,
        }
    }

    /// The more recently modified of two stamps; `self` wins a tie.
    pub fn latest(self, other: Self) -> Self {
        if self.modified_at >= other.modified_at {
            self
        } else {
            other
        }
    }
}

/// The stamp of each layer of a balance.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerStamps {
    pub settled: Stamp,
    pub pending: Stamp,
    pub encumbrance: Stamp,
}

impl LayerStamps {
    /// Every layer stamped with `stamp`.
    pub fn all(stamp: Stamp) -> Self {
        Self {
            settled: stamp,
            pending: stamp,
            encumbrance: stamp,
        }
    }

    pub fn of(&self, layer: Layer) -> Stamp {
        match layer {
            Layer::Settled => self.settled,
            Layer::Pending => self.pending,
            Layer::Encumbrance => self.encumbrance,
        }
    }

    fn set(&mut self, layer: Layer, stamp: Stamp) {
        match layer {
            Layer::Settled => self.settled = stamp,
            Layer::Pending => self.pending = stamp,
            Layer::Encumbrance => self.encumbrance = stamp,
        }
    }
}

/// A balance at one version: whose it is, its version and stamps, and its
/// [`BalanceTotals`].
///
/// The snapshot holds no arithmetic of its own. Every value comes from
/// [`BalanceSnapshot::totals`], whose operations are proved and whose
/// invariant guarantees that reading cannot fail. Overflow surfaces only
/// where totals are built or changed: `BalanceTotals::try_new`, `try_apply`,
/// `try_add`, `try_diff`, and deserialising.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BalanceSnapshot {
    journal_id: JournalId,
    account_id: AccountId,
    version: u64,
    created_at: DateTime<Utc>,
    last: Stamp,
    totals: BalanceTotals,
    layers: LayerStamps,
}

impl BalanceSnapshot {
    /// A snapshot of `totals`. `last` is the entry that produced this
    /// version; `layers` the entry that last changed each layer.
    pub(crate) fn new(
        journal_id: JournalId,
        account_id: AccountId,
        version: u64,
        created_at: DateTime<Utc>,
        last: Stamp,
        totals: BalanceTotals,
        layers: LayerStamps,
    ) -> Self {
        Self {
            journal_id,
            account_id,
            version,
            created_at,
            last,
            totals,
            layers,
        }
    }

    /// A snapshot at version 0 with every total zero, each layer and the
    /// snapshot itself stamped with `entry_id` at `time`.
    pub(crate) fn zero(
        journal_id: JournalId,
        account_id: AccountId,
        currency: Currency,
        entry_id: EntryId,
        time: DateTime<Utc>,
    ) -> Self {
        let stamp = Stamp::new(entry_id, time);
        Self {
            journal_id,
            account_id,
            version: 0,
            created_at: time,
            last: stamp,
            totals: BalanceTotals::zero(currency),
            layers: LayerStamps::all(stamp),
        }
    }

    pub fn journal_id(&self) -> JournalId {
        self.journal_id
    }

    pub fn account_id(&self) -> AccountId {
        self.account_id
    }

    pub fn currency(&self) -> Currency {
        self.totals.currency()
    }

    /// The number of entries applied.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    /// When the last entry was applied.
    pub fn modified_at(&self) -> DateTime<Utc> {
        self.last.modified_at
    }

    /// The last entry applied.
    pub fn entry_id(&self) -> EntryId {
        self.last.entry_id
    }

    /// The debit and credit totals of each layer.
    pub fn totals(&self) -> BalanceTotals {
        self.totals
    }

    /// The entry that last changed `layer`, and when.
    pub fn stamp(&self, layer: Layer) -> Stamp {
        self.layers.of(layer)
    }

    /// The stamp of each layer.
    pub fn stamps(&self) -> LayerStamps {
        self.layers
    }

    /// The most recent stamp among `layer` and the layers below it: the stamp
    /// of the cumulative totals and of the available balance of `layer`.
    pub fn cumulative_stamp(&self, layer: Layer) -> Stamp {
        match layer {
            Layer::Settled => self.layers.settled,
            Layer::Pending => self.layers.settled.latest(self.layers.pending),
            Layer::Encumbrance => self
                .layers
                .settled
                .latest(self.layers.pending)
                .latest(self.layers.encumbrance),
        }
    }

    /// Applies one entry: adds `amount` to the total named by `layer` and
    /// `direction`, stamps that layer and the snapshot with `entry_id` at
    /// `time`, and advances the version by one.
    ///
    /// Rejected with `Overflow` when the totals would not fit: the amount is
    /// too large for this balance. Two failures are fatal, because no caller
    /// input causes them: an `amount` in another currency, and a version
    /// counter that cannot be incremented.
    pub(crate) fn apply_entry(
        self,
        time: DateTime<Utc>,
        entry_id: EntryId,
        layer: Layer,
        direction: DebitOrCredit,
        amount: AnySignedAmount,
    ) -> Result<Self, Fail<Overflow, lanes!(Fatal)>> {
        let totals = match self.totals.try_apply(layer, direction, amount) {
            Ok(totals) => totals,
            Err(AmountRejection::Overflow(overflow)) => return Err(Fail::Rejected(overflow)),
            Err(AmountRejection::CurrencyMismatch(mismatch)) => {
                return Err(EntryInAnotherCurrency(mismatch).into());
            }
        };
        let Some(version) = self.version.checked_add(1) else {
            return Err(Fatal::new(FatalKind::CorruptState)
                .with_context("balance version cannot be incremented")
                .into());
        };
        let stamp = Stamp::new(entry_id, time);
        let mut layers = self.layers;
        layers.set(layer, stamp);
        Ok(Self {
            version,
            last: stamp,
            totals,
            layers,
            ..self
        })
    }

    /// The same snapshot holding `totals`.
    pub(crate) fn with_totals(self, totals: BalanceTotals) -> Self {
        Self { totals, ..self }
    }

    /// The same snapshot at `version`.
    pub(crate) fn with_version(self, version: u64) -> Self {
        Self { version, ..self }
    }
}

/// A [`BalanceSnapshot`] as of the end of one effective date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectiveBalanceSnapshot {
    pub effective: NaiveDate,
    /// Entries folded into the series since its first row.
    pub all_time_version: u64,
    pub snapshot: BalanceSnapshot,
}

#[cfg(test)]
mod tests {
    use super::*;
    use cala_money::SignedDecimal;

    fn amount(text: &str) -> AnySignedAmount {
        AnySignedAmount::new(text.parse::<SignedDecimal>().unwrap(), Currency::USD)
    }

    fn snapshot() -> BalanceSnapshot {
        let created: DateTime<Utc> = "2026-01-02T03:04:05Z".parse().unwrap();
        let first = EntryId::new();
        let second = EntryId::new();
        BalanceSnapshot::zero(
            JournalId::new(),
            AccountId::new(),
            Currency::USD,
            first,
            created,
        )
        .apply_entry(
            created,
            first,
            Layer::Settled,
            DebitOrCredit::Debit,
            amount("10.50"),
        )
        .unwrap()
        .apply_entry(
            "2026-01-03T04:05:06.123456Z".parse().unwrap(),
            second,
            Layer::Pending,
            DebitOrCredit::Credit,
            amount("-2.125"),
        )
        .unwrap()
    }

    #[test]
    fn apply_entry_updates_totals_stamps_and_version() {
        let snapshot = snapshot();
        assert_eq!(snapshot.version(), 2);
        assert_eq!(snapshot.currency(), Currency::USD);
        assert_eq!(snapshot.totals().dr(Layer::Settled), amount("10.50"));
        assert_eq!(snapshot.totals().cr(Layer::Pending), amount("-2.125"));
        // The snapshot and the layer just changed carry the last entry.
        assert_eq!(snapshot.stamp(Layer::Pending).entry_id, snapshot.entry_id());
        assert_eq!(
            snapshot.stamp(Layer::Pending).modified_at,
            snapshot.modified_at()
        );
        // The other layers keep their own stamp.
        assert_ne!(snapshot.stamp(Layer::Settled).entry_id, snapshot.entry_id());
        assert_eq!(
            snapshot.stamp(Layer::Settled).modified_at,
            snapshot.created_at()
        );
        assert_eq!(
            snapshot.cumulative_stamp(Layer::Settled),
            snapshot.stamp(Layer::Settled)
        );
        assert_eq!(
            snapshot.cumulative_stamp(Layer::Pending),
            snapshot.stamp(Layer::Pending)
        );
    }

    #[test]
    fn applying_an_entry_in_another_currency_is_an_invariant_fault() {
        let other = AnySignedAmount::new(SignedDecimal::from(1), Currency::BTC);
        assert!(matches!(
            snapshot().apply_entry(
                Utc::now(),
                EntryId::new(),
                Layer::Settled,
                DebitOrCredit::Credit,
                other
            ),
            Err(Fail::Fatal(fatal)) if fatal.kind == FatalKind::Invariant
        ));
    }

    #[test]
    fn stored_json_round_trips() {
        let snapshot = snapshot();
        let json = serde_json::to_value(&snapshot).unwrap();
        // No total is normalised: each keeps the exponent it was stored with.
        assert_eq!(json["totals"]["currency"], "USD");
        assert_eq!(json["totals"]["settled_dr"], "10.50");
        assert_eq!(json["totals"]["pending_cr"], "-2.125");
        let back: BalanceSnapshot = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, snapshot);
        assert_eq!(serde_json::to_value(&back).unwrap(), json);
    }

    #[test]
    fn stored_json_that_does_not_fit_is_rejected() {
        let max = u128::MAX.to_string();
        let mut json = serde_json::to_value(snapshot()).unwrap();
        json["totals"]["settled_dr"] = max.clone().into();
        json["totals"]["settled_cr"] = format!("-{max}").into();
        assert!(serde_json::from_value::<BalanceSnapshot>(json).is_err());
    }
}
