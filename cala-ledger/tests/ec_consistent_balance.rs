//! End-to-end tests for consistent balance reads over eventually-consistent
//! (EC) plain accounts and account sets (`Balances::find_consistent*` and
//! `Balances::find_all_consistent*`).
//!
//! Because `cala.ec_balance_rollup` is a global outbox consumer, every test
//! uses an isolated database (`helpers::init_isolated_pool`).

mod helpers;

use rand::distr::{Alphanumeric, SampleString};

use cala_ledger::{
    account::{Account, NewAccount},
    account_set::{AccountSet, AccountSetId, NewAccountSet},
    balance::error::BalanceNotFound,
    job::Jobs,
    money::SignedDecimal,
    primitives::{BalanceRollup, DebitOrCredit, Layer},
    tx_template::{
        NewParamDefinition, NewTxTemplate, NewTxTemplateEntry, NewTxTemplateTransaction,
        ParamDataType, Params,
    },
    AccountId, CalaLedger, CalaLedgerConfig, Currency, JournalId, TransactionId,
};

struct Fixture {
    cala: CalaLedger,
    pool: sqlx::PgPool,
    journal_id: JournalId,
    sender: Account,
    tx_code: String,
    layered_tx_code: String,
}

fn layered_template(code: &str) -> NewTxTemplate {
    let params = vec![
        NewParamDefinition::builder()
            .name("journal_id")
            .r#type(ParamDataType::Uuid)
            .build()
            .unwrap(),
        NewParamDefinition::builder()
            .name("sender")
            .r#type(ParamDataType::Uuid)
            .build()
            .unwrap(),
        NewParamDefinition::builder()
            .name("recipient")
            .r#type(ParamDataType::Uuid)
            .build()
            .unwrap(),
        NewParamDefinition::builder()
            .name("amount")
            .r#type(ParamDataType::Decimal)
            .build()
            .unwrap(),
        NewParamDefinition::builder()
            .name("layer")
            .r#type(ParamDataType::String)
            .build()
            .unwrap(),
    ];
    let entries = vec![
        NewTxTemplateEntry::builder()
            .entry_type("'LAYERED_DR'")
            .account_id("params.sender")
            .layer("params.layer")
            .direction("DEBIT")
            .units("params.amount")
            .currency("'USD'")
            .build()
            .unwrap(),
        NewTxTemplateEntry::builder()
            .entry_type("'LAYERED_CR'")
            .account_id("params.recipient")
            .layer("params.layer")
            .direction("CREDIT")
            .units("params.amount")
            .currency("'USD'")
            .build()
            .unwrap(),
    ];
    NewTxTemplate::builder()
        .id(uuid::Uuid::now_v7())
        .code(code)
        .params(params)
        .transaction(
            NewTxTemplateTransaction::builder()
                .effective("date()")
                .journal_id("params.journal_id")
                .build()
                .unwrap(),
        )
        .entries(entries)
        .build()
}

async fn setup() -> anyhow::Result<(Fixture, Jobs)> {
    let pool = helpers::init_isolated_pool().await?;
    let mut jobs = helpers::init_jobs(pool.clone()).await?;
    let cala_config = CalaLedgerConfig::builder()
        .pool(pool.clone())
        .exec_migrations(false)
        .build()?;
    let cala = CalaLedger::init(cala_config, &mut jobs).await?;

    let journal = cala.journals().create(helpers::test_journal()).await?;
    let sender_code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    let sender = cala
        .accounts()
        .create(
            NewAccount::builder()
                .id(uuid::Uuid::now_v7())
                .name(format!("consistent sender {sender_code}"))
                .code(sender_code)
                .build(),
        )
        .await?;

    let tx_code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates()
        .create(helpers::simple_template_with_date_default(&tx_code))
        .await?;

    let layered_tx_code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates()
        .create(layered_template(&layered_tx_code))
        .await?;

    Ok((
        Fixture {
            cala,
            pool,
            journal_id: journal.id(),
            sender,
            tx_code,
            layered_tx_code,
        },
        jobs,
    ))
}

