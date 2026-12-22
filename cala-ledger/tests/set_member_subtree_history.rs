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
        .pool(pool)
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
