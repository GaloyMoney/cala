use cala_money::{MoneyRejection, SignedDecimal};

use crate::primitives::*;
use cala_types::balance::*;

/// Representation of account's balance tracked in 3 distinct layers.
///
/// Every derived value is computed once, when the balance is built
/// ([`BalanceSnapshot::derive`]), and stored; the accessors only return it.
/// The snapshot and the balance type are private so the stored values cannot
/// go stale.
#[derive(Debug, Clone)]
pub struct AccountBalance {
    balance_type: DebitOrCredit,
    details: BalanceSnapshot,
    derived: DerivedBalances,
}

impl AccountBalance {
    /// Fails when a derived value does not fit: the snapshot holds a balance
    /// cala's write path would have refused.
    pub(crate) fn new(
        balance_type: DebitOrCredit,
        details: BalanceSnapshot,
    ) -> Result<Self, MoneyRejection> {
        let derived = details.derive(balance_type)?;
        Ok(Self {
            balance_type,
            details,
            derived,
        })
    }

    pub(crate) fn zero(
        journal_id: JournalId,
        account_id: AccountId,
        currency: Currency,
        balance_type: DebitOrCredit,
    ) -> Self {
        use chrono::{TimeZone, Utc};
        let zero_time = Utc.timestamp_opt(0, 0).single().expect("0 timestamp");
        let zero_entry = EntryId::from(super::snapshot::UNASSIGNED_ENTRY_ID);
        let zero_amount = BalanceAmount {
            dr_balance: SignedDecimal::ZERO,
            cr_balance: SignedDecimal::ZERO,
            entry_id: zero_entry,
            modified_at: zero_time,
        };
        let zero = SignedDecimal::ZERO;
        Self {
            balance_type,
            details: BalanceSnapshot {
                journal_id,
                account_id,
                currency,
                version: 0,
                created_at: zero_time,
                modified_at: zero_time,
                entry_id: zero_entry,
                settled: zero_amount.clone(),
                pending: zero_amount.clone(),
                encumbrance: zero_amount,
            },
            derived: DerivedBalances {
                settled: zero,
                pending: zero,
                encumbrance: zero,
                available_settled: zero,
                available_pending: zero,
                available_encumbrance: zero,
            },
        }
    }

    /// The change from `since` to `self`, built through [`AccountBalance::new`].
    pub(crate) fn derive_diff(self, since: &Self) -> Result<Self, MoneyRejection> {
        let diff = |now: &BalanceAmount, then: &BalanceAmount| -> Result<_, MoneyRejection> {
            Ok(BalanceAmount {
                dr_balance: now.dr_balance.checked_sub(then.dr_balance)?,
                cr_balance: now.cr_balance.checked_sub(then.cr_balance)?,
                ..now.clone()
            })
        };
        let mut details = self.details;
        details.settled = diff(&details.settled, &since.details.settled)?;
        details.pending = diff(&details.pending, &since.details.pending)?;
        details.encumbrance = diff(&details.encumbrance, &since.details.encumbrance)?;
        Self::new(self.balance_type, details)
    }

    /// The version does not enter any derived value.
    pub(crate) fn set_version(&mut self, version: u32) {
        self.details.version = version;
    }

    /// The account's normal balance type.
    pub fn balance_type(&self) -> DebitOrCredit {
        self.balance_type
    }

    /// The stored snapshot this balance was built from.
    pub fn details(&self) -> &BalanceSnapshot {
        &self.details
    }

    pub fn pending(&self) -> SignedDecimal {
        self.derived.pending
    }

    pub fn settled(&self) -> SignedDecimal {
        self.derived.settled
    }

    pub fn encumbrance(&self) -> SignedDecimal {
        self.derived.encumbrance
    }

    pub fn available(&self, layer: Layer) -> SignedDecimal {
        self.derived.available(layer)
    }
}

/// Fuzz entry point: builds an account balance from an arbitrary snapshot and
/// reads every derived value. Building may reject; it must never panic.
#[cfg(feature = "fuzz")]
#[doc(hidden)]
pub fn fuzz_account_balance(balance_type: DebitOrCredit, details: BalanceSnapshot) {
    if let Ok(balance) = AccountBalance::new(balance_type, details) {
        let _ = balance.settled();
        let _ = balance.pending();
        let _ = balance.encumbrance();
        for layer in [Layer::Settled, Layer::Pending, Layer::Encumbrance] {
            let _ = balance.available(layer);
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    fn account_balance() -> AccountBalance {
        let entry_id = EntryId::new();
        let time = Utc::now();
        let amount = BalanceAmount {
            dr_balance: SignedDecimal::ZERO,
            cr_balance: SignedDecimal::ZERO,
            entry_id,
            modified_at: time,
        };
        AccountBalance::new(
            DebitOrCredit::Credit,
            BalanceSnapshot {
                journal_id: JournalId::new(),
                account_id: AccountId::new(),
                entry_id,
                currency: Currency::USD,
                settled: amount.clone(),
                pending: amount.clone(),
                encumbrance: amount,
                version: 0,
                modified_at: time,
                created_at: time,
            },
        )
        .expect("zero balances derive")
    }

    #[test]
    fn from_bounds_sets_period_version_to_the_diff() {
        let range =
            BalanceRange::from_bounds(Some(account_balance()), 3, Some(account_balance()), 10)
                .expect("the balances derive")
                .expect("a close balance yields a range");
        assert_eq!(range.period.details().version, 7);
    }

    #[test]
    fn from_bounds_without_close_is_none() {
        assert!(
            BalanceRange::from_bounds(Some(account_balance()), 3, None, 10)
                .expect("the balances derive")
                .is_none()
        );
        assert!(BalanceRange::from_bounds(None, 0, None, 0)
            .expect("the balances derive")
            .is_none());
    }

    #[test]
    fn hydration_rejects_an_underivable_snapshot() {
        let mut balance = account_balance();
        let max: SignedDecimal = "340282366920938463463374607431768211455".parse().unwrap();
        let min: SignedDecimal = "-340282366920938463463374607431768211455".parse().unwrap();
        balance.details.settled.cr_balance = max;
        balance.details.settled.dr_balance = min;
        assert!(matches!(
            AccountBalance::new(DebitOrCredit::Credit, balance.details.clone()),
            Err(MoneyRejection::Overflow)
        ));
    }

    #[test]
    fn accessors_return_the_derived_values() {
        let mut details = account_balance().details().clone();
        details.settled.cr_balance = "10.5".parse().unwrap();
        details.settled.dr_balance = "0.25".parse().unwrap();
        details.pending.cr_balance = "1".parse().unwrap();
        let credit = AccountBalance::new(DebitOrCredit::Credit, details.clone()).unwrap();
        assert_eq!(credit.settled(), "10.25".parse().unwrap());
        assert_eq!(credit.available(Layer::Pending), "11.25".parse().unwrap());
        let debit = AccountBalance::new(DebitOrCredit::Debit, details).unwrap();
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
    pub fn new(
        start: Option<AccountBalance>,
        end: AccountBalance,
        version_diff: u32,
    ) -> Result<Self, MoneyRejection> {
        Ok(match start {
            Some(start) => {
                let close = end.clone();
                let mut period = end.derive_diff(&start)?;
                period.set_version(version_diff);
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
                range.set_version(version_diff);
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
    pub fn from_bounds(
        start: Option<AccountBalance>,
        start_version: u32,
        end: Option<AccountBalance>,
        end_version: u32,
    ) -> Result<Option<Self>, MoneyRejection> {
        end.map(|end| Self::new(start, end, end_version - start_version))
            .transpose()
    }
}
