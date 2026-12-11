//! Trailing zeros are stripped in one place only: when a template's `units`
//! expression becomes an entry's units. Balances keep the finest exponent ever
//! added to them.

mod helpers;

use rand::distr::{Alphanumeric, SampleString};

use cala_ledger::{money::SignedDecimal, tx_template::*, *};

/// A balanced USD template whose entries' units are `units`.
fn template(code: &str, units: &str) -> NewTxTemplate {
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
            .units(units)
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
            entry("'NORMALIZE_DR'", "params.sender", "DEBIT"),
            entry("'NORMALIZE_CR'", "params.recipient", "CREDIT"),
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

async fn setup(units: &str) -> anyhow::Result<Setup> {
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
    // The tests post sub-cent USD amounts: raise the USD scale ceiling.
    let ceilings = account::ScaleCeilings::default().with(Currency::USD, 6)?;
    let account = |name: &str| {
        account::NewAccount::builder()
            .id(uuid::Uuid::now_v7())
            .name(name)
            .code(Alphanumeric.sample_string(&mut rand::rng(), 32))
            .scale_ceilings(ceilings.clone())
            .build()
    };
    let sender = cala.accounts().create(account("Sender")).await?;
    let recipient = cala.accounts().create(account("Recipient")).await?;
    let code = Alphanumeric.sample_string(&mut rand::rng(), 32);
    cala.tx_templates().create(template(&code, units)).await?;
    Ok(Setup {
        cala,
        journal_id: journal.id(),
        sender: sender.id(),
        recipient: recipient.id(),
        code,
    })
}

impl Setup {
    async fn post(&self, amount: &str) -> anyhow::Result<transaction::Transaction> {
        let mut params = Params::new();
        params.insert("journal_id", self.journal_id);
        params.insert("sender", self.sender);
        params.insert("recipient", self.recipient);
        params.insert("amount", helpers::dec(amount));
        Ok(self
            .cala
            .post_transaction(TransactionId::new(), &self.code, params)
            .await?)
    }

    async fn recipient_settled(&self) -> anyhow::Result<SignedDecimal> {
        Ok(self
            .cala
            .balances()
            .find(self.journal_id, self.recipient, Currency::USD)
            .await?
            .balances()
            .settled()
            .number())
    }
}

#[tokio::test]
async fn computed_units_have_no_trailing_zeros() -> anyhow::Result<()> {
    let setup = setup("decimal.Mul(params.amount, decimal('0.50'))").await?;
    let tx = setup.post("3").await?;
    let entries = setup
        .cala
        .entries()
        .find_all(&tx.values().entry_ids)
        .await?;
    assert_eq!(entries.len(), 2);
    for entry in entries.values() {
        let units = entry.values().units;
        assert_eq!(units, helpers::dec("1.5"));
        assert_eq!(units.scale(), 1);
        assert_eq!(units.to_string(), "1.5");
    }
    Ok(())
}

#[tokio::test]
async fn balance_keeps_the_finest_exponent_added() -> anyhow::Result<()> {
    let setup = setup("params.amount").await?;
    setup.post("1.5").await?;
    setup.post("0.001").await?;
    let settled = setup.recipient_settled().await?;
    assert_eq!(settled, helpers::dec("1.501"));
    assert_eq!(settled.scale(), 3);
    Ok(())
}

#[tokio::test]
async fn trailing_zeros_do_not_raise_a_balance_exponent() -> anyhow::Result<()> {
    let setup = setup("params.amount").await?;
    setup.post("2").await?;
    assert_eq!(setup.recipient_settled().await?.scale(), 0);
    setup.post("2.500").await?;
    let settled = setup.recipient_settled().await?;
    assert_eq!(settled, helpers::dec("4.5"));
    assert_eq!(settled.scale(), 1);
    Ok(())
}
