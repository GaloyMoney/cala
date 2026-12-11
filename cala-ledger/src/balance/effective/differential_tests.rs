//! Differential test: the set-based SQL rule against the old in-memory fold.
//!
//! Random histories (several pairs, mixed dates, batches of mixed-date
//! transactions, all three layers) are applied twice:
//!
//! * through the old per-entry fold (`fold_oracle::EffectiveBalanceData`),
//!   modelling the old table as a `Vec` of per-entry rows per pair, and
//! * through the new `EffectiveBalanceRepo::apply_deltas_in_op` against a
//!   real Postgres.
//!
//! After every batch, for each `(pair, date)` the old last-version row must
//! equal the new row in the six amounts, `version`, `all_time_version`, the
//! row's `entry_id` and the per-layer entry ids.
//!
//! Needs `PG_CON` (the repo's dev Postgres); each case uses fresh random
//! journal/account ids, so cases and other suites do not interfere.

use cala_units::SignedDecimal;
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rand::{rngs::StdRng, RngExt, SeedableRng};

use std::collections::HashMap;

use crate::{
    balance::{BalanceSnapshot, EffectiveBalanceSnapshot},
    entry::EntryValues,
    primitives::*,
};

use super::{
    fold_oracle::{EffectiveBalanceData, SnapshotOrEntry},
    repo::EffectiveBalanceRepo,
};
use crate::balance::cursor::EffectiveBalancesModifiedCursor;
use crate::effective::delta::DeltaAccumulator;

type Pair = (AccountId, Currency);

struct OracleTxn {
    effective: NaiveDate,
    created_at: DateTime<Utc>,
    entries: Vec<(Vec<AccountId>, EntryValues)>,
}

fn units(units: u128, exponent: u8) -> SignedDecimal {
    let scale = i8::try_from(exponent).expect("exponent at most 38");
    SignedDecimal::try_from_parts(false, units, scale).expect("exponent at most 38")
}

fn to_balance_snapshot(row: &EffectiveBalanceSnapshot) -> BalanceSnapshot {
    row.snapshot.clone()
}

/// Entry units are `1..=100` units at an exponent drawn from `exponents`.
fn random_history(
    rng: &mut StdRng,
    journal_id: JournalId,
    accounts: &[AccountId],
    base_date: NaiveDate,
    base_time: DateTime<Utc>,
    exponents: &[u8],
) -> Vec<Vec<OracleTxn>> {
    let batches = rng.random_range(1..=7);
    let span_days = rng.random_range(1..=9);
    let mut clock = 0i64;
    (0..batches)
        .map(|_| {
            (0..rng.random_range(1..=4))
                .map(|_| {
                    clock += 1;
                    let transaction_id = TransactionId::new();
                    let entries = (0..rng.random_range(1..=4u32))
                        .map(|sequence| {
                            let layer = match rng.random_range(0..3) {
                                0 => Layer::Settled,
                                1 => Layer::Pending,
                                _ => Layer::Encumbrance,
                            };
                            let direction = if rng.random_bool(0.5) {
                                DebitOrCredit::Debit
                            } else {
                                DebitOrCredit::Credit
                            };
                            let currency = if rng.random_bool(0.7) {
                                Currency::USD
                            } else {
                                Currency::BTC
                            };
                            // Non-empty subset of accounts: the entry's own
                            // account plus any ancestor sets it fans into.
                            let mut targets: Vec<AccountId> = accounts
                                .iter()
                                .copied()
                                .filter(|_| rng.random_bool(0.5))
                                .collect();
                            if targets.is_empty() {
                                targets.push(accounts[rng.random_range(0..accounts.len())]);
                            }
                            let entry = EntryValues {
                                id: EntryId::new(),
                                version: 1,
                                transaction_id,
                                journal_id,
                                account_id: targets[0],
                                entry_type: "ENTRY".to_string(),
                                sequence,
                                layer,
                                units: units(
                                    rng.random_range(1..=100),
                                    exponents[rng.random_range(0..exponents.len())],
                                ),
                                currency,
                                direction,
                                description: None,
                                metadata: None,
                            };
                            (targets, entry)
                        })
                        .collect();
                    OracleTxn {
                        effective: base_date + Duration::days(rng.random_range(0..span_days)),
                        created_at: base_time + Duration::seconds(clock),
                        entries,
                    }
                })
                .collect()
        })
        .collect()
}

