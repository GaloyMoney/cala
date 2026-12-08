//! serde for the calculation types (feature `serde`).
//!
//! | Type | JSON form |
//! |---|---|
//! | `Rounding` | `"toward_zero"`, `"away_from_zero"` or `"half_away_from_zero"` |
//! | `RoundingSpec` | `{"exponent": 6, "rounding": "toward_zero"}` |
//! | `Ratio`, `Share` | `{"num": "<integer>", "den": "<integer>"}` |
//! | `Rate<Base, Quote, ..>` | `{"quote_units": "<integer>", "base_units": "<integer>"}` |
//! | `AnyRate` | `{"base": "<code>", "quote": "<code>", "num": "<integer>", "den": "<integer>"}` |
//! | `AnnualRate` | the percentage, as a `Decimal` |
//! | `DayCount` | `"actual_365_fixed"` or `"actual_360"` |
//! | `NonZeroAmount<C, SUB>` | as `Amount<C, SUB>` |
//!
//! An integer is written as a string, as for `Amount`, and read from a string
//! or a JSON integer. Reading checks what the constructor checks: a zero
//! denominator, a share above the whole and a zero amount are errors.
//!
//! [`integer_units`] and [`signed_integer_units`] write an amount as a JSON
//! integer instead, for `#[serde(with = "...")]` on a field whose readers
//! expect a number. [`decimal_number`] and [`signed_decimal_number`] read a
//! decimal from a JSON float as well, for a field filled by an outside feed.
//!
//! Error messages name what was expected, never the input.

use serde::de::{self, Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};

use crate::{
    Amount, AnnualRate, AnyRate, CurrencyCode, DayCount, Decimal, NonZeroAmount, Rate, Ratio,
    Rounding, RoundingSpec, Share, StaticCurrency, serde_impls::UnitsVisitor,
};

/// A `u128` as a string, read from a string or a JSON integer.
struct Units(u128);

impl Serialize for Units {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Units {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (_, units) = deserializer.deserialize_any(UnitsVisitor {
            allow_negative: false,
        })?;
        Ok(Units(units))
    }
}

impl Serialize for Rounding {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            Rounding::TowardZero => "toward_zero",
            Rounding::AwayFromZero => "away_from_zero",
            Rounding::HalfAwayFromZero => "half_away_from_zero",
        })
    }
}

impl<'de> Deserialize<'de> for Rounding {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "toward_zero" => Ok(Rounding::TowardZero),
            "away_from_zero" => Ok(Rounding::AwayFromZero),
            "half_away_from_zero" => Ok(Rounding::HalfAwayFromZero),
            _ => Err(de::Error::custom(
                "expected toward_zero, away_from_zero or half_away_from_zero",
            )),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SpecRepr {
    exponent: u8,
    rounding: Rounding,
}

impl Serialize for RoundingSpec {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SpecRepr {
            exponent: self.exponent(),
            rounding: self.rounding(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for RoundingSpec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = SpecRepr::deserialize(deserializer)?;
        RoundingSpec::try_new(repr.exponent, repr.rounding)
            .map_err(|_| de::Error::custom("expected an exponent of at most 38"))
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct RatioRepr {
    num: Units,
    den: Units,
}

impl Serialize for Ratio {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        RatioRepr {
            num: Units(self.num()),
            den: Units(self.den()),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Ratio {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = RatioRepr::deserialize(deserializer)?;
        Ratio::try_new(repr.num.0, repr.den.0)
            .map_err(|_| de::Error::custom("expected a denominator that is not zero"))
    }
}

impl Serialize for Share {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.ratio().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Share {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = RatioRepr::deserialize(deserializer)?;
        Share::try_new(repr.num.0, repr.den.0).map_err(|_| {
            de::Error::custom("expected a numerator of at most a denominator that is not zero")
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct RateRepr {
    quote_units: Units,
    base_units: Units,
}

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> Serialize
    for Rate<Base, Quote, BSUB, QSUB>
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        RateRepr {
            quote_units: Units(self.quote_units()),
            base_units: Units(self.base_units()),
        }
        .serialize(serializer)
    }
}

impl<'de, Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8>
    Deserialize<'de> for Rate<Base, Quote, BSUB, QSUB>
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = RateRepr::deserialize(deserializer)?;
        Rate::try_new(
            Amount::from_units(repr.quote_units.0),
            Amount::from_units(repr.base_units.0),
        )
        .map_err(|_| de::Error::custom("expected base units that are not zero"))
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AnyRateRepr {
    base: CurrencyCode,
    quote: CurrencyCode,
    num: Units,
    den: Units,
}

impl Serialize for AnyRate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        AnyRateRepr {
            base: self.base(),
            quote: self.quote(),
            num: Units(self.ratio().num()),
            den: Units(self.ratio().den()),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AnyRate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = AnyRateRepr::deserialize(deserializer)?;
        let ratio = Ratio::try_new(repr.num.0, repr.den.0)
            .map_err(|_| de::Error::custom("expected a denominator that is not zero"))?;
        Ok(AnyRate::from_ratio(repr.base, repr.quote, ratio))
    }
}

impl Serialize for AnnualRate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.percent().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AnnualRate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        AnnualRate::from_percent(Decimal::deserialize(deserializer)?).map_err(|_| {
            de::Error::custom("expected a percentage of at most 35 decimal places and 64 bits")
        })
    }
}

impl Serialize for DayCount {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            DayCount::Actual365Fixed => "actual_365_fixed",
            DayCount::Actual360 => "actual_360",
        })
    }
}

impl<'de> Deserialize<'de> for DayCount {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "actual_365_fixed" => Ok(DayCount::Actual365Fixed),
            "actual_360" => Ok(DayCount::Actual360),
            _ => Err(de::Error::custom("expected actual_365_fixed or actual_360")),
        }
    }
}

