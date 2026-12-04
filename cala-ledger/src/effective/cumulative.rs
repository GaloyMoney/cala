use chrono::NaiveDate;
use es_entity::errlanes::{self, lanes, Fault, ResultExt};
use std::collections::HashMap;

use cala_types::primitives::BalanceId;

use crate::balance::{AccountBalance, BalanceRange};

/// Bounds the dates in one request. Equals `MAX_EFFECTIVE_PERIODS + 1` so a
/// period run of `MAX_EFFECTIVE_PERIODS` fits as a date set.
pub const MAX_EFFECTIVE_DATES: usize = super::periods::MAX_EFFECTIVE_PERIODS + 1;

#[derive(Debug, errlanes::Rejection)]
#[rejection(code = "CALA_INVALID_EFFECTIVE_DATES")]
#[error("effective dates must be non-empty and within the work limit")]
pub struct InvalidEffectiveDates;

/// The effective dates at which cumulative balances are read (Twisp's
/// `effective.cumulative`, several at once). Stored sorted ascending and
/// deduplicated; dates are always explicit and the database clock is never
/// consulted.
#[derive(Debug, Clone)]
pub struct EffectiveDates {
    dates: Vec<NaiveDate>,
    /// The first and last of `dates`, captured when the non-empty set is
    /// checked so reading them cannot fail.
    first: NaiveDate,
    last: NaiveDate,
}

impl EffectiveDates {
    /// Sorts and deduplicates. Rejects an empty set or more than
    /// [`MAX_EFFECTIVE_DATES`] distinct dates.
    pub fn try_new(
        dates: impl IntoIterator<Item = NaiveDate>,
    ) -> Result<Self, InvalidEffectiveDates> {
        let mut dates: Vec<NaiveDate> = dates.into_iter().collect();
        dates.sort_unstable();
        dates.dedup();
        if dates.len() > MAX_EFFECTIVE_DATES {
            return Err(InvalidEffectiveDates);
        }
        let (Some(&first), Some(&last)) = (dates.first(), dates.last()) else {
            return Err(InvalidEffectiveDates);
        };
        Ok(Self { dates, first, last })
    }

    /// The distinct dates, ascending.
    pub fn dates(&self) -> &[NaiveDate] {
        &self.dates
    }

    pub fn len(&self) -> usize {
        self.dates.len()
    }

    /// Always `false`: an empty set is rejected by [`Self::try_new`].
    pub fn is_empty(&self) -> bool {
        self.dates.is_empty()
    }

    pub fn first(&self) -> NaiveDate {
        self.first
    }

    pub fn last(&self) -> NaiveDate {
        self.last
    }
}

#[derive(Debug, Clone)]
struct CumulativeEntry {
    date: NaiveDate,
    balance: AccountBalance,
    /// `None` when the pair had no row at or before `date` and `balance` is
    /// the zero fill.
    all_time_version: Option<u64>,
}

/// The cumulative balances of one balance at every requested date,
/// ascending. Exactly `dates.len()` entries.
#[derive(Debug, Clone)]
pub struct CumulativeBalances {
    entries: Vec<CumulativeEntry>,
}

impl CumulativeBalances {
    fn entry(&self, date: NaiveDate) -> Option<&CumulativeEntry> {
        self.entries
            .binary_search_by_key(&date, |entry| entry.date)
            .ok()
            .and_then(|index| self.entries.get(index))
    }

    /// Cumulative balance as of `date`. `None` only when `date` was not
    /// requested.
    pub fn at(&self, date: NaiveDate) -> Option<&AccountBalance> {
        self.entry(date).map(|entry| &entry.balance)
    }

    /// `(date, balance)` for every requested date, ascending.
    pub fn iter(&self) -> impl Iterator<Item = (NaiveDate, &AccountBalance)> + '_ {
        self.entries
            .iter()
            .map(|entry| (entry.date, &entry.balance))
    }

    /// The range `[from, until]`, Twisp's `range` at day format: `open` is
    /// the balance as of `from - 1`, `close` the balance as of `until`,
    /// `period` their difference with `details.version` = entries in
    /// between. Identical to `find_all_in_range(ids, from, Some(until))` for
    /// a present id, including the zero `open` when the pair had no row
    /// before `from`. `None` only when `from - 1` or `until` was not
    /// requested (or `from` has no predecessor).
    ///
    /// The period is computed on request from the two stored balances, so it
    /// fails, as a fatal fault, when their difference does not fit.
    pub fn range(
        &self,
        from: NaiveDate,
        until: NaiveDate,
    ) -> Result<Option<BalanceRange>, Fault<lanes!(Fatal)>> {
        let Some((open, close)) = from
            .pred_opt()
            .and_then(|before| self.entry(before))
            .zip(self.entry(until))
        else {
            return Ok(None);
        };
        let close_version = close.all_time_version.unwrap_or(0);
        let range = match open.all_time_version {
            // (default) `checked_sub`, as the stored range queries do: a
            // close version below the open version is inconsistent stored
            // data, a fatal fault.
            Some(open_version) => BalanceRange::try_new(
                Some(open.balance.clone()),
                close.balance.clone(),
                crate::balance::stored_version_diff(open_version, close_version)?,
            ),
            None => BalanceRange::try_new(None, close.balance.clone(), close_version),
        }
        .classify::<crate::error::CouldNotDeriveStoredBalance>()?;
        Ok(Some(range))
    }
}

