//! serde for the money types (feature `serde`).
//!
//! | Type | JSON form |
//! |---|---|
//! | `Decimal`, `SignedDecimal` | a string in the text form; a JSON integer is also accepted, a float is not |
//! | `CurrencyCode` | a string |
//! | `Amount<C, SUB>`, `SignedAmount<C, SUB>`, static `C` | the integer unit count: a JSON number when it fits in 64 bits, a string above that; either is accepted |
//! | `Amount<AnyCurrency, SUB>`, `SignedAmount<AnyCurrency, SUB>` | `{"units": <unit count>, "currency": "<code>"}` |
//! | `DecimalAmount<C>`, `SignedDecimalAmount<C>`, static `C` | as `Decimal` |
//! | `AnyAmount`, `AnySignedAmount` | `{"value": "<Decimal>", "currency": "<code>"}` |
//!
//! The two runtime forms use different keys on purpose: `units` is always an
//! integer count of units, `value` is always a decimal of major units. A
//! payload of one kind does not read as the other.
//!
//! Error messages name what was expected, never the input.

use core::fmt;
use core::marker::PhantomData;

use serde::de::{self, Deserialize, Deserializer, Visitor};
use serde::ser::{Serialize, Serializer};

use crate::{
    Amount, Currency, CurrencyCode, Decimal, DecimalAmount, SignedAmount, SignedDecimal,
    SignedDecimalAmount,
};

/// Reads a decimal from a string or a JSON integer.
///
/// With `floats`, also from a JSON number with a fraction, through its
/// shortest decimal text (`1.178` reads as `1.178`).
pub(crate) struct DecimalVisitor<T> {
    pub(crate) floats: bool,
    pub(crate) target: PhantomData<T>,
}

/// What a decimal visitor needs from its target type.
pub(crate) trait FromDecimalInput: Sized {
    const EXPECTED: &'static str;
    fn from_text(text: &str) -> Option<Self>;
    fn from_integer(negative: bool, magnitude: u128) -> Option<Self>;
}

impl FromDecimalInput for Decimal {
    const EXPECTED: &'static str = "a non-negative decimal string or integer";

    fn from_text(text: &str) -> Option<Self> {
        text.parse().ok()
    }

    fn from_integer(negative: bool, magnitude: u128) -> Option<Self> {
        if negative && magnitude != 0 {
            return None;
        }
        Decimal::try_new(magnitude, 0).ok()
    }
}

impl FromDecimalInput for SignedDecimal {
    const EXPECTED: &'static str = "a decimal string or integer";

    fn from_text(text: &str) -> Option<Self> {
        text.parse().ok()
    }

    fn from_integer(negative: bool, magnitude: u128) -> Option<Self> {
        SignedDecimal::try_new(negative, magnitude, 0).ok()
    }
}

impl<'de, T: FromDecimalInput> Visitor<'de> for DecimalVisitor<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(T::EXPECTED)
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<T, E> {
        T::from_text(v).ok_or_else(|| E::custom(T::EXPECTED))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<T, E> {
        T::from_integer(false, v as u128).ok_or_else(|| E::custom(T::EXPECTED))
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> Result<T, E> {
        T::from_integer(false, v).ok_or_else(|| E::custom(T::EXPECTED))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<T, E> {
        T::from_integer(v < 0, v.unsigned_abs() as u128).ok_or_else(|| E::custom(T::EXPECTED))
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> Result<T, E> {
        T::from_integer(v < 0, v.unsigned_abs()).ok_or_else(|| E::custom(T::EXPECTED))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<T, E> {
        if !self.floats || !v.is_finite() {
            return Err(E::custom(T::EXPECTED));
        }
        // `Display` of a float is its shortest text that reads back to the
        // same float, without an exponent.
        T::from_text(&v.to_string()).ok_or_else(|| E::custom(T::EXPECTED))
    }
}

impl Serialize for Decimal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Decimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DecimalVisitor {
            floats: false,
            target: PhantomData,
        })
    }
}

impl Serialize for SignedDecimal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for SignedDecimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DecimalVisitor {
            floats: false,
            target: PhantomData,
        })
    }
}

