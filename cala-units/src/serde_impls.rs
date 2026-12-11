//! | a quantity of a [`Dimensionless`] unit | `{"number": "12.5", "unit": "percent"}`: the unit is its name |serde for numbers, quantities and money (feature `serde`).
//!
//! | Type | JSON form |
//! |---|---|
//! | a number: `Decimal`, `DecimalAt<N, S>` | its decimal text, `"1.50"`; a fixed scale writes exactly its places |
//! | `CurrencyCode` (= `AnyCurrency`) | a string, wherever it appears: as a value, a `unit`, `quote` / `base` of a rate, a map key |
//! | `CurrencyInfo` (a standalone currency) | `{"code": "<code>", "minor_units_per_major": <count>, "is_iso": <bool>}`; on read all three are required and must agree with the currency table |
//! | a quantity of a [`Dimensionless`] unit | as its number: the unit has no name |
//! | money: `Quantity<C, N>` for a currency `C`, static or runtime | `{"number": "1.50", "unit": "USD", "currency": {"code": "USD", "minor_units_per_major": 100, "is_iso": true}}` |
//! | a rate: `Quantity<Per<Q, B>, N>`, static or runtime | `{"number": "65000.00", "unit": {"quote": "USD", "base": "BTC"}}` |
//!
//! Each layer adds to the one below: a quantity is its number under `number`
//! and its unit under `unit`, and money adds what is known of the currency
//! under `currency`. The same key is the same thing everywhere.
//!
//! On read, a number at a fixed scale takes a string only, with no more
//! places than its scale holds: fewer are widened, a digit past it is rejected. A floating
//! `Decimal` also reads a JSON integer; no number reads a float. `currency`
//! is not needed to read money; when it is there it must be about `unit`. A
//! currency fixed by its type rejects any other code.
//!
//! [`Rational`](crate::Rational) and [`Share`](crate::Share) have no stored form:
//! they are for arithmetic, and what is stored is quantized. A stored rate is
//! a quantized `Rate`, such as `Rate<Usd, Btc, DecimalAt<18>>`.
//!
//! Error messages name what was expected, never the input.

use core::fmt;
use core::marker::PhantomData;

use serde::de::{
    self, Deserialize, DeserializeOwned, Deserializer, IgnoredAny, MapAccess, Visitor,
};
use serde::ser::{Serialize, SerializeStruct, Serializer};

use crate::{
    AnyScale, AtScale, Currency, CurrencyCode, Dimensionless, FixedPoint, Per, Quantity, Scale,
    Sign, SubUnitScale, Unit, UnitScale,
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

impl<S: Sign> FromDecimalInput for FixedPoint<AnyScale, S> {
    const EXPECTED: &'static str = if S::SIGNED {
        "a decimal string or integer"
    } else {
        "a non-negative decimal string or integer"
    };

    fn from_text(text: &str) -> Option<Self> {
        crate::text::parse_floating(text).ok()
    }

    fn from_integer(negative: bool, magnitude: u128) -> Option<Self> {
        if negative && magnitude != 0 && !S::SIGNED {
            return None;
        }
        Some(FixedPoint::from_stored(
            magnitude,
            0,
            negative && S::SIGNED,
            AnyScale::from_raw(0),
        ))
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

impl<S: Sign> Serialize for FixedPoint<AnyScale, S> {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        serializer.collect_str(self)
    }
}

impl<'de, S: Sign> Deserialize<'de> for FixedPoint<AnyScale, S> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DecimalVisitor {
            floats: false,
            target: PhantomData,
        })
    }
}

impl Serialize for CurrencyCode {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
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

/// Reads an integer count from a string or a JSON integer, not negative.
pub(crate) struct UnitsVisitor;

const UNITS_EXPECTED: &str = "an integer unit count as a string or integer";

impl Visitor<'_> for UnitsVisitor {
    type Value = u128;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(UNITS_EXPECTED)
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<u128, E> {
        if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
            return Err(E::custom(UNITS_EXPECTED));
        }
        v.parse().map_err(|_| E::custom(UNITS_EXPECTED))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<u128, E> {
        Ok(u128::from(v))
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> Result<u128, E> {
        Ok(v)
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<u128, E> {
        u128::try_from(v).map_err(|_| E::custom(UNITS_EXPECTED))
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> Result<u128, E> {
        u128::try_from(v).map_err(|_| E::custom(UNITS_EXPECTED))
    }
}

/// An integer count, as `minor_units_per_major` of a currency: a JSON number
/// when it fits in 64 bits, which every JSON reader can hold as an integer,
/// and a string above that. Read from either.
#[doc(hidden)]
pub struct Units(pub(crate) u128);

impl Serialize for Units {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        match u64::try_from(self.0) {
            Ok(units) => serializer.serialize_u64(units),
            Err(_) => serializer.collect_str(&self.0),
        }
    }
}

impl<'de> Deserialize<'de> for Units {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Units(deserializer.deserialize_any(UnitsVisitor)?))
    }
}

