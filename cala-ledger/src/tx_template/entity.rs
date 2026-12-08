use serde::{Deserialize, Serialize};
use tracing::instrument;

pub use crate::param::definition::*;
pub use cala_types::{primitives::TxTemplateId, tx_template::*};
use cel_interpreter::{CelExpression, CelParseRejection};
use es_entity::*;

#[derive(EsEvent, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
#[es_event(id = "TxTemplateId", event_context = false)]
pub enum TxTemplateEvent {
    Initialized { values: TxTemplateValues },
}

impl TxTemplateEvent {
    pub fn into_values(self) -> TxTemplateValues {
        match self {
            TxTemplateEvent::Initialized { values } => values,
        }
    }
}

#[derive(EsEntity)]
pub struct TxTemplate {
    pub id: TxTemplateId,
    values: TxTemplateValues,
    events: EntityEvents<TxTemplateEvent>,
}

impl TxTemplate {
    pub fn id(&self) -> TxTemplateId {
        self.values.id
    }

    pub fn values(&self) -> &TxTemplateValues {
        &self.values
    }

    pub fn into_values(self) -> TxTemplateValues {
        self.values
    }

    #[cfg_attr(
        not(test),
        expect(
            clippy::expect_used,
            reason = "es-entity persisted-event accessor: es-entity 0.24 offers no infallible read; signature kept (default)"
        )
    )]
    pub fn created_at(&self) -> chrono::DateTime<chrono::Utc> {
        self.events
            .entity_first_persisted_at()
            .expect("No persisted events")
    }

    #[cfg_attr(
        not(test),
        expect(
            clippy::expect_used,
            reason = "es-entity persisted-event accessor: es-entity 0.24 offers no infallible read; signature kept (default)"
        )
    )]
    pub fn modified_at(&self) -> chrono::DateTime<chrono::Utc> {
        self.events
            .entity_last_modified_at()
            .expect("No events for account")
    }
}

impl TryFromEvents<TxTemplateEvent> for TxTemplate {
    fn try_from_events(
        events: EntityEvents<TxTemplateEvent>,
    ) -> Result<Self, EntityHydrationError> {
        let mut hydrator = TxTemplate::hydrator();
        for event in events.iter_all() {
            match event {
                TxTemplateEvent::Initialized { values } => {
                    hydrator.id(values.id).values(values.clone());
                }
            }
        }
        hydrator.build(events)
    }
}

#[derive(bon::Builder, Debug)]
pub struct NewTxTemplate {
    #[builder(into)]
    pub(super) id: TxTemplateId,
    #[builder(into)]
    pub(super) code: String,
    #[builder(into)]
    pub(super) description: Option<String>,
    pub(super) params: Option<Vec<NewParamDefinition>>,
    pub(super) transaction: NewTxTemplateTransaction,
    pub(super) entries: Vec<NewTxTemplateEntry>,
    #[builder(with = |metadata: impl serde::Serialize| -> Result<_, serde_json::Error> {
        serde_json::to_value(metadata)
    })]
    pub(super) metadata: Option<serde_json::Value>,
}

impl IntoEvents<TxTemplateEvent> for NewTxTemplate {
    type IdSource = FromCaller;

    fn into_events(
        self,
        builder: EntityEventsBuilder<TxTemplateEvent, FromCaller>,
    ) -> EntityEvents<TxTemplateEvent> {
        builder.initial_events(
            self.id,
            [TxTemplateEvent::Initialized {
                values: TxTemplateValues {
                    id: self.id,
                    version: 1,
                    code: self.code,
                    description: self.description,
                    params: self
                        .params
                        .map(|p| p.into_iter().map(|p| p.into()).collect()),
                    transaction: self.transaction.into(),
                    entries: self.entries.into_iter().map(|e| e.into()).collect(),
                    metadata: self.metadata,
                },
            }],
        )
    }
}

#[derive(Clone, Debug)]
pub struct NewTxTemplateEntry {
    entry_type: CelExpression,
    account_id: CelExpression,
    layer: CelExpression,
    direction: CelExpression,
    units: CelExpression,
    currency: CelExpression,
    description: Option<CelExpression>,
    metadata: Option<CelExpression>,
    condition: Option<CelExpression>,
}

