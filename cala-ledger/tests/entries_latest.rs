mod helpers;

use rand::distr::{Alphanumeric, SampleString};

use cala_ledger::{account::NewAccount, entry::EntryTypeFilter, tx_template::*, *};

async fn create_account(cala: &CalaLedger) -> anyhow::Result<AccountId> {
    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    let account = NewAccount::builder()
        .id(uuid::Uuid::now_v7())
        .name(format!("Latest Test Account {code}"))
        .code(code)
        .build();
    Ok(cala.accounts().create(account).await?.id())
}

fn single_entry_template(code: &str) -> NewTxTemplate {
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
            .name("debit_type")
            .r#type(ParamDataType::String)
            .build()
            .unwrap(),
        NewParamDefinition::builder()
            .name("credit_type")
            .r#type(ParamDataType::String)
            .build()
            .unwrap(),
    ];
    let entries = vec![
        NewTxTemplateEntry::builder()
            .entry_type("params.debit_type")
            .account_id("params.sender")
            .layer("SETTLED")
            .direction("DEBIT")
            .units("decimal('100')")
            .currency("'USD'")
            .build()
            .unwrap(),
        NewTxTemplateEntry::builder()
            .entry_type("params.credit_type")
            .account_id("params.recipient")
            .layer("SETTLED")
            .direction("CREDIT")
            .units("decimal('100')")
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

fn dual_recipient_entry_template(code: &str) -> NewTxTemplate {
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
    ];
    let entries = vec![
        NewTxTemplateEntry::builder()
            .entry_type("'TIE_DR'")
            .account_id("params.sender")
            .layer("SETTLED")
            .direction("DEBIT")
            .units("decimal('100')")
            .currency("'USD'")
            .build()
            .unwrap(),
        NewTxTemplateEntry::builder()
            .entry_type("'TIE_CR'")
            .account_id("params.recipient")
            .layer("SETTLED")
            .direction("CREDIT")
            .units("decimal('40')")
            .currency("'USD'")
            .build()
            .unwrap(),
        NewTxTemplateEntry::builder()
            .entry_type("'TIE_CR'")
            .account_id("params.recipient")
            .layer("SETTLED")
            .direction("CREDIT")
            .units("decimal('60')")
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

async fn post_typed(
    cala: &CalaLedger,
    template_code: &str,
    journal_id: JournalId,
    sender: AccountId,
    recipient: AccountId,
    debit_type: &str,
    credit_type: &str,
) -> anyhow::Result<TransactionId> {
    let mut params = Params::new();
    params.insert("journal_id", journal_id);
    params.insert("sender", sender);
    params.insert("recipient", recipient);
    params.insert("debit_type", debit_type.to_string());
    params.insert("credit_type", credit_type.to_string());
    let tx_id = TransactionId::new();
    cala.post_transaction(tx_id, template_code, params).await?;
    Ok(tx_id)
}

#[tokio::test]
async fn find_latest_for_accounts_edge_cases_and_filters() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let mut jobs = helpers::init_jobs(pool.clone()).await?;
    let cala_config = CalaLedgerConfig::builder()
        .pool(pool)
        .exec_migrations(false)
        .build()?;
    let cala = CalaLedger::init(cala_config, &mut jobs).await?;

    let journal = cala.journals().create(helpers::test_journal()).await?;
    let counter = create_account(&cala).await?;
    let acct_a = create_account(&cala).await?;
    let acct_b = create_account(&cala).await?;
    let acct_c = create_account(&cala).await?;
    let acct_d = create_account(&cala).await?;

    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates()
        .create(single_entry_template(&code))
        .await?;

    // 1. Empty inputs: empty account_ids with every filter variant, and non-empty
    // account_ids with Include(&[]).
    assert!(cala
        .entries()
        .find_latest_for_accounts(journal.id(), &[], EntryTypeFilter::Any)
        .await?
        .is_empty());
    assert!(cala
        .entries()
        .find_latest_for_accounts(journal.id(), &[], EntryTypeFilter::Include(&["DEPOSIT_CR"]))
        .await?
        .is_empty());
    assert!(cala
        .entries()
        .find_latest_for_accounts(
            journal.id(),
            &[],
            EntryTypeFilter::Exclude(&["INTEREST_CR"])
        )
        .await?
        .is_empty());
    assert!(cala
        .entries()
        .find_latest_for_accounts(
            journal.id(),
            &[acct_a, acct_b],
            EntryTypeFilter::Include(&[])
        )
        .await?
        .is_empty());

    // Populate accounts:
    // - Acct A: DEPOSIT_CR -> INTEREST_CR -> FREEZE_DR
    let tx_a_deposit = post_typed(
        &cala,
        &code,
        journal.id(),
        counter,
        acct_a,
        "OMNIBUS_DR",
        "DEPOSIT_CR",
    )
    .await?;
    let tx_a_interest = post_typed(
        &cala,
        &code,
        journal.id(),
        counter,
        acct_a,
        "OMNIBUS_DR",
        "INTEREST_CR",
    )
    .await?;
    let tx_a_freeze = post_typed(
        &cala,
        &code,
        journal.id(),
        acct_a,
        counter,
        "FREEZE_DR",
        "OMNIBUS_CR",
    )
    .await?;

    // - Acct B: INTEREST_CR -> FREEZE_DR (only non-qualifying entries for dormancy)
    let _tx_b_interest_1 = post_typed(
        &cala,
        &code,
        journal.id(),
        counter,
        acct_b,
        "OMNIBUS_DR",
        "INTEREST_CR",
    )
    .await?;
    let tx_b_interest_2 = post_typed(
        &cala,
        &code,
        journal.id(),
        counter,
        acct_b,
        "OMNIBUS_DR",
        "INTEREST_CR",
    )
    .await?;
    let tx_b_freeze = post_typed(
        &cala,
        &code,
        journal.id(),
        acct_b,
        counter,
        "FREEZE_DR",
        "OMNIBUS_CR",
    )
    .await?;

    // - Acct C: INTEREST_CR -> WITHDRAWAL_DR
    let tx_c_interest = post_typed(
        &cala,
        &code,
        journal.id(),
        counter,
        acct_c,
        "OMNIBUS_DR",
        "INTEREST_CR",
    )
    .await?;
    let tx_c_withdrawal = post_typed(
        &cala,
        &code,
        journal.id(),
        acct_c,
        counter,
        "WITHDRAWAL_DR",
        "OMNIBUS_CR",
    )
    .await?;

    // - Acct D: no entries at all.

    let all_accounts = [acct_a, acct_b, acct_c, acct_d];

    // 2. EntryTypeFilter::Any and EntryTypeFilter::Exclude(&[]) parity.
    let any_map = cala
        .entries()
        .find_latest_for_accounts(journal.id(), &all_accounts, EntryTypeFilter::Any)
        .await?;
    let exclude_empty_map = cala
        .entries()
        .find_latest_for_accounts(journal.id(), &all_accounts, EntryTypeFilter::Exclude(&[]))
        .await?;

    assert_eq!(any_map.len(), 3);
    assert!(!any_map.contains_key(&acct_d));
    assert_eq!(any_map[&acct_a].values().transaction_id, tx_a_freeze);
    assert_eq!(any_map[&acct_a].values().entry_type, "FREEZE_DR");
    assert_eq!(any_map[&acct_b].values().transaction_id, tx_b_freeze);
    assert_eq!(any_map[&acct_b].values().entry_type, "FREEZE_DR");
    assert_eq!(any_map[&acct_c].values().transaction_id, tx_c_withdrawal);
    assert_eq!(any_map[&acct_c].values().entry_type, "WITHDRAWAL_DR");

    assert_eq!(exclude_empty_map.len(), any_map.len());
    for (acct, entry) in &any_map {
        assert_eq!(exclude_empty_map[acct].id(), entry.id());
    }

    // 3. EntryTypeFilter::Exclude(&["INTEREST_CR", "FREEZE_DR"]) (Lana dormancy case).
    let excluded = cala
        .entries()
        .find_latest_for_accounts(
            journal.id(),
            &all_accounts,
            EntryTypeFilter::Exclude(&["INTEREST_CR", "FREEZE_DR"]),
        )
        .await?;
    assert_eq!(excluded.len(), 2);
    assert_eq!(excluded[&acct_a].values().transaction_id, tx_a_deposit);
    assert_eq!(excluded[&acct_a].values().entry_type, "DEPOSIT_CR");
    assert!(!excluded.contains_key(&acct_b));
    assert_eq!(excluded[&acct_c].values().transaction_id, tx_c_withdrawal);
    assert_eq!(excluded[&acct_c].values().entry_type, "WITHDRAWAL_DR");
    assert!(!excluded.contains_key(&acct_d));

    // 4. EntryTypeFilter::Include(&[...]).
    let included = cala
        .entries()
        .find_latest_for_accounts(
            journal.id(),
            &all_accounts,
            EntryTypeFilter::Include(&["INTEREST_CR"]),
        )
        .await?;
    assert_eq!(included.len(), 3);
    assert_eq!(included[&acct_a].values().transaction_id, tx_a_interest);
    assert_eq!(included[&acct_b].values().transaction_id, tx_b_interest_2);
    assert_eq!(included[&acct_c].values().transaction_id, tx_c_interest);
    assert!(!included.contains_key(&acct_d));

    let non_existent = cala
        .entries()
        .find_latest_for_accounts(
            journal.id(),
            &all_accounts,
            EntryTypeFilter::Include(&["NON_EXISTENT"]),
        )
        .await?;
    assert!(non_existent.is_empty());

    // 5. Duplicate AccountIds are deduplicated.
    let deduped = cala
        .entries()
        .find_latest_for_accounts(
            journal.id(),
            &[acct_a, acct_a, acct_b],
            EntryTypeFilter::Any,
        )
        .await?;
    assert_eq!(deduped.len(), 2);
    assert_eq!(deduped[&acct_a].values().transaction_id, tx_a_freeze);
    assert_eq!(deduped[&acct_b].values().transaction_id, tx_b_freeze);

    Ok(())
}

#[tokio::test]
async fn find_latest_for_accounts_journal_isolation() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let mut jobs = helpers::init_jobs(pool.clone()).await?;
    let cala_config = CalaLedgerConfig::builder()
        .pool(pool)
        .exec_migrations(false)
        .build()?;
    let cala = CalaLedger::init(cala_config, &mut jobs).await?;

    let journal_1 = cala.journals().create(helpers::test_journal()).await?;
    let journal_2 = cala.journals().create(helpers::test_journal()).await?;
    let counter = create_account(&cala).await?;
    let acct = create_account(&cala).await?;

    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates()
        .create(single_entry_template(&code))
        .await?;

    let tx_j1 = post_typed(
        &cala,
        &code,
        journal_1.id(),
        counter,
        acct,
        "OMNIBUS_DR",
        "DEPOSIT_J1",
    )
    .await?;
    let tx_j2 = post_typed(
        &cala,
        &code,
        journal_2.id(),
        counter,
        acct,
        "OMNIBUS_DR",
        "DEPOSIT_J2",
    )
    .await?;

    // Querying journal_1 returns only journal_1's entry despite journal_2 having a newer entry.
    let j1_latest = cala
        .entries()
        .find_latest_for_accounts(journal_1.id(), &[acct], EntryTypeFilter::Any)
        .await?;
    assert_eq!(j1_latest.len(), 1);
    assert_eq!(j1_latest[&acct].values().transaction_id, tx_j1);
    assert_eq!(j1_latest[&acct].values().entry_type, "DEPOSIT_J1");

    let j2_latest = cala
        .entries()
        .find_latest_for_accounts(journal_2.id(), &[acct], EntryTypeFilter::Any)
        .await?;
    assert_eq!(j2_latest.len(), 1);
    assert_eq!(j2_latest[&acct].values().transaction_id, tx_j2);
    assert_eq!(j2_latest[&acct].values().entry_type, "DEPOSIT_J2");

    Ok(())
}

