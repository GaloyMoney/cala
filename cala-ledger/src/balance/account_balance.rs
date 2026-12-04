use cala_money::{MoneyRejection, SignedDecimal};
use es_entity::errlanes::{lanes, Fatal, FatalKind, Fault, ResultExt};

use crate::primitives::*;
use cala_types::balance::*;

/// Representation of account's balance tracked in 3 distinct layers.
///
/// Every accessor is computed by the snapshot's kernel balance, whose
/// invariant guarantees it fits, so none can fail.
#[derive(Debug, Clone)]
pub struct AccountBalance {
    pub balance_type: DebitOrCredit,
    pub details: BalanceSnapshot,
}

impl AccountBalance {
    pub(crate) fn new(balance_type: DebitOrCredit, details: BalanceSnapshot) -> Self {
        Self {
            balance_type,
            details,
        }
    }

    pub(crate) fn zero(
        journal_id: JournalId,
        account_id: AccountId,
        currency: Currency,
        balance_type: DebitOrCredit,
    ) -> Self {
        let zero_time = chrono::DateTime::<chrono::Utc>::UNIX_EPOCH;
        let zero_entry = EntryId::from(super::snapshot::UNASSIGNED_ENTRY_ID);
        Self {
            balance_type,
            details: BalanceSnapshot::zero(journal_id, account_id, currency, zero_entry, zero_time),
        }
    }

    /// The change from `since` to `self`, keeping `self`'s ids and stamps.
    pub(crate) fn derive_diff(self, since: &Self) -> Result<Self, MoneyRejection> {
        Ok(Self {
            balance_type: self.balance_type,
            details: self.details.try_diff(&since.details)?,
        })
    }

    pub fn pending(&self) -> SignedDecimal {
        self.details.net(Layer::Pending, self.balance_type)
    }

    pub fn settled(&self) -> SignedDecimal {
        self.details.net(Layer::Settled, self.balance_type)
    }

    pub fn encumbrance(&self) -> SignedDecimal {
        self.details.net(Layer::Encumbrance, self.balance_type)
    }

    pub fn available(&self, layer: Layer) -> SignedDecimal {
        self.details.net_available(layer, self.balance_type)
    }
}