async fn create_account(
    cala: &CalaLedger,
    name: &str,
    rollup: BalanceRollup,
    normal: DebitOrCredit,
) -> anyhow::Result<Account> {
    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    Ok(cala
        .accounts()
        .create(
            NewAccount::builder()
                .id(uuid::Uuid::now_v7())
                .name(format!("{name} {code}"))
                .code(code)
                .balance_rollup(rollup)
                .normal_balance_type(normal)
                .build(),
        )
        .await?)
}

async fn create_set(
    cala: &CalaLedger,
    journal_id: JournalId,
    name: &str,
    rollup: BalanceRollup,
) -> anyhow::Result<AccountSet> {
    Ok(cala
        .account_sets()
        .create(
            NewAccountSet::builder()
                .id(AccountSetId::new())
                .name(name)
                .journal_id(journal_id)
                .balance_rollup(rollup)
                .build(),
        )
        .await?)
}

async fn post_settled(
    fixture: &Fixture,
    sender: AccountId,
    recipient: AccountId,
    amount: SignedDecimal,
) -> anyhow::Result<()> {
    let mut params = Params::new();
    params.insert("journal_id", fixture.journal_id.to_string());
    params.insert("sender", sender);
    params.insert("recipient", recipient);
    params.insert("amount", amount);
    fixture
        .cala
        .post_transaction(TransactionId::new(), &fixture.tx_code, params)
        .await?;
    Ok(())
}

async fn post_layer(
    fixture: &Fixture,
    sender: AccountId,
    recipient: AccountId,
    amount: SignedDecimal,
    layer: &str,
) -> anyhow::Result<()> {
    let mut params = Params::new();
    params.insert("journal_id", fixture.journal_id.to_string());
    params.insert("sender", sender);
    params.insert("recipient", recipient);
    params.insert("amount", amount);
    params.insert("layer", layer.to_string());
    fixture
        .cala
        .post_transaction(TransactionId::new(), &fixture.layered_tx_code, params)
        .await?;
    Ok(())
}

async fn pending_count(pool: &sqlx::PgPool) -> anyhow::Result<i64> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cala_ec_pending_entries")
        .fetch_one(pool)
        .await?;
    Ok(count)
}