/// A stored cumulative balance together with its `all_time_version`.
pub(crate) type Checkpoint = (AccountBalance, u64);

pub(crate) type Checkpoints = HashMap<(NaiveDate, BalanceId), Checkpoint>;

/// Folds the checkpoints fetched at `dates` for `id` (always a base
/// `BalanceId`; calculation checkpoints are keyed by their series' base id).
/// Each date carries the latest checkpoint at or before it forward; dates
/// before the first are zero-filled. `None` when the pair has no checkpoint
/// at any requested date.
pub(crate) fn fold_cumulative(
    id: BalanceId,
    dates: &EffectiveDates,
    checkpoints: &Checkpoints,
) -> Option<CumulativeBalances> {
    let checkpoint_at = |date: &NaiveDate| checkpoints.get(&(*date, id));
    let normal_side = dates
        .dates()
        .iter()
        .find_map(checkpoint_at)
        .map(|(balance, _)| balance.normal_side)?;

    let (journal_id, account_id, currency) = id;
    let mut current: Option<&Checkpoint> = None;
    let entries = dates
        .dates()
        .iter()
        .map(|date| {
            current = checkpoint_at(date).or(current);
            match current {
                Some((balance, version)) => CumulativeEntry {
                    date: *date,
                    balance: balance.clone(),
                    all_time_version: Some(*version),
                },
                None => CumulativeEntry {
                    date: *date,
                    balance: AccountBalance::zero(journal_id, account_id, currency, normal_side),
                    all_time_version: None,
                },
            }
        })
        .collect();
    Some(CumulativeBalances { entries })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::balance::UNASSIGNED_ENTRY_ID;
    use cala_money::SignedDecimal;
    use cala_types::{
        balance::{BalanceSnapshot, BalanceTotals, LayerStamps, Stamp},
        primitives::{AccountId, Currency, DebitOrCredit, EntryId, JournalId},
    };
    use chrono::Utc;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn balance_id() -> BalanceId {
        (
            JournalId::new(),
            AccountId::new(),
            "USD".parse::<Currency>().unwrap(),
        )
    }

    fn checkpoint(id: BalanceId, cumulative: i64, version: u64) -> Checkpoint {
        let entry_id = EntryId::new();
        let stamp = || Stamp::new(entry_id, Utc::now());
        let totals = BalanceTotals::try_new(
            id.2,
            SignedDecimal::ZERO,
            SignedDecimal::from(cumulative),
            SignedDecimal::ZERO,
            SignedDecimal::from(0),
            SignedDecimal::ZERO,
            SignedDecimal::from(0),
        )
        .unwrap();
        (
            AccountBalance::new(
                DebitOrCredit::Credit,
                BalanceSnapshot::new(
                    id.0,
                    id.1,
                    version,
                    Utc::now(),
                    stamp(),
                    totals,
                    LayerStamps {
                        settled: stamp(),
                        pending: stamp(),
                        encumbrance: stamp(),
                    },
                ),
            ),
            version,
        )
    }

    fn assert_range_eq(actual: &BalanceRange, expected: &BalanceRange) {
        assert_eq!(actual.open.snapshot, expected.open.snapshot);
        assert_eq!(actual.period.snapshot, expected.period.snapshot);
        assert_eq!(actual.close.snapshot, expected.close.snapshot);
        assert_eq!(actual.open.normal_side, expected.open.normal_side);
        assert_eq!(actual.period.normal_side, expected.period.normal_side);
        assert_eq!(actual.close.normal_side, expected.close.normal_side);
    }

    #[test]
    fn try_new_sorts_and_dedups() {
        let dates = EffectiveDates::try_new([
            date(2024, 3, 31),
            date(2023, 12, 31),
            date(2024, 3, 31),
            date(2024, 1, 31),
        ])
        .unwrap();
        assert_eq!(
            dates.dates(),
            &[date(2023, 12, 31), date(2024, 1, 31), date(2024, 3, 31)],
        );
        assert_eq!(dates.len(), 3);
        assert!(!dates.is_empty());
        assert_eq!(dates.first(), date(2023, 12, 31));
        assert_eq!(dates.last(), date(2024, 3, 31));
    }

    #[test]
    fn try_new_rejects_empty_and_too_many() {
        let jan_1 = date(2024, 1, 1);
        let days = |count: u64| (0..count).map(move |n| jan_1 + chrono::Days::new(n));
        assert!(EffectiveDates::try_new([]).is_err());
        assert!(EffectiveDates::try_new(days(402)).is_err());
        assert_eq!(EffectiveDates::try_new(days(401)).unwrap().len(), 401);
        assert_eq!(
            EffectiveDates::try_new(days(401).chain(days(401)))
                .unwrap()
                .len(),
            401,
        );
    }

    #[test]
    fn fold_cumulative_carries_forward_and_zero_fills() {
        let id = balance_id();
        let dates = EffectiveDates::try_new([
            date(2024, 1, 31),
            date(2024, 2, 29),
            date(2024, 3, 31),
            date(2024, 4, 30),
        ])
        .unwrap();
        let stored = checkpoint(id, 70, 3);
        let checkpoints: Checkpoints = HashMap::from([((date(2024, 2, 29), id), stored.clone())]);
        let cumulative = fold_cumulative(id, &dates, &checkpoints).expect("present");

        let entries: Vec<_> = cumulative.iter().collect();
        assert_eq!(entries.len(), 4);
        let (first_date, zero) = entries[0];
        assert_eq!(first_date, date(2024, 1, 31));
        assert_eq!(zero.balances().settled().value(), SignedDecimal::ZERO);
        assert_eq!(zero.snapshot.version(), 0);
        assert_eq!(zero.snapshot.entry_id(), EntryId::from(UNASSIGNED_ENTRY_ID));
        assert_eq!(zero.snapshot.modified_at().timestamp(), 0);
        assert_eq!(zero.snapshot.created_at().timestamp(), 0);
        assert_eq!(zero.normal_side, DebitOrCredit::Credit);
        assert_eq!(
            (
                zero.snapshot.journal_id(),
                zero.snapshot.account_id(),
                zero.snapshot.currency()
            ),
            id,
        );
        for (carried_date, carried) in &entries[1..] {
            assert_eq!(carried.snapshot, stored.0.snapshot, "{carried_date}");
        }
        assert_eq!(
            cumulative.at(date(2024, 4, 30)).unwrap().snapshot,
            stored.0.snapshot
        );
        assert!(cumulative.at(date(2024, 4, 29)).is_none());
    }

    #[test]
    fn fold_cumulative_without_rows_is_absent() {
        let id = balance_id();
        let dates = EffectiveDates::try_new([date(2024, 1, 31)]).unwrap();
        assert!(fold_cumulative(id, &dates, &HashMap::new()).is_none());
        let other = balance_id();
        let elsewhere: Checkpoints =
            HashMap::from([((date(2024, 1, 31), other), checkpoint(other, 5, 1))]);
        assert!(fold_cumulative(id, &dates, &elsewhere).is_none());
    }

    #[test]
    fn range_matches_balance_range_new() {
        let id = balance_id();
        let dates = EffectiveDates::try_new([
            date(2023, 12, 31),
            date(2024, 1, 17),
            date(2024, 2, 29),
            date(2024, 3, 31),
        ])
        .unwrap();
        let (open, open_version) = checkpoint(id, 120, 2);
        let (close, close_version) = checkpoint(id, 170, 5);
        let checkpoints: Checkpoints = HashMap::from([
            ((date(2024, 1, 17), id), (open.clone(), open_version)),
            ((date(2024, 2, 29), id), (close.clone(), close_version)),
        ]);
        let cumulative = fold_cumulative(id, &dates, &checkpoints).expect("present");

        let real_open = cumulative
            .range(date(2024, 1, 18), date(2024, 2, 29))
            .unwrap()
            .unwrap();
        assert_range_eq(
            &real_open,
            &BalanceRange::try_new(Some(open.clone()), close.clone(), 3).unwrap(),
        );
        assert_eq!(
            real_open.period.balances().settled().value(),
            SignedDecimal::from(50)
        );
        assert_eq!(real_open.period.snapshot.version(), 3);

        let zero_open = cumulative
            .range(date(2024, 1, 1), date(2024, 2, 29))
            .unwrap()
            .unwrap();
        assert_range_eq(
            &zero_open,
            &BalanceRange::try_new(None, close.clone(), 5).unwrap(),
        );

        let carried = cumulative
            .range(date(2024, 3, 1), date(2024, 3, 31))
            .unwrap()
            .unwrap();
        assert_range_eq(
            &carried,
            &BalanceRange::try_new(Some(close.clone()), close, 0).unwrap(),
        );

        let all_zero = cumulative
            .range(date(2024, 1, 1), date(2023, 12, 31))
            .unwrap()
            .unwrap();
        for balance in [&all_zero.open, &all_zero.period, &all_zero.close] {
            assert_eq!(balance.balances().settled().value(), SignedDecimal::ZERO);
            assert_eq!(balance.snapshot.version(), 0);
        }

        assert!(cumulative
            .range(date(2024, 1, 2), date(2024, 2, 29))
            .unwrap()
            .is_none());
        assert!(cumulative
            .range(date(2024, 1, 1), date(2024, 2, 28))
            .unwrap()
            .is_none());
        assert!(cumulative
            .range(NaiveDate::MIN, date(2024, 2, 29))
            .unwrap()
            .is_none());
    }
}
