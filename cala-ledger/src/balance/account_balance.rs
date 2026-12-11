use cala_units::QuantityRejection;
use es_entity::errlanes::{lanes, Fatal, FatalKind, Fault, ResultExt};

use super::values::*;
use crate::primitives::*;

/// The balance of an account: a [`BalanceSnapshot`] together with the
/// account's normal side.
///
/// [`AccountBalance::balances`] gives the balances seen from that side. They
/// are computed by `cala-core`'s proved code from the snapshot's totals, whose
/// invariant guarantees each fits, so none can fail.
#[derive(Debug, Clone)]
pub struct AccountBalance {
    pub normal_side: DebitOrCredit,
    pub snapshot: BalanceSnapshot,
}

impl AccountBalance {
    pub(crate) fn new(normal_side: DebitOrCredit, snapshot: BalanceSnapshot) -> Self {
        Self {
            normal_side,
            snapshot,
        }
    }

    pub(crate) fn zero(
        journal_id: JournalId,
        account_id: AccountId,
        currency: Currency,
        normal_side: DebitOrCredit,
    ) -> Self {
        let zero_time = chrono::DateTime::<chrono::Utc>::UNIX_EPOCH;
        let zero_entry = EntryId::from(super::snapshot::UNASSIGNED_ENTRY_ID);
        Self {
            normal_side,
            snapshot: BalanceSnapshot::zero(
                journal_id, account_id, currency, zero_entry, zero_time,
            ),
        }
    }

    /// The journal, account and currency this balance belongs to.
    pub fn id(&self) -> BalanceId {
        (
            self.snapshot.journal_id(),
            self.snapshot.account_id(),
            self.snapshot.currency(),
        )
    }

    /// The debit and credit totals of each layer.
    pub fn totals(&self) -> BalanceTotals {
        self.snapshot.totals()
    }

    /// The balances seen from the account's normal side: `settled()`,
    /// `pending()`, `encumbrance()` and `available(layer)`.
    pub fn balances(&self) -> NetBalances {
        self.snapshot.totals().normalized(self.normal_side)
    }

    /// The same account balance holding `totals` at `version`: the result of
    /// combining stored balances, which keeps `self`'s ids and stamps.
    pub(crate) fn derived(self, totals: BalanceTotals, version: u64) -> Self {
        Self {
            normal_side: self.normal_side,
            snapshot: self.snapshot.with_totals(totals).with_version(version),
        }
    }
}

/// Fuzz entry point: builds an account balance from arbitrary totals and reads
/// every derived value. Building may reject; reading must never panic.
#[cfg(feature = "fuzz")]
#[doc(hidden)]
pub fn fuzz_account_balance(normal_side: DebitOrCredit, totals: [cala_units::SignedDecimal; 6]) {
    let [settled_dr, settled_cr, pending_dr, pending_cr, encumbrance_dr, encumbrance_cr] = totals;
    let Ok(totals) = BalanceTotals::try_new(
        Currency::USD,
        settled_dr,
        settled_cr,
        pending_dr,
        pending_cr,
        encumbrance_dr,
        encumbrance_cr,
    ) else {
        return;
    };
    let balance = AccountBalance::zero(
        JournalId::new(),
        AccountId::new(),
        Currency::USD,
        normal_side,
    )
    .derived(totals, 0);
    let balances = balance.balances();
    let _ = balances.settled();
    let _ = balances.pending();
    let _ = balances.encumbrance();
    for layer in [Layer::Settled, Layer::Pending, Layer::Encumbrance] {
        let _ = balances.net(layer);
        let _ = balances.available(layer);
        let _ = balance.totals().cumulative_dr(layer);
        let _ = balance.totals().cumulative_cr(layer);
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
    ) -> Result<Self, QuantityRejection> {
        Ok(match start {
            Some(start) => {
                let totals = end.totals().try_diff(&start.totals())?;
                let period = end.clone().derived(totals, version_diff);
                Self {
                    close: end,
                    period,
                    open: start,
                }
            }
            None => {
                let open = AccountBalance::zero(
                    end.snapshot.journal_id(),
                    end.snapshot.account_id(),
                    end.snapshot.currency(),
                    end.normal_side,
                );
                let period = end.clone().derived(end.totals(), version_diff);
                Self {
                    period,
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
                .classify::<crate::error::CouldNotDiffStoredBalances>()?,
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

#[cfg(test)]
mod tests {
    use super::*;
    use cala_units::SignedDecimal;

    fn decimal(text: &str) -> SignedDecimal {
        text.parse().unwrap()
    }

    fn account_balance_with(
        normal_side: DebitOrCredit,
        settled: (&str, &str),
        pending: (&str, &str),
    ) -> Result<AccountBalance, cala_units::Overflow> {
        let totals = BalanceTotals::try_new(
            Currency::USD,
            decimal(settled.0),
            decimal(settled.1),
            decimal(pending.0),
            decimal(pending.1),
            SignedDecimal::ZERO,
            SignedDecimal::ZERO,
        )?;
        Ok(AccountBalance::zero(
            JournalId::new(),
            AccountId::new(),
            Currency::USD,
            normal_side,
        )
        .derived(totals, 0))
    }

    fn account_balance() -> AccountBalance {
        account_balance_with(DebitOrCredit::Credit, ("0", "0"), ("0", "0"))
            .expect("zero balances derive")
    }

    #[test]
    fn from_bounds_sets_period_version_to_the_diff() {
        let range =
            BalanceRange::try_from_bounds(Some(account_balance()), 3, Some(account_balance()), 10)
                .expect("the balances derive")
                .expect("a close balance yields a range");
        assert_eq!(range.period.snapshot.version(), 7);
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
            account_balance_with(DebitOrCredit::Credit, (min, max), ("0", "0")),
            Err(cala_units::Overflow)
        ));
    }

    #[test]
    fn accessors_return_the_derived_values() {
        let credit =
            account_balance_with(DebitOrCredit::Credit, ("0.25", "10.5"), ("0", "1")).unwrap();
        assert_eq!(credit.balances().settled().number(), decimal("10.25"));
        assert_eq!(
            credit.balances().available(Layer::Pending).number(),
            decimal("11.25")
        );
        assert_eq!(credit.balances().settled().currency(), Currency::USD);
        let debit =
            account_balance_with(DebitOrCredit::Debit, ("0.25", "10.5"), ("0", "1")).unwrap();
        assert_eq!(debit.balances().settled().number(), decimal("-10.25"));
    }

    #[test]
    fn the_period_of_a_range_is_close_minus_open() {
        let open = account_balance_with(DebitOrCredit::Credit, ("1", "4"), ("0", "0")).unwrap();
        let close = account_balance_with(DebitOrCredit::Credit, ("1.5", "10"), ("0", "2")).unwrap();
        let range = BalanceRange::try_new(Some(open), close, 3).unwrap();
        assert_eq!(
            range.period.totals().dr(Layer::Settled).number(),
            decimal("0.5")
        );
        assert_eq!(range.period.balances().settled().number(), decimal("5.5"));
        assert_eq!(range.period.balances().pending().number(), decimal("2"));
        assert_eq!(range.period.snapshot.version(), 3);
    }
}
