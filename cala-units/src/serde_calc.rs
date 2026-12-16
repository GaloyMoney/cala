//! serde for the calculation types (feature `serde`).
//!
//! | Type | JSON form |
//! |---|---|
//! | `Rounding` | `"toward_zero"`, `"away_from_zero"`, `"half_away_from_zero"`, `"ceiling"` or `"floor"` |
//! | `RoundingSpec` | `{"scale": 6, "rounding": "toward_zero"}` |
//! | `AnnualRate` | `{"percent": "<Decimal>", "day_count": "<DayCount>"}` |
//! | `DayCount` | `"actual_365_fixed"`, `"actual_360"` or `"actual_actual_isda"` |
//! | `InterestAccrual<C, Sc>` | as its total, `Money<C, FixedPoint<Sc>>` |
//! | `NonZero<Q>` | as `Q` |
//!
//! A [`Share`](crate::Share) has no stored form: like [`Rational`](crate::Rational)
//! it is for arithmetic. Reading checks what the constructor checks: a zero
//! value is an error.
//!
//! [`decimal_number`] and [`signed_decimal_number`] read a floating value
//! from a JSON float as well, for a field filled by an outside feed.
//!
//! Error messages name what was expected, never the input.

use serde::de::{self, Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};

use crate::{
    AccrualScale, AnnualRate, Currency, DayCount, Decimal, FixedPoint, InterestAccrual, Money,
    NonZero, Percent, Quantity, Rounding, RoundingSpec, Scale, Sign, Unit,
};

impl Serialize for Rounding {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            Rounding::TowardZero => "toward_zero",
            Rounding::AwayFromZero => "away_from_zero",
            Rounding::HalfAwayFromZero => "half_away_from_zero",
            Rounding::Ceiling => "ceiling",
            Rounding::Floor => "floor",
        })
    }
}

impl<'de> Deserialize<'de> for Rounding {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "toward_zero" => Ok(Rounding::TowardZero),
            "away_from_zero" => Ok(Rounding::AwayFromZero),
            "half_away_from_zero" => Ok(Rounding::HalfAwayFromZero),
            "ceiling" => Ok(Rounding::Ceiling),
            "floor" => Ok(Rounding::Floor),
            _ => Err(de::Error::custom(
                "expected toward_zero, away_from_zero, half_away_from_zero, ceiling or floor",
            )),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SpecRepr {
    scale: i8,
    rounding: Rounding,
}

impl Serialize for RoundingSpec {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SpecRepr {
            scale: self.scale(),
            rounding: self.rounding(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for RoundingSpec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = SpecRepr::deserialize(deserializer)?;
        RoundingSpec::try_new(repr.scale, repr.rounding)
            .map_err(|_| de::Error::custom("expected a scale in -38..=38"))
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AnnualRateRepr {
    percent: Decimal,
    day_count: DayCount,
}

impl Serialize for AnnualRate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        AnnualRateRepr {
            percent: self.percent().number(),
            day_count: self.day_count(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AnnualRate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = AnnualRateRepr::deserialize(deserializer)?;
        AnnualRate::from_percent(Quantity::new(repr.percent, Percent), repr.day_count).map_err(
            |_| de::Error::custom("expected a percentage of at most 35 decimal places and 64 bits"),
        )
    }
}

impl Serialize for DayCount {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            DayCount::Actual365Fixed => "actual_365_fixed",
            DayCount::Actual360 => "actual_360",
            DayCount::ActualActualIsda => "actual_actual_isda",
        })
    }
}

impl<'de> Deserialize<'de> for DayCount {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "actual_365_fixed" => Ok(DayCount::Actual365Fixed),
            "actual_360" => Ok(DayCount::Actual360),
            "actual_actual_isda" => Ok(DayCount::ActualActualIsda),
            _ => Err(de::Error::custom(
                "expected actual_365_fixed, actual_360 or actual_actual_isda",
            )),
        }
    }
}

impl<C: Currency, Sc: AccrualScale> Serialize for InterestAccrual<C, Sc>
where
    Money<C, FixedPoint<Sc>>: Serialize,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.amount().serialize(serializer)
    }
}

impl<'de, C: Currency, Sc: AccrualScale> Deserialize<'de> for InterestAccrual<C, Sc>
where
    Money<C, FixedPoint<Sc>>: Deserialize<'de>,
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(InterestAccrual::from_amount(Money::deserialize(
            deserializer,
        )?))
    }
}

