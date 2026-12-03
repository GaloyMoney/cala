//! JSON schemas for the money types (feature `json-schema`), written by hand to
//! match the serde forms in `serde_impls.rs`. They are inlined, as
//! `rust_decimal`'s schema was.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{
    Amount, AnyAmount, AnySignedAmount, CurrencyCode, Decimal, DecimalAmount, SignedAmount,
    SignedDecimal, SignedDecimalAmount, StaticCurrency,
};

impl JsonSchema for Decimal {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "Decimal".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": ["string", "integer"],
            "pattern": "^\\d+(\\.\\d+)?$",
            "minimum": 0
        })
    }
}

impl JsonSchema for SignedDecimal {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "SignedDecimal".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": ["string", "integer"],
            "pattern": "^-?\\d+(\\.\\d+)?$"
        })
    }
}

impl JsonSchema for CurrencyCode {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "CurrencyCode".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": "^[A-Z0-9]{3,8}$"
        })
    }
}

impl<C: StaticCurrency, const SUB: u8> JsonSchema for Amount<C, SUB> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "Amount".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": ["string", "integer"],
            "pattern": "^\\d+$",
            "minimum": 0
        })
    }
}

impl<C: StaticCurrency, const SUB: u8> JsonSchema for SignedAmount<C, SUB> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "SignedAmount".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": ["string", "integer"],
            "pattern": "^-?\\d+$"
        })
    }
}

impl<C: StaticCurrency> JsonSchema for DecimalAmount<C> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "DecimalAmount".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Decimal::json_schema(generator)
    }
}

impl<C: StaticCurrency> JsonSchema for SignedDecimalAmount<C> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "SignedDecimalAmount".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        SignedDecimal::json_schema(generator)
    }
}

impl JsonSchema for AnyAmount {
    fn schema_name() -> Cow<'static, str> {
        "AnyAmount".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": {
                "units": generator.subschema_for::<Decimal>(),
                "currency": generator.subschema_for::<CurrencyCode>()
            },
            "required": ["units", "currency"]
        })
    }
}

impl JsonSchema for AnySignedAmount {
    fn schema_name() -> Cow<'static, str> {
        "AnySignedAmount".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": {
                "units": generator.subschema_for::<SignedDecimal>(),
                "currency": generator.subschema_for::<CurrencyCode>()
            },
            "required": ["units", "currency"]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemas_match_the_serde_forms() {
        let decimal = schemars::schema_for!(SignedDecimal);
        assert_eq!(
            decimal.get("pattern").and_then(|p| p.as_str()),
            Some("^-?\\d+(\\.\\d+)?$")
        );
        let any = schemars::schema_for!(AnyAmount);
        let props = any.get("properties").unwrap();
        assert!(props.get("units").is_some());
        assert!(props.get("currency").is_some());
    }
}