#[tokio::test]
async fn ec_leaf_consistent_before_during_and_after_rollup() -> anyhow::Result<()> {
    let usd: Currency = "USD".parse()?;
    let (fixture, mut jobs) = setup().await?;

    let ec_control = create_account(
        &fixture.cala,
        "ec control",
        BalanceRollup::EventuallyConsistent,
        DebitOrCredit::Debit,
    )
    .await?;

    let missing = fixture
        .cala
        .balances()
        .find_consistent(fixture.journal_id, ec_control.id(), usd)
        .await;
    assert!(matches!(
        missing,
        Err(cala_ledger::errlanes::Fail::Rejected(BalanceNotFound(..)))
    ));

    // Post initial funding (+1000 settled) and a pending reservation (-250 pending)
    // while the rollup job has not started yet.
    post_layer(
        &fixture,
        ec_control.id(),
        fixture.sender.id(),
        helpers::dec("1000"),
        "SETTLED",
    )
    .await?;
    post_layer(
        &fixture,
        fixture.sender.id(),
        ec_control.id(),
        helpers::dec("250"),
        "PENDING",
    )
    .await?;

    assert!(matches!(
        fixture
            .cala
            .balances()
            .find(fixture.journal_id, ec_control.id(), usd)
            .await,
        Err(cala_ledger::errlanes::Fail::Rejected(BalanceNotFound(..)))
    ));

    let live = fixture
        .cala
        .balances()
        .find_consistent(fixture.journal_id, ec_control.id(), usd)
        .await?;
    assert_eq!(live.balances().settled().number(), helpers::dec("1000"));
    assert_eq!(live.balances().pending().number(), helpers::dec("-250"));
    assert_eq!(
        live.balances().available(Layer::Pending).number(),
        helpers::dec("750")
    );
    assert_eq!(live.snapshot.version(), 2);

    // Let the rollup catch up and verify pending rows drain and find == find_consistent.
    jobs.start_poll().await?;
    fixture
        .cala
        .ec_rollup_status()
        .await?
        .await_completion(std::time::Duration::from_secs(10))
        .await?;

    assert_eq!(pending_count(&fixture.pool).await?, 0);
    let rolled = fixture
        .cala
        .balances()
        .find(fixture.journal_id, ec_control.id(), usd)
        .await?;
    let consistent_after = fixture
        .cala
        .balances()
        .find_consistent(fixture.journal_id, ec_control.id(), usd)
        .await?;
    assert_eq!(rolled.totals(), consistent_after.totals());
    assert_eq!(
        rolled.snapshot.version(),
        consistent_after.snapshot.version()
    );

    // Freeze rollup by locking the materialized balance row, then post back-to-back
    // withdrawals (-100, -150) and verify each consistent read reflects the exact
    // decremented balance immediately while `find` stays stale.
    let mut gate = fixture.pool.begin().await?;
    let locked: Vec<uuid::Uuid> = sqlx::query_scalar(
        "SELECT account_id FROM cala_current_balances WHERE account_id = $1 FOR UPDATE",
    )
    .bind(uuid::Uuid::from(ec_control.id()))
    .fetch_all(&mut *gate)
    .await?;
    assert!(!locked.is_empty());

    post_settled(
        &fixture,
        fixture.sender.id(),
        ec_control.id(),
        helpers::dec("100"),
    )
    .await?;
    let stale = fixture
        .cala
        .balances()
        .find(fixture.journal_id, ec_control.id(), usd)
        .await?;
    assert_eq!(stale.balances().settled().number(), helpers::dec("1000"));
    let after_first = fixture
        .cala
        .balances()
        .find_consistent(fixture.journal_id, ec_control.id(), usd)
        .await?;
    assert_eq!(
        after_first.balances().settled().number(),
        helpers::dec("900")
    );
    assert_eq!(
        after_first.balances().available(Layer::Pending).number(),
        helpers::dec("650")
    );

    post_settled(
        &fixture,
        fixture.sender.id(),
        ec_control.id(),
        helpers::dec("150"),
    )
    .await?;
    let after_second = fixture
        .cala
        .balances()
        .find_consistent(fixture.journal_id, ec_control.id(), usd)
        .await?;
    assert_eq!(
        after_second.balances().settled().number(),
        helpers::dec("750")
    );
    assert_eq!(
        after_second.balances().available(Layer::Pending).number(),
        helpers::dec("500")
    );
    assert_eq!(after_second.snapshot.version(), 4);

    gate.commit().await?;
    fixture
        .cala
        .ec_rollup_status()
        .await?
        .await_completion(std::time::Duration::from_secs(10))
        .await?;

    assert_eq!(pending_count(&fixture.pool).await?, 0);
    let final_rolled = fixture
        .cala
        .balances()
        .find(fixture.journal_id, ec_control.id(), usd)
        .await?;
    assert_eq!(final_rolled.totals(), after_second.totals());
    assert_eq!(final_rolled.snapshot.version(), 4);
    Ok(())
}