/// The decimal text of a number whose scale is fixed by its type or its
/// unit. A string only: a JSON integer is not read as one, so an integer
/// count written by an older form does not read as a whole number.
#[doc(hidden)]
pub struct DecimalText<S: Sign>(pub(crate) FixedPoint<AnyScale, S>);

const TEXT_EXPECTED: &str = "a decimal string";
const UNSIGNED_TEXT_EXPECTED: &str = "a decimal string, not negative";
const DOES_NOT_FIT: &str = "a decimal the scale holds exactly";

impl<'de, S: Sign> Deserialize<'de> for DecimalText<S> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TextVisitor<S>(PhantomData<S>);

        impl<S: Sign> TextVisitor<S> {
            const EXPECTED: &'static str = if S::SIGNED {
                TEXT_EXPECTED
            } else {
                UNSIGNED_TEXT_EXPECTED
            };
        }

        impl<S: Sign> Visitor<'_> for TextVisitor<S> {
            type Value = DecimalText<S>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(Self::EXPECTED)
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<DecimalText<S>, E> {
                crate::text::parse_floating(v)
                    .map(DecimalText)
                    .map_err(|_| E::custom(Self::EXPECTED))
            }
        }

        deserializer.deserialize_str(TextVisitor(PhantomData))
    }
}

impl<const N: i8, S: Sign> Serialize for FixedPoint<AtScale<N>, S> {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        serializer.collect_str(self)
    }
}

impl<'de, const N: i8, S: Sign> Deserialize<'de> for FixedPoint<AtScale<N>, S> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let () = AtScale::<N>::VALID;
        let DecimalText(text) = DecimalText::<S>::deserialize(deserializer)?;
        text.rescale_in(AtScale::<N>)
            .map_err(|_| de::Error::custom(DOES_NOT_FIT))
    }
}

/// A number that can be stored next to its unit: a fixed-point number. An
/// [`Rational`](crate::Rational) value is not one; it has no stored form.
///
/// Every number is written as its decimal text. Next to a unit it is under
/// the key `number`.
pub trait NumberWire: Copy {
    /// What is read for the number before it meets its unit.
    #[doc(hidden)]
    type Raw: DeserializeOwned;

    /// The number, paired with the unit it was read next to.
    #[doc(hidden)]
    fn attach<U: Unit>(raw: Self::Raw, unit: U) -> Result<Quantity<U, Self>, &'static str>;

    /// Writes the number.
    #[doc(hidden)]
    fn write<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error>;
}

impl<const N: i8, S: Sign> NumberWire for FixedPoint<AtScale<N>, S> {
    type Raw = Self;

    fn attach<U: Unit>(raw: Self, unit: U) -> Result<Quantity<U, Self>, &'static str> {
        Ok(Quantity::new(raw, unit))
    }

    fn write<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        self.serialize(serializer)
    }
}

impl<S: Sign> NumberWire for FixedPoint<AnyScale, S>
where
    Self: Serialize + DeserializeOwned,
{
    type Raw = Self;

    fn attach<U: Unit>(raw: Self, unit: U) -> Result<Quantity<U, Self>, &'static str> {
        Ok(Quantity::new(raw, unit))
    }

    fn write<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        self.serialize(serializer)
    }
}

/// The scale the unit dictates, for a number read next to it.
fn unit_scale<U: Unit>(unit: U) -> UnitScale {
    UnitScale::from_raw(unit.natural_scale().scale())
}

/// A number at its unit's scale is written as its decimal at that scale
/// (`"1.50"` for 150 cents) and read exactly at it: a string with fewer
/// places is widened, one with a digit past it is rejected.
impl<S: Sign> NumberWire for FixedPoint<UnitScale, S> {
    type Raw = DecimalText<S>;

