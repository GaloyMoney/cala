//! JSON schemas for the money types (feature `json-schema`), written by hand to
//! match the serde forms in `serde_impls.rs`. They are inlined, so event
//! schemas show a decimal as a plain string schema.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{
    Amount, Currency, CurrencyCode, Decimal, DecimalAmount, SignedAmount, SignedDecimal,
    SignedDecimalAmount,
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

/// A plain string, under the definition name `Currency` that cala's event
/// schemas used before. No `enum` list of the table's codes: it would copy
/// every code into every event schema.
impl JsonSchema for CurrencyCode {
    fn schema_name() -> Cow<'static, str> {
        "Currency".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string"
        })
    }
}

/// An integer unit count: a JSON integer, or a string above 64 bits.
pub(crate) fn units_schema() -> Schema {
    json_schema!({
        "type": ["integer", "string"],
        "pattern": "^\\d+$",
        "minimum": 0
    })
}

/// A signed integer unit count: a JSON integer, or a string outside 64 bits.
fn signed_units_schema() -> Schema {
    json_schema!({
        "type": ["integer", "string"],
        "pattern": "^-?\\d+$"
    })
}

/// `{key: number, "currency": code}`: an amount with a runtime currency.
fn with_currency(key: &str, number: Schema, generator: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "object",
        "properties": {
            key: number,
            "currency": generator.subschema_for::<CurrencyCode>()
        },
        "required": [key, "currency"]
    })
}

// One implementation for every currency, as for serde. With a static
// currency the schema is the number alone and is inlined; with a runtime one
// it is the object, under its own name.

impl<C: Currency, const SUB: u8> JsonSchema for Amount<C, SUB> {
    fn inline_schema() -> bool {
        C::STATIC.is_some()
    }

    fn schema_name() -> Cow<'static, str> {
        match C::STATIC {
            Some(_) => "Amount".into(),
            None => "AnyUnitAmount".into(),
        }
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        match C::STATIC {
            Some(_) => units_schema(),
            None => with_currency("units", units_schema(), generator),
        }
    }
}

impl<C: Currency, const SUB: u8> JsonSchema for SignedAmount<C, SUB> {
    fn inline_schema() -> bool {
        C::STATIC.is_some()
    }

    fn schema_name() -> Cow<'static, str> {
        match C::STATIC {
            Some(_) => "SignedAmount".into(),
            None => "AnySignedUnitAmount".into(),
        }
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        match C::STATIC {
            Some(_) => signed_units_schema(),
            None => with_currency("units", signed_units_schema(), generator),
        }
    }
}

impl<C: Currency> JsonSchema for DecimalAmount<C> {
    fn inline_schema() -> bool {
        C::STATIC.is_some()
    }

    fn schema_name() -> Cow<'static, str> {
        match C::STATIC {
            Some(_) => "DecimalAmount".into(),
            None => "AnyAmount".into(),
        }
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        match C::STATIC {
            Some(_) => Decimal::json_schema(generator),
            None => {
                let value = generator.subschema_for::<Decimal>();
                with_currency("value", value, generator)
            }
        }
    }
}

impl<C: Currency> JsonSchema for SignedDecimalAmount<C> {
    fn inline_schema() -> bool {
        C::STATIC.is_some()
    }

    fn schema_name() -> Cow<'static, str> {
        match C::STATIC {
            Some(_) => "SignedDecimalAmount".into(),
            None => "AnySignedAmount".into(),
        }
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        match C::STATIC {
            Some(_) => SignedDecimal::json_schema(generator),
            None => {
                let value = generator.subschema_for::<SignedDecimal>();
                with_currency("value", value, generator)
            }
        }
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
        let any = schemars::schema_for!(crate::AnyAmount);
        let props = any.get("properties").unwrap();
        assert!(props.get("value").is_some());
        assert!(props.get("units").is_none());
        assert!(props.get("currency").is_some());

        // A static amount is the integer itself; a runtime one is an object.
        let fixed = schemars::schema_for!(Amount<crate::currencies::Usd>);
        assert_eq!(
            fixed.get("type"),
            Some(&serde_json::json!(["integer", "string"]))
        );
        let runtime = schemars::schema_for!(Amount<crate::AnyCurrency>);
        let props = runtime.get("properties").unwrap();
        assert_eq!(
            props.get("units").and_then(|u| u.get("type")),
            Some(&serde_json::json!(["integer", "string"]))
        );
        assert!(props.get("currency").is_some());
        let signed = schemars::schema_for!(SignedAmount<crate::AnyCurrency>);
        assert!(signed.get("properties").unwrap().get("units").is_some());
    }

    #[test]
    fn currency_is_a_plain_string() {
        let currency = schemars::schema_for!(CurrencyCode);
        assert_eq!(
            currency.get("type").and_then(|t| t.as_str()),
            Some("string")
        );
        assert!(currency.get("pattern").is_none());
        assert!(currency.get("enum").is_none());
    }
}
