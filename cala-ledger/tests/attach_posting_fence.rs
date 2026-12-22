//! Attach-fence regression tests: membership mutations vs in-flight
//! postings.
//!
//! The posting flow SHARED-locks its distinct entry accounts *before*
//! inserting its first entry row and *before* reading the account-set
//! mappings (`Balances::lock_entry_accounts_in_op`); the membership
//! guard (`MemberHasBalanceHistory`) takes EXCLUSIVE on the member
//! being attached/removed. Together they close two races:
//!
//! - **Race A (EC members):** an attach used to slip past an in-flight
//!   *first* posting to an EC account — posters held no lock on EC
//!   accounts, so the guard's `EXISTS` ran against an empty committed
//!   state while entries sat uncommitted in the poster's transaction,
//!   and pre-join activity later folded into the parent.
//! - **Race B (synchronous parents):** an attach could commit between
//!   the poster's mappings read and its (late) lock acquisition, so the
//!   poster fanned out over stale mappings and the new parent silently
//!   missed its entries — permanent drift on a synchronous set.
//!
//! Both tests fail without the fence (the EC attach never blocks; the
//! synchronous parent's balance misses the concurrent posting).
//!
//! Membership ops hold coarse/per-member advisory locks while a
//! transaction is deliberately held open here, so each test gets its
//! own database (`helpers::init_isolated_pool`) — which the streaming
//! rollup (a global outbox consumer) needs anyway.

mod helpers;

use std::time::Duration;

use cala_ledger::{
    account::*,
    account_set::{error::*, NewAccountSet},
    primitives::BalanceRollup,
    tx_template::Params,
    *,
};
use helpers::dec;
use rand::distr::{Alphanumeric, SampleString};

/// How long a lock-blocked task must remain pending before we accept
/// that it is truly waiting (and not just slow).
const MUST_STILL_BE_PENDING: Duration = Duration::from_millis(300);

async fn init_cala(pool: sqlx::PgPool) -> anyhow::Result<(CalaLedger, job::Jobs)> {
    let mut jobs = helpers::init_jobs(pool.clone()).await?;
    let cala_config = CalaLedgerConfig::builder()
        .pool(pool)
        .exec_migrations(false)
        .build()?;
    let cala = CalaLedger::init(cala_config, &mut jobs).await?;
    Ok((cala, jobs))
}

fn new_account(name: &str, rollup: BalanceRollup) -> NewAccount {
    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    NewAccount::builder()
        .id(uuid::Uuid::now_v7())
        .name(format!("{name} {code}"))
        .code(code)
        .balance_rollup(rollup)
        .build()
}

fn new_set(journal_id: JournalId, name: &str, rollup: BalanceRollup) -> NewAccountSet {
    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    NewAccountSet::builder()
        .id(uuid::Uuid::now_v7())
        .name(format!("{name} {code}"))
        .journal_id(journal_id)
        .balance_rollup(rollup)
        .build()
}

async fn create_template(cala: &CalaLedger) -> anyhow::Result<String> {
    let tx_code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates()
        .create(helpers::simple_template_with_date_default(&tx_code))
        .await?;
    Ok(tx_code)
}

fn posting_params(
    journal_id: JournalId,
    sender: AccountId,
    recipient: AccountId,
    amount: money::SignedDecimal,
) -> Params {
    let mut params = Params::new();
    params.insert("journal_id", journal_id.to_string());
    params.insert("sender", sender);
    params.insert("recipient", recipient);
    params.insert("amount", amount);
    params
}