#[tokio::test]
async fn ec_leaf_consistent_in_op_observes_same_tx_writes() -> anyhow::Result<()> {
    let usd: Currency = "USD".parse()?;
    let (fixture, _jobs) = setup().await?;

    let ec_leaf = create_account(
        &fixture.cala,
        "ec in-op leaf",
        BalanceRollup::EventuallyConsistent,
        DebitOrCredit::Credit,
    )
    .await?;

    let mut op = fixture.cala.begin_operation().await?;
    for amount in ["40", "60"] {
        let mut params = Params::new();
        params.insert("journal_id", fixture.journal_id.to_string());
        params.insert("sender", fixture.sender.id());
        params.insert("recipient", ec_leaf.id());
        params.insert("amount", helpers::dec(amount));
        fixture
            .cala
            .post_transaction_in_op(&mut op, TransactionId::new(), &fixture.tx_code, params)
            .await?;
    }

    let in_op = fixture
        .cala
        .balances()
        .find_consistent_in_op(&mut op, fixture.journal_id, ec_leaf.id(), usd)
        .await?;
    assert_eq!(in_op.balances().settled().number(), helpers::dec("100"));
    assert_eq!(in_op.snapshot.version(), 2);

    // Outside the uncommitted op the balance is still absent.
    assert!(matches!(
        fixture
            .cala
            .balances()
            .find_consistent(fixture.journal_id, ec_leaf.id(), usd)
            .await,
        Err(cala_ledger::errlanes::Fail::Rejected(BalanceNotFound(..)))
    ));

    op.commit().await?;

    let committed = fixture
        .cala
        .balances()
        .find_consistent(fixture.journal_id, ec_leaf.id(), usd)
        .await?;
    assert_eq!(committed.balances().settled().number(), helpers::dec("100"));
    Ok(())
}