/// Apply one batch through the old fold, as the old `find_for_update` +
/// `re_calculate_snapshots` + `insert_new_snapshots` did: per pair, take the
/// row at-or-before the pair's earliest date as the anchor, "delete" every
/// later row, replay them with the batch's entries, and store the result.
fn apply_batch_with_oracle(
    model: &mut HashMap<Pair, Vec<EffectiveBalanceSnapshot>>,
    journal_id: JournalId,
    batch: &[OracleTxn],
) {
    type PairEntries<'a> = Vec<(usize, NaiveDate, DateTime<Utc>, &'a EntryValues)>;
    let mut per_pair: HashMap<Pair, PairEntries<'_>> = HashMap::new();
    for (tx_index, tx) in batch.iter().enumerate() {
        for (targets, entry) in &tx.entries {
            for &account_id in targets {
                per_pair
                    .entry((account_id, entry.currency))
                    .or_default()
                    .push((tx_index, tx.effective, tx.created_at, entry));
            }
        }
    }
    let rewritten_at = batch.iter().map(|tx| tx.created_at).max().unwrap();

    for ((account_id, currency), entries) in per_pair {
        let earliest = entries.iter().map(|(_, date, _, _)| *date).min().unwrap();
        let rows = model.entry((account_id, currency)).or_default();
        let (kept, deleted): (Vec<_>, Vec<_>) =
            rows.drain(..).partition(|r| r.effective <= earliest);
        let anchor = kept.iter().max_by_key(|r| r.all_time_version);
        let last_snapshot = anchor.map(|r| (r.effective, to_balance_snapshot(r)));
        let latest_all_time_version = anchor.map(|r| r.all_time_version).unwrap_or(0);
        let updates = deleted
            .iter()
            .map(|r| SnapshotOrEntry::Snapshot {
                effective: r.effective,
                values: to_balance_snapshot(r),
            })
            .collect();
        let mut data = EffectiveBalanceData::new(
            account_id,
            currency,
            last_snapshot,
            latest_all_time_version,
            updates,
        );
        for (tx_index, effective, created_at, entry) in entries {
            data.push(effective, tx_index, created_at, entry);
        }
        data.re_calculate_snapshots(rewritten_at)
            .expect("test totals fit");
        let mut rebuilt = kept;
        rebuilt.extend(data.into_snapshots(journal_id));
        *rows = rebuilt;
    }
}

async fn apply_batch_with_sql(
    repo: &EffectiveBalanceRepo,
    pool: &sqlx::PgPool,
    journal_id: JournalId,
    batch: &[OracleTxn],
) -> anyhow::Result<()> {
    let mut deltas = DeltaAccumulator::new();
    for (tx_index, tx) in batch.iter().enumerate() {
        for (targets, entry) in &tx.entries {
            for &account_id in targets {
                deltas.push(account_id, tx.effective, tx_index, entry)?;
            }
        }
    }
    let modified_at = batch.iter().map(|tx| tx.created_at).max().unwrap();
    let mut db = pool.begin().await?;
    repo.apply_deltas_in_op(&mut db, journal_id, &deltas.into_deltas(), modified_at)
        .await
        .map_err(|e| anyhow::anyhow!("apply_deltas_in_op failed: {e:?}"))?;
    db.commit().await?;
    Ok(())
}

async fn stored_rows(
    repo: &EffectiveBalanceRepo,
    journal_id: JournalId,
) -> anyhow::Result<Vec<EffectiveBalanceSnapshot>> {
    let page = repo
        .list_modified_since(
            journal_id,
            Utc.timestamp_opt(0, 0).unwrap(),
            es_entity::PaginatedQueryArgs::<EffectiveBalancesModifiedCursor> {
                first: 100_000,
                after: None,
            },
        )
        .await
        .map_err(|e| anyhow::anyhow!("list_modified_since failed: {e:?}"))?;
    Ok(page.entities().to_vec())
}

/// The old table kept every per-entry row; readers only ever used the last
/// one of each date, which is what the new table stores.
fn last_row_per_date(
    model: &HashMap<Pair, Vec<EffectiveBalanceSnapshot>>,
) -> Vec<EffectiveBalanceSnapshot> {
    let mut out = Vec::new();
    for rows in model.values() {
        let mut by_date: HashMap<NaiveDate, &EffectiveBalanceSnapshot> = HashMap::new();
        for row in rows {
            let slot = by_date.entry(row.effective).or_insert(row);
            if row.snapshot.version() > slot.snapshot.version() {
                *slot = row;
            }
        }
        out.extend(by_date.into_values().cloned());
    }
    out.sort_by_key(|r| {
        (
            r.snapshot.account_id(),
            r.snapshot.currency().as_str().to_string(),
            r.effective,
        )
    });
    out
}

