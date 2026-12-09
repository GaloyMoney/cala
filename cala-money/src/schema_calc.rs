//! JSON schemas for the calculation types (feature `json-schema`), written by
//! hand to match the serde forms in `serde_calc.rs`.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{
    Amount, AnnualRate, AnyRate, Currency, CurrencyCode, DayCount, Decimal, NonZeroAmount, Rate,
    Ratio, Rounding, RoundingSpec, Share, StaticCurrency, schema::units_schema as integer,
};

impl JsonSchema for Rounding {
    fn schema_name() -> Cow<'static, str> {
        "Rounding".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "enum": ["toward_zero", "away_from_zero", "half_away_from_zero"]
        })
    }
}

impl JsonSchema for RoundingSpec {
    fn schema_name() -> Cow<'static, str> {
        "RoundingSpec".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": {
                "exponent": { "type": "integer", "minimum": 0, "maximum": 38 },
                "rounding": generator.subschema_for::<Rounding>()
            },
            "required": ["exponent", "rounding"]
        })
    }
}

impl JsonSchema for Ratio {
    fn schema_name() -> Cow<'static, str> {
        "Ratio".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": { "num": integer(), "den": integer() },
            "required": ["num", "den"]
        })
    }
}

impl JsonSchema for Share {
    fn schema_name() -> Cow<'static, str> {
        "Share".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": { "num": integer(), "den": integer() },
            "required": ["num", "den"]
        })
    }
}

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> JsonSchema
    for Rate<Base, Quote, BSUB, QSUB>
{
    fn schema_name() -> Cow<'static, str> {
        "Rate".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": { "quote_units": integer(), "base_units": integer() },
            "required": ["quote_units", "base_units"]
        })
    }
}

impl JsonSchema for AnyRate {
    fn schema_name() -> Cow<'static, str> {
        "AnyRate".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": {
                "base": generator.subschema_for::<CurrencyCode>(),
                "quote": generator.subschema_for::<CurrencyCode>(),
                "num": integer(),
                "den": integer()
            },
            "required": ["base", "quote", "num", "den"]
        })
    }
}

impl JsonSchema for AnnualRate {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "AnnualRate".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Decimal::json_schema(generator)
    }
}

impl JsonSchema for DayCount {
    fn schema_name() -> Cow<'static, str> {
        "DayCount".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "enum": ["actual_365_fixed", "actual_360"]
        })
    }
}

impl<C: Currency, const SUB: u8> JsonSchema for NonZeroAmount<C, SUB> {
    fn inline_schema() -> bool {
        C::STATIC.is_some()
    }

    fn schema_name() -> Cow<'static, str> {
        "NonZeroAmount".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Amount::<C, SUB>::json_schema(generator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currencies::{Btc, Usd};

    #[cfg(all(feature = "serde", feature = "strum"))]
    #[test]
    fn rounding_text_forms_agree() {
        use strum::{IntoEnumIterator, VariantNames};
        let schema = schemars::schema_for!(Rounding);
        let names: Vec<&str> = schema
            .get("enum")
            .and_then(|e| e.as_array())
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap())
            .collect();
        assert_eq!(names, Rounding::VARIANTS);
        for (rounding, name) in Rounding::iter().zip(names) {
            assert_eq!(rounding.to_string(), name);
            assert_eq!(name.parse::<Rounding>().unwrap(), rounding);
            let json = serde_json::to_value(rounding).unwrap();
            assert_eq!(json, serde_json::json!(name));
            assert_eq!(serde_json::from_value::<Rounding>(json).unwrap(), rounding);
        }
    }

    #[test]
    fn schemas_match_the_serde_forms() {
        let spec = schemars::schema_for!(RoundingSpec);
        let props = spec.get("properties").unwrap();
        assert!(props.get("exponent").is_some());
        assert!(props.get("rounding").is_some());
        let rate = schemars::schema_for!(Rate<Btc, Usd>);
        let props = rate.get("properties").unwrap();
        assert!(props.get("quote_units").is_some());
        assert!(props.get("base_units").is_some());
        let any = schemars::schema_for!(AnyRate);
        let props = any.get("properties").unwrap();
        for field in ["base", "quote", "num", "den"] {
            assert!(props.get(field).is_some());
        }
        let day = schemars::schema_for!(DayCount);
        assert_eq!(day.get("type").and_then(|t| t.as_str()), Some("string"));
        let annual = schemars::schema_for!(AnnualRate);
        assert!(annual.get("pattern").is_some());
        let non_zero = schemars::schema_for!(NonZeroAmount<Usd>);
        assert_eq!(
            non_zero.get("pattern").and_then(|p| p.as_str()),
            Some("^\\d+$")
        );
    }
}