#[tokio::test]
async fn find_latest_for_accounts_same_timestamp_tie_breaking() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let mut jobs = helpers::init_jobs(pool.clone()).await?;
    let cala_config = CalaLedgerConfig::builder()
        .pool(pool)
        .exec_migrations(false)
        .build()?;
    let cala = CalaLedger::init(cala_config, &mut jobs).await?;

    let journal = cala.journals().create(helpers::test_journal()).await?;
    let sender = create_account(&cala).await?;
    let recipient = create_account(&cala).await?;

    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates()
        .create(dual_recipient_entry_template(&code))
        .await?;

    let mut params = Params::new();
    params.insert("journal_id", journal.id());
    params.insert("sender", sender);
    params.insert("recipient", recipient);
    let tx_id = TransactionId::new();
    cala.post_transaction(tx_id, &code, params).await?;

    // Both TIE_CR entries share the exact same created_at timestamp; list_for_account_id
    // Descending puts the max (created_at, id) first.
    let listed = cala
        .entries()
        .list_for_account_id(
            recipient,
            es_entity::PaginatedQueryArgs {
                first: 10,
                after: None,
            },
            es_entity::ListDirection::Descending,
        )
        .await?;
    assert_eq!(listed.entities().len(), 2);
    assert_eq!(
        listed.entities()[0].created_at(),
        listed.entities()[1].created_at()
    );
    let max_entry_id = listed.entities().iter().map(|e| e.id()).max().unwrap();
    assert_eq!(listed.entities()[0].id(), max_entry_id);

    for filter in [
        EntryTypeFilter::Any,
        EntryTypeFilter::Include(&["TIE_CR"]),
        EntryTypeFilter::Exclude(&["OTHER"]),
    ] {
        let latest = cala
            .entries()
            .find_latest_for_accounts(journal.id(), &[recipient], filter)
            .await?;
        assert_eq!(latest.len(), 1);
        assert_eq!(latest[&recipient].id(), max_entry_id);
    }

    Ok(())
}

