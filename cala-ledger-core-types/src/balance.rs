use cala_ledger_kernel::Balance;
use cala_money::{MoneyRejection, SignedDecimal};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use super::primitives::*;

/// A balance at one version: its ids and stamps, and the six totals.
///
/// The totals live in a kernel `Balance`, so every value read from a snapshot
/// is computed by proved code and cannot fail. Overflow surfaces only where a
/// snapshot is built (`try_new`, deserialising) or changed (`try_apply`,
/// `try_diff`).
///
/// The serialised form is the one the balance tables store and must not
/// change: it goes through `BalanceSnapshotRepr`, which has the field layout
/// of the earlier plain struct.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "BalanceSnapshotRepr", into = "BalanceSnapshotRepr")]
pub struct BalanceSnapshot {
    pub journal_id: JournalId,
    pub account_id: AccountId,
    pub currency: Currency,
    pub version: u64,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    pub entry_id: EntryId,
    balance: Balance,
    settled_stamp: LayerStamp,
    pending_stamp: LayerStamp,
    encumbrance_stamp: LayerStamp,
}

/// The last entry that changed one layer, and when.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LayerStamp {
    entry_id: EntryId,
    modified_at: DateTime<Utc>,
}

impl LayerStamp {
    /// The more recently modified of two stamps; `self` wins a tie.
    fn latest(self, other: Self) -> Self {
        if self.modified_at >= other.modified_at {
            self
        } else {
            other
        }
    }
}

impl BalanceSnapshot {
    /// Fails with `MoneyRejection::Overflow` when a value derived from the
    /// totals would not fit.
    // The scalar fields and the three layers are the snapshot itself; a
    // struct to carry them would be a second public shape of the same data.
    #[allow(clippy::too_many_arguments)]
    pub fn try_new(
        journal_id: JournalId,
        account_id: AccountId,
        currency: Currency,
        version: u64,
        created_at: DateTime<Utc>,
        modified_at: DateTime<Utc>,
        entry_id: EntryId,
        settled: BalanceAmount,
        pending: BalanceAmount,
        encumbrance: BalanceAmount,
    ) -> Result<Self, MoneyRejection> {
        let balance = Balance::try_new(
            settled.dr_balance,
            settled.cr_balance,
            pending.dr_balance,
            pending.cr_balance,
            encumbrance.dr_balance,
            encumbrance.cr_balance,
        )?;
        Ok(Self {
            journal_id,
            account_id,
            currency,
            version,
            created_at,
            modified_at,
            entry_id,
            balance,
            settled_stamp: settled.stamp(),
            pending_stamp: pending.stamp(),
            encumbrance_stamp: encumbrance.stamp(),
        })
    }

    /// A snapshot at version 0 with every total zero, each layer and the
    /// snapshot itself stamped with `entry_id` at `time`.
    pub fn zero(
        journal_id: JournalId,
        account_id: AccountId,
        currency: Currency,
        entry_id: EntryId,
        time: DateTime<Utc>,
    ) -> Self {
        let stamp = LayerStamp {
            entry_id,
            modified_at: time,
        };
        Self {
            journal_id,
            account_id,
            currency,
            version: 0,
            created_at: time,
            modified_at: time,
            entry_id,
            balance: Balance::zero(),
            settled_stamp: stamp,
            pending_stamp: stamp,
            encumbrance_stamp: stamp,
        }
    }

    fn stamp(&self, layer: Layer) -> LayerStamp {
        match layer {
            Layer::Settled => self.settled_stamp,
            Layer::Pending => self.pending_stamp,
            Layer::Encumbrance => self.encumbrance_stamp,
        }
    }

    fn layer(&self, layer: Layer) -> BalanceAmount {
        let stamp = self.stamp(layer);
        BalanceAmount {
            dr_balance: self.balance.dr(layer),
            cr_balance: self.balance.cr(layer),
            entry_id: stamp.entry_id,
            modified_at: stamp.modified_at,
        }
    }

    pub fn settled(&self) -> BalanceAmount {
        self.layer(Layer::Settled)
    }

    pub fn pending(&self) -> BalanceAmount {
        self.layer(Layer::Pending)
    }

    pub fn encumbrance(&self) -> BalanceAmount {
        self.layer(Layer::Encumbrance)
    }

    /// The debit and credit totals of `layer` and every layer below it. The
    /// stamp is that of the most recently modified of those layers.
    pub fn available(&self, layer: Layer) -> BalanceAmount {
        let stamp = match layer {
            Layer::Settled => self.settled_stamp,
            Layer::Pending => self.settled_stamp.latest(self.pending_stamp),
            Layer::Encumbrance => self
                .settled_stamp
                .latest(self.pending_stamp)
                .latest(self.encumbrance_stamp),
        };
        BalanceAmount {
            dr_balance: self.balance.cumulative_dr(layer),
            cr_balance: self.balance.cumulative_cr(layer),
            entry_id: stamp.entry_id,
            modified_at: stamp.modified_at,
        }
    }

    /// The balance of `layer` alone, seen from `direction`.
    pub fn net(&self, layer: Layer, direction: DebitOrCredit) -> SignedDecimal {
        self.balance.net(layer, direction)
    }

    /// The balance of `layer` and every layer below it, seen from `direction`.
    pub fn net_available(&self, layer: Layer, direction: DebitOrCredit) -> SignedDecimal {
        self.balance.available(layer, direction)
    }

    /// Whether `net_available(layer, direction)` is greater than `limit`.
    pub fn exceeds(&self, layer: Layer, direction: DebitOrCredit, limit: SignedDecimal) -> bool {
        self.balance.exceeds(layer, direction, limit)
    }

