//! The no-history rule for **set** members covers the member set's whole
//! subtree.
//!
//! A set never carries entries itself, and an eventually-consistent set
//! only gets balance history once the streaming rollup has run. So a set
//! whose leaves have already posted can look empty when only its own id is
//! checked. Attaching it to (or detaching it from) a parent at that point
//! would leave the parent permanently out of step with its members: cala
//! never backfills or unfolds.
//!
//! Every test runs with the rollup job *not* started, so the member set has
//! entries under it but no balance history of its own. Each one gets its own
//! database (`helpers::init_isolated_pool`) so that no other test's rollup
//! can run in between.

mod helpers;

use cala_ledger::{
    account::*,
    account_set::{error::*, AccountSet, NewAccountSet},
    errlanes::Fail,
    primitives::BalanceRollup,
    tx_template::Params,
    *,
};
use helpers::dec;
use rand::distr::{Alphanumeric, SampleString};

struct Ledger {
    pool: sqlx::PgPool,
    cala: CalaLedger,
    _jobs: job::Jobs,
    journal_id: JournalId,
    tx_code: String,
    sender: AccountId,
}

async fn init() -> anyhow::Result<Ledger> {
    let pool = helpers::init_isolated_pool().await?;
    let mut jobs = helpers::init_jobs(pool.clone()).await?;
    let cala_config = CalaLedgerConfig::builder()
        .pool(pool.clone())
        .exec_migrations(false)
        .build()?;
    let cala = CalaLedger::init(cala_config, &mut jobs).await?;
    let journal = cala.journals().create(helpers::test_journal()).await?;
    let tx_code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates()
        .create(helpers::simple_template_with_date_default(&tx_code))
        .await?;
    let sender = account(&cala, BalanceRollup::Synchronous).await?;
    Ok(Ledger {
        pool,
        cala,
        _jobs: jobs,
        journal_id: journal.id(),
        tx_code,
        sender,
    })
}

async fn account(cala: &CalaLedger, rollup: BalanceRollup) -> anyhow::Result<AccountId> {
    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    let account = cala
        .accounts()
        .create(
            NewAccount::builder()
                .id(uuid::Uuid::now_v7())
                .name(format!("account {code}"))
                .code(code)
                .balance_rollup(rollup)
                .build(),
        )
        .await?;
    Ok(account.id())
}

impl Ledger {
    async fn set(&self, rollup: BalanceRollup) -> anyhow::Result<AccountSet> {
        let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
        Ok(self
            .cala
            .account_sets()
            .create(
                NewAccountSet::builder()
                    .id(uuid::Uuid::now_v7())
                    .name(format!("set {code}"))
                    .journal_id(self.journal_id)
                    .balance_rollup(rollup)
                    .build(),
            )
            .await?)
    }

    /// An eventually-consistent set with one leaf that has posted.
    async fn ec_set_with_posted_leaf(&self) -> anyhow::Result<AccountSet> {
        let set = self.set(BalanceRollup::EventuallyConsistent).await?;
        let leaf = account(&self.cala, BalanceRollup::Synchronous).await?;
        self.cala.account_sets().add_member(set.id(), leaf).await?;
        self.post_to(leaf).await?;
        Ok(set)
    }

    async fn post_to(&self, recipient: AccountId) -> anyhow::Result<()> {
        let mut params = Params::new();
        params.insert("journal_id", self.journal_id.to_string());
        params.insert("sender", self.sender);
        params.insert("recipient", recipient);
        params.insert("amount", dec("100"));
        self.cala
            .post_transaction(TransactionId::new(), &self.tx_code, params)
            .await?;
        Ok(())
    }
}

fn assert_add_rejected(
    result: Result<AccountSet, Fail<AddMemberRejection, errlanes::lanes!(Transient, Fatal)>>,
    member: &AccountSet,
) {
    match result {
        Err(Fail::Rejected(AddMemberRejection::MemberHasBalanceHistory(
            MemberHasBalanceHistory { member_id, .. },
        ))) => assert_eq!(member_id, AccountId::from(member.id())),
        Err(other) => panic!("expected MemberHasBalanceHistory, got {other:?}"),
        Ok(_) => panic!("a set whose leaves have posted must not be attached"),
    }
}

fn assert_set_add_rejected(
    result: Result<(), Fail<AddSetMembersRejection, errlanes::lanes!(Transient, Fatal)>>,
    member: &AccountSet,
) {
    match result {
        Err(Fail::Rejected(AddSetMembersRejection::MemberHasBalanceHistory(
            MemberHasBalanceHistory { member_id, .. },
        ))) => assert_eq!(member_id, AccountId::from(member.id())),
        Err(other) => panic!("expected MemberHasBalanceHistory, got {other:?}"),
        Ok(()) => panic!("a set whose leaves have posted must not be attached"),
    }
}

#[tokio::test]
async fn add_member_rejects_set_with_unrolled_leaf_entries() -> anyhow::Result<()> {
    let ledger = init().await?;
    let child = ledger.ec_set_with_posted_leaf().await?;
    let parent = ledger.set(BalanceRollup::Synchronous).await?;

    let result = ledger
        .cala
        .account_sets()
        .add_member(parent.id(), child.id())
        .await;
    assert_add_rejected(result, &child);
    Ok(())
}