/// Race A, poster first: an attach of an EC account with an in-flight
/// *first* posting must block on the poster's SHARED entry-account lock
/// and, once the poster commits, see the committed entries and reject
/// with `MemberHasBalanceHistory`. Without the fence the attach sails
/// through (posters held no lock on EC accounts) and pre-join activity
/// folds into the parent.
#[tokio::test]
async fn attach_blocks_on_in_flight_first_ec_posting_then_rejects() -> anyhow::Result<()> {
    let pool = helpers::init_isolated_pool().await?;
    let (cala, _jobs) = init_cala(pool).await?;

    let journal = cala.journals().create(helpers::test_journal()).await?;
    let tx_code = create_template(&cala).await?;

    let ec_x = cala
        .accounts()
        .create(new_account("ec x", BalanceRollup::EventuallyConsistent))
        .await?;
    let ec_y = cala
        .accounts()
        .create(new_account("ec y", BalanceRollup::EventuallyConsistent))
        .await?;
    let ec_set = cala
        .account_sets()
        .create(new_set(
            journal.id(),
            "race-a set",
            BalanceRollup::EventuallyConsistent,
        ))
        .await?;

    // First-ever posting to X, transaction held open: entries inserted,
    // uncommitted; the fence's SHARED lock on X is held.
    let mut op = cala.begin_operation().await?;
    cala.post_transaction_in_op(
        &mut op,
        TransactionId::new(),
        &tx_code,
        posting_params(journal.id(), ec_x.id(), ec_y.id(), dec("5")),
    )
    .await?;

    // The attach must BLOCK: its guard takes EXCLUSIVE on X, which
    // waits on the poster's SHARED.
    let cala2 = cala.clone();
    let set_id = ec_set.id();
    let member_id = ec_x.id();
    let mut blocked =
        tokio::spawn(async move { cala2.account_sets().add_member(set_id, member_id).await });
    assert!(
        tokio::time::timeout(MUST_STILL_BE_PENDING, &mut blocked)
            .await
            .is_err(),
        "attach of an account with an in-flight first posting must block on the fence"
    );

    // Poster commits -> the guard's EXISTS now sees the committed
    // entries -> the attach is correctly rejected.
    op.commit().await?;
    match blocked.await? {
        Err(cala_ledger::errlanes::Fail::Rejected(
            AddMemberRejection::MemberHasBalanceHistory(MemberHasBalanceHistory { .. }),
        )) => {}
        Err(other) => panic!("expected MemberHasBalanceHistory, got {other:?}"),
        Ok(_) => panic!("attach must be rejected once the first posting has committed"),
    }

    Ok(())
}

/// Race A, attach first: a poster starting while an attach of one of
/// its entry accounts is open must block at the fence *before*
/// inserting entries or reading mappings, and resume post-commit as
/// post-join activity — the streaming rollup folds it into the new EC
/// parent. Without the fence the poster never blocks and its activity
/// races the attach's guard check.
#[tokio::test]
async fn poster_blocks_on_open_ec_attach_then_folds_into_new_parent() -> anyhow::Result<()> {
    let pool = helpers::init_isolated_pool().await?;
    let (cala, mut jobs) = init_cala(pool).await?;

    let journal = cala.journals().create(helpers::test_journal()).await?;
    let tx_code = create_template(&cala).await?;
    let usd = "USD".parse::<Currency>()?;

    let ec_x = cala
        .accounts()
        .create(new_account("ec x", BalanceRollup::EventuallyConsistent))
        .await?;
    let ec_y = cala
        .accounts()
        .create(new_account("ec y", BalanceRollup::EventuallyConsistent))
        .await?;
    let ec_set = cala
        .account_sets()
        .create(new_set(
            journal.id(),
            "race-a-reverse set",
            BalanceRollup::EventuallyConsistent,
        ))
        .await?;

    // Attach of X held open: the guard's EXCLUSIVE on X is held.
    let mut op = cala.begin_operation().await?;
    cala.account_sets()
        .add_member_in_op(&mut op, ec_set.id(), ec_x.id())
        .await?;

    // The poster must BLOCK at the fence prelude, before any entry
    // insert and before the mappings read.
    let cala2 = cala.clone();
    let params = posting_params(journal.id(), ec_y.id(), ec_x.id(), dec("5"));
    let code = tx_code.clone();
    let mut blocked = tokio::spawn(async move {
        cala2
            .post_transaction(TransactionId::new(), &code, params)
            .await
    });
    assert!(
        tokio::time::timeout(MUST_STILL_BE_PENDING, &mut blocked)
            .await
            .is_err(),
        "a posting to an account with an open attach must block on the fence"
    );

    // Attach commits -> the poster resumes as post-join activity.
    op.commit().await?;
    blocked.await??;

    // The rollup folds the (post-join) entries into the new parent.
    jobs.start_poll().await?;
    helpers::wait_for_settled(&cala, journal.id(), ec_set.id(), usd, dec("5")).await?;

    Ok(())
}