    fn attach<U: Unit>(raw: DecimalText<S>, unit: U) -> Result<Quantity<U, Self>, &'static str> {
        let number = raw
            .0
            .rescale_in(unit_scale(unit))
            .map_err(|_| DOES_NOT_FIT)?;
        Ok(Quantity::pair(number, unit))
    }

    fn write<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        serializer.collect_str(self)
    }
}

/// A sub-unit number is written as its decimal at the full resolved scale
/// (`"54.945000000000"` for USD at `X = 10`) and read exactly at that scale:
/// a string with fewer places is widened, one with a digit past it is rejected.
impl<const X: u8, S: Sign> NumberWire for FixedPoint<SubUnitScale<X>, S> {
    type Raw = DecimalText<S>;

    fn attach<U: Unit>(raw: DecimalText<S>, unit: U) -> Result<Quantity<U, Self>, &'static str> {
        let scale = SubUnitScale::<X>::resolve_from(unit.natural_scale().scale())
            .map_err(|_| "a sub-unit scale within -38..=38")?;
        let number = raw.0.rescale_in(scale).map_err(|_| DOES_NOT_FIT)?;
        Ok(Quantity::pair(number, unit))
    }

    fn write<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        serializer.collect_str(self)
    }
}

/// How a unit is written next to a number, by how many currency codes name
/// it: none for a [`Dimensionless`] unit, which is written as its own name
/// (`"percent"`); one for a currency; two for [`Per`] of two currencies. A currency
/// fixed by its type is written like one carried at run time. Implemented by
/// every currency, by [`Per`] of two currencies, and by every
/// [`Dimensionless`] unit, so a unit declared outside cala gets the serde
/// form by implementing [`Dimensionless`].
#[doc(hidden)]
pub trait UnitWire: Unit {
    /// How many currency codes name the unit: 0, 1 or 2.
    const CODES: usize;

    /// The name of a unit that no currency code names.
    const NAME: &'static str = "";

    /// The codes to write: the currency, or the quote and the base.
    fn codes(self) -> [Option<CurrencyCode>; 2];

    /// The unit for the codes read.
    fn from_codes(codes: [Option<CurrencyCode>; 2]) -> Result<Self, &'static str>;
}

impl<U: Dimensionless> UnitWire for U {
    const CODES: usize = 0;
    const NAME: &'static str = <U as Dimensionless>::NAME;

    fn codes(self) -> [Option<CurrencyCode>; 2] {
        [None, None]
    }

    fn from_codes(_: [Option<CurrencyCode>; 2]) -> Result<Self, &'static str> {
        Ok(U::unit())
    }
}

impl UnitWire for CurrencyCode {
    const CODES: usize = 1;

    fn codes(self) -> [Option<CurrencyCode>; 2] {
        [Some(self), None]
    }

    fn from_codes(codes: [Option<CurrencyCode>; 2]) -> Result<Self, &'static str> {
        let [code, _] = codes;
        code.ok_or("a currency")
    }
}

impl<Q: Currency, B: Currency> UnitWire for Per<Q, B> {
    const CODES: usize = 2;

    fn codes(self) -> [Option<CurrencyCode>; 2] {
        [Some(self.0.code()), Some(self.1.code())]
    }

    fn from_codes(codes: [Option<CurrencyCode>; 2]) -> Result<Self, &'static str> {
        let [quote, base] = codes;
        Ok(Per(currency_of(quote)?, currency_of(base)?))
    }
}

/// [`UnitWire`] for a static currency, written by `define_currency!`: its
/// code is written, and a different code is rejected on read.
#[cfg(feature = "serde")]
#[doc(hidden)]
#[macro_export]
macro_rules! __wire_static {
    ($name:ident) => {
        impl $crate::UnitWire for $name {
            const CODES: usize = 1;

            fn codes(self) -> [Option<$crate::CurrencyCode>; 2] {
                [Some(<Self as $crate::Currency>::code(self)), None]
            }

            fn from_codes(codes: [Option<$crate::CurrencyCode>; 2]) -> Result<Self, &'static str> {
                let [code, _] = codes;
                $crate::__currency_of(code)
            }
        }
    };
}

/// The currency for a code read from JSON. Never fails for a runtime
/// currency; for a static one, fails for any code but its own.
#[doc(hidden)]
pub fn currency_of<C: Currency>(code: Option<CurrencyCode>) -> Result<C, &'static str> {
    let code = code.ok_or("a currency")?;
    C::from_code(code).map_err(|_| "a currency this type does not hold")
}