impl<U: Unit, Sc: Scale, S: Sign> Serialize for NonZero<Quantity<U, FixedPoint<Sc, S>>>
where
    Quantity<U, FixedPoint<Sc, S>>: Serialize,
{
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        self.get().serialize(serializer)
    }
}

impl<'de, U: Unit, Sc: Scale, S: Sign> Deserialize<'de> for NonZero<Quantity<U, FixedPoint<Sc, S>>>
where
    Quantity<U, FixedPoint<Sc, S>>: Deserialize<'de>,
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        NonZero::new(Quantity::deserialize(deserializer)?)
            .ok_or_else(|| de::Error::custom("expected a value that is not zero"))
    }
}

/// A [`Decimal`] that may arrive as a JSON number with a fraction,
/// for `#[serde(with = "cala_units::decimal_number")]` on a field read from an
/// outside source, such as a price feed that sends `"rate": 1.178`.
///
/// Reading accepts what `Decimal` accepts and also a float, taken at its
/// shortest decimal text. A float is binary: a sender's `0.1` is whatever
/// float is nearest, so use this only where the sender gives no string.
/// Writing is that of `Decimal`: a string.
pub mod decimal_number {
    use super::*;
    use crate::serde_impls::DecimalVisitor;

    /// Writes the value as a string.
    pub fn serialize<S: Serializer>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
        value.serialize(serializer)
    }

    /// Reads the value from a string, a JSON integer or a JSON float.
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Decimal, D::Error> {
        deserializer.deserialize_any(DecimalVisitor {
            floats: true,
            target: core::marker::PhantomData,
        })
    }
}

/// A [`SignedDecimal`](crate::SignedDecimal) that may arrive as a JSON number with a fraction,
/// for `#[serde(with = "cala_units::signed_decimal_number")]`. As
/// [`decimal_number`], with a sign.
pub mod signed_decimal_number {
    use super::*;
    use crate::{SignedDecimal, serde_impls::DecimalVisitor};

    /// Writes the value as a string.
    pub fn serialize<S: Serializer>(
        value: &SignedDecimal,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value.serialize(serializer)
    }

    /// Reads the value from a string, a JSON integer or a JSON float.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SignedDecimal, D::Error> {
        deserializer.deserialize_any(DecimalVisitor {
            floats: true,
            target: core::marker::PhantomData,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SignedDecimal, currencies::Usd};
    use serde_json::json;

    #[test]
    fn the_calculation_types_round_trip() {
        let spec = RoundingSpec::try_new(-3, Rounding::HalfAwayFromZero).unwrap();
        let value = serde_json::to_value(spec).unwrap();
        assert_eq!(
            value,
            json!({"scale": -3, "rounding": "half_away_from_zero"})
        );
        assert_eq!(serde_json::from_value::<RoundingSpec>(value).unwrap(), spec);
        assert!(
            serde_json::from_value::<RoundingSpec>(json!({"scale": 39, "rounding": "toward_zero"}))
                .is_err()
        );

        let rate = AnnualRate::from_percent(
            Quantity::new("5.25".parse().unwrap(), Percent),
            DayCount::Actual360,
        )
        .unwrap();
        let value = serde_json::to_value(rate).unwrap();
        assert_eq!(value, json!({"percent": "5.25", "day_count": "actual_360"}));
        assert_eq!(serde_json::from_value::<AnnualRate>(value).unwrap(), rate);
    }

    #[test]
    fn non_zero_reads_as_its_value() {
        let one = Money::<Usd>::from_minor(1).non_zero().unwrap();
        let value = serde_json::to_value(one).unwrap();
        assert_eq!(value.get("number"), Some(&json!("0.01")));
        assert_eq!(
            serde_json::from_value::<NonZero<Money<Usd>>>(value).unwrap(),
            one
        );
        assert!(
            serde_json::from_value::<NonZero<Money<Usd>>>(json!({"number": "0.00", "unit": "USD"}))
                .is_err()
        );
    }

    #[test]
    fn a_feed_may_send_floats() {
        #[derive(serde::Deserialize)]
        struct Feed {
            #[serde(with = "crate::decimal_number")]
            rate: Decimal,
            #[serde(with = "crate::signed_decimal_number")]
            change: SignedDecimal,
        }
        let feed: Feed = serde_json::from_value(json!({"rate": 1.178, "change": -0.5})).unwrap();
        assert_eq!(feed.rate.to_string(), "1.178");
        assert_eq!(feed.change.to_string(), "-0.5");
    }
}