/// Race B (synchronous parents, pre-existing): a poster that starts
/// while an attach to a *synchronous* set is open must block *before*
/// its mappings read, so on resume it fans inline into the new parent.
/// Without the fence the poster reads mappings first and only blocks at
/// its late balance-lock acquisition — resuming with stale mappings and
/// permanently dropping the new parent's share (this final assertion
/// fails without the fence).
#[tokio::test]
async fn poster_blocks_on_open_synchronous_attach_then_fans_into_new_parent() -> anyhow::Result<()>
{
    let pool = helpers::init_isolated_pool().await?;
    let (cala, _jobs) = init_cala(pool).await?;

    let journal = cala.journals().create(helpers::test_journal()).await?;
    let tx_code = create_template(&cala).await?;
    let usd = "USD".parse::<Currency>()?;

    let sync_x = cala
        .accounts()
        .create(new_account("sync x", BalanceRollup::Synchronous))
        .await?;
    let sync_y = cala
        .accounts()
        .create(new_account("sync y", BalanceRollup::Synchronous))
        .await?;
    let sync_set = cala
        .account_sets()
        .create(new_set(
            journal.id(),
            "race-b set",
            BalanceRollup::Synchronous,
        ))
        .await?;

    // Attach of X to the synchronous set held open.
    let mut op = cala.begin_operation().await?;
    cala.account_sets()
        .add_member_in_op(&mut op, sync_set.id(), sync_x.id())
        .await?;

    // The poster must block at the fence prelude — before the mappings
    // read, not merely before its balance writes.
    let cala2 = cala.clone();
    let params = posting_params(journal.id(), sync_y.id(), sync_x.id(), dec("5"));
    let code = tx_code.clone();
    let mut blocked = tokio::spawn(async move {
        cala2
            .post_transaction(TransactionId::new(), &code, params)
            .await
    });
    assert!(
        tokio::time::timeout(MUST_STILL_BE_PENDING, &mut blocked)
            .await
            .is_err(),
        "a posting to an account with an open attach must block on the fence"
    );

    op.commit().await?;
    blocked.await??;

    // Synchronous sets are maintained inline by the poster: the resumed
    // posting must have fanned into the newly-attached parent.
    let parent_balance = cala
        .balances()
        .find(journal.id(), sync_set.id(), usd)
        .await?;
    assert_eq!(
        parent_balance.balances().settled().number(),
        dec("5"),
        "the synchronous parent must include the concurrent posting's entries"
    );

    Ok(())
}

// ---------------------------------------------------------------------------
// Set-to-set membership changes vs postings under the member set.
//
// No poster ever locks a set id, so the class-1 fence above cannot cover a
// set member. Instead a structure change takes ACCESS EXCLUSIVE on
// `cala_account_set_graph_epoch`, which every posting reads (ACCESS SHARE,
// held to commit) in the statement that reads its memberships. A posting
// that has read waits the structure change out; one that has not yet read
// waits at that read and resumes with a fresh snapshot that includes the
// new edge.
// ---------------------------------------------------------------------------

struct SetFixture {
    cala: CalaLedger,
    _jobs: job::Jobs,
    pool: sqlx::PgPool,
    journal_id: JournalId,
    tx_code: String,
    sender: AccountId,
}

impl SetFixture {
    async fn init() -> anyhow::Result<Self> {
        let pool = helpers::init_isolated_pool().await?;
        let (cala, jobs) = init_cala(pool.clone()).await?;
        let journal = cala.journals().create(helpers::test_journal()).await?;
        let tx_code = create_template(&cala).await?;
        let sender = cala
            .accounts()
            .create(new_account("sender", BalanceRollup::Synchronous))
            .await?
            .id();
        Ok(Self {
            cala,
            _jobs: jobs,
            pool,
            journal_id: journal.id(),
            tx_code,
            sender,
        })
    }

    async fn sync_set(&self, name: &str) -> anyhow::Result<cala_ledger::account_set::AccountSet> {
        Ok(self
            .cala
            .account_sets()
            .create(new_set(self.journal_id, name, BalanceRollup::Synchronous))
            .await?)
    }

