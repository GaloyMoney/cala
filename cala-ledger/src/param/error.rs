use cel_interpreter::{CelConversionRejection, CelParseRejection, CelType};
use es_entity::errlanes;

use super::values::ParamDataType;

#[derive(Debug, errlanes::Rejection)]
pub enum ParamValueRejection {
    #[rejection(code = "PARAM_TYPE_MISMATCH")]
    #[error("Type mismatch: expected {:?}, got {:?}", expected, actual)]
    TypeMismatch {
        expected: ParamDataType,
        actual: CelType,
    },
    #[rejection(code = "PARAM_INVALID_UUID")]
    #[error("Could not parse {} as Uuid: {}", input, source)]
    InvalidUuid {
        input: String,
        #[source]
        source: uuid::Error,
    },
    #[rejection(code = "PARAM_INVALID_DECIMAL")]
    #[error("Could not parse {} as Decimal: {}", input, source)]
    InvalidDecimal {
        input: String,
        #[source]
        source: cala_money::ParseMoneyRejection,
    },
    #[rejection(code = "PARAM_INVALID_DATE")]
    #[error("Could not parse {} as Date: {}", input, source)]
    InvalidDate {
        input: String,
        #[source]
        source: chrono::ParseError,
    },
}

#[derive(Debug, errlanes::Rejection)]
#[rejection(code = "UNSUPPORTED_PARAM_TYPE")]
#[error("Unsupported parameter type: {0:?}")]
pub struct UnsupportedParamType(pub CelType);

#[derive(Debug, errlanes::Rejection)]
pub enum InvalidParamDefinition {
    #[error("{0}")]
    #[rejection(delegate, from)]
    Parse(CelParseRejection),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Evaluation(CelConversionRejection),
    #[error("Default expression does not match parameter type {specified:?}: {source}")]
    #[rejection(code = "CALA_PARAM_DEFAULT_TYPE_MISMATCH")]
    DefaultTypeMismatch {
        specified: ParamDataType,
        #[source]
        source: ParamValueRejection,
    },
}

/// Evaluating an omitted parameter's default and coercing it to its declared type.
#[derive(Debug, errlanes::Rejection)]
pub enum ParamDefaultRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    Evaluation(CelConversionRejection),
    #[error("{0}")]
    #[rejection(delegate, from)]
    Value(ParamValueRejection),
}