/// `(what differs, description)` for every disagreement.
fn diff_rows(
    expected: &[EffectiveBalanceSnapshot],
    actual: &[EffectiveBalanceSnapshot],
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let mut actual_sorted = actual.to_vec();
    actual_sorted.sort_by_key(|r| {
        (
            r.snapshot.account_id(),
            r.snapshot.currency().as_str().to_string(),
            r.effective,
        )
    });
    if expected.len() != actual_sorted.len() {
        out.push((
            "row-set",
            format!(
                "expected {} rows, got {}",
                expected.len(),
                actual_sorted.len()
            ),
        ));
        return out;
    }
    for (e, a) in expected.iter().zip(&actual_sorted) {
        let at = format!(
            "{} {} {}",
            e.snapshot.account_id(),
            e.snapshot.currency(),
            e.effective
        );
        if (e.snapshot.account_id(), e.snapshot.currency(), e.effective)
            != (a.snapshot.account_id(), a.snapshot.currency(), a.effective)
        {
            out.push(("row-set", format!("{at}: key mismatch with {a:?}")));
            continue;
        }
        // Value and exponent: Postgres keeps the finest scale of a sum, and
        // so must the Rust fold.
        let amounts = |s: &EffectiveBalanceSnapshot| {
            let totals = s.snapshot.totals();
            [
                totals.dr(Layer::Settled).number(),
                totals.cr(Layer::Settled).number(),
                totals.dr(Layer::Pending).number(),
                totals.cr(Layer::Pending).number(),
                totals.dr(Layer::Encumbrance).number(),
                totals.cr(Layer::Encumbrance).number(),
            ]
            .map(|amount| (amount, amount.scale()))
        };
        if amounts(e) != amounts(a) {
            out.push((
                "amounts",
                format!("{at}: {:?} != {:?}", amounts(e), amounts(a)),
            ));
        }
        if e.snapshot.version() != a.snapshot.version() {
            out.push((
                "version",
                format!("{at}: {} != {}", e.snapshot.version(), a.snapshot.version()),
            ));
        }
        if e.all_time_version != a.all_time_version {
            out.push((
                "all_time_version",
                format!("{at}: {} != {}", e.all_time_version, a.all_time_version),
            ));
        }
        if e.snapshot.entry_id() != a.snapshot.entry_id() {
            out.push((
                "entry_id",
                format!(
                    "{at}: {} != {}",
                    e.snapshot.entry_id(),
                    a.snapshot.entry_id()
                ),
            ));
        }
        for (layer, el, al) in [
            (
                "settled",
                e.snapshot.stamp(Layer::Settled),
                a.snapshot.stamp(Layer::Settled),
            ),
            (
                "pending",
                e.snapshot.stamp(Layer::Pending),
                a.snapshot.stamp(Layer::Pending),
            ),
            (
                "encumbrance",
                e.snapshot.stamp(Layer::Encumbrance),
                a.snapshot.stamp(Layer::Encumbrance),
            ),
        ] {
            if el.entry_id != al.entry_id {
                out.push((
                    "layer_entry_id",
                    format!("{at} {layer}: {} != {}", el.entry_id, al.entry_id),
                ));
            }
        }
    }
    out
}

async fn run_case(
    seed: u64,
    pool: &sqlx::PgPool,
    exponents: &[u8],
) -> anyhow::Result<Vec<(&'static str, String)>> {
    let mut rng = StdRng::seed_from_u64(seed);
    let journal_id = JournalId::new();
    let accounts: Vec<AccountId> = (0..3).map(|_| AccountId::new()).collect();
    let base_date = NaiveDate::from_ymd_opt(2024, 1, 10).unwrap();
    let base_time = Utc.with_ymd_and_hms(2024, 6, 1, 0, 0, 0).unwrap();
    let history = random_history(
        &mut rng, journal_id, &accounts, base_date, base_time, exponents,
    );
    run_history(seed, pool, journal_id, &history).await
}