#[tokio::test]
async fn remove_member_rejects_set_with_unrolled_leaf_entries() -> anyhow::Result<()> {
    let ledger = init().await?;
    let child = ledger.set(BalanceRollup::EventuallyConsistent).await?;
    let parent = ledger.set(BalanceRollup::Synchronous).await?;
    let leaf = account(&ledger.cala, BalanceRollup::Synchronous).await?;
    ledger
        .cala
        .account_sets()
        .add_member(child.id(), leaf)
        .await?;
    ledger
        .cala
        .account_sets()
        .add_member(parent.id(), child.id())
        .await?;
    ledger.post_to(leaf).await?;

    match ledger
        .cala
        .account_sets()
        .remove_member(parent.id(), child.id())
        .await
    {
        Err(Fail::Rejected(RemoveMemberRejection::MemberHasBalanceHistory(
            MemberHasBalanceHistory { member_id, .. },
        ))) => assert_eq!(member_id, AccountId::from(child.id())),
        Err(other) => panic!("expected MemberHasBalanceHistory, got {other:?}"),
        Ok(_) => panic!("a set whose leaves have posted must not be detached"),
    }
    Ok(())
}

#[tokio::test]
async fn add_member_sets_rejects_set_with_unrolled_leaf_entries() -> anyhow::Result<()> {
    let ledger = init().await?;
    let child = ledger.ec_set_with_posted_leaf().await?;
    let parent = ledger.set(BalanceRollup::Synchronous).await?;

    let result = ledger
        .cala
        .account_sets()
        .add_member_sets(&[(parent.id(), child.id())])
        .await;
    assert_set_add_rejected(result, &child);
    Ok(())
}

#[tokio::test]
async fn ensure_member_sets_rejects_set_with_unrolled_leaf_entries() -> anyhow::Result<()> {
    let ledger = init().await?;
    let child = ledger.ec_set_with_posted_leaf().await?;
    let parent = ledger.set(BalanceRollup::Synchronous).await?;

    let mut op = ledger.cala.begin_operation().await?;
    let result = ledger
        .cala
        .account_sets()
        .ensure_member_sets_in_op(&mut op, &[(parent.id(), child.id())])
        .await
        .map(|_| ());
    assert_set_add_rejected(result, &child);
    Ok(())
}

#[tokio::test]
async fn add_member_rejects_set_with_entries_two_levels_down() -> anyhow::Result<()> {
    let ledger = init().await?;
    let child = ledger.set(BalanceRollup::EventuallyConsistent).await?;
    let grandchild = ledger.set(BalanceRollup::EventuallyConsistent).await?;
    let parent = ledger.set(BalanceRollup::Synchronous).await?;
    // Build the hierarchy before the leaf posts: attaching a set whose
    // leaves have posted is exactly what is rejected.
    ledger
        .cala
        .account_sets()
        .add_member(child.id(), grandchild.id())
        .await?;
    let leaf = account(&ledger.cala, BalanceRollup::Synchronous).await?;
    ledger
        .cala
        .account_sets()
        .add_member(grandchild.id(), leaf)
        .await?;
    ledger.post_to(leaf).await?;

    let result = ledger
        .cala
        .account_sets()
        .add_member(parent.id(), child.id())
        .await;
    assert_add_rejected(result, &child);
    Ok(())
}

#[tokio::test]
async fn set_without_leaf_entries_attaches_and_detaches() -> anyhow::Result<()> {
    let ledger = init().await?;
    let child = ledger.set(BalanceRollup::EventuallyConsistent).await?;
    let grandchild = ledger.set(BalanceRollup::Synchronous).await?;
    let parent = ledger.set(BalanceRollup::Synchronous).await?;
    let leaf = account(&ledger.cala, BalanceRollup::Synchronous).await?;
    ledger
        .cala
        .account_sets()
        .add_member(child.id(), grandchild.id())
        .await?;
    ledger
        .cala
        .account_sets()
        .add_member(grandchild.id(), leaf)
        .await?;
    // An entry in another journal does not count against this one.
    let other_journal = ledger
        .cala
        .journals()
        .create(helpers::test_journal())
        .await?;
    let mut params = Params::new();
    params.insert("journal_id", other_journal.id().to_string());
    params.insert("sender", ledger.sender);
    params.insert("recipient", leaf);
    params.insert("amount", dec("100"));
    ledger
        .cala
        .post_transaction(TransactionId::new(), &ledger.tx_code, params)
        .await?;

    ledger
        .cala
        .account_sets()
        .add_member(parent.id(), child.id())
        .await?;
    ledger
        .cala
        .account_sets()
        .remove_member(parent.id(), child.id())
        .await?;
    Ok(())
}