/// The key of the number of a quantity.
const NUMBER_KEY: &str = "number";
/// The key of the unit of a quantity: a currency code, or the two of a rate.
const UNIT_KEY: &str = "unit";
/// The key of the facts about the currency of money.
const CURRENCY_KEY: &str = "currency";
const QUOTE_KEY: &str = "quote";
const BASE_KEY: &str = "base";

/// The unit of a rate: `{"quote": "<code>", "base": "<code>"}`.
struct RateUnit {
    quote: CurrencyCode,
    base: CurrencyCode,
}

impl Serialize for RateUnit {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        let mut s = serializer.serialize_struct("RateUnit", 2)?;
        s.serialize_field(QUOTE_KEY, &self.quote)?;
        s.serialize_field(BASE_KEY, &self.base)?;
        s.end()
    }
}

impl<'de> Deserialize<'de> for RateUnit {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RateUnitVisitor;

        impl<'de> Visitor<'de> for RateUnitVisitor {
            type Value = RateUnit;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object with `quote` and `base`")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RateUnit, A::Error> {
                let mut quote: Option<CurrencyCode> = None;
                let mut base: Option<CurrencyCode> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        QUOTE_KEY => quote = Some(map.next_value()?),
                        BASE_KEY => base = Some(map.next_value()?),
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(RateUnit {
                    quote: quote.ok_or_else(|| de::Error::missing_field(QUOTE_KEY))?,
                    base: base.ok_or_else(|| de::Error::missing_field(BASE_KEY))?,
                })
            }
        }

        deserializer.deserialize_map(RateUnitVisitor)
    }
}

/// Reads `{"number": <number>, "unit": <unit>}` for a quantity whose unit
/// has a name, with `"currency"` next to them for money. Unknown fields are
/// ignored, as a derived struct ignores them.
struct NamedVisitor<N> {
    codes: usize,
    name: &'static str,
    number: PhantomData<N>,
}

impl<'de, N: NumberWire> Visitor<'de> for NamedVisitor<N> {
    type Value = (N::Raw, [Option<CurrencyCode>; 2]);

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object with `number` and `unit`")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut number: Option<N::Raw> = None;
        let mut codes: Option<[Option<CurrencyCode>; 2]> = None;
        let mut currency: Option<crate::CurrencyInfo> = None;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                NUMBER_KEY => number = Some(map.next_value()?),
                UNIT_KEY if self.codes == 2 => {
                    let RateUnit { quote, base } = map.next_value()?;
                    codes = Some([Some(quote), Some(base)]);
                }
                UNIT_KEY if self.codes == 0 => {
                    let name: String = map.next_value()?;
                    if name != self.name {
                        return Err(de::Error::custom("the unit of this type"));
                    }
                    codes = Some([None, None]);
                }
                UNIT_KEY => codes = Some([Some(map.next_value()?), None]),
                CURRENCY_KEY if self.codes == 1 => currency = Some(map.next_value()?),
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let number = number.ok_or_else(|| de::Error::missing_field(NUMBER_KEY))?;
        let codes = codes.ok_or_else(|| de::Error::missing_field(UNIT_KEY))?;
        // The currency facts are an annotation: not needed to read the
        // number, but when they are there they must be about the unit.
        if let Some(info) = currency
            && codes != [Some(CurrencyCode::from(info)), None]
        {
            return Err(de::Error::custom("`currency` with the code of `unit`"));
        }
        Ok((number, codes))
    }
}

/// A number written through [`NumberWire::write`].
struct Written<'a, N>(&'a N);

impl<N: NumberWire> Serialize for Written<'_, N> {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        self.0.write(serializer)
    }
}

// One implementation serves every unit, so a type written over `C: Currency`
// can derive serde, and a static currency and a runtime one have one form.

impl<U: UnitWire, N: NumberWire> Serialize for Quantity<U, N> {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        match (U::CODES, self.unit().codes()) {
            (1, [Some(code), _]) => {
                let mut s = serializer.serialize_struct("Quantity", 3)?;
                s.serialize_field(NUMBER_KEY, &Written(&self.number()))?;
                s.serialize_field(UNIT_KEY, &code)?;
                s.serialize_field(CURRENCY_KEY, &crate::CurrencyInfo::from(code))?;
                s.end()
            }
            (2, [Some(quote), Some(base)]) => {
                let mut s = serializer.serialize_struct("Quantity", 2)?;
                s.serialize_field(NUMBER_KEY, &Written(&self.number()))?;
                s.serialize_field(UNIT_KEY, &RateUnit { quote, base })?;
                s.end()
            }
            _ => {
                let mut s = serializer.serialize_struct("Quantity", 2)?;
                s.serialize_field(NUMBER_KEY, &Written(&self.number()))?;
                s.serialize_field(UNIT_KEY, U::NAME)?;
                s.end()
            }
        }
    }
}