impl<C: StaticCurrency, const SUB: u8> Serialize for NonZeroAmount<C, SUB> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.get().serialize(serializer)
    }
}

impl<'de, C: StaticCurrency, const SUB: u8> Deserialize<'de> for NonZeroAmount<C, SUB> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        NonZeroAmount::new(Amount::deserialize(deserializer)?)
            .ok_or_else(|| de::Error::custom("expected an amount that is not zero"))
    }
}

/// An [`Amount`] as a JSON integer, for `#[serde(with = "cala_money::integer_units")]`.
///
/// The units are written as a number when they fit in 64 bits, which a JSON
/// number can carry, and as a string otherwise. Reading is that of `Amount`: a
/// string or an integer.
pub mod integer_units {
    use super::*;

    /// Writes the units as a JSON integer.
    pub fn serialize<C: StaticCurrency, const SUB: u8, S: Serializer>(
        amount: &Amount<C, SUB>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match u64::try_from(amount.units()) {
            Ok(units) => serializer.serialize_u64(units),
            Err(_) => amount.serialize(serializer),
        }
    }

    /// Reads the units from a string or a JSON integer.
    pub fn deserialize<'de, C: StaticCurrency, const SUB: u8, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Amount<C, SUB>, D::Error> {
        Amount::deserialize(deserializer)
    }
}

/// A [`Decimal`] that may arrive as a JSON number with a fraction, for
/// `#[serde(with = "cala_money::decimal_number")]` on a field read from an
/// outside source, such as a price feed that sends `"rate": 1.178`.
///
/// Reading accepts what `Decimal` accepts and also a float, taken at its
/// shortest decimal text. A float is binary: a sender's `0.1` is whatever
/// float is nearest, so use this only where the sender gives no string.
/// Writing is that of `Decimal`: a string.
pub mod decimal_number {
    use super::*;
    use crate::serde_impls::DecimalVisitor;

    /// Writes the decimal as a string.
    pub fn serialize<S: Serializer>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
        value.serialize(serializer)
    }

    /// Reads the decimal from a string, a JSON integer or a JSON float.
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Decimal, D::Error> {
        deserializer.deserialize_any(DecimalVisitor {
            floats: true,
            target: core::marker::PhantomData,
        })
    }
}

/// A [`SignedDecimal`](crate::SignedDecimal) that may arrive as a JSON number
/// with a fraction, for `#[serde(with = "cala_money::signed_decimal_number")]`.
/// As [`decimal_number`], with a sign.
pub mod signed_decimal_number {
    use super::*;
    use crate::{SignedDecimal, serde_impls::DecimalVisitor};

    /// Writes the decimal as a string.
    pub fn serialize<S: Serializer>(
        value: &SignedDecimal,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value.serialize(serializer)
    }

    /// Reads the decimal from a string, a JSON integer or a JSON float.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SignedDecimal, D::Error> {
        deserializer.deserialize_any(DecimalVisitor {
            floats: true,
            target: core::marker::PhantomData,
        })
    }
}

/// A [`SignedAmount`](crate::SignedAmount) as a JSON integer, for
/// `#[serde(with = "cala_money::signed_integer_units")]`. As
/// [`integer_units`], with a sign.
pub mod signed_integer_units {
    use super::*;
    use crate::SignedAmount;

