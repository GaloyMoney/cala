//! JSON schemas for numbers, quantities and money (feature `json-schema`),
//! written by hand to match the serde forms in `serde_impls.rs`. Numbers are
//! inlined, so event schemas show a decimal as a plain string schema.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{
    AnyScale, AtScale, CurrencyCode, FixedPoint, NumberWire, Quantity, Sign, SubUnitScale,
    UnitScale, UnitWire,
};

impl<S: Sign> JsonSchema for FixedPoint<AnyScale, S> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        if S::SIGNED {
            "SignedDecimal".into()
        } else {
            "Decimal".into()
        }
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        if S::SIGNED {
            json_schema!({
                "type": ["string", "integer"],
                "pattern": "^-?\\d+(\\.\\d+)?$"
            })
        } else {
            json_schema!({
                "type": ["string", "integer"],
                "pattern": "^\\d+(\\.\\d+)?$",
                "minimum": 0
            })
        }
    }
}

/// The decimal text of a number whose scale is fixed by its type or its
/// unit: a string only.
fn fixed_schema<S: Sign>() -> Schema {
    if S::SIGNED {
        json_schema!({
            "type": "string",
            "pattern": "^-?\\d+(\\.\\d+)?$"
        })
    } else {
        json_schema!({
            "type": "string",
            "pattern": "^\\d+(\\.\\d+)?$"
        })
    }
}

fn fixed_name<S: Sign>() -> Cow<'static, str> {
    if S::SIGNED {
        "SignedFixedDecimal".into()
    } else {
        "FixedDecimal".into()
    }
}

impl<const N: i8, S: Sign> JsonSchema for FixedPoint<AtScale<N>, S> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        fixed_name::<S>()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        fixed_schema::<S>()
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

/// An integer count: a JSON integer, or a string above 64 bits.
pub(crate) fn units_schema() -> Schema {
    json_schema!({
        "type": ["integer", "string"],
        "pattern": "^\\d+$",
        "minimum": 0
    })
}

impl<const X: u8, S: Sign> JsonSchema for FixedPoint<SubUnitScale<X>, S> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        fixed_name::<S>()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        fixed_schema::<S>()
    }
}

impl<S: Sign> JsonSchema for FixedPoint<UnitScale, S> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        fixed_name::<S>()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        fixed_schema::<S>()
    }
}

// One implementation for every unit, as for serde: the object `Money_*` for
// a currency, `Rate_*` for two, and `Quantity_<unit>_*` for a unit written
// as its name.

impl<U: UnitWire, N: JsonSchema + NumberWire> JsonSchema for Quantity<U, N> {
    fn schema_name() -> Cow<'static, str> {
        match U::CODES {
            0 => format!("Quantity_{}_{}", U::NAME, N::schema_name()).into(),
            2 => format!("Rate_{}", N::schema_name()).into(),
            _ => format!("Money_{}", N::schema_name()).into(),
        }
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        match U::CODES {
            0 => json_schema!({
                "type": "object",
                "properties": {
                    "number": generator.subschema_for::<N>(),
                    "unit": { "type": "string", "const": U::NAME }
                },
                "required": ["number", "unit"]
            }),
            2 => json_schema!({
                "type": "object",
                "properties": {
                    "number": generator.subschema_for::<N>(),
                    "unit": {
                        "type": "object",
                        "properties": {
                            "quote": generator.subschema_for::<CurrencyCode>(),
                            "base": generator.subschema_for::<CurrencyCode>()
                        },
                        "required": ["quote", "base"]
                    }
                },
                "required": ["number", "unit"]
            }),
            _ => json_schema!({
                "type": "object",
                "properties": {
                    "number": generator.subschema_for::<N>(),
                    "unit": generator.subschema_for::<CurrencyCode>(),
                    "currency": generator.subschema_for::<crate::CurrencyInfo>()
                },
                "required": ["number", "unit"]
            }),
        }
    }
}

/// A standalone currency: `{"code", "minor_units_per_major", "is_iso"}`, all
/// required.
impl JsonSchema for crate::CurrencyInfo {
    fn schema_name() -> Cow<'static, str> {
        "CurrencyInfo".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": {
                "code": generator.subschema_for::<CurrencyCode>(),
                "minor_units_per_major": units_schema(),
                "is_iso": { "type": "boolean" }
            },
            "required": ["code", "minor_units_per_major", "is_iso"]
        })
    }
}