async fn run_history(
    seed: u64,
    pool: &sqlx::PgPool,
    journal_id: JournalId,
    history: &[Vec<OracleTxn>],
) -> anyhow::Result<Vec<(&'static str, String)>> {
    let repo = EffectiveBalanceRepo::new(pool);
    let mut model: HashMap<Pair, Vec<EffectiveBalanceSnapshot>> = HashMap::new();
    let mut mismatches = Vec::new();
    for (batch_no, batch) in history.iter().enumerate() {
        apply_batch_with_oracle(&mut model, journal_id, batch);
        apply_batch_with_sql(&repo, pool, journal_id, batch).await?;
        let actual = stored_rows(&repo, journal_id).await?;
        for (what, msg) in diff_rows(&last_row_per_date(&model), &actual) {
            mismatches.push((what, format!("seed {seed} batch {batch_no}: {msg}")));
        }
    }
    Ok(mismatches)
}

async fn pool() -> anyhow::Result<sqlx::PgPool> {
    let pg_con = std::env::var("PG_CON")?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect(&pg_con)
        .await?;
    sqlx::migrate!().run(&pool).await?;
    Ok(pool)
}

/// The SQL rule must reproduce the old fold in everything a reader sees:
/// amounts, versions, `all_time_version`, and the entry ids.
#[tokio::test]
async fn sql_delta_rule_matches_old_fold() -> anyhow::Result<()> {
    let pool = pool().await?;
    let mut all = Vec::new();
    for seed in 0..300 {
        all.extend(run_case(seed, &pool, &[0]).await?);
    }
    assert_no_mismatches(&all);
    Ok(())
}

/// The same with entries at exponents 0, 8 and 11 on the same pairs: the SQL
/// sums and the Rust fold must agree on value and exponent.
#[tokio::test]
async fn sql_delta_rule_matches_old_fold_mixed_precision() -> anyhow::Result<()> {
    let pool = pool().await?;
    let mut all = Vec::new();
    for seed in 0..300 {
        all.extend(run_case(seed, &pool, &[0, 8, 11]).await?);
    }
    assert_no_mismatches(&all);
    Ok(())
}

/// A backdated entry finer than every row after it raises the exponent of
/// those rows, in Postgres and in the fold.
#[tokio::test]
async fn backdated_finer_entry_rewrites_later_rows() -> anyhow::Result<()> {
    let pool = pool().await?;
    let journal_id = JournalId::new();
    let account_id = AccountId::new();
    let day = |d| NaiveDate::from_ymd_opt(2024, 1, d).unwrap();
    let time = |s| Utc.with_ymd_and_hms(2024, 6, 1, 0, 0, s).unwrap();
    let txn = |effective, created_at, units| OracleTxn {
        effective,
        created_at,
        entries: vec![(
            vec![account_id],
            EntryValues {
                id: EntryId::new(),
                version: 1,
                transaction_id: TransactionId::new(),
                journal_id,
                account_id,
                entry_type: "ENTRY".to_string(),
                sequence: 0,
                layer: Layer::Settled,
                units,
                currency: Currency::USD,
                direction: DebitOrCredit::Credit,
                description: None,
                metadata: None,
            },
        )],
    };
    let history = vec![
        vec![txn(day(10), time(1), units(5, 0))],
        vec![txn(day(12), time(2), units(7, 0))],
        vec![txn(day(5), time(3), units(1, 11))],
    ];
    let mismatches = run_history(0, &pool, journal_id, &history).await?;
    assert_no_mismatches(&mismatches);

    let repo = EffectiveBalanceRepo::new(&pool);
    let rows = stored_rows(&repo, journal_id).await?;
    assert_eq!(rows.len(), 3);
    for row in rows {
        assert_eq!(
            row.snapshot.totals().cr(Layer::Settled).number().scale(),
            11,
            "{}",
            row.effective
        );
    }
    Ok(())
}

fn assert_no_mismatches(all: &[(&'static str, String)]) {
    let mut by_kind: HashMap<&str, usize> = HashMap::new();
    for (what, _) in all {
        *by_kind.entry(*what).or_default() += 1;
    }
    assert!(
        all.is_empty(),
        "SQL rule diverges from the old fold: {by_kind:?}\nfirst few:\n{}",
        all.iter()
            .take(8)
            .map(|(w, m)| format!("[{w}] {m}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}