    async fn sync_leaf_in(&self, set_id: AccountSetId) -> anyhow::Result<AccountId> {
        let leaf = self
            .cala
            .accounts()
            .create(new_account("leaf", BalanceRollup::Synchronous))
            .await?;
        self.cala
            .account_sets()
            .add_member(set_id, leaf.id())
            .await?;
        Ok(leaf.id())
    }

    fn params_to(&self, recipient: AccountId) -> Params {
        posting_params(self.journal_id, self.sender, recipient, dec("5"))
    }

    fn spawn_post_to(&self, recipient: AccountId) -> tokio::task::JoinHandle<anyhow::Result<()>> {
        let cala = self.cala.clone();
        let code = self.tx_code.clone();
        let params = self.params_to(recipient);
        tokio::spawn(async move {
            cala.post_transaction(TransactionId::new(), &code, params)
                .await?;
            Ok(())
        })
    }

    async fn settled(
        &self,
        id: impl Into<AccountId> + std::fmt::Debug,
    ) -> anyhow::Result<Option<money::SignedDecimal>> {
        let usd = "USD".parse::<Currency>()?;
        match self.cala.balances().find(self.journal_id, id, usd).await {
            Ok(balance) => Ok(Some(balance.balances().settled().number())),
            Err(cala_ledger::errlanes::Fail::Rejected(_)) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

async fn assert_pending<T>(task: &mut tokio::task::JoinHandle<T>, what: &str) {
    assert!(
        tokio::time::timeout(MUST_STILL_BE_PENDING, task)
            .await
            .is_err(),
        "{what}"
    );
}

/// A posting to an existing leaf of C while `add_member_in_op(P, C)` is
/// open waits for the attach, then fans into P as well as C.
#[tokio::test]
async fn poster_blocks_on_open_set_attach_then_fans_into_new_parent() -> anyhow::Result<()> {
    let f = SetFixture::init().await?;
    let child = f.sync_set("child").await?;
    let parent = f.sync_set("parent").await?;
    let leaf = f.sync_leaf_in(child.id()).await?;

    let mut op = f.cala.begin_operation().await?;
    f.cala
        .account_sets()
        .add_member_in_op(&mut op, parent.id(), child.id())
        .await?;

    let mut poster = f.spawn_post_to(leaf);
    assert_pending(&mut poster, "a posting under an attaching set must wait").await;

    op.commit().await?;
    poster.await??;

    assert_eq!(f.settled(child.id()).await?, Some(dec("5")));
    assert_eq!(f.settled(parent.id()).await?, Some(dec("5")));
    Ok(())
}

/// A leaf created inside C with `initial_account_set` while the attach of
/// C is open, then posted to: the posting waits and fans into P.
#[tokio::test]
async fn new_leaf_posting_blocks_on_open_set_attach_then_fans_into_new_parent() -> anyhow::Result<()>
{
    let f = SetFixture::init().await?;
    let child = f.sync_set("child").await?;
    let parent = f.sync_set("parent").await?;

    let mut op = f.cala.begin_operation().await?;
    f.cala
        .account_sets()
        .add_member_in_op(&mut op, parent.id(), child.id())
        .await?;

    let cala = f.cala.clone();
    let code = f.tx_code.clone();
    let (journal_id, sender, child_id) = (f.journal_id, f.sender, child.id());
    let mut work = tokio::spawn(async move {
        let code_suffix = Alphanumeric.sample_string(&mut rand::rng(), 32);
        let leaf = cala
            .accounts()
            .create(
                NewAccount::builder()
                    .id(uuid::Uuid::now_v7())
                    .name(format!("new leaf {code_suffix}"))
                    .code(code_suffix)
                    .initial_account_set(child_id)
                    .build(),
            )
            .await?;
        cala.post_transaction(
            TransactionId::new(),
            &code,
            posting_params(journal_id, sender, leaf.id(), dec("5")),
        )
        .await?;
        anyhow::Ok(())
    });
    assert_pending(&mut work, "a posting under an attaching set must wait").await;

    op.commit().await?;
    work.await??;

    assert_eq!(f.settled(child.id()).await?, Some(dec("5")));
    assert_eq!(f.settled(parent.id()).await?, Some(dec("5")));
    Ok(())
}

/// A posting to a leaf of C is open when `add_member(P, C)` starts: the
/// attach waits for it, then sees its entries and is rejected.
#[tokio::test]
async fn set_attach_blocks_on_open_posting_then_rejects() -> anyhow::Result<()> {
    let f = SetFixture::init().await?;
    let child = f.sync_set("child").await?;
    let parent = f.sync_set("parent").await?;
    let leaf = f.sync_leaf_in(child.id()).await?;

    let mut op = f.cala.begin_operation().await?;
    f.cala
        .post_transaction_in_op(&mut op, TransactionId::new(), &f.tx_code, f.params_to(leaf))
        .await?;

    let cala = f.cala.clone();
    let (parent_id, child_id) = (parent.id(), child.id());
    let mut attach =
        tokio::spawn(async move { cala.account_sets().add_member(parent_id, child_id).await });
    assert_pending(&mut attach, "a set attach must wait for an open posting").await;

    op.commit().await?;
    match attach.await? {
        Err(cala_ledger::errlanes::Fail::Rejected(
            AddMemberRejection::MemberHasBalanceHistory(MemberHasBalanceHistory { .. }),
        )) => {}
        Err(other) => panic!("expected MemberHasBalanceHistory, got {other:?}"),
        Ok(_) => panic!("attach must be rejected once the posting has committed"),
    }
    assert_eq!(f.settled(parent.id()).await?, None);
    Ok(())
}

/// A posting to a leaf of C while `remove_member_in_op(P, C)` is open
/// waits for the removal, then writes C and not P.
#[tokio::test]
async fn poster_blocks_on_open_set_removal_then_skips_old_parent() -> anyhow::Result<()> {
    let f = SetFixture::init().await?;
    let child = f.sync_set("child").await?;
    let parent = f.sync_set("parent").await?;
    let leaf = f.sync_leaf_in(child.id()).await?;
    f.cala
        .account_sets()
        .add_member(parent.id(), child.id())
        .await?;

    let mut op = f.cala.begin_operation().await?;
    f.cala
        .account_sets()
        .remove_member_in_op(&mut op, parent.id(), child.id())
        .await?;

    let mut poster = f.spawn_post_to(leaf);
    assert_pending(&mut poster, "a posting under a detaching set must wait").await;

    op.commit().await?;
    poster.await??;

    assert_eq!(f.settled(child.id()).await?, Some(dec("5")));
    assert_eq!(f.settled(parent.id()).await?, None);
    Ok(())
}

/// The batch path: a posting under C while `add_member_sets_in_op` with
/// `(P, C)` is open waits, then fans into P.
#[tokio::test]
async fn poster_blocks_on_open_batch_set_attach_then_fans_into_new_parent() -> anyhow::Result<()> {
    let f = SetFixture::init().await?;
    let child = f.sync_set("child").await?;
    let parent = f.sync_set("parent").await?;
    let leaf = f.sync_leaf_in(child.id()).await?;

    let mut op = f.cala.begin_operation().await?;
    f.cala
        .account_sets()
        .add_member_sets_in_op(&mut op, &[(parent.id(), child.id())])
        .await?;

    let mut poster = f.spawn_post_to(leaf);
    assert_pending(&mut poster, "a posting under an attaching set must wait").await;

    op.commit().await?;
    poster.await??;

    assert_eq!(f.settled(child.id()).await?, Some(dec("5")));
    assert_eq!(f.settled(parent.id()).await?, Some(dec("5")));
    Ok(())
}

/// A structure change that cannot get the fence within the lock timeout
/// fails in the `Transient` lane instead of stalling postings behind it;
/// a posting queued behind it then completes, and a retry succeeds once
/// the open posting commits.
#[tokio::test]
async fn set_attach_times_out_as_transient_behind_open_posting() -> anyhow::Result<()> {
    let f = SetFixture::init().await?;
    let child = f.sync_set("child").await?;
    let parent = f.sync_set("parent").await?;
    let unrelated_a = f
        .cala
        .accounts()
        .create(new_account("unrelated a", BalanceRollup::Synchronous))
        .await?
        .id();
    let unrelated_b = f
        .cala
        .accounts()
        .create(new_account("unrelated b", BalanceRollup::Synchronous))
        .await?
        .id();
    let other_sender = f
        .cala
        .accounts()
        .create(new_account("other sender", BalanceRollup::Synchronous))
        .await?
        .id();
    // A posting outside the hierarchy, held open past the lock timeout.
    let mut op = f.cala.begin_operation().await?;
    f.cala
        .post_transaction_in_op(
            &mut op,
            TransactionId::new(),
            &f.tx_code,
            f.params_to(unrelated_a),
        )
        .await?;

    let cala = f.cala.clone();
    let (parent_id, child_id) = (parent.id(), child.id());
    let mut attach =
        tokio::spawn(async move { cala.account_sets().add_member(parent_id, child_id).await });
    assert_pending(&mut attach, "the attach must wait for the open posting").await;

    // Queued behind the waiting attach. Its accounts share nothing with
    // the open posting, so the fence is the only thing it can wait on.
    let cala = f.cala.clone();
    let code = f.tx_code.clone();
    let params = posting_params(f.journal_id, other_sender, unrelated_b, dec("5"));
    let mut queued = tokio::spawn(async move {
        cala.post_transaction(TransactionId::new(), &code, params)
            .await
    });
    assert_pending(&mut queued, "a posting queues behind the waiting attach").await;

    match attach.await? {
        Err(cala_ledger::errlanes::Fail::Transient(transient)) => {
            assert_eq!(
                transient.kind,
                cala_ledger::errlanes::TransientKind::Congestion
            );
        }
        Err(other) => panic!("expected a Transient lock timeout, got {other:?}"),
        Ok(_) => panic!("the attach must not get the fence while a posting is open"),
    }
    // The queued posting completes while the first is still open.
    tokio::time::timeout(Duration::from_secs(5), &mut queued).await???;

    op.commit().await?;
    f.cala
        .account_sets()
        .add_member(parent.id(), child.id())
        .await?;
    Ok(())
}

/// The fence is implicit on the posting side: it exists only because the
/// posting reads the epoch table inside its transaction. Pin that, and the
/// structure side's table lock, in `pg_locks`.
#[tokio::test]
async fn posting_and_structure_change_hold_the_epoch_table_locks() -> anyhow::Result<()> {
    use cala_ledger::es_entity::AtomicOperation;

    async fn epoch_table_lock_modes(pool: &sqlx::PgPool, pid: i32) -> anyhow::Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            r#"
            SELECT mode FROM pg_locks
            WHERE locktype = 'relation'
              AND relation = 'cala_account_set_graph_epoch'::regclass
              AND pid = $1
              AND granted
            "#,
        )
        .bind(pid)
        .fetch_all(pool)
        .await?)
    }