/// Fuzz entry point: builds an account balance from arbitrary totals and reads
/// every derived value. Building may reject; reading must never panic.
#[cfg(feature = "fuzz")]
#[doc(hidden)]
pub fn fuzz_account_balance(
    balance_type: DebitOrCredit,
    settled: BalanceAmount,
    pending: BalanceAmount,
    encumbrance: BalanceAmount,
) {
    let Ok(details) = BalanceSnapshot::try_new(
        JournalId::new(),
        AccountId::new(),
        Currency::USD,
        0,
        settled.modified_at,
        settled.modified_at,
        settled.entry_id,
        settled,
        pending,
        encumbrance,
    ) else {
        return;
    };
    let balance = AccountBalance::new(balance_type, details);
    let _ = balance.settled();
    let _ = balance.pending();
    let _ = balance.encumbrance();
    for layer in [Layer::Settled, Layer::Pending, Layer::Encumbrance] {
        let _ = balance.available(layer);
        let _ = balance.details.available(layer);
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    fn snapshot(
        settled: (&str, &str),
        pending: (&str, &str),
    ) -> Result<BalanceSnapshot, MoneyRejection> {
        let entry_id = EntryId::new();
        let time = Utc::now();
        let amount = |(dr, cr): (&str, &str)| BalanceAmount {
            dr_balance: dr.parse().unwrap(),
            cr_balance: cr.parse().unwrap(),
            entry_id,
            modified_at: time,
        };
        BalanceSnapshot::try_new(
            JournalId::new(),
            AccountId::new(),
            Currency::USD,
            0,
            time,
            time,
            entry_id,
            amount(settled),
            amount(pending),
            amount(("0", "0")),
        )
    }

    fn account_balance() -> AccountBalance {
        AccountBalance::new(
            DebitOrCredit::Credit,
            snapshot(("0", "0"), ("0", "0")).expect("zero balances derive"),
        )
    }

    #[test]
    fn from_bounds_sets_period_version_to_the_diff() {
        let range =
            BalanceRange::try_from_bounds(Some(account_balance()), 3, Some(account_balance()), 10)
                .expect("the balances derive")
                .expect("a close balance yields a range");
        assert_eq!(range.period.details.version, 7);
    }

    #[test]
    fn from_bounds_without_close_is_none() {
        assert!(
            BalanceRange::try_from_bounds(Some(account_balance()), 3, None, 10)
                .expect("the balances derive")
                .is_none()
        );
        assert!(BalanceRange::try_from_bounds(None, 0, None, 0)
            .expect("the balances derive")
            .is_none());
    }

    #[test]
    fn hydration_rejects_an_underivable_snapshot() {
        let max = "340282366920938463463374607431768211455";
        let min = "-340282366920938463463374607431768211455";
        assert!(matches!(
            snapshot((min, max), ("0", "0")),
            Err(MoneyRejection::Overflow)
        ));
    }

    #[test]
    fn accessors_return_the_derived_values() {
        let details = snapshot(("0.25", "10.5"), ("0", "1")).unwrap();
        let credit = AccountBalance::new(DebitOrCredit::Credit, details.clone());
        assert_eq!(credit.settled(), "10.25".parse().unwrap());
        assert_eq!(credit.available(Layer::Pending), "11.25".parse().unwrap());
        let debit = AccountBalance::new(DebitOrCredit::Debit, details);
        assert_eq!(debit.settled(), "-10.25".parse().unwrap());
    }
}

#[derive(Debug, Clone)]
pub struct BalanceRange {
    pub open: AccountBalance,
    pub period: AccountBalance,
    pub close: AccountBalance,
}

impl BalanceRange {
    /// Fails when the period, the difference of the two stored balances, does
    /// not fit.
    pub fn try_new(
        start: Option<AccountBalance>,
        end: AccountBalance,
        version_diff: u64,
    ) -> Result<Self, MoneyRejection> {
        Ok(match start {
            Some(start) => {
                let close = end.clone();
                let mut period = end.derive_diff(&start)?;
                period.details.version = version_diff;
                Self {
                    close,
                    period,
                    open: start,
                }
            }
            None => {
                let open = AccountBalance::zero(
                    end.details.journal_id,
                    end.details.account_id,
                    end.details.currency,
                    end.balance_type,
                );
                let mut range = end.clone();
                range.details.version = version_diff;
                Self {
                    period: range,
                    close: end,
                    open,
                }
            }
        })
    }

    /// Build a range from its `(open, close)` bounds. Returns `None` when
    /// there is no closing balance — i.e. the account had no activity in
    /// the window, so there is no range to report.
    ///
    /// The bounds are stored balances, so a period that does not fit, or an
    /// end version below the start version, is a fatal fault.
    pub fn try_from_bounds(
        start: Option<AccountBalance>,
        start_version: u64,
        end: Option<AccountBalance>,
        end_version: u64,
    ) -> Result<Option<Self>, Fault<lanes!(Fatal)>> {
        let Some(end) = end else {
            return Ok(None);
        };
        let version_diff = stored_version_diff(start_version, end_version)?;
        Ok(Some(
            Self::try_new(start, end, version_diff)
                .classify::<crate::error::CouldNotDeriveStoredBalance>()?,
        ))
    }
}

/// `end - start` for two stored all-time versions of one balance. The
/// versions only grow, so `end < start` means the stored rows are
/// inconsistent: a fatal fault.
pub(crate) fn stored_version_diff(start: u64, end: u64) -> Result<u64, Fault<lanes!(Fatal)>> {
    end.checked_sub(start).ok_or_else(|| {
        Fatal::new(FatalKind::CorruptState)
            .with_context("stored balance versions decrease across a range")
            .into()
    })
}
