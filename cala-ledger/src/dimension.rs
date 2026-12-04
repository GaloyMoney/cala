use cala_types::dimension::PartitionKey;
use cel_interpreter::{CelExpression, CelParseRejection};
use tracing::instrument;

#[derive(Clone, Debug)]
pub struct NewPartitionKey {
    pub(crate) alias: String,
    pub(crate) value: CelExpression,
}

#[bon::bon]
impl NewPartitionKey {
    #[builder]
    pub fn new(
        #[builder(into)] alias: String,
        #[builder(into)] value: String,
    ) -> Result<Self, CelParseRejection> {
        let value = parse_expression(value)?;
        Ok(Self { alias, value })
    }
}

impl From<NewPartitionKey> for PartitionKey {
    fn from(NewPartitionKey { alias, value }: NewPartitionKey) -> Self {
        PartitionKey { alias, value }
    }
}

#[instrument(name = "velocity_limit.validate_expression", skip(expr), fields(expression = %expr), err(level = tracing::Level::WARN))]
fn parse_expression(expr: String) -> Result<CelExpression, CelParseRejection> {
    CelExpression::try_from(expr)
}
