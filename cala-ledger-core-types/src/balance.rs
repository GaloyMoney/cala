use cala_money::{MoneyRejection, SignedDecimal};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use super::primitives::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BalanceSnapshot {
    pub journal_id: JournalId,
    pub account_id: AccountId,
    pub currency: Currency,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    pub entry_id: EntryId,
    pub settled: BalanceAmount,
    pub pending: BalanceAmount,
    pub encumbrance: BalanceAmount,
}

/// The values derived from a snapshot for one balance direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DerivedBalances {
    pub settled: SignedDecimal,
    pub pending: SignedDecimal,
    pub encumbrance: SignedDecimal,
    pub available_settled: SignedDecimal,
    pub available_pending: SignedDecimal,
    pub available_encumbrance: SignedDecimal,
}

impl DerivedBalances {
    pub fn available(&self, layer: Layer) -> SignedDecimal {
        match layer {
            Layer::Settled => self.available_settled,
            Layer::Pending => self.available_pending,
            Layer::Encumbrance => self.available_encumbrance,
        }
    }
}

impl BalanceSnapshot {
    /// The debit and credit totals of `layer` and every layer below it.
    pub fn available(&self, layer: Layer) -> Result<BalanceAmount, MoneyRejection> {
        match layer {
            Layer::Settled => Ok(self.settled.clone()),
            Layer::Pending => self.settled.rollup(&self.pending),
            Layer::Encumbrance => self
                .settled
                .rollup(&self.pending)?
                .rollup(&self.encumbrance),
        }
    }

    /// Every value a balance read derives from this snapshot, for `direction`.
    ///
    /// This is the one place those values are computed: the write path calls it
    /// before storing a snapshot, so a snapshot that cannot be read is never
    /// written, and the read path calls it when it hydrates an account balance.
    /// The debit and credit rollups of [`BalanceSnapshot::available`] are
    /// checked too.
    pub fn derive(&self, direction: DebitOrCredit) -> Result<DerivedBalances, MoneyRejection> {
        let net = |amount: &BalanceAmount| match direction {
            DebitOrCredit::Credit => amount.cr_balance.checked_sub(amount.dr_balance),
            DebitOrCredit::Debit => amount.dr_balance.checked_sub(amount.cr_balance),
        };
        let settled = net(&self.settled)?;
        let pending = net(&self.pending)?;
        let encumbrance = net(&self.encumbrance)?;
        let available_pending = pending.checked_add(settled)?;
        let available_encumbrance = encumbrance.checked_add(available_pending)?;
        self.available(Layer::Encumbrance)?;
        Ok(DerivedBalances {
            settled,
            pending,
            encumbrance,
            available_settled: settled,
            available_pending,
            available_encumbrance,
        })
    }

    /// Fails exactly when a read of this snapshot would fail. Negating a
    /// difference cannot overflow in sign-and-magnitude form, so both
    /// directions fail together; both are computed anyway.
    pub fn check_derivable(&self) -> Result<(), MoneyRejection> {
        self.derive(DebitOrCredit::Debit)?;
        self.derive(DebitOrCredit::Credit)?;
        Ok(())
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
    fn rollup(&self, other: &Self) -> Result<Self, MoneyRejection> {
        let (modified_at, entry_id) = if self.modified_at >= other.modified_at {
            (self.modified_at, self.entry_id)
        } else {
            (other.modified_at, other.entry_id)
        };

        Ok(Self {
            dr_balance: self.dr_balance.checked_add(other.dr_balance)?,
            cr_balance: self.cr_balance.checked_add(other.cr_balance)?,
            entry_id,
            modified_at,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectiveBalanceSnapshot {
    pub journal_id: JournalId,
    pub account_id: AccountId,
    pub currency: Currency,
    pub effective: NaiveDate,
    pub version: u32,
    pub all_time_version: u32,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    pub entry_id: EntryId,
    pub settled: BalanceAmount,
    pub pending: BalanceAmount,
    pub encumbrance: BalanceAmount,
}