#[tokio::test]
async fn find_latest_for_accounts_in_op_sees_uncommitted_write() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let mut jobs = helpers::init_jobs(pool.clone()).await?;
    let cala_config = CalaLedgerConfig::builder()
        .pool(pool.clone())
        .exec_migrations(false)
        .build()?;
    let cala = CalaLedger::init(cala_config, &mut jobs).await?;

    let journal = cala.journals().create(helpers::test_journal()).await?;
    let counter = create_account(&cala).await?;
    let acct = create_account(&cala).await?;

    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates()
        .create(single_entry_template(&code))
        .await?;

    let mut params = Params::new();
    params.insert("journal_id", journal.id());
    params.insert("sender", counter);
    params.insert("recipient", acct);
    params.insert("debit_type", "OMNIBUS_DR".to_string());
    params.insert("credit_type", "DEPOSIT_CR".to_string());

    let tx_id = TransactionId::new();
    let mut op = cala.begin_operation().await?;
    cala.post_transaction_in_op(&mut op, tx_id, &code, params)
        .await?;

    // Uncommitted write is NOT visible on the pool.
    let pool_before_commit = cala
        .entries()
        .find_latest_for_accounts(journal.id(), &[acct], EntryTypeFilter::Any)
        .await?;
    assert!(pool_before_commit.is_empty());

    // Uncommitted write IS visible on `op`.
    let in_op = cala
        .entries()
        .find_latest_for_accounts_in_op(&mut op, journal.id(), &[acct], EntryTypeFilter::Any)
        .await?;
    assert_eq!(in_op.len(), 1);
    assert_eq!(in_op[&acct].values().transaction_id, tx_id);
    assert_eq!(in_op[&acct].values().entry_type, "DEPOSIT_CR");

    let in_op_filtered = cala
        .entries()
        .find_latest_for_accounts_in_op(
            &mut op,
            journal.id(),
            &[acct],
            EntryTypeFilter::Include(&["DEPOSIT_CR"]),
        )
        .await?;
    assert_eq!(in_op_filtered.len(), 1);
    assert_eq!(in_op_filtered[&acct].values().transaction_id, tx_id);

    op.commit().await?;

    // After commit, visible on both pool and via `_in_op(&pool, ...)`.
    let pool_after_commit = cala
        .entries()
        .find_latest_for_accounts(journal.id(), &[acct], EntryTypeFilter::Any)
        .await?;
    assert_eq!(pool_after_commit.len(), 1);
    assert_eq!(pool_after_commit[&acct].values().transaction_id, tx_id);

    let via_pool_in_op = cala
        .entries()
        .find_latest_for_accounts_in_op(&pool, journal.id(), &[acct], EntryTypeFilter::Any)
        .await?;
    assert_eq!(via_pool_in_op.len(), 1);
    assert_eq!(via_pool_in_op[&acct].id(), pool_after_commit[&acct].id());

    Ok(())
}
