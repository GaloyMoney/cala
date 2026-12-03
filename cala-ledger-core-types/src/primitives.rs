use serde::{Deserialize, Serialize};

use cel_interpreter::{CelResult, CelType, CelValue, ExternalTypeCoercion};

es_entity::entity_id! { AccountId }
impl From<AccountId> for cel_interpreter::CelValue {
    fn from(id: AccountId) -> Self {
        cel_interpreter::CelValue::Uuid(id.0)
    }
}
es_entity::entity_id! { AccountSetId }
impl From<AccountSetId> for cel_interpreter::CelValue {
    fn from(id: AccountSetId) -> Self {
        cel_interpreter::CelValue::Uuid(id.0)
    }
}
es_entity::entity_id! { JournalId }
impl From<JournalId> for cel_interpreter::CelValue {
    fn from(id: JournalId) -> Self {
        cel_interpreter::CelValue::Uuid(id.0)
    }
}
es_entity::entity_id! { TxTemplateId }
impl From<TxTemplateId> for cel_interpreter::CelValue {
    fn from(id: TxTemplateId) -> Self {
        cel_interpreter::CelValue::Uuid(id.0)
    }
}
es_entity::entity_id! { TransactionId }
impl From<TransactionId> for cel_interpreter::CelValue {
    fn from(id: TransactionId) -> Self {
        cel_interpreter::CelValue::Uuid(id.0)
    }
}
es_entity::entity_id! { EntryId }
impl From<EntryId> for cel_interpreter::CelValue {
    fn from(id: EntryId) -> Self {
        cel_interpreter::CelValue::Uuid(id.0)
    }
}
es_entity::entity_id! { CalculationId }
impl From<CalculationId> for cel_interpreter::CelValue {
    fn from(id: CalculationId) -> Self {
        cel_interpreter::CelValue::Uuid(id.0)
    }
}
es_entity::entity_id! { VelocityLimitId }
es_entity::entity_id! { VelocityControlId }

pub type BalanceId = (JournalId, AccountId, Currency);
impl From<&AccountSetId> for AccountId {
    fn from(id: &AccountSetId) -> Self {
        Self(id.0)
    }
}
impl From<AccountSetId> for AccountId {
    fn from(id: AccountSetId) -> Self {
        Self(id.0)
    }
}

#[derive(
    Default,
    Debug,
    Serialize,
    Deserialize,
    Clone,
    Copy,
    PartialEq,
    Eq,
    sqlx::Type,
    strum::Display,
    strum::EnumString,
)]
#[sqlx(type_name = "DebitOrCredit", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum DebitOrCredit {
    Debit,
    #[default]
    Credit,
}

impl TryFrom<CelResult<'_>> for DebitOrCredit {
    type Error = ExternalTypeCoercion;

    fn try_from(CelResult { expr, val }: CelResult) -> Result<Self, Self::Error> {
        match val {
            CelValue::String(v) if v.as_ref() == "DEBIT" => Ok(DebitOrCredit::Debit),
            CelValue::String(v) if v.as_ref() == "CREDIT" => Ok(DebitOrCredit::Credit),
            v => Err(ExternalTypeCoercion(
                format!("{expr:?}"),
                CelType::from(&v),
                "DebitOrCredit",
            )),
        }
    }
}

impl From<DebitOrCredit> for CelValue {
    fn from(v: DebitOrCredit) -> Self {
        match v {
            DebitOrCredit::Debit => "DEBIT".into(),
            DebitOrCredit::Credit => "CREDIT".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceRollup {
    /// Rolled up inside every posting to a member account, under an
    /// exclusive lock per (journal, set, currency).
    Synchronous,
    /// Skipped at posting time; refreshed by recalculating the sets
    /// returned from `list_eventually_consistent_ids`.
    EventuallyConsistent,
}

#[derive(Default, Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "Status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Status {
    #[default]
    Active,
    Locked,
}

#[derive(Default, Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(type_name = "Layer", rename_all = "snake_case")]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Layer {
    #[default]
    Settled,
    Pending,
    Encumbrance,
}

#[derive(es_entity::errlanes::Rejection, Debug)]
pub enum ParseLayerError {
    #[rejection(code = "CALA_UNKNOWN_LAYER")]
    #[error("CalaCoreTypeError - UnknownLayer: {0:?}")]
    UnknownLayer(String),
}

impl TryFrom<CelResult<'_>> for Layer {
    type Error = ExternalTypeCoercion;