impl Serialize for CurrencyCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for CurrencyCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CodeVisitor;

        impl Visitor<'_> for CodeVisitor {
            type Value = CurrencyCode;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a currency code of 3 to 8 ASCII uppercase letters or digits")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<CurrencyCode, E> {
                v.parse().map_err(|_| E::custom("an invalid currency code"))
            }
        }

        deserializer.deserialize_str(CodeVisitor)
    }
}

/// Reads an integer unit count from a string or a JSON integer.
pub(crate) struct UnitsVisitor {
    pub(crate) allow_negative: bool,
}

const UNITS_EXPECTED: &str = "an integer unit count as a string or integer";

impl Visitor<'_> for UnitsVisitor {
    type Value = (bool, u128);

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(UNITS_EXPECTED)
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<(bool, u128), E> {
        let (negative, digits) = match v.strip_prefix('-') {
            Some(rest) if self.allow_negative => (true, rest),
            _ => (false, v),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(E::custom(UNITS_EXPECTED));
        }
        let units: u128 = digits.parse().map_err(|_| E::custom(UNITS_EXPECTED))?;
        Ok((negative, units))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<(bool, u128), E> {
        Ok((false, v as u128))
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> Result<(bool, u128), E> {
        Ok((false, v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<(bool, u128), E> {
        self.visit_i128(v as i128)
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> Result<(bool, u128), E> {
        if v < 0 && !self.allow_negative {
            return Err(E::custom(UNITS_EXPECTED));
        }
        Ok((v < 0, v.unsigned_abs()))
    }
}

/// An integer unit count: a JSON number when it fits in 64 bits, which every
/// JSON reader can hold as an integer, and a string above that. Read from
/// either.
pub(crate) struct Units(pub(crate) u128);

impl Serialize for Units {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match u64::try_from(self.0) {
            Ok(units) => serializer.serialize_u64(units),
            Err(_) => serializer.collect_str(&self.0),
        }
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

/// A signed integer unit count: a JSON number when it fits in a signed 64-bit
/// integer, and a string outside that. Read from either.
pub(crate) struct SignedUnits(pub(crate) bool, pub(crate) u128);

impl Serialize for SignedUnits {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let SignedUnits(negative, magnitude) = *self;
        // Through `i128`, so that `i64::MIN`, whose magnitude is one above
        // `i64::MAX`, is still written as a number.
        let small = i128::try_from(magnitude)
            .ok()
            .and_then(|units| {
                if negative {
                    units.checked_neg()
                } else {
                    Some(units)
                }
            })
            .and_then(|units| i64::try_from(units).ok());
        match small {
            Some(units) => serializer.serialize_i64(units),
            None if negative => serializer.collect_str(&format_args!("-{magnitude}")),
            None => serializer.collect_str(&magnitude),
        }
    }
}

impl<'de> Deserialize<'de> for SignedUnits {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (negative, units) = deserializer.deserialize_any(UnitsVisitor {
            allow_negative: true,
        })?;
        Ok(SignedUnits(negative, units))
    }
}

/// An amount whose currency is carried at run time: its number and its code.
#[derive(serde::Serialize, serde::Deserialize)]
struct UnitsRepr<V> {
    units: V,
    currency: CurrencyCode,
}

/// A decimal amount whose currency is carried at run time.
#[derive(serde::Serialize, serde::Deserialize)]
struct ValueRepr<V> {
    value: V,
    currency: CurrencyCode,
}

/// The currency for a code read from JSON. Never fails for a runtime
/// currency.
fn currency_of<C: Currency, E: de::Error>(code: CurrencyCode) -> Result<C, E> {
    C::from_code(code).map_err(|_| E::custom("a currency this type does not hold"))
}

// One implementation serves every currency, so a type written over
// `C: Currency` can derive serde. A static currency is in the type and is not
// written; a runtime one is written next to the number.

impl<C: Currency, const SUB: u8> Serialize for Amount<C, SUB> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match C::STATIC {
            Some(_) => Units(self.units()).serialize(serializer),
            None => UnitsRepr {
                units: Units(self.units()),
                currency: self.currency(),
            }
            .serialize(serializer),
        }
    }
}

impl<'de, C: Currency, const SUB: u8> Deserialize<'de> for Amount<C, SUB> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match C::STATIC {
            Some(currency) => {
                let Units(units) = Units::deserialize(deserializer)?;
                Ok(Amount::of(currency, units))
            }
            None => {
                let repr = UnitsRepr::<Units>::deserialize(deserializer)?;
                Ok(Amount::of(currency_of(repr.currency)?, repr.units.0))
            }
        }
    }
}

