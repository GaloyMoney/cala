use cel_interpreter::{CelExpression, CelParseRejection};
use serde::{Deserialize, Serialize};
use tracing::instrument;

use es_entity::*;

use super::values::*;
pub use crate::dimension::NewPartitionKey;
pub use crate::param::definition::*;
pub use crate::primitives::*;

#[derive(EsEvent, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
#[es_event(id = "VelocityLimitId", event_context = false)]
pub enum VelocityLimitEvent {
    Initialized { values: VelocityLimitValues },
}

#[derive(EsEntity)]
pub struct VelocityLimit {
    pub id: VelocityLimitId,
    values: VelocityLimitValues,
    events: EntityEvents<VelocityLimitEvent>,
}

impl VelocityLimit {
    pub fn id(&self) -> VelocityLimitId {
        self.values.id
    }

    pub fn into_values(self) -> VelocityLimitValues {
        self.values
    }

    pub fn values(&self) -> &VelocityLimitValues {
        &self.values
    }
}

impl TryFromEvents<VelocityLimitEvent> for VelocityLimit {
    fn try_from_events(
        events: EntityEvents<VelocityLimitEvent>,
    ) -> Result<Self, EntityHydrationError> {
        let mut hydrator = VelocityLimit::hydrator();
        for event in events.iter_all() {
            match event {
                VelocityLimitEvent::Initialized { values } => {
                    hydrator.id(values.id).values(values.clone());
                }
            }
        }
        hydrator.build(events)
    }
}

/// Representation of a ***new*** velocity limit entity with required/optional properties and a builder.
#[derive(Debug)]
pub struct NewVelocityLimit {
    pub(super) id: VelocityLimitId,
    pub(super) name: String,
    description: String,
    window: Vec<NewPartitionKey>,
    condition: Option<CelExpression>,
    currency: Option<Currency>,
    params: Option<Vec<NewParamDefinition>>,
    limit: NewLimit,
}

#[bon::bon]
impl NewVelocityLimit {
    #[builder]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        #[builder(into)] id: VelocityLimitId,
        #[builder(into)] name: String,
        #[builder(into)] description: String,
        window: Vec<NewPartitionKey>,
        #[builder(into)] condition: Option<String>,
        #[builder(into)] currency: Option<Currency>,
        params: Option<Vec<NewParamDefinition>>,
        limit: NewLimit,
    ) -> Result<Self, CelParseRejection> {
        let condition = parse_optional_expression(condition)?;
        Ok(Self {
            id,
            name,
            description,
            window,
            condition,
            currency,
            params,
            limit,
        })
    }
}

impl IntoEvents<VelocityLimitEvent> for NewVelocityLimit {
    type IdSource = FromCaller;

    fn into_events(
        self,
        builder: EntityEventsBuilder<VelocityLimitEvent, FromCaller>,
    ) -> EntityEvents<VelocityLimitEvent> {
        let limit = self.limit;
        builder.initial_events(
            self.id,
            [VelocityLimitEvent::Initialized {
                values: VelocityLimitValues {
                    id: self.id,
                    name: self.name,
                    description: self.description,
                    currency: self.currency,
                    window: self.window.into_iter().map(PartitionKey::from).collect(),
                    condition: self.condition,
                    params: self
                        .params
                        .map(|params| params.into_iter().map(ParamDefinition::from).collect()),
                    limit: Limit {
                        timestamp_source: limit.timestamp_source,
                        balance: limit
                            .balance
                            .into_iter()
                            .map(|input| BalanceLimit {
                                limit_type: input.limit_type,
                                layer: input.layer,
                                amount: input.amount,
                                enforcement_direction: input.enforcement_direction,
                                start: input.start,
                                end: input.end,
                            })
                            .collect(),
                    },
                },
            }],
        )
    }
}

#[derive(Clone, Debug)]
pub struct NewLimit {
    timestamp_source: Option<CelExpression>,
    balance: Vec<NewBalanceLimit>,
}

#[bon::bon]
impl NewLimit {
    #[builder]
    pub fn new(
        #[builder(into)] timestamp_source: Option<String>,
        balance: Vec<NewBalanceLimit>,
    ) -> Result<Self, CelParseRejection> {
        let timestamp_source = parse_optional_expression(timestamp_source)?;
        Ok(Self {
            timestamp_source,
            balance,
        })
    }
}

#[derive(Clone, Debug)]
pub struct NewBalanceLimit {
    limit_type: BalanceLimitType,
    layer: CelExpression,
    amount: CelExpression,
    enforcement_direction: CelExpression,
    start: CelExpression,
    end: Option<CelExpression>,
}

#[bon::bon]
impl NewBalanceLimit {
    #[builder]
    pub fn new(
        #[builder(into, default)] limit_type: BalanceLimitType,
        #[builder(into)] layer: String,
        #[builder(into)] amount: String,
        #[builder(into)] enforcement_direction: String,
        #[builder(into)] start: String,
        #[builder(into)] end: Option<String>,
    ) -> Result<Self, CelParseRejection> {
        Ok(Self {
            limit_type,
            layer: parse_expression(layer)?,
            amount: parse_expression(amount)?,
            enforcement_direction: parse_expression(enforcement_direction)?,
            start: parse_expression(start)?,
            end: parse_optional_expression(end)?,
        })
    }
}

impl<S: new_balance_limit_builder::State> NewBalanceLimitBuilder<S> {
    pub fn always_active(self) -> NewBalanceLimitBuilder<new_balance_limit_builder::SetStart<S>>
    where
        S::Start: new_balance_limit_builder::IsUnset,
    {
        self.start("timestamp('1970-01-01T00:00:00Z')")
    }
}

#[instrument(name = "velocity_limit.validate_expression", skip(expr), fields(expression = %expr), err(level = tracing::Level::WARN))]
fn parse_expression(expr: String) -> Result<CelExpression, CelParseRejection> {
    CelExpression::try_from(expr)
}

#[instrument(name = "velocity_limit.validate_optional_expression", skip(expr), err(level = tracing::Level::WARN))]
fn parse_optional_expression(
    expr: Option<String>,
) -> Result<Option<CelExpression>, CelParseRejection> {
    expr.map(CelExpression::try_from).transpose()
}