#[tokio::test]
async fn ec_sets_and_nested_ancestors_consistent_without_double_counting_sync_members(
) -> anyhow::Result<()> {
    let usd: Currency = "USD".parse()?;
    let (fixture, mut jobs) = setup().await?;

    let sync_leaf = create_account(
        &fixture.cala,
        "sync leaf",
        BalanceRollup::Synchronous,
        DebitOrCredit::Credit,
    )
    .await?;
    let ec_leaf = create_account(
        &fixture.cala,
        "ec leaf",
        BalanceRollup::EventuallyConsistent,
        DebitOrCredit::Credit,
    )
    .await?;
    let unrelated_ec_leaf = create_account(
        &fixture.cala,
        "unrelated ec leaf",
        BalanceRollup::EventuallyConsistent,
        DebitOrCredit::Credit,
    )
    .await?;

    let sync_set = create_set(
        &fixture.cala,
        fixture.journal_id,
        "sync set",
        BalanceRollup::Synchronous,
    )
    .await?;
    let ec_mid = create_set(
        &fixture.cala,
        fixture.journal_id,
        "ec mid",
        BalanceRollup::EventuallyConsistent,
    )
    .await?;
    let ec_top = create_set(
        &fixture.cala,
        fixture.journal_id,
        "ec top",
        BalanceRollup::EventuallyConsistent,
    )
    .await?;
    let ec_other = create_set(
        &fixture.cala,
        fixture.journal_id,
        "ec other",
        BalanceRollup::EventuallyConsistent,
    )
    .await?;

    // Sync leaf -> sync_set -> ec_top; ec_leaf -> ec_mid -> ec_top;
    // unrelated_ec_leaf -> ec_other (verifies sibling sets do not leak into ec_top).
    fixture
        .cala
        .account_sets()
        .add_member(sync_set.id(), sync_leaf.id())
        .await?;
    fixture
        .cala
        .account_sets()
        .add_member(ec_top.id(), sync_set.id())
        .await?;
    fixture
        .cala
        .account_sets()
        .add_member(ec_mid.id(), ec_leaf.id())
        .await?;
    fixture
        .cala
        .account_sets()
        .add_member(ec_top.id(), ec_mid.id())
        .await?;
    fixture
        .cala
        .account_sets()
        .add_member(ec_other.id(), unrelated_ec_leaf.id())
        .await?;

    post_settled(
        &fixture,
        fixture.sender.id(),
        sync_leaf.id(),
        helpers::dec("30"),
    )
    .await?;
    post_settled(
        &fixture,
        fixture.sender.id(),
        ec_leaf.id(),
        helpers::dec("50"),
    )
    .await?;
    post_settled(
        &fixture,
        fixture.sender.id(),
        unrelated_ec_leaf.id(),
        helpers::dec("99"),
    )
    .await?;

    // Before rollup starts: sync leaf & sync set must NOT double-count pending entries,
    // ec_mid and ec_top must fold their descendant pending entries, and ec_other must stay isolated.
    assert_eq!(
        fixture
            .cala
            .balances()
            .find_consistent(fixture.journal_id, sync_leaf.id(), usd)
            .await?
            .balances()
            .settled()
            .number(),
        helpers::dec("30")
    );
    assert_eq!(
        fixture
            .cala
            .balances()
            .find_consistent(fixture.journal_id, sync_set.id(), usd)
            .await?
            .balances()
            .settled()
            .number(),
        helpers::dec("30")
    );
    assert_eq!(
        fixture
            .cala
            .balances()
            .find_consistent(fixture.journal_id, ec_leaf.id(), usd)
            .await?
            .balances()
            .settled()
            .number(),
        helpers::dec("50")
    );
    assert_eq!(
        fixture
            .cala
            .balances()
            .find_consistent(fixture.journal_id, ec_mid.id(), usd)
            .await?
            .balances()
            .settled()
            .number(),
        helpers::dec("50")
    );
    assert_eq!(
        fixture
            .cala
            .balances()
            .find_consistent(fixture.journal_id, ec_top.id(), usd)
            .await?
            .balances()
            .settled()
            .number(),
        helpers::dec("80")
    );
    assert_eq!(
        fixture
            .cala
            .balances()
            .find_consistent(fixture.journal_id, ec_other.id(), usd)
            .await?
            .balances()
            .settled()
            .number(),
        helpers::dec("99")
    );

    // Batch read across all mixed types + absent account + absent currency.
    let eur: Currency = "EUR".parse()?;
    let empty_map = fixture.cala.balances().find_all_consistent(&[]).await?;
    assert!(empty_map.is_empty());

    let ids = [
        (fixture.journal_id, sync_leaf.id(), usd),
        (fixture.journal_id, sync_set.id().into(), usd),
        (fixture.journal_id, ec_leaf.id(), usd),
        (fixture.journal_id, ec_mid.id().into(), usd),
        (fixture.journal_id, ec_top.id().into(), usd),
        (fixture.journal_id, ec_other.id().into(), usd),
        (fixture.journal_id, AccountId::new(), usd),
        (fixture.journal_id, ec_leaf.id(), eur),
    ];
    let batch = fixture.cala.balances().find_all_consistent(&ids).await?;
    assert_eq!(batch.len(), 6);
    assert_eq!(
        batch[&(fixture.journal_id, sync_leaf.id(), usd)]
            .balances()
            .settled()
            .number(),
        helpers::dec("30")
    );
    assert_eq!(
        batch[&(fixture.journal_id, sync_set.id().into(), usd)]
            .balances()
            .settled()
            .number(),
        helpers::dec("30")
    );
    assert_eq!(
        batch[&(fixture.journal_id, ec_leaf.id(), usd)]
            .balances()
            .settled()
            .number(),
        helpers::dec("50")
    );
    assert_eq!(
        batch[&(fixture.journal_id, ec_mid.id().into(), usd)]
            .balances()
            .settled()
            .number(),
        helpers::dec("50")
    );
    assert_eq!(
        batch[&(fixture.journal_id, ec_top.id().into(), usd)]
            .balances()
            .settled()
            .number(),
        helpers::dec("80")
    );
    assert_eq!(
        batch[&(fixture.journal_id, ec_other.id().into(), usd)]
            .balances()
            .settled()
            .number(),
        helpers::dec("99")
    );

    jobs.start_poll().await?;
    fixture
        .cala
        .ec_rollup_status()
        .await?
        .await_completion(std::time::Duration::from_secs(10))
        .await?;

    assert_eq!(pending_count(&fixture.pool).await?, 0);
    for id in [
        sync_leaf.id(),
        sync_set.id().into(),
        ec_leaf.id(),
        ec_mid.id().into(),
        ec_top.id().into(),
        ec_other.id().into(),
    ] {
        let rolled = fixture
            .cala
            .balances()
            .find(fixture.journal_id, id, usd)
            .await?;
        let consistent = fixture
            .cala
            .balances()
            .find_consistent(fixture.journal_id, id, usd)
            .await?;
        assert_eq!(rolled.totals(), consistent.totals());
        assert_eq!(rolled.snapshot.version(), consistent.snapshot.version());
    }
    Ok(())
}