    let f = SetFixture::init().await?;
    let child = f.sync_set("child").await?;
    let parent = f.sync_set("parent").await?;
    let leaf = f
        .cala
        .accounts()
        .create(new_account("leaf", BalanceRollup::Synchronous))
        .await?
        .id();

    let mut op = f.cala.begin_operation().await?;
    f.cala
        .post_transaction_in_op(&mut op, TransactionId::new(), &f.tx_code, f.params_to(leaf))
        .await?;
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(op.as_executor())
        .await?;
    let modes = epoch_table_lock_modes(&f.pool, pid).await?;
    assert!(
        modes.iter().any(|m| m == "AccessShareLock"),
        "a posting must hold ACCESS SHARE on the epoch table until commit, got {modes:?}"
    );
    op.commit().await?;

    let mut op = f.cala.begin_operation().await?;
    f.cala
        .account_sets()
        .add_member_in_op(&mut op, parent.id(), child.id())
        .await?;
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(op.as_executor())
        .await?;
    let modes = epoch_table_lock_modes(&f.pool, pid).await?;
    assert!(
        modes.iter().any(|m| m == "AccessExclusiveLock"),
        "a structure change must hold ACCESS EXCLUSIVE on the epoch table, got {modes:?}"
    );
    op.commit().await?;
    Ok(())
}