    /// Writes the signed units as a JSON integer.
    pub fn serialize<C: StaticCurrency, const SUB: u8, S: Serializer>(
        amount: &SignedAmount<C, SUB>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let signed = i64::try_from(amount.units()).ok().and_then(|units| {
            if amount.is_negative() {
                units.checked_neg()
            } else {
                Some(units)
            }
        });
        match signed {
            Some(units) => serializer.serialize_i64(units),
            None => amount.serialize(serializer),
        }
    }

    /// Reads the signed units from a string or a JSON integer.
    pub fn deserialize<'de, C: StaticCurrency, const SUB: u8, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SignedAmount<C, SUB>, D::Error> {
        SignedAmount::deserialize(deserializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        SignedAmount,
        currencies::{Btc, Usd},
    };
    use serde_json::json;

    fn d(units: u128, exponent: u8) -> Decimal {
        Decimal::try_new(units, exponent).unwrap()
    }

    #[test]
    fn rounding_and_spec() {
        for (rounding, text) in [
            (Rounding::TowardZero, "toward_zero"),
            (Rounding::AwayFromZero, "away_from_zero"),
            (Rounding::HalfAwayFromZero, "half_away_from_zero"),
        ] {
            assert_eq!(serde_json::to_value(rounding).unwrap(), json!(text));
            let back: Rounding = serde_json::from_value(json!(text)).unwrap();
            assert_eq!(serde_json::to_value(back).unwrap(), json!(text));
        }
        assert!(serde_json::from_value::<Rounding>(json!("up")).is_err());
        let spec = RoundingSpec::try_new(6, Rounding::AwayFromZero).unwrap();
        let value = serde_json::to_value(spec).unwrap();
        assert_eq!(value, json!({"exponent": 6, "rounding": "away_from_zero"}));
        let back: RoundingSpec = serde_json::from_value(value).unwrap();
        assert_eq!(back.exponent(), 6);
        assert!(
            serde_json::from_value::<RoundingSpec>(
                json!({"exponent": 39, "rounding": "toward_zero"})
            )
            .is_err()
        );
    }

    #[test]
    fn ratio_and_share() {
        let ratio = Ratio::try_new(u128::MAX, 3).unwrap();
        let value = serde_json::to_value(ratio).unwrap();
        assert_eq!(
            value,
            json!({"num": "340282366920938463463374607431768211455", "den": "3"})
        );
        let back: Ratio = serde_json::from_value(value).unwrap();
        assert_eq!((back.num(), back.den()), (u128::MAX, 3));
        let from_numbers: Ratio = serde_json::from_value(json!({"num": 2, "den": 3})).unwrap();
        assert_eq!((from_numbers.num(), from_numbers.den()), (2, 3));
        assert!(serde_json::from_value::<Ratio>(json!({"num": "1", "den": "0"})).is_err());
        let share: Share = serde_json::from_value(json!({"num": "1", "den": "4"})).unwrap();
        assert_eq!(
            serde_json::to_value(share).unwrap(),
            json!({"num": "1", "den": "4"})
        );
        assert!(serde_json::from_value::<Share>(json!({"num": "5", "den": "4"})).is_err());
    }

    #[test]
    fn rates() {
        let rate = Rate::<Btc, Usd>::from_price(d(6_712_345, 2)).unwrap();
        let value = serde_json::to_value(rate).unwrap();
        assert_eq!(
            value,
            json!({"quote_units": "6712345", "base_units": "100000000"})
        );
        let back: Rate<Btc, Usd> = serde_json::from_value(value).unwrap();
        assert_eq!(
            (back.quote_units(), back.base_units()),
            (6_712_345, 100_000_000)
        );
        assert!(
            serde_json::from_value::<Rate<Btc, Usd>>(
                json!({"quote_units": "1", "base_units": "0"})
            )
            .is_err()
        );
        let any = AnyRate::from_price(CurrencyCode::BTC, CurrencyCode::USD, d(6_712_345, 2));
        let value = serde_json::to_value(any).unwrap();
        assert_eq!(
            value,
            json!({"base": "BTC", "quote": "USD", "num": "6712345", "den": "100"})
        );
        let back: AnyRate = serde_json::from_value(value).unwrap();
        assert_eq!(
            (back.base(), back.quote()),
            (CurrencyCode::BTC, CurrencyCode::USD)
        );
        assert_eq!((back.ratio().num(), back.ratio().den()), (6_712_345, 100));
    }

