//! serde for the money types (feature `serde`).
//!
//! | Type | JSON form |
//! |---|---|
//! | `Decimal`, `SignedDecimal` | a string in the text form; a JSON integer is also accepted, a float is not |
//! | `CurrencyCode` | a string |
//! | `Amount<C, SUB>`, `SignedAmount<C, SUB>` | a string holding the integer unit count; a JSON integer is also accepted |
//! | `DecimalAmount<C>`, `SignedDecimalAmount<C>` | as `Decimal` |
//! | `AnyAmount`, `AnySignedAmount` | `{"units": "<Decimal>", "currency": "<code>"}` |
//!
//! Error messages name what was expected, never the input.

use core::fmt;
use core::marker::PhantomData;

use serde::de::{self, Deserialize, Deserializer, Visitor};
use serde::ser::{Serialize, Serializer};

use crate::{
    Amount, AnyAmount, AnySignedAmount, CurrencyCode, Decimal, DecimalAmount, SignedAmount,
    SignedDecimal, SignedDecimalAmount, StaticCurrency,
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
        serializer.serialize_str(self.code())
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

impl<C: StaticCurrency, const SUB: u8> Serialize for Amount<C, SUB> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.units())
    }
}

impl<'de, C: StaticCurrency, const SUB: u8> Deserialize<'de> for Amount<C, SUB> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (_, units) = deserializer.deserialize_any(UnitsVisitor {
            allow_negative: false,
        })?;
        Ok(Amount::from_units(units))
    }
}

impl<C: StaticCurrency, const SUB: u8> Serialize for SignedAmount<C, SUB> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.is_negative() {
            serializer.collect_str(&format_args!("-{}", self.units()))
        } else {
            serializer.collect_str(&self.units())
        }
    }
}

impl<'de, C: StaticCurrency, const SUB: u8> Deserialize<'de> for SignedAmount<C, SUB> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (negative, units) = deserializer.deserialize_any(UnitsVisitor {
            allow_negative: true,
        })?;
        Ok(SignedAmount::new(negative, units))
    }
}

impl<C: StaticCurrency> Serialize for DecimalAmount<C> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value().serialize(serializer)
    }
}

impl<'de, C: StaticCurrency> Deserialize<'de> for DecimalAmount<C> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(DecimalAmount::new(
            Decimal::deserialize(deserializer)?,
            C::INSTANCE,
        ))
    }
}

impl<C: StaticCurrency> Serialize for SignedDecimalAmount<C> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value().serialize(serializer)
    }
}

impl<'de, C: StaticCurrency> Deserialize<'de> for SignedDecimalAmount<C> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(SignedDecimalAmount::new(
            SignedDecimal::deserialize(deserializer)?,
            C::INSTANCE,
        ))
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AnyRepr<V> {
    units: V,
    currency: CurrencyCode,
}

impl Serialize for AnyAmount {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        AnyRepr {
            units: self.value(),
            currency: self.currency(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AnyAmount {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = AnyRepr::<Decimal>::deserialize(deserializer)?;
        Ok(AnyAmount::new(repr.units, repr.currency))
    }
}

impl Serialize for AnySignedAmount {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        AnyRepr {
            units: self.value(),
            currency: self.currency(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AnySignedAmount {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = AnyRepr::<SignedDecimal>::deserialize(deserializer)?;
        Ok(AnySignedAmount::new(repr.units, repr.currency))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currencies::{Btc, Usd};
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
        assert_eq!(serde_json::to_value(a).unwrap(), json!("150000"));
        let back: Amount<Btc, 3> = serde_json::from_value(json!("150000")).unwrap();
        assert_eq!(back, a);
        let back: Amount<Btc, 3> = serde_json::from_value(json!(150000)).unwrap();
        assert_eq!(back, a);
        assert!(serde_json::from_value::<Amount<Btc>>(json!("-1")).is_err());
        assert!(serde_json::from_value::<Amount<Btc>>(json!("1.5")).is_err());
        assert!(serde_json::from_value::<Amount<Btc>>(json!("+1")).is_err());
        let s = SignedAmount::<Usd>::new(true, 150);
        assert_eq!(serde_json::to_value(s).unwrap(), json!("-150"));
        let back: SignedAmount<Usd> = serde_json::from_value(json!("-150")).unwrap();
        assert_eq!(back, s);
        let back: SignedAmount<Usd> = serde_json::from_value(json!(-150)).unwrap();
        assert_eq!(back, s);
        let max: Amount<Usd> = serde_json::from_value(json!(u128::MAX.to_string())).unwrap();
        assert_eq!(max.units(), u128::MAX);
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
            json!({"units": "1.50", "currency": "USD"})
        );
        let back: AnyAmount =
            serde_json::from_value(json!({"units": "1.50", "currency": "USD"})).unwrap();
        assert_eq!(back, any);
        let signed = AnySignedAmount::from(SignedAmount::<Usd>::new(true, 150));
        assert_eq!(
            serde_json::to_value(signed).unwrap(),
            json!({"units": "-1.50", "currency": "USD"})
        );
        let back: SignedDecimalAmount<Usd> = serde_json::from_value(json!("-1.50")).unwrap();
        assert_eq!(back.value().to_string(), "-1.50");
    }
}