impl<C: Currency, const SUB: u8> Serialize for SignedAmount<C, SUB> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let units = SignedUnits(self.is_negative(), self.units());
        match C::STATIC {
            Some(_) => units.serialize(serializer),
            None => UnitsRepr {
                units,
                currency: self.currency(),
            }
            .serialize(serializer),
        }
    }
}

impl<'de, C: Currency, const SUB: u8> Deserialize<'de> for SignedAmount<C, SUB> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match C::STATIC {
            Some(currency) => {
                let SignedUnits(negative, units) = SignedUnits::deserialize(deserializer)?;
                Ok(SignedAmount::of(currency, negative, units))
            }
            None => {
                let repr = UnitsRepr::<SignedUnits>::deserialize(deserializer)?;
                let SignedUnits(negative, units) = repr.units;
                Ok(SignedAmount::of(
                    currency_of(repr.currency)?,
                    negative,
                    units,
                ))
            }
        }
    }
}

impl<C: Currency> Serialize for DecimalAmount<C> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match C::STATIC {
            Some(_) => self.value().serialize(serializer),
            None => ValueRepr {
                value: self.value(),
                currency: self.currency(),
            }
            .serialize(serializer),
        }
    }
}

impl<'de, C: Currency> Deserialize<'de> for DecimalAmount<C> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match C::STATIC {
            Some(currency) => Ok(DecimalAmount::new(
                Decimal::deserialize(deserializer)?,
                currency,
            )),
            None => {
                let repr = ValueRepr::<Decimal>::deserialize(deserializer)?;
                Ok(DecimalAmount::new(repr.value, currency_of(repr.currency)?))
            }
        }
    }
}

impl<C: Currency> Serialize for SignedDecimalAmount<C> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match C::STATIC {
            Some(_) => self.value().serialize(serializer),
            None => ValueRepr {
                value: self.value(),
                currency: self.currency(),
            }
            .serialize(serializer),
        }
    }
}