impl<'de, U: UnitWire, N: NumberWire> Deserialize<'de> for Quantity<U, N> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (raw, codes) = deserializer.deserialize_map(NamedVisitor::<N> {
            codes: U::CODES,
            name: U::NAME,
            number: PhantomData,
        })?;
        let unit = U::from_codes(codes).map_err(de::Error::custom)?;
        N::attach(raw, unit).map_err(de::Error::custom)
    }
}

/// The key of the minor units in one major unit of a currency.
const PER_MAJOR_KEY: &str = "minor_units_per_major";

// ----------------------------------------------------- a standalone currency

impl Serialize for crate::CurrencyInfo {
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        let mut s = serializer.serialize_struct("CurrencyInfo", 3)?;
        s.serialize_field("code", &self.code())?;
        s.serialize_field(PER_MAJOR_KEY, &Units(self.minor_units_per_major()))?;
        s.serialize_field("is_iso", &self.is_iso())?;
        s.end()
    }
}

impl<'de> Deserialize<'de> for crate::CurrencyInfo {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(CurrencyInfoVisitor)
    }
}

/// Reads `{"code", "minor_units_per_major", "is_iso"}`: all three required,
/// and the last two must agree with the currency table.
struct CurrencyInfoVisitor;

impl<'de> Visitor<'de> for CurrencyInfoVisitor {
    type Value = crate::CurrencyInfo;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object with `code`, `minor_units_per_major` and `is_iso`")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut code: Option<CurrencyCode> = None;
        let mut per_major: Option<u128> = None;
        let mut is_iso: Option<bool> = None;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "code" => code = Some(map.next_value()?),
                PER_MAJOR_KEY => {
                    let Units(n) = map.next_value()?;
                    per_major = Some(n);
                }
                "is_iso" => is_iso = Some(map.next_value()?),
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let code = code.ok_or_else(|| de::Error::missing_field("code"))?;
        let per_major = per_major.ok_or_else(|| de::Error::missing_field(PER_MAJOR_KEY))?;
        let is_iso = is_iso.ok_or_else(|| de::Error::missing_field("is_iso"))?;
        let info = crate::CurrencyInfo::from(code);
        if per_major != info.minor_units_per_major() {
            return Err(de::Error::custom(
                "`minor_units_per_major` equal to the currency's own",
            ));
        }
        if is_iso != info.is_iso() {
            return Err(de::Error::custom("`is_iso` equal to the currency's own"));
        }
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AnyCurrency, Decimal, DecimalAt, Money, Rate, Signed, SignedDecimal,
        currencies::{Btc, Usd},
    };
    use serde_json::json;

    fn usd_info() -> serde_json::Value {
        json!({"code": "USD", "minor_units_per_major": 100, "is_iso": true})
    }

    #[test]
    fn floating_is_a_string() {
        let v: SignedDecimal = "-1.50".parse().unwrap();
        assert_eq!(serde_json::to_value(v).unwrap(), json!("-1.50"));
        let back: SignedDecimal = serde_json::from_value(json!("-1.50")).unwrap();
        assert_eq!((back.unscaled(), back.scale()), (150, 2));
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
    fn a_fixed_scale_is_its_decimal_text() {
        let a = DecimalAt::<2>::from_unscaled(150);
        assert_eq!(serde_json::to_value(a).unwrap(), json!("1.50"));
        assert_eq!(
            serde_json::from_value::<DecimalAt<2>>(json!("1.50")).unwrap(),
            a
        );
        // Every place of the scale is written, and fewer are widened on read.
        let fine = DecimalAt::<6>::from_unscaled(1_500_000);
        assert_eq!(serde_json::to_value(fine).unwrap(), json!("1.500000"));
        assert_eq!(
            serde_json::from_value::<DecimalAt<6>>(json!("1.5")).unwrap(),
            fine
        );
        // A digit past the scale is rejected, not rounded; zeros past it are not digits lost.
        assert_eq!(
            serde_json::from_value::<DecimalAt<2>>(json!("1.500")).unwrap(),
            a
        );
        assert!(serde_json::from_value::<DecimalAt<2>>(json!("1.501")).is_err());
        // A string only: an integer is not read as a count, nor as a whole
        // number, and a float is not read at all.
        assert!(serde_json::from_value::<DecimalAt<2>>(json!(150)).is_err());
        assert!(serde_json::from_value::<DecimalAt<2>>(json!(1.5)).is_err());
        assert!(serde_json::from_value::<DecimalAt<2>>(json!("-1.50")).is_err());
        assert!(serde_json::from_value::<DecimalAt<2>>(json!("+1.50")).is_err());
        let s = -DecimalAt::<2, Signed>::from(a);
        assert_eq!(serde_json::to_value(s).unwrap(), json!("-1.50"));
        assert_eq!(
            serde_json::from_value::<DecimalAt<2, Signed>>(json!("-1.50")).unwrap(),
            s
        );
        // A negative scale counts thousands: the text is the whole number.
        let k: DecimalAt<-3> = serde_json::from_value(json!("7000")).unwrap();
        assert_eq!(k.unscaled(), 7);
        assert_eq!(serde_json::to_value(k).unwrap(), json!("7000"));
        assert!(serde_json::from_value::<DecimalAt<-3>>(json!("7001")).is_err());
        // The whole range of the count round-trips.
        let max = DecimalAt::<2>::from_unscaled(u128::MAX);
        let value = serde_json::to_value(max).unwrap();
        assert_eq!(serde_json::from_value::<DecimalAt<2>>(value).unwrap(), max);
    }

    #[test]
    fn money_is_a_number_a_unit_and_its_currency() {
        // Minor units of a runtime currency.
        let f = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 150);
        let value = serde_json::to_value(f).unwrap();
        assert_eq!(
            value,
            json!({"number": "1.50", "unit": "USD", "currency": usd_info()})
        );
        let back: Money<AnyCurrency> = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(back, f);
        assert_eq!(back.scale(), 2);

        // A currency fixed by its type has the same form, and reads it.
        let typed = Money::<Usd>::from_minor(150);
        assert_eq!(serde_json::to_value(typed).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<Money<Usd>>(value.clone()).unwrap(),
            typed
        );
        // It rejects any other currency.
        assert!(serde_json::from_value::<Money<Btc>>(value).is_err());
        assert!(
            serde_json::from_value::<Money<Btc>>(json!({"number": "1.50", "unit": "USD"})).is_err()
        );

        // The number is at the scale of its type: every place is written.
        let fine = Money::<AnyCurrency, DecimalAt<6>>::new(
            DecimalAt::from_unscaled(1_500_000),
            CurrencyCode::USD,
        );
        let value = serde_json::to_value(fine).unwrap();
        assert_eq!(
            value,
            json!({"number": "1.500000", "unit": "USD", "currency": usd_info()})
        );
        assert_eq!(
            serde_json::from_value::<Money<AnyCurrency, DecimalAt<6>>>(value).unwrap(),
            fine
        );
        let floating =
            Money::<AnyCurrency, Decimal>::new("1.5".parse().unwrap(), CurrencyCode::USD);
        let value = serde_json::to_value(floating).unwrap();
        assert_eq!(
            value,
            json!({"number": "1.5", "unit": "USD", "currency": usd_info()})
        );
        // One form: what one number type wrote, another reads when it can
        // hold the value exactly.
        assert_eq!(
            serde_json::from_value::<Money<AnyCurrency>>(value.clone()).unwrap(),
            f
        );
        assert_eq!(
            serde_json::from_value::<Money<AnyCurrency, DecimalAt<6>>>(value).unwrap(),
            fine
        );

        // Yen has no minor unit; bitcoin has eight places.
        let yen = Money::<AnyCurrency>::of_minor(CurrencyCode::Jpy, 150);
        let value = serde_json::to_value(yen).unwrap();
        assert_eq!(value.get("number"), Some(&json!("150")));
        assert_eq!(
            serde_json::from_value::<Money<AnyCurrency>>(value).unwrap(),
            yen
        );
        let big = Money::<AnyCurrency>::of_minor(CurrencyCode::BTC, u128::from(u64::MAX) + 1);
        let value = serde_json::to_value(big).unwrap();
        assert_eq!(value.get("number"), Some(&json!("184467440737.09551616")));
        assert_eq!(
            value.get("currency"),
            Some(&json!({"code": "BTC", "minor_units_per_major": 100_000_000, "is_iso": false}))
        );
        assert_eq!(
            serde_json::from_value::<Money<AnyCurrency>>(value).unwrap(),
            big
        );
        let s = -crate::aliases::SignedAnyMinorUnits::of_minor(CurrencyCode::USD, 5);
        let value = serde_json::to_value(s).unwrap();
        assert_eq!(value.get("number"), Some(&json!("-0.05")));
        assert_eq!(
            serde_json::from_value::<crate::aliases::SignedAnyMinorUnits>(value).unwrap(),
            s
        );
    }

    #[test]
    fn money_is_read_strictly() {
        type Any = Money<AnyCurrency>;
        // `currency` is an annotation: money reads without it.
        let bare: Any = serde_json::from_value(json!({"number": "1.50", "unit": "USD"})).unwrap();
        assert_eq!(bare, Any::of_minor(CurrencyCode::USD, 150));
        // Fewer places than the currency's are widened.
        let short: Any = serde_json::from_value(json!({"number": "1.5", "unit": "USD"})).unwrap();
        assert_eq!(short, bare);
        for bad in [
            // More places than the currency has.
            json!({"number": "1.505", "unit": "USD"}),
            json!({"number": "1.5", "unit": "JPY"}),
            // Not a decimal string.
            json!({"number": 150, "unit": "USD"}),
            json!({"number": 1.5, "unit": "USD"}),
            json!({"number": "-1.50", "unit": "USD"}),
            // A missing or invalid unit.
            json!({"number": "1.50"}),
            json!({"number": "1.50", "unit": "usd"}),
            json!({"unit": "USD"}),
            // `currency` about another currency, or disagreeing with the table.
            json!({"number": "1.50", "unit": "USD", "currency":
                {"code": "EUR", "minor_units_per_major": 100, "is_iso": true}}),
            json!({"number": "1.50", "unit": "USD", "currency":
                {"code": "USD", "minor_units_per_major": 1000, "is_iso": true}}),
            // The forms before this one.
            json!({"currency": "USD", "minor_units": 150, "minor_units_per_major": 100}),
            json!({"currency": "USD", "count": 150}),
            json!({"currency": "USD", "value": "1.50"}),
            json!({"currency": "USD", "units": 150}),
            json!("1.50"),
            json!(150),
        ] {
            assert!(serde_json::from_value::<Any>(bad.clone()).is_err(), "{bad}");
        }
        assert!(
            serde_json::from_value::<crate::aliases::SignedAnyMinorUnits>(
                json!({"number": "-0.001", "unit": "JPY"})
            )
            .is_err()
        );
    }

    #[test]
    fn a_quantized_rate_round_trips_and_returns_from_exact() {
        // A stored rate is quantized; arithmetic converts it to `Rational`, and
        // rounding back at its own scale returns it unchanged.
        let rate: Rate<Usd, Btc, DecimalAt<18>> =
            Quantity::new("50000.123456789012345678".parse().unwrap(), Per(Usd, Btc));
        let value = serde_json::to_value(rate).unwrap();
        assert_eq!(
            value,
            json!({
                "number": "50000.123456789012345678",
                "unit": {"quote": "USD", "base": "BTC"}
            })
        );
        let back: Rate<Usd, Btc, DecimalAt<18>> = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(back, rate);
        let (again, rest): (Rate<Usd, Btc, DecimalAt<18>>, _) = back
            .with_rational_number()
            .round_with_remainder(crate::Rounding::TowardZero)
            .unwrap();
        assert!(rest.is_zero());
        assert_eq!(again, rate);
        // The other way round is another unit.
        assert!(serde_json::from_value::<Rate<Btc, Usd, DecimalAt<18>>>(value).is_err());

        let any: Quantity<Per<CurrencyCode, CurrencyCode>, DecimalAt<2>> = Quantity::new(
            DecimalAt::from_unscaled(5_000_000),
            Per(CurrencyCode::USD, CurrencyCode::BTC),
        );
        let value = serde_json::to_value(any).unwrap();
        assert_eq!(
            value,
            json!({"number": "50000.00", "unit": {"quote": "USD", "base": "BTC"}})
        );
        let back: Quantity<Per<CurrencyCode, CurrencyCode>, DecimalAt<2>> =
            serde_json::from_value(value).unwrap();
        assert_eq!(back, any);
        assert!(
            serde_json::from_value::<Quantity<Per<CurrencyCode, CurrencyCode>, DecimalAt<2>>>(
                json!({"number": "50000.00", "unit": "USD"})
            )
            .is_err()
        );
    }

    /// A type written once over `C: Currency` derives serde for both kinds.
    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    #[serde(bound = "")]
    struct Posting<C: Currency> {
        amount: Money<C, FixedPoint<AnyScale>>,
        delta: Money<C, FixedPoint<AnyScale, Signed>>,
    }

    #[test]
    fn a_generic_type_derives_serde() {
        let fixed = Posting::<Usd> {
            amount: Quantity::new("1.50".parse().unwrap(), Usd),
            delta: Quantity::new("-0.05".parse().unwrap(), Usd),
        };
        let value = serde_json::to_value(&fixed).unwrap();
        assert_eq!(
            value,
            json!({
                "amount": {"number": "1.50", "unit": "USD", "currency": usd_info()},
                "delta": {"number": "-0.05", "unit": "USD", "currency": usd_info()},
            })
        );
        assert_eq!(
            serde_json::from_value::<Posting<Usd>>(value.clone()).unwrap(),
            fixed
        );

        // The same JSON for a currency carried at run time.
        let code = CurrencyCode::USD;
        let runtime = Posting::<AnyCurrency> {
            amount: Quantity::new("1.50".parse().unwrap(), code),
            delta: Quantity::new("-0.05".parse().unwrap(), code),
        };
        assert_eq!(serde_json::to_value(&runtime).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<Posting<AnyCurrency>>(value).unwrap(),
            runtime
        );
    }

    #[test]
    fn a_standalone_currency_is_an_object() {
        let usd = crate::CurrencyInfo::from(CurrencyCode::USD);
        let value = serde_json::to_value(usd).unwrap();
        assert_eq!(
            value,
            json!({"code": "USD", "minor_units_per_major": 100, "is_iso": true})
        );
        assert_eq!(
            serde_json::from_value::<crate::CurrencyInfo>(value).unwrap(),
            usd
        );
        let btc = crate::CurrencyInfo::from(CurrencyCode::BTC);
        let value = serde_json::to_value(btc).unwrap();
        assert_eq!(
            value,
            json!({"code": "BTC", "minor_units_per_major": 100_000_000, "is_iso": false})
        );
        assert_eq!(
            serde_json::from_value::<crate::CurrencyInfo>(value).unwrap(),
            btc
        );
        assert_eq!(CurrencyCode::from(btc), CurrencyCode::BTC);

        // All three keys are required and must agree with the table.
        for bad in [
            json!({"code": "USD", "minor_units_per_major": 1000, "is_iso": true}),
            json!({"code": "USD", "minor_units_per_major": 100, "is_iso": false}),
            json!({"code": "BTC", "minor_units_per_major": 100_000_000, "is_iso": true}),
            json!({"code": "USD", "minor_units_per_major": 100}),
            json!({"code": "USD", "is_iso": true}),
            json!({"minor_units_per_major": 100, "is_iso": true}),
            json!({"code": "USD", "minor_units_per_major": 100, "is_fiat": true}),
            json!("USD"),
        ] {
            assert!(
                serde_json::from_value::<crate::CurrencyInfo>(bad.clone()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_currency_inside_a_value_stays_a_string() {
        // As a value of its own, `AnyCurrency` (= `CurrencyCode`) is the code.
        assert_eq!(
            serde_json::to_value(CurrencyCode::USD).unwrap(),
            json!("USD")
        );
        // Inside an amount and a rate.
        let amount = Money::<AnyCurrency>::of_minor(CurrencyCode::Eur, 1);
        let value = serde_json::to_value(amount).unwrap();
        assert_eq!(value.get("unit"), Some(&json!("EUR")));
        let rate: Quantity<Per<CurrencyCode, CurrencyCode>, Decimal> = Quantity::new(
            "1.08".parse().unwrap(),
            Per(CurrencyCode::Eur, CurrencyCode::USD),
        );
        let value = serde_json::to_value(rate).unwrap();
        assert_eq!(
            value,
            json!({"number": "1.08", "unit": {"quote": "EUR", "base": "USD"}})
        );
        // As a map key.
        let mut balances = std::collections::BTreeMap::new();
        balances.insert(CurrencyCode::USD, amount);
        let value = serde_json::to_value(&balances).unwrap();
        assert!(value.get("USD").is_some());
        let back: std::collections::BTreeMap<CurrencyCode, Money<AnyCurrency>> =
            serde_json::from_value(value).unwrap();
        assert_eq!(back, balances);
    }
}
