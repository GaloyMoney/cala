use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::error::ScaleCeilingOutOfRange;
use crate::primitives::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AccountValues {
    pub id: AccountId,
    pub version: u32,
    pub code: String,
    pub name: String,
    pub normal_balance_type: DebitOrCredit,
    pub status: Status,
    pub external_id: Option<String>,
    pub description: Option<String>,
    pub metadata: Option<serde_json::Value>,
    pub config: AccountConfig,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AccountConfig {
    pub is_account_set: bool,
    pub eventually_consistent: bool,
    /// Per-currency overrides of the finest scale the account accepts.
    #[serde(default, skip_serializing_if = "ScaleCeilings::is_empty")]
    pub scale_ceilings: ScaleCeilings,
}

/// The finest scale an account accepts, per currency (the account scale
/// ceiling). A currency with no override uses its minor scale: cents for
/// USD. An entry with a non-zero digit finer than the ceiling is rejected at
/// posting; a coarser entry is accepted.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(transparent)]
pub struct ScaleCeilings(BTreeMap<Currency, i8>);

impl ScaleCeilings {
    /// The finest and coarsest ceilings: the scale range of a stored value.
    pub const MIN: i8 = -38;
    pub const MAX: i8 = 38;

    /// These overrides with `currency` set to `scale`.
    pub fn with(mut self, currency: Currency, scale: i8) -> Result<Self, ScaleCeilingOutOfRange> {
        self.set(currency, Some(scale))?;
        Ok(self)
    }

    /// Sets (`Some`) or removes (`None`) the override for `currency`.
    fn set(&mut self, currency: Currency, scale: Option<i8>) -> Result<(), ScaleCeilingOutOfRange> {
        match scale {
            Some(scale) if !(Self::MIN..=Self::MAX).contains(&scale) => {
                Err(ScaleCeilingOutOfRange { currency, scale })
            }
            Some(scale) => {
                self.0.insert(currency, scale);
                Ok(())
            }
            None => {
                self.0.remove(&currency);
                Ok(())
            }
        }
    }

    /// The override for `currency`, if any.
    pub fn get(&self, currency: Currency) -> Option<i8> {
        self.0.get(&currency).copied()
    }

    /// The ceiling in force for `currency`: its override, else its natural
    /// scale.
    pub fn ceiling(&self, currency: Currency) -> i8 {
        self.get(currency)
            .unwrap_or_else(|| cala_units::Scale::scale(cala_units::Unit::natural_scale(currency)))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ceilings_default_to_the_minor_scale_and_reject_out_of_range() {
        let ceilings = ScaleCeilings::default();
        assert_eq!(ceilings.ceiling(Currency::USD), 2);
        let ceilings = ceilings.with(Currency::USD, 6).unwrap();
        assert_eq!(ceilings.ceiling(Currency::USD), 6);
        assert_eq!(ceilings.ceiling(Currency::BTC), 8);
        assert!(ceilings.clone().with(Currency::USD, 39).is_err());
        let json = serde_json::to_value(&ceilings).unwrap();
        assert_eq!(json, serde_json::json!({ "USD": 6 }));
        let back: ScaleCeilings = serde_json::from_value(json).unwrap();
        assert_eq!(back, ceilings);
    }

    #[test]
    fn empty_ceilings_are_omitted_from_the_config() {
        let json = serde_json::to_value(AccountConfig::default()).unwrap();
        assert!(json.get("scale_ceilings").is_none());
        let back: AccountConfig = serde_json::from_value(
            serde_json::json!({ "is_account_set": false, "eventually_consistent": false }),
        )
        .unwrap();
        assert!(back.scale_ceilings.is_empty());
    }
}
