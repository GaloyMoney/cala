use cel_interpreter::{CelExpression, CelType, CelValue};
use serde::{Deserialize, Serialize};

use super::error::{ParamValueRejection, UnsupportedParamType};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ParamDefinition {
    pub name: String,
    pub r#type: ParamDataType,
    pub default: Option<CelExpression>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum ParamDataType {
    String,
    Integer,
    Decimal,
    Boolean,
    Uuid,
    Date,
    Timestamp,
    Json,
}

impl ParamDataType {
    pub fn coerce_value(&self, value: CelValue) -> Result<CelValue, ParamValueRejection> {
        use cel_interpreter::CelType::*;
        match (self, value) {
            // Coercions
            (ParamDataType::Date, CelValue::Timestamp(ts)) => Ok(CelValue::Date(ts.date_naive())),
            (ParamDataType::Uuid, CelValue::String(s)) => {
                let uuid = s.parse().map_err(|e| ParamValueRejection::InvalidUuid {
                    input: s.to_string(),
                    source: e,
                })?;
                Ok(CelValue::Uuid(uuid))
            }
            (ParamDataType::Decimal, CelValue::String(s)) => {
                let decimal = s.parse().map_err(|e| ParamValueRejection::InvalidDecimal {
                    input: s.to_string(),
                    source: e,
                })?;
                Ok(CelValue::Decimal(decimal))
            }
            (ParamDataType::Date, CelValue::String(s)) => {
                let date = s.parse().map_err(|e| ParamValueRejection::InvalidDate {
                    input: s.to_string(),
                    source: e,
                })?;
                Ok(CelValue::Date(date))
            }
            (_, value) => match CelType::from(&value) {
                UInt if *self == ParamDataType::Integer => Ok(value),
                Int if *self == ParamDataType::Integer => Ok(value),
                String if *self == ParamDataType::String => Ok(value),
                Map if *self == ParamDataType::Json => Ok(value),
                Date if *self == ParamDataType::Date => Ok(value),
                Timestamp if *self == ParamDataType::Timestamp => Ok(value),
                Uuid if *self == ParamDataType::Uuid => Ok(value),
                Decimal if *self == ParamDataType::Decimal => Ok(value),
                Bool if *self == ParamDataType::Boolean => Ok(value),
                actual => Err(ParamValueRejection::TypeMismatch {
                    expected: self.clone(),
                    actual,
                }),
            },
        }
    }
}

impl TryFrom<&CelValue> for ParamDataType {
    type Error = UnsupportedParamType;

    fn try_from(value: &CelValue) -> Result<Self, Self::Error> {
        use cel_interpreter::CelType::*;
        match CelType::from(value) {
            Int => Ok(ParamDataType::Integer),
            String => Ok(ParamDataType::String),
            Map => Ok(ParamDataType::Json),
            Date => Ok(ParamDataType::Date),
            Uuid => Ok(ParamDataType::Uuid),
            Decimal => Ok(ParamDataType::Decimal),
            Bool => Ok(ParamDataType::Boolean),
            _ => Err(UnsupportedParamType(CelType::from(value))),
        }
    }
}