    /// Adds `units` to the total named by `layer` and `direction` and stamps
    /// that layer. The snapshot's own `version`, `modified_at` and `entry_id`
    /// are left to the caller.
    pub fn try_apply(
        self,
        time: DateTime<Utc>,
        entry_id: EntryId,
        layer: Layer,
        direction: DebitOrCredit,
        units: SignedDecimal,
    ) -> Result<Self, MoneyRejection> {
        let balance = self.balance.try_apply(layer, direction, units)?;
        let stamp = LayerStamp {
            entry_id,
            modified_at: time,
        };
        let mut next = Self { balance, ..self };
        match layer {
            Layer::Settled => next.settled_stamp = stamp,
            Layer::Pending => next.pending_stamp = stamp,
            Layer::Encumbrance => next.encumbrance_stamp = stamp,
        }
        Ok(next)
    }

    /// The totals of `self` minus those of `since`, keeping `self`'s ids and
    /// stamps.
    pub fn try_diff(self, since: &Self) -> Result<Self, MoneyRejection> {
        let balance = self.balance.try_diff(&since.balance)?;
        Ok(Self { balance, ..self })
    }
}

/// The stored JSON layout of a `BalanceSnapshot`. Field names and order are
/// the serialised form; do not change them.
#[derive(Serialize, Deserialize)]
struct BalanceSnapshotRepr {
    journal_id: JournalId,
    account_id: AccountId,
    currency: Currency,
    version: u64,
    created_at: DateTime<Utc>,
    modified_at: DateTime<Utc>,
    entry_id: EntryId,
    settled: BalanceAmount,
    pending: BalanceAmount,
    encumbrance: BalanceAmount,
}

impl TryFrom<BalanceSnapshotRepr> for BalanceSnapshot {
    type Error = MoneyRejection;

    fn try_from(repr: BalanceSnapshotRepr) -> Result<Self, Self::Error> {
        Self::try_new(
            repr.journal_id,
            repr.account_id,
            repr.currency,
            repr.version,
            repr.created_at,
            repr.modified_at,
            repr.entry_id,
            repr.settled,
            repr.pending,
            repr.encumbrance,
        )
    }
}

impl From<BalanceSnapshot> for BalanceSnapshotRepr {
    fn from(snapshot: BalanceSnapshot) -> Self {
        Self {
            journal_id: snapshot.journal_id,
            account_id: snapshot.account_id,
            currency: snapshot.currency,
            version: snapshot.version,
            created_at: snapshot.created_at,
            modified_at: snapshot.modified_at,
            entry_id: snapshot.entry_id,
            settled: snapshot.settled(),
            pending: snapshot.pending(),
            encumbrance: snapshot.encumbrance(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BalanceAmount {
    pub dr_balance: SignedDecimal,
    pub cr_balance: SignedDecimal,
    pub entry_id: EntryId,
    pub modified_at: DateTime<Utc>,
}

impl BalanceAmount {
    fn stamp(&self) -> LayerStamp {
        LayerStamp {
            entry_id: self.entry_id,
            modified_at: self.modified_at,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectiveBalanceSnapshot {
    pub journal_id: JournalId,
    pub account_id: AccountId,
    pub currency: Currency,
    pub effective: NaiveDate,
    pub version: u64,
    pub all_time_version: u64,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    pub entry_id: EntryId,
    pub settled: BalanceAmount,
    pub pending: BalanceAmount,
    pub encumbrance: BalanceAmount,
}

#[cfg(test)]
mod tests {
    use super::*;

    // Written by the code before the snapshot held a kernel balance. The
    // exponents differ between totals on purpose: none may be normalised.
    const STORED: &str = r#"{"journal_id":"0b4f5a3e-6a35-4b5f-9b3a-6f0f6e8a1c01","account_id":"5d6e7f80-1a2b-4c3d-8e9f-a0b1c2d3e4f5","currency":"USD","version":7,"created_at":"2026-01-02T03:04:05Z","modified_at":"2026-01-03T04:05:06.123456Z","entry_id":"9a8b7c6d-5e4f-4a3b-9c2d-1e0f9a8b7c6d","settled":{"dr_balance":"10.50","cr_balance":"3","entry_id":"11111111-2222-4333-8444-555555555555","modified_at":"2026-01-02T03:04:05Z"},"pending":{"dr_balance":"0","cr_balance":"-2.125","entry_id":"66666666-7777-4888-9999-aaaaaaaaaaaa","modified_at":"2026-01-03T04:05:06.123456Z"},"encumbrance":{"dr_balance":"1.000","cr_balance":"0","entry_id":"bbbbbbbb-cccc-4ddd-8eee-ffffffffffff","modified_at":"2026-01-01T00:00:00Z"}}"#;

    #[test]
    fn stored_json_round_trips_unchanged() {
        let value: serde_json::Value = serde_json::from_str(STORED).unwrap();
        let snapshot: BalanceSnapshot = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&snapshot).unwrap(), value);
        assert_eq!(serde_json::to_string(&snapshot).unwrap(), STORED);
    }

    #[test]
    fn stored_json_that_does_not_fit_is_rejected() {
        let max = u128::MAX.to_string();
        let value: serde_json::Value = serde_json::from_str(
            &STORED
                .replace(
                    r#""dr_balance":"10.50""#,
                    &format!(r#""dr_balance":"{max}""#),
                )
                .replace(r#""cr_balance":"3""#, &format!(r#""cr_balance":"-{max}""#)),
        )
        .unwrap();
        assert!(serde_json::from_value::<BalanceSnapshot>(value).is_err());
    }
}