#[tokio::test]
async fn consistent_read_is_monotonic_under_concurrent_posts_and_rollup() -> anyhow::Result<()> {
    let usd: Currency = "USD".parse()?;
    let (fixture, mut jobs) = setup().await?;

    let ec_leaf = create_account(
        &fixture.cala,
        "ec concurrent leaf",
        BalanceRollup::EventuallyConsistent,
        DebitOrCredit::Credit,
    )
    .await?;
    let ec_set = create_set(
        &fixture.cala,
        fixture.journal_id,
        "ec concurrent set",
        BalanceRollup::EventuallyConsistent,
    )
    .await?;
    fixture
        .cala
        .account_sets()
        .add_member(ec_set.id(), ec_leaf.id())
        .await?;

    jobs.start_poll().await?;

    let n_posts = 40;
    let step = helpers::dec("7");
    let expected_final = helpers::dec("280");

    let reader_cala = fixture.cala.clone();
    let journal_id = fixture.journal_id;
    let leaf_id = ec_leaf.id();
    let set_id: AccountId = ec_set.id().into();

    let reader = tokio::spawn(async move {
        let mut last_leaf = SignedDecimal::ZERO;
        let mut last_set = SignedDecimal::ZERO;
        loop {
            match reader_cala
                .balances()
                .find_consistent(journal_id, leaf_id, usd)
                .await
            {
                Ok(b) => {
                    let v = b.balances().settled().number();
                    assert!(
                        v >= last_leaf && v <= expected_final,
                        "leaf balance regressed or overshot: prev={last_leaf}, cur={v}"
                    );
                    last_leaf = v;
                }
                Err(cala_ledger::errlanes::Fail::Rejected(BalanceNotFound(..))) => {
                    assert_eq!(last_leaf, SignedDecimal::ZERO);
                }
                Err(e) => panic!("unexpected leaf read error: {e:?}"),
            }
            match reader_cala
                .balances()
                .find_consistent(journal_id, set_id, usd)
                .await
            {
                Ok(b) => {
                    let v = b.balances().settled().number();
                    assert!(
                        v >= last_set && v <= expected_final,
                        "set balance regressed or overshot: prev={last_set}, cur={v}"
                    );
                    last_set = v;
                }
                Err(cala_ledger::errlanes::Fail::Rejected(BalanceNotFound(..))) => {
                    assert_eq!(last_set, SignedDecimal::ZERO);
                }
                Err(e) => panic!("unexpected set read error: {e:?}"),
            }
            if last_leaf == expected_final && last_set == expected_final {
                break;
            }
            tokio::task::yield_now().await;
        }
    });

    for _ in 0..n_posts {
        post_settled(&fixture, fixture.sender.id(), ec_leaf.id(), step).await?;
    }

    tokio::time::timeout(std::time::Duration::from_secs(15), reader).await??;
    fixture
        .cala
        .ec_rollup_status()
        .await?
        .await_completion(std::time::Duration::from_secs(10))
        .await?;
    assert_eq!(pending_count(&fixture.pool).await?, 0);
    Ok(())
}