impl<'de, C: Currency> Deserialize<'de> for SignedDecimalAmount<C> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match C::STATIC {
            Some(currency) => Ok(SignedDecimalAmount::new(
                SignedDecimal::deserialize(deserializer)?,
                currency,
            )),
            None => {
                let repr = ValueRepr::<SignedDecimal>::deserialize(deserializer)?;
                Ok(SignedDecimalAmount::new(
                    repr.value,
                    currency_of(repr.currency)?,
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AnyAmount, AnySignedAmount,
        currencies::{Btc, Usd},
    };
    use serde_json::json;

    #[test]
    fn decimal_is_a_string() {
        let v: SignedDecimal = "-1.50".parse().unwrap();
        assert_eq!(serde_json::to_value(v).unwrap(), json!("-1.50"));
        let back: SignedDecimal = serde_json::from_value(json!("-1.50")).unwrap();
        assert_eq!((back.units(), back.exponent()), (150, 2));
        let int: SignedDecimal = serde_json::from_value(json!(-7)).unwrap();
        assert_eq!(int.to_string(), "-7");
        let int: Decimal = serde_json::from_value(json!(7)).unwrap();
        assert_eq!(int.to_string(), "7");
        assert!(serde_json::from_value::<SignedDecimal>(json!(1.5)).is_err());
        assert!(serde_json::from_value::<Decimal>(json!(-1)).is_err());
        assert!(serde_json::from_value::<Decimal>(json!("-1")).is_err());
        assert!(serde_json::from_value::<Decimal>(json!("1e5")).is_err());
    }

    #[test]
    fn currency_code_is_a_string() {
        assert_eq!(
            serde_json::to_value(CurrencyCode::USD).unwrap(),
            json!("USD")
        );
        let back: CurrencyCode = serde_json::from_value(json!("BTC")).unwrap();
        assert_eq!(back, CurrencyCode::BTC);
        assert!(serde_json::from_value::<CurrencyCode>(json!("usd")).is_err());
    }

    #[test]
    fn amounts_are_unit_counts() {
        let a = Amount::<Btc, 3>::from_units(150_000);
        assert_eq!(serde_json::to_value(a).unwrap(), json!(150000));
        let back: Amount<Btc, 3> = serde_json::from_value(json!("150000")).unwrap();
        assert_eq!(back, a);
        let back: Amount<Btc, 3> = serde_json::from_value(json!(150000)).unwrap();
        assert_eq!(back, a);
        assert!(serde_json::from_value::<Amount<Btc>>(json!("-1")).is_err());
        assert!(serde_json::from_value::<Amount<Btc>>(json!("1.5")).is_err());
        assert!(serde_json::from_value::<Amount<Btc>>(json!("+1")).is_err());
        let s = SignedAmount::<Usd>::new(true, 150);
        assert_eq!(serde_json::to_value(s).unwrap(), json!(-150));
        let back: SignedAmount<Usd> = serde_json::from_value(json!("-150")).unwrap();
        assert_eq!(back, s);
        let back: SignedAmount<Usd> = serde_json::from_value(json!(-150)).unwrap();
        assert_eq!(back, s);
        let max: Amount<Usd> = serde_json::from_value(json!(u128::MAX.to_string())).unwrap();
        assert_eq!(max.units(), u128::MAX);
    }

    #[test]
    fn a_unit_count_is_a_number_while_it_fits_64_bits() {
        let top = Amount::<Usd>::from_units(u128::from(u64::MAX));
        assert_eq!(serde_json::to_value(top).unwrap(), json!(u64::MAX));
        let above = Amount::<Usd>::from_units(u128::from(u64::MAX) + 1);
        assert_eq!(
            serde_json::to_value(above).unwrap(),
            json!("18446744073709551616")
        );
        let back: Amount<Usd> = serde_json::from_value(json!("18446744073709551616")).unwrap();
        assert_eq!(back, above);

        let low = SignedAmount::<Usd>::new(true, 1 << 63);
        assert_eq!(serde_json::to_value(low).unwrap(), json!(i64::MIN));
        let below = SignedAmount::<Usd>::new(true, (1 << 63) + 1);
        assert_eq!(
            serde_json::to_value(below).unwrap(),
            json!("-9223372036854775809")
        );
        let back: SignedAmount<Usd> =
            serde_json::from_value(json!("-9223372036854775809")).unwrap();
        assert_eq!(back, below);
        let high = SignedAmount::<Usd>::new(false, 1 << 63);
        assert_eq!(
            serde_json::to_value(high).unwrap(),
            json!("9223372036854775808")
        );
    }

    #[test]
    fn a_runtime_amount_carries_its_currency() {
        use crate::AnyCurrency;

        let a = Amount::<AnyCurrency>::of(CurrencyCode::USD, 150);
        let value = serde_json::to_value(a).unwrap();
        assert_eq!(value, json!({"units": 150, "currency": "USD"}));
        let back: Amount<AnyCurrency> = serde_json::from_value(value).unwrap();
        assert_eq!(back, a);
        let back: Amount<AnyCurrency> =
            serde_json::from_value(json!({"units": "150", "currency": "USD"})).unwrap();
        assert_eq!(back, a);

        let s = SignedAmount::<AnyCurrency>::of(CurrencyCode::BTC, true, 7);
        let value = serde_json::to_value(s).unwrap();
        assert_eq!(value, json!({"units": -7, "currency": "BTC"}));
        let back: SignedAmount<AnyCurrency> = serde_json::from_value(value).unwrap();
        assert_eq!(back, s);

        // The integer form and the decimal form do not read as each other.
        assert!(
            serde_json::from_value::<Amount<AnyCurrency>>(
                json!({"value": "1.50", "currency": "USD"})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<AnyAmount>(json!({"units": 150, "currency": "USD"})).is_err()
        );
        assert!(
            serde_json::from_value::<Amount<AnyCurrency>>(json!({"units": 1, "currency": "usd"}))
                .is_err()
        );
        assert!(serde_json::from_value::<Amount<AnyCurrency>>(json!(150)).is_err());
    }

    /// A type written once over `C: Currency` derives serde for both kinds.
    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    #[serde(bound = "")]
    struct Posting<C: crate::Currency> {
        amount: Amount<C>,
        delta: SignedAmount<C>,
        value: DecimalAmount<C>,
    }

    #[test]
    fn a_generic_type_derives_serde() {
        let fixed = Posting::<Usd> {
            amount: Amount::from_units(150),
            delta: SignedAmount::new(true, 5),
            value: DecimalAmount::new("1.50".parse().unwrap(), Usd),
        };
        let value = serde_json::to_value(&fixed).unwrap();
        assert_eq!(value, json!({"amount": 150, "delta": -5, "value": "1.50"}));
        assert_eq!(
            serde_json::from_value::<Posting<Usd>>(value).unwrap(),
            fixed
        );

        let code = CurrencyCode::USD;
        let runtime = Posting::<crate::AnyCurrency> {
            amount: Amount::of(code, 150),
            delta: SignedAmount::of(code, true, 5),
            value: DecimalAmount::new("1.50".parse().unwrap(), code),
        };
        let value = serde_json::to_value(&runtime).unwrap();
        assert_eq!(
            value,
            json!({
                "amount": {"units": 150, "currency": "USD"},
                "delta": {"units": -5, "currency": "USD"},
                "value": {"value": "1.50", "currency": "USD"},
            })
        );
        assert_eq!(
            serde_json::from_value::<Posting<crate::AnyCurrency>>(value).unwrap(),
            runtime
        );
    }

    #[test]
    fn decimal_amounts_and_any() {
        let a = DecimalAmount::<Usd>::from(Amount::<Usd>::from_units(150));
        assert_eq!(serde_json::to_value(a).unwrap(), json!("1.50"));
        let back: DecimalAmount<Usd> = serde_json::from_value(json!("1.50")).unwrap();
        assert_eq!(back, a);
        let any = AnyAmount::from(a);
        assert_eq!(
            serde_json::to_value(any).unwrap(),
            json!({"value": "1.50", "currency": "USD"})
        );
        let back: AnyAmount =
            serde_json::from_value(json!({"value": "1.50", "currency": "USD"})).unwrap();
        assert_eq!(back, any);
        let signed = AnySignedAmount::from(SignedAmount::<Usd>::new(true, 150));
        assert_eq!(
            serde_json::to_value(signed).unwrap(),
            json!({"value": "-1.50", "currency": "USD"})
        );
        let back: SignedDecimalAmount<Usd> = serde_json::from_value(json!("-1.50")).unwrap();
        assert_eq!(back.value().to_string(), "-1.50");
    }
}