/// Attaching a batch of fresh empty sets (the product-creation shape) must
/// probe `cala_account_set_member_accounts` and `cala_entries` via their
/// indexes rather than sequentially scanning either table.
///
/// Regression guard for the planner flip where a flat
/// `EXISTS (cala_account_set_member_accounts JOIN cala_entries)` caused
/// Postgres to pick `Seq Scan on cala_entries` as the outer loop for every
/// empty set in the batch, and where a plain nested `EXISTS` pulled up into
/// a `Hash Semi Join` seq-scanning `cala_account_set_member_accounts`.
#[tokio::test]
async fn add_member_sets_batch_does_not_seq_scan_entries_or_members() -> anyhow::Result<()> {
    let ledger = init().await?;

    // Seed enough populated sets, member accounts, and entries so Postgres
    // plans with realistic non-trivial table sizes after ANALYZE:
    // 200 sets x 40 accounts = 8,000 member-account rows (0.5% selectivity
    // per set), and 25,000 entries across 250 active accounts (100 entries
    // per account, ~300 heap pages).
    sqlx::query(
        r#"
        WITH sets AS (
            SELECT gen_random_uuid() AS id, g AS n
            FROM generate_series(1, 200) AS g
        ),
        ins_set_accounts AS (
            INSERT INTO cala_accounts (
                id, code, name, normal_balance_type, eventually_consistent,
                is_account_set, velocity_context_values, status, created_at
            )
            SELECT id, 'seed-set-' || n, 'Seed Set ' || n, 'credit', FALSE,
                   TRUE, '{}'::jsonb, 'active', NOW()
            FROM sets
        ),
        ins_sets AS (
            INSERT INTO cala_account_sets (id, journal_id, name)
            SELECT id, $1, 'Seed Set ' || n
            FROM sets
        ),
        leaves AS (
            SELECT gen_random_uuid() AS id, g AS n
            FROM generate_series(1, 8000) AS g
        ),
        ins_leaves AS (
            INSERT INTO cala_accounts (
                id, code, name, normal_balance_type, eventually_consistent,
                is_account_set, velocity_context_values, status, created_at
            )
            SELECT id, 'seed-leaf-' || n, 'Seed Leaf ' || n, 'credit', FALSE,
                   FALSE, '{}'::jsonb, 'active', NOW()
            FROM leaves
        ),
        ins_members AS (
            INSERT INTO cala_account_set_member_accounts (account_set_id, member_account_id)
            SELECT s.id, l.id
            FROM leaves l
            JOIN sets s ON s.n = ((l.n - 1) % 200) + 1
        )
        INSERT INTO cala_entries (id, journal_id, account_id, transaction_id)
        SELECT gen_random_uuid(), $1, l.id, gen_random_uuid()
        FROM leaves l
        CROSS JOIN generate_series(1, 100) AS e
        WHERE l.n <= 250
        "#,
    )
    .bind(ledger.journal_id)
    .execute(&ledger.pool)
    .await?;

    sqlx::query(
        "ANALYZE cala_account_set_member_account_sets, cala_account_set_member_accounts, cala_entries",
    )
    .execute(&ledger.pool)
    .await?;

    let parent = ledger.set(BalanceRollup::Synchronous).await?;
    let mut edges = Vec::with_capacity(33);
    for _ in 0..33 {
        let child = ledger.set(BalanceRollup::EventuallyConsistent).await?;
        edges.push((parent.id(), child.id()));
    }

    let seq_scans = |pool: sqlx::PgPool| async move {
        let mut conn = pool.acquire().await?;
        sqlx::query("SELECT pg_stat_clear_snapshot()")
            .execute(&mut *conn)
            .await?;
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT relname::text, COALESCE(seq_scan, 0) \
             FROM pg_stat_user_tables \
             WHERE relname IN ('cala_entries', 'cala_account_set_member_accounts')",
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok::<_, sqlx::Error>(
            rows.into_iter()
                .collect::<std::collections::HashMap<_, _>>(),
        )
    };

    // Ensure stats from seeding are flushed before taking the baseline.
    let mut flush_conns = Vec::new();
    for _ in 0..ledger.pool.size() {
        let mut conn = ledger.pool.acquire().await?;
        sqlx::query("SELECT pg_stat_force_next_flush()")
            .execute(&mut *conn)
            .await?;
        flush_conns.push(conn);
    }
    drop(flush_conns);
    let before = seq_scans(ledger.pool.clone()).await?;

    ledger.cala.account_sets().add_member_sets(&edges).await?;

    // Force every pooled session's stats to flush, then read the delta.
    let mut conns = Vec::new();
    for _ in 0..ledger.pool.size() {
        let mut conn = ledger.pool.acquire().await?;
        sqlx::query("SELECT pg_stat_force_next_flush()")
            .execute(&mut *conn)
            .await?;
        conns.push(conn);
    }
    drop(conns);
    let after = seq_scans(ledger.pool.clone()).await?;

    let entries_seq_delta = after["cala_entries"] - before["cala_entries"];
    let members_seq_delta =
        after["cala_account_set_member_accounts"] - before["cala_account_set_member_accounts"];
    assert_eq!(
        entries_seq_delta, 0,
        "add_member_sets must not seq-scan cala_entries (observed {entries_seq_delta})"
    );
    assert_eq!(
        members_seq_delta, 0,
        "add_member_sets must not seq-scan cala_account_set_member_accounts (observed {members_seq_delta})"
    );
    Ok(())
}