    fn try_from(CelResult { expr, val }: CelResult) -> Result<Self, Self::Error> {
        match val {
            CelValue::String(v) if v.as_ref() == "SETTLED" => Ok(Layer::Settled),
            CelValue::String(v) if v.as_ref() == "PENDING" => Ok(Layer::Pending),
            CelValue::String(v) if v.as_ref() == "ENCUMBRANCE" => Ok(Layer::Encumbrance),
            v => Err(ExternalTypeCoercion(
                format!("{expr:?}"),
                CelType::from(&v),
                "Layer",
            )),
        }
    }
}

impl From<Layer> for CelValue {
    fn from(l: Layer) -> Self {
        match l {
            Layer::Settled => "SETTLED".into(),
            Layer::Pending => "PENDING".into(),
            Layer::Encumbrance => "ENCUMBRANCE".into(),
        }
    }
}

/// A currency code. Any well-formed code (3 to 8 ASCII uppercase letters or
/// digits) is accepted. The CEL conversions live in `cel-interpreter`.
pub type Currency = cala_money::CurrencyCode;

#[cfg(test)]
mod tests {
    use super::{Currency, DebitOrCredit, Layer};
    use cala_money::ParseMoneyRejection;
    use cel_interpreter::{
        CelContext, CelConversionRejection, CelExecutionError, CelExpression, ExternalParseError,
    };
    use es_entity::errlanes::{Level, Rejection};
    use std::error::Error;

    #[test]
    fn currency_constants() {
        assert_eq!(Currency::USD, "USD".parse().unwrap());
        assert_eq!(Currency::BTC, "BTC".parse().unwrap());
    }

    #[test]
    fn every_target_returns_the_same_evaluation_failure() {
        let context = CelContext::new();
        let expression: CelExpression = "missing_variable".parse().unwrap();
        let results: [Result<(), CelConversionRejection>; 5] = [
            expression.try_evaluate::<bool>(&context).map(|_| ()),
            expression.try_evaluate::<Layer>(&context).map(|_| ()),
            expression
                .try_evaluate::<DebitOrCredit>(&context)
                .map(|_| ()),
            expression.try_evaluate::<Currency>(&context).map(|_| ()),
            expression
                .try_evaluate::<serde_json::Value>(&context)
                .map(|_| ()),
        ];
        for result in results {
            let error = result.unwrap_err();
            assert_eq!(<&str>::from(error.code()), "CEL_UNKNOWN_IDENTIFIER");
            assert_eq!(error.level(), Level::Warn);
            assert!(error.source().unwrap().is::<CelExecutionError>());
            assert!(matches!(
                error,
                CelConversionRejection::UnknownIdent { expression, .. }
                    if expression == "missing_variable"
            ));
        }
    }

    #[test]
    fn external_targets_share_conversion_contract_and_preserve_sources() {
        let context = CelContext::new();
        // Any well-formed code is a currency now, so the invalid input is a
        // malformed one.
        let expression: CelExpression = "'invalid'".parse().unwrap();
        let currency: Result<Currency, CelConversionRejection> = expression.try_evaluate(&context);
        let error = currency.unwrap_err();
        assert_eq!(<&str>::from(error.code()), "CEL_EXTERNAL_PARSE_ERROR");
        assert_eq!(error.level(), Level::Warn);
        assert!(error
            .source()
            .unwrap()
            .source()
            .unwrap()
            .is::<ParseMoneyRejection>());
        assert!(matches!(
            &error,
            CelConversionRejection::ExternalParse(ExternalParseError {
                type_name: "currency",
                ..
            })
        ));
        let direct = Currency::try_from(cel_interpreter::CelResult {
            expr: "'invalid'",
            val: cel_interpreter::CelValue::from("invalid"),
        })
        .unwrap_err();
        assert_eq!(error.to_string(), direct.to_string());
        let layer: Result<Layer, CelConversionRejection> = expression.try_evaluate(&context);
        assert!(matches!(
            layer,
            Err(CelConversionRejection::ExternalTypeCoercion(_))
        ));
    }
}
