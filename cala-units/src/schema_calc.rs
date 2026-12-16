//! JSON schemas for the calculation types (feature `json-schema`), written by
//! hand to match the serde forms in `serde_calc.rs`.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{
    AccrualScale, AnnualRate, Currency, DayCount, Decimal, FixedPoint, InterestAccrual, Money,
    NonZero, Quantity, Rounding, RoundingSpec, Scale, Sign, Unit,
};

impl JsonSchema for Rounding {
    fn schema_name() -> Cow<'static, str> {
        "Rounding".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "enum": ["toward_zero", "away_from_zero", "half_away_from_zero", "ceiling", "floor"]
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
                "scale": { "type": "integer", "minimum": -38, "maximum": 38 },
                "rounding": generator.subschema_for::<Rounding>()
            },
            "required": ["scale", "rounding"]
        })
    }
}

impl JsonSchema for AnnualRate {
    fn schema_name() -> Cow<'static, str> {
        "AnnualRate".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": {
                "percent": <Decimal as JsonSchema>::json_schema(generator),
                "day_count": generator.subschema_for::<DayCount>()
            },
            "required": ["percent", "day_count"]
        })
    }
}

impl JsonSchema for DayCount {
    fn schema_name() -> Cow<'static, str> {
        "DayCount".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "enum": ["actual_365_fixed", "actual_360", "actual_actual_isda"]
        })
    }
}

impl<C: Currency, Sc: AccrualScale> JsonSchema for InterestAccrual<C, Sc>
where
    Money<C, FixedPoint<Sc>>: JsonSchema,
{
    fn inline_schema() -> bool {
        <Money<C, FixedPoint<Sc>>>::inline_schema()
    }

    fn schema_name() -> Cow<'static, str> {
        <Money<C, FixedPoint<Sc>>>::schema_name()
    }

    fn schema_id() -> Cow<'static, str> {
        <Money<C, FixedPoint<Sc>>>::schema_id()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        <Money<C, FixedPoint<Sc>>>::json_schema(generator)
    }
}

impl<U: Unit, Sc: Scale, S: Sign> JsonSchema for NonZero<Quantity<U, FixedPoint<Sc, S>>>
where
    Quantity<U, FixedPoint<Sc, S>>: JsonSchema,
{
    fn inline_schema() -> bool {
        <Quantity<U, FixedPoint<Sc, S>>>::inline_schema()
    }

    fn schema_name() -> Cow<'static, str> {
        format!(
            "NonZero_{}",
            <Quantity<U, FixedPoint<Sc, S>>>::schema_name()
        )
        .into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        <Quantity<U, FixedPoint<Sc, S>>>::json_schema(generator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AnyCurrency, AnyScale, AtScale, Rate, SubUnitScale,
        currencies::{Btc, Usd},
    };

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
        assert!(props.get("scale").is_some());
        assert!(props.get("rounding").is_some());
        // A rate is its number and its unit, static or runtime.
        let rate = schemars::schema_for!(Rate<Usd, Btc, crate::DecimalAt<18>>);
        let props = rate.get("properties").unwrap();
        for field in ["number", "unit"] {
            assert!(props.get(field).is_some());
        }
        let any = schemars::schema_for!(Rate<AnyCurrency, AnyCurrency, crate::Decimal>);
        let props = any.get("properties").unwrap();
        for field in ["number", "unit"] {
            assert!(props.get(field).is_some());
        }
        // Money is its number and its unit: the currency facts are not in it.
        let minor = schemars::schema_for!(Money<AnyCurrency>);
        let props = minor.get("properties").unwrap();
        for field in ["number", "unit"] {
            assert!(props.get(field).is_some());
        }
        assert!(props.get("currency").is_none());
        let explicit = schemars::schema_for!(Money<AnyCurrency, crate::DecimalAt<2>>);
        let props = explicit.get("properties").unwrap();
        for field in ["number", "unit"] {
            assert!(props.get(field).is_some());
        }
        assert!(props.get("currency").is_none());
        let info = schemars::schema_for!(crate::CurrencyInfo);
        let props = info.get("properties").unwrap();
        for field in ["code", "minor_units_per_major", "is_iso"] {
            assert!(props.get(field).is_some());
        }
        assert_eq!(
            info.get("required")
                .and_then(|r| r.as_array())
                .map(|r| r.len()),
            Some(3)
        );
        let day = schemars::schema_for!(DayCount);
        assert_eq!(day.get("type").and_then(|t| t.as_str()), Some("string"));
        assert_eq!(
            day.get("enum").and_then(|e| e.as_array()).map(|e| e.len()),
            Some(3)
        );
        assert_eq!(
            schemars::schema_for!(InterestAccrual<AnyCurrency, AnyScale>),
            schemars::schema_for!(Money<AnyCurrency, FixedPoint<AnyScale>>)
        );
        assert_eq!(
            schemars::schema_for!(InterestAccrual<AnyCurrency, AtScale<6>>),
            schemars::schema_for!(Money<AnyCurrency, FixedPoint<AtScale<6>>>)
        );
        assert_eq!(
            schemars::schema_for!(InterestAccrual<AnyCurrency, SubUnitScale<4>>),
            schemars::schema_for!(Money<AnyCurrency, FixedPoint<SubUnitScale<4>>>)
        );
        let annual = schemars::schema_for!(AnnualRate);
        assert!(annual.get("properties").unwrap().get("percent").is_some());
        let non_zero = schemars::schema_for!(NonZero<Money<Usd>>);
        assert!(non_zero.get("properties").unwrap().get("number").is_some());
    }
}