    #[test]
    fn annual_rate_and_day_count() {
        let rate = AnnualRate::from_percent(d(1175, 2)).unwrap();
        assert_eq!(serde_json::to_value(rate).unwrap(), json!("11.75"));
        let back: AnnualRate = serde_json::from_value(json!("11.75")).unwrap();
        assert_eq!(back.percent(), d(1175, 2));
        assert_eq!(back.percent().exponent(), 2);
        assert!(serde_json::from_value::<AnnualRate>(json!("-1")).is_err());
        assert_eq!(
            serde_json::to_value(DayCount::Actual365Fixed).unwrap(),
            json!("actual_365_fixed")
        );
        let day: DayCount = serde_json::from_value(json!("actual_360")).unwrap();
        assert!(matches!(day, DayCount::Actual360));
        assert!(serde_json::from_value::<DayCount>(json!("30_360")).is_err());
    }

    #[test]
    fn a_non_zero_amount_rejects_zero() {
        let one = Amount::<Usd>::from_units(1).non_zero().unwrap();
        assert_eq!(serde_json::to_value(one).unwrap(), json!("1"));
        let back: NonZeroAmount<Usd> = serde_json::from_value(json!("1")).unwrap();
        assert_eq!(back.get().units(), 1);
        assert!(serde_json::from_value::<NonZeroAmount<Usd>>(json!("0")).is_err());
        assert!(serde_json::from_value::<NonZeroAmount<Usd>>(json!(0)).is_err());
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Row {
        #[serde(with = "crate::integer_units")]
        amount: Amount<Usd>,
        #[serde(with = "crate::signed_integer_units")]
        delta: SignedAmount<Usd>,
    }

    #[test]
    fn integer_form_writes_numbers() {
        let row = Row {
            amount: Amount::from_units(1050),
            delta: SignedAmount::new(true, 25),
        };
        let value = serde_json::to_value(&row).unwrap();
        assert_eq!(value, json!({"amount": 1050, "delta": -25}));
        let back: Row = serde_json::from_value(value).unwrap();
        assert_eq!(back.amount.units(), 1050);
        assert!(back.delta.is_negative());
        assert_eq!(back.delta.units(), 25);
        // The string form is read too.
        let back: Row = serde_json::from_value(json!({"amount": "7", "delta": "-3"})).unwrap();
        assert_eq!((back.amount.units(), back.delta.units()), (7, 3));
        // Units above 64 bits fall back to a string.
        let big = Row {
            amount: Amount::from_units(u128::MAX),
            delta: SignedAmount::new(true, u128::MAX),
        };
        assert_eq!(
            serde_json::to_value(&big).unwrap(),
            json!({
                "amount": "340282366920938463463374607431768211455",
                "delta": "-340282366920938463463374607431768211455"
            })
        );
    }

    #[test]
    fn decimal_number_reads_a_float() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct Tick {
            #[serde(with = "crate::decimal_number")]
            rate: Decimal,
            #[serde(with = "crate::signed_decimal_number")]
            change: crate::SignedDecimal,
        }

        // The Frankfurter shape: `"rate":1.178`.
        let tick: Tick = serde_json::from_str(r#"{"rate":1.178,"change":-0.0125}"#).unwrap();
        assert_eq!(tick.rate.units(), 1178);
        assert_eq!(tick.rate.exponent(), 3);
        assert!(tick.change.is_negative());
        assert_eq!(tick.change.units(), 125);
        assert_eq!(tick.change.exponent(), 4);
        // Written back as strings.
        assert_eq!(
            serde_json::to_value(&tick).unwrap(),
            json!({"rate": "1.178", "change": "-0.0125"})
        );

        // Strings and integers still read; a small float has no exponent form.
        let tick: Tick = serde_json::from_str(r#"{"rate":"67890.51","change":3}"#).unwrap();
        assert_eq!(tick.rate.units(), 6_789_051);
        assert_eq!(tick.change.units(), 3);
        let tick: Tick = serde_json::from_str(r#"{"rate":1.5e-5,"change":0}"#).unwrap();
        assert_eq!(tick.rate.units(), 15);
        assert_eq!(tick.rate.exponent(), 6);

        // A negative float is not a `Decimal`; a float too large is rejected.
        assert!(serde_json::from_str::<Tick>(r#"{"rate":-1.5,"change":0}"#).is_err());
        assert!(serde_json::from_str::<Tick>(r#"{"rate":1e300,"change":0}"#).is_err());
        // Without the attribute a float is still rejected.
        assert!(serde_json::from_value::<Decimal>(json!(1.5)).is_err());
    }
}