#[bon::bon]
impl NewTxTemplateEntry {
    #[builder]
    #[allow(clippy::too_many_arguments)]
    #[instrument(name = "tx_template_entry.validate", skip_all, err(level = tracing::Level::WARN))]
    pub fn new(
        #[builder(into)] entry_type: String,
        #[builder(into)] account_id: String,
        #[builder(into)] layer: String,
        #[builder(into)] direction: String,
        #[builder(into)] units: String,
        #[builder(into)] currency: String,
        #[builder(into)] description: Option<String>,
        #[builder(into)] metadata: Option<String>,
        #[builder(into)] condition: Option<String>,
    ) -> Result<Self, CelParseRejection> {
        Ok(Self {
            entry_type: parse_expression(entry_type)?,
            account_id: parse_expression(account_id)?,
            layer: parse_expression(layer)?,
            direction: parse_expression(direction)?,
            units: parse_expression(units)?,
            currency: parse_expression(currency)?,
            description: parse_optional_expression(description)?,
            metadata: parse_optional_expression(metadata)?,
            condition: parse_optional_expression(condition)?,
        })
    }
}

impl From<NewTxTemplateEntry> for cala_types::tx_template::TxTemplateEntry {
    fn from(input: NewTxTemplateEntry) -> Self {
        cala_types::tx_template::TxTemplateEntry {
            entry_type: input.entry_type,
            account_id: input.account_id,
            layer: input.layer,
            direction: input.direction,
            units: input.units,
            currency: input.currency,
            description: input.description,
            metadata: input.metadata,
            condition: input.condition,
        }
    }
}

/// Contains the transaction-level details needed to create a `Transaction`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewTxTemplateTransaction {
    effective: CelExpression,
    journal_id: CelExpression,
    correlation_id: Option<CelExpression>,
    external_id: Option<CelExpression>,
    description: Option<CelExpression>,
    metadata: Option<CelExpression>,
}

#[bon::bon]
impl NewTxTemplateTransaction {
    #[builder]
    #[instrument(name = "tx_template_transaction.validate", skip_all, err(level = tracing::Level::WARN))]
    pub fn new(
        #[builder(into)] effective: String,
        #[builder(into)] journal_id: String,
        #[builder(into)] correlation_id: Option<String>,
        #[builder(into)] external_id: Option<String>,
        #[builder(into)] description: Option<String>,
        #[builder(into)] metadata: Option<String>,
    ) -> Result<Self, CelParseRejection> {
        Ok(Self {
            effective: parse_expression(effective)?,
            journal_id: parse_expression(journal_id)?,
            correlation_id: parse_optional_expression(correlation_id)?,
            external_id: parse_optional_expression(external_id)?,
            description: parse_optional_expression(description)?,
            metadata: parse_optional_expression(metadata)?,
        })
    }
}

impl From<NewTxTemplateTransaction> for cala_types::tx_template::TxTemplateTransaction {
    fn from(
        NewTxTemplateTransaction {
            effective,
            journal_id,
            correlation_id,
            external_id,
            description,
            metadata,
        }: NewTxTemplateTransaction,
    ) -> Self {
        cala_types::tx_template::TxTemplateTransaction {
            effective,
            journal_id,
            correlation_id,
            external_id,
            description,
            metadata,
        }
    }
}

#[instrument(name = "tx_template.validate_expression", skip(expr), fields(expression = %expr), err(level = tracing::Level::WARN))]
fn parse_expression(expr: String) -> Result<CelExpression, CelParseRejection> {
    CelExpression::try_from(expr)
}

#[instrument(name = "tx_template.validate_optional_expression", skip(expr), err(level = tracing::Level::WARN))]
fn parse_optional_expression(
    expr: Option<String>,
) -> Result<Option<CelExpression>, CelParseRejection> {
    expr.map(CelExpression::try_from).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn it_builds() {
        let journal_id = Uuid::now_v7();
        let entries = vec![NewTxTemplateEntry::builder()
            .entry_type("'TEST_DR'")
            .account_id("param.recipient")
            .layer("'Settled'")
            .direction("'Settled'")
            .units("1290")
            .currency("'BTC'")
            .metadata(r#"{"sender": param.sender}"#)
            .build()
            .unwrap()];
        let new_tx_template = NewTxTemplate::builder()
            .id(TxTemplateId::new())
            .code("CODE")
            .transaction(
                NewTxTemplateTransaction::builder()
                    .effective("date('2022-11-01')")
                    .journal_id(format!("uuid('{journal_id}')"))
                    .build()
                    .unwrap(),
            )
            .entries(entries)
            .build();
        assert_eq!(new_tx_template.description, None);
    }

    #[test]
    fn rejects_invalid_expressions() {
        let entry = NewTxTemplateEntry::builder()
            .entry_type("'TEST_DR'")
            .account_id("param.recipient")
            .layer("'Settled'")
            .direction("'Settled'")
            .units("1290 +")
            .currency("'BTC'")
            .build();
        assert!(matches!(entry, Err(CelParseRejection::ParseError(_))));

        let transaction = NewTxTemplateTransaction::builder()
            .effective("date('2022-11-01')")
            .journal_id("uuid(")
            .build();
        assert!(matches!(transaction, Err(CelParseRejection::ParseError(_))));
    }
}
