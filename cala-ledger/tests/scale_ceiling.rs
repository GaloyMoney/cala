//! The account scale ceiling (v2 handoff, D14): for each currency, an account
//! accepts entries no finer than a ceiling. The default ceiling is the
//! currency's minor scale; an account can override it per currency. A finer
//! entry is rejected at posting, before commit; a coarser one is accepted.

mod helpers;

use rand::distr::{Alphanumeric, SampleString};

use cala_ledger::{account::*, tx_template::*, *};

/// A balanced USD template whose entries' units are `params.amount`.
fn template(code: &str) -> NewTxTemplate {
    let params = ["recipient", "sender", "journal_id"]
        .into_iter()
        .map(|name| {
            NewParamDefinition::builder()
                .name(name)
                .r#type(ParamDataType::Uuid)
                .build()
                .unwrap()
        })
        .chain(std::iter::once(
            NewParamDefinition::builder()
                .name("amount")
                .r#type(ParamDataType::Decimal)
                .build()
                .unwrap(),
        ))
        .collect();
    let entry = |entry_type: &str, account: &str, direction: &str| {
        NewTxTemplateEntry::builder()
            .entry_type(entry_type)
            .account_id(account)
            .layer("SETTLED")
            .direction(direction)
            .units("params.amount")
            .currency("'USD'")
            .build()
            .unwrap()
    };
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
        .entries(vec![
            entry("'CEILING_DR'", "params.sender", "DEBIT"),
            entry("'CEILING_CR'", "params.recipient", "CREDIT"),
        ])
        .build()
}

struct Setup {
    cala: CalaLedger,
    journal_id: JournalId,
    sender: AccountId,
    recipient: AccountId,
    code: String,
}

/// Two accounts, both with the USD ceiling `usd_ceiling` (the default when
/// `None`).
async fn setup(usd_ceiling: Option<i8>) -> anyhow::Result<Setup> {
    let pool = helpers::init_pool().await?;
    let mut jobs = helpers::init_jobs(pool.clone()).await?;
    let cala = CalaLedger::init(
        CalaLedgerConfig::builder()
            .pool(pool)
            .exec_migrations(false)
            .build()?,
        &mut jobs,
    )
    .await?;
    let journal = cala.journals().create(helpers::test_journal()).await?;
    let ceilings = match usd_ceiling {
        Some(scale) => ScaleCeilings::default().with(Currency::USD, scale)?,
        None => ScaleCeilings::default(),
    };
    let account = |name: &str| {
        NewAccount::builder()
            .id(uuid::Uuid::now_v7())
            .name(name)
            .code(Alphanumeric.sample_string(&mut rand::rng(), 32))
            .scale_ceilings(ceilings.clone())
            .build()
    };
    let sender = cala.accounts().create(account("Sender")).await?;
    let recipient = cala.accounts().create(account("Recipient")).await?;
    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates().create(template(&code)).await?;
    Ok(Setup {
        cala,
        journal_id: journal.id(),
        sender: sender.id(),
        recipient: recipient.id(),
        code,
    })
}

impl Setup {
    /// Posts `amount`; a failure comes back as its debug rendering.
    async fn post(&self, amount: &str) -> anyhow::Result<()> {
        let mut params = Params::new();
        params.insert("journal_id", self.journal_id);
        params.insert("sender", self.sender);
        params.insert("recipient", self.recipient);
        params.insert("amount", helpers::dec(amount));
        self.cala
            .post_transaction(TransactionId::new(), &self.code, params)
            .await
            .map(|_| ())
            .map_err(|failure| anyhow::anyhow!("{failure:?}"))
    }
}

fn is_ceiling_rejection(failure: &anyhow::Error) -> bool {
    failure.to_string().contains("EntryFinerThanCeiling")
}

#[tokio::test]
async fn the_default_ceiling_is_the_minor_unit() -> anyhow::Result<()> {
    let setup = setup(None).await?;
    setup.post("1.50").await?;
    // Trailing zeros finer than a cent are not digits: the template strips
    // them before the check.
    setup.post("2.500").await?;
    let rejected = setup.post("0.001").await.unwrap_err();
    assert!(is_ceiling_rejection(&rejected), "{rejected:?}");
    let settled = setup
        .cala
        .balances()
        .find(setup.journal_id, setup.recipient, Currency::USD)
        .await?
        .balances()
        .settled()
        .number();
    // Nothing of the rejected posting was committed.
    assert_eq!(settled, helpers::dec("4.00"));
    Ok(())
}

#[tokio::test]
async fn an_override_accepts_finer_entries() -> anyhow::Result<()> {
    let setup = setup(Some(3)).await?;
    setup.post("0.001").await?;
    let rejected = setup.post("0.0001").await.unwrap_err();
    assert!(is_ceiling_rejection(&rejected), "{rejected:?}");
    Ok(())
}

/// An account whose ceiling is the natural scale plus 10 (a sub-minor-unit
/// account, such as an fx gain and loss account) takes an entry at that
/// scale and reads it back at full scale.
#[tokio::test]
async fn a_sub_minor_ceiling_posts_and_reads_back_at_full_scale() -> anyhow::Result<()> {
    let setup = setup(Some(2 + 10)).await?;
    setup.post("54.945000000001").await?;
    let settled = setup
        .cala
        .balances()
        .find(setup.journal_id, setup.recipient, Currency::USD)
        .await?
        .balances()
        .settled()
        .number();
    assert_eq!(settled, helpers::dec("54.945000000001"));
    assert_eq!(settled.to_string(), "54.945000000001");
    let rejected = setup.post("0.0000000000001").await.unwrap_err();
    assert!(is_ceiling_rejection(&rejected), "{rejected:?}");
    Ok(())
}

#[tokio::test]
async fn a_coarser_entry_is_accepted() -> anyhow::Result<()> {
    let setup = setup(Some(6)).await?;
    setup.post("2").await?;
    let settled = setup
        .cala
        .balances()
        .find(setup.journal_id, setup.recipient, Currency::USD)
        .await?
        .balances()
        .settled()
        .number();
    assert_eq!(settled, helpers::dec("2"));
    Ok(())
}
