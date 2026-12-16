//! GraphQL for money and declared units (feature `graphql`).
//!
//! | GraphQL | Rust | Written as | Read from |
//! |---|---|---|---|
//! | `scalar Decimal` | [`SignedDecimal`] and nothing else | the decimal text, `"1234.56"`; trailing zeros are kept | a string, or an integer; never a float |
//! | `scalar CurrencyCode` | [`CurrencyCode`] | the code, `"USD"` | a string holding a known code |
//! | `type Money` | [`Money`], built `From` any stored quantity of a currency | `number` (major units, exact), `currency` (a `Currency`), `formatted(rounding, negative)` (text for a person, see [`MoneyRounding`] and [`NegativeStyle`]), `isZero`, `isNegative` | |
//! | `type Currency` | [`CurrencyInfo`] and nothing else | `code`, `decimalPlaces` (2 for USD), `isIso`, `symbol`, `symbolFirst` | |
//! | `input MoneyInput` | [`MoneyInput`], read `TryFrom` into a quantity of a currency | | `number` and `currency` |
//! | one scalar per declared unit | `Quantity<U, DecimalAt<N>>` for a [`NamedUnit`] `U` declared `scale = N` | the number at the unit's scale, `"80.000000000000"` | a string, or an integer; never a float |
//! | `Signed…` scalar of a unit | `Quantity<U, DecimalAt<N, Signed>>` | `"-1.500000000000"` | as above, negative allowed |
//!
//! # One GraphQL name, one Rust type
//!
//! `async-graphql` panics when a schema is built if two Rust types register
//! one GraphQL name. So no scalar is written over all number types: the GraphQL
//! scalar `Decimal` is the Rust type [`SignedDecimal`] (cala's unsigned
//! [`Decimal`](crate::Decimal) has no scalar), and a unit scalar exists only for
//! a quantity at its unit's own declared scale. These are not GraphQL types
//! (they do not compile as a field): a quantity of a unit declared `scale =
//! any`, a [`Rational`](crate::Rational) quantity, a quantity at a scale other
//! than its unit's, and money held as a quantity of a currency (use [`Money`]).
//!
//! A unit scalar is named from [`NamedUnit::NAME`]: `ltv_percent` is
//! `LtvPercent`, and `SignedLtvPercent` when signed. The `name` given to
//! [`define_unit!`](crate::define_unit) must therefore be unique within a
//! schema.
//!
//! A quantity at its unit's scale is a field:
//!
//! ```
//! use async_graphql::Object;
//! use cala_units::Quantity;
//! cala_units::define_unit! { pub struct LtvPercent; name = "ltv_percent"; per_one = 100; scale = 12; }
//! struct Query;
//! #[Object]
//! impl Query {
//!     async fn ltv(&self) -> Quantity<LtvPercent> { todo!() }
//! }
//! ```
//!
//! and these are not:
//!
//! ```compile_fail
//! use async_graphql::Object;
//! use cala_units::{Percent, Quantity};
//! struct Query;
//! #[Object]
//! impl Query {
//!     async fn ltv(&self) -> Quantity<Percent> { todo!() }
//! }
//! ```
//!
//! ```compile_fail
//! use async_graphql::Object;
//! use cala_units::{Quantity, Rational};
//! cala_units::define_unit! { pub struct LtvPercent; name = "ltv_percent"; per_one = 100; scale = 12; }
//! struct Query;
//! #[Object]
//! impl Query {
//!     async fn ltv(&self) -> Quantity<LtvPercent, Rational> { todo!() }
//! }
//! ```
//!
//! ```compile_fail
//! use async_graphql::Object;
//! use cala_units::{DecimalAt, Quantity};
//! cala_units::define_unit! { pub struct LtvPercent; name = "ltv_percent"; per_one = 100; scale = 12; }
//! struct Query;
//! #[Object]
//! impl Query {
//!     async fn ltv(&self) -> Quantity<LtvPercent, DecimalAt<4>> { todo!() }
//! }
//! ```
//!
//! # Reading
//!
//! The number of an input is read by the rules of the JSON form (`serde`): a
//! number with fewer places than the target scale is widened, one with a digit
//! past it is rejected, a negative number is rejected for an unsigned target,
//! and a currency fixed by its type rejects any other code. They are applied by
//! the same code ([`NumberWire::attach`], [`UnitWire::from_codes`]).
//!
//! Error messages name what was expected (the field, or the scalar), never the
//! input.
//!
//! `Money` and `MoneyInput` live here, not at the crate root, which already
//! has a [`Money`](crate::Money) alias.

use std::borrow::Cow;
use std::fmt;

use async_graphql::{
    ComplexObject, Enum, InputObject, InputValueError, InputValueResult, Object, Scalar,
    ScalarType, SimpleObject, TypeName, Value,
};

use crate::serde_impls::{DecimalText, FromDecimalInput};
use crate::{
    AnyScale, AtScale, Currency, CurrencyCode, CurrencyInfo, DisplayPlaces, FixedPoint,
    FormatMoney, FormatOptions, NamedUnit, NegativeStyle, NumberWire, Quantity, Rounding, Scale,
    Sign, Signed, SignedDecimal, SubUnitScale, UnitScale, UnitWire,
};

/// Reads a decimal from a GraphQL string or integer. A float is not read.
fn read_decimal<S: Sign>(value: &Value) -> Option<FixedPoint<AnyScale, S>> {
    type Number<S> = FixedPoint<AnyScale, S>;
    match value {
        Value::String(text) => <Number<S>>::from_text(text),
        Value::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => <Number<S>>::from_integer(i < 0, u128::from(i.unsigned_abs())),
            (None, Some(u)) => <Number<S>>::from_integer(false, u128::from(u)),
            (None, None) => None,
        },
        _ => None,
    }
}

/// What a decimal of sign `S` is read as, for a message.
fn expected_decimal<S: Sign>() -> &'static str {
    <FixedPoint<AnyScale, S> as FromDecimalInput>::EXPECTED
}

fn rejected<T: async_graphql::InputType>(name: &str, expected: &str) -> InputValueError<T> {
    InputValueError::custom(format!("{name}: expected {expected}"))
}

// ------------------------------------------------------------------ Decimal

/// A signed decimal number, exact, written as a string: "1234.56". Read from
/// a string or an integer, never from a float.
#[Scalar(name = "Decimal")]
impl ScalarType for SignedDecimal {
    fn parse(value: Value) -> InputValueResult<Self> {
        read_decimal::<Signed>(&value)
            .ok_or_else(|| rejected("Decimal", expected_decimal::<Signed>()))
    }

    fn to_value(&self) -> Value {
        Value::String(self.to_string())
    }
}

// ------------------------------------------------------------- CurrencyCode

/// A currency code, such as "USD".
#[Scalar(name = "CurrencyCode")]
impl ScalarType for CurrencyCode {
    fn parse(value: Value) -> InputValueResult<Self> {
        match &value {
            Value::String(text) => text
                .parse()
                .map_err(|_| rejected("CurrencyCode", "a known currency code")),
            _ => Err(rejected("CurrencyCode", "a known currency code")),
        }
    }

    fn to_value(&self) -> Value {
        Value::String(self.to_string())
    }
}

// -------------------------------------------------- the number of a quantity

/// A fixed-point number a GraphQL input can be turned into: it names the
/// sign, and builds what [`NumberWire::attach`] reads from a decimal.
#[doc(hidden)]
pub trait StoredNumber: NumberWire {
    /// The sign of the number.
    type Sign: Sign;

    /// What [`NumberWire::attach`] reads, for a decimal as written.
    fn raw_from(number: FixedPoint<AnyScale, Self::Sign>) -> Result<Self::Raw, &'static str>;
}

impl<const N: i8, S: Sign> StoredNumber for FixedPoint<AtScale<N>, S> {
    type Sign = S;

    fn raw_from(number: FixedPoint<AnyScale, S>) -> Result<Self, &'static str> {
        number
            .rescale_in(AtScale::<N>)
            .map_err(|_| crate::serde_impls::DOES_NOT_FIT)
    }
}

impl<S: Sign> StoredNumber for FixedPoint<UnitScale, S> {
    type Sign = S;

    fn raw_from(number: FixedPoint<AnyScale, S>) -> Result<DecimalText<S>, &'static str> {
        Ok(DecimalText(number))
    }
}

impl<const X: u8, S: Sign> StoredNumber for FixedPoint<SubUnitScale<X>, S> {
    type Sign = S;

    fn raw_from(number: FixedPoint<AnyScale, S>) -> Result<DecimalText<S>, &'static str> {
        Ok(DecimalText(number))
    }
}

// ------------------------------------------------------------ unit scalars

/// The name of the scalar of a unit: its [`NamedUnit::NAME`] in
/// `PascalCase`, with `Signed` before it for a signed number.
impl<U, const N: i8, S: Sign> TypeName for Quantity<U, FixedPoint<AtScale<N>, S>>
where
    U: NamedUnit<NaturalScale = AtScale<N>> + Send + Sync,
{
    fn type_name() -> Cow<'static, str> {
        let mut name = String::new();
        if S::SIGNED {
            name.push_str("Signed");
        }
        for word in U::NAME.split('_') {
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                name.extend(first.to_uppercase());
                name.push_str(chars.as_str());
            }
        }
        Cow::Owned(name)
    }
}

/// A quantity of a declared unit, written as its number at the unit's scale.
/// The unit is the scalar's name.
#[Scalar(name_type)]
impl<U, const N: i8, S: Sign> ScalarType for Quantity<U, FixedPoint<AtScale<N>, S>>
where
    U: NamedUnit<NaturalScale = AtScale<N>> + Send + Sync,
{
    fn parse(value: Value) -> InputValueResult<Self> {
        let name = <Self as TypeName>::type_name();
        let number =
            read_decimal::<S>(&value).ok_or_else(|| rejected(&name, expected_decimal::<S>()))?;
        let raw = <FixedPoint<AtScale<N>, S> as StoredNumber>::raw_from(number)
            .map_err(|expected| rejected::<Self>(&name, expected))?;
        <FixedPoint<AtScale<N>, S> as NumberWire>::attach(raw, U::instance())
            .map_err(|expected| rejected(&name, expected))
    }

    fn to_value(&self) -> Value {
        Value::String(self.number().to_string())
    }
}

// ------------------------------------------------------------------- Money

/// A currency, with what a reader without the currency table needs to know
/// about it.
#[Object(name = "Currency")]
impl CurrencyInfo {
    /// The code, such as "USD".
    #[graphql(name = "code")]
    async fn field_code(&self) -> CurrencyCode {
        self.code()
    }

    /// How many decimal places an amount in this currency has: 2 for USD, 8
    /// for BTC, 0 for JPY.
    async fn decimal_places(&self) -> i32 {
        i32::from(self.code().minor_scale())
    }

    /// Whether the code is on the ISO 4217 list. That list also holds metals,
    /// fund units and test codes, so this is not the same as fiat.
    #[graphql(name = "isIso")]
    async fn field_is_iso(&self) -> bool {
        self.is_iso()
    }

    /// The symbol written with an amount: $, €, ₿, or the code where the
    /// currency has none.
    #[graphql(name = "symbol")]
    async fn field_symbol(&self) -> &'static str {
        self.symbol()
    }

    /// Whether the symbol goes before the amount ($1.00) or after it
    /// (1.00 USDC).
    #[graphql(name = "symbolFirst")]
    async fn field_symbol_first(&self) -> bool {
        self.symbol_first()
    }
}

/// How an amount is rounded for `Money.formatted`.
#[derive(Enum, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoneyRounding {
    /// As held, with the currency's places: $12,345.67.
    #[default]
    Exact,
    /// To whole units, half away from zero: $12,346.
    Whole,
    /// To thousands, half away from zero: $12,000.
    Thousand,
}

impl MoneyRounding {
    /// What `formatted` writes for this rounding.
    fn places(self) -> DisplayPlaces {
        let rounded = |scale| DisplayPlaces::Rounded {
            scale,
            rounding: Rounding::HalfAwayFromZero,
        };
        match self {
            MoneyRounding::Exact => DisplayPlaces::Exact,
            MoneyRounding::Whole => rounded(AnyScale::zero_scale()),
            // `-3` is inside `-38..=38`, so `from_raw` holds.
            MoneyRounding::Thousand => rounded(AnyScale::from_raw(-3)),
        }
    }
}

/// An amount of a currency.
#[derive(SimpleObject, Clone, Debug, PartialEq, Eq)]
#[graphql(complex)]
pub struct Money {
    /// The amount in major units at the precision it is held, exact:
    /// "1234.56".
    pub number: SignedDecimal,
    /// The currency of the amount.
    pub currency: CurrencyInfo,
}

impl Money {
    fn quantity(&self) -> Quantity<CurrencyCode, SignedDecimal> {
        Quantity::new(self.number, self.currency.code())
    }
}

#[ComplexObject]
impl Money {
    /// The amount for a person to read, written as is usual for its currency:
    /// `$1,234.56`, `€1.234,56`. Not for a program to read; use `number`.
    async fn formatted(
        &self,
        #[graphql(default)] rounding: MoneyRounding,
        #[graphql(default)] negative: NegativeStyle,
    ) -> async_graphql::Result<String> {
        let options = FormatOptions {
            places: rounding.places(),
            negative,
        };
        Ok(self.quantity().formatted_with(options)?)
    }

    /// Whether the amount is exactly zero.
    async fn is_zero(&self) -> bool {
        self.quantity().is_zero()
    }

    /// Whether the amount is below zero.
    async fn is_negative(&self) -> bool {
        self.quantity().is_negative()
    }
}

impl<C: Currency, Sc: Scale, S: Sign> From<Quantity<C, FixedPoint<Sc, S>>> for Money {
    fn from(money: Quantity<C, FixedPoint<Sc, S>>) -> Self {
        let n = money.number();
        Money {
            number: FixedPoint::from_stored(
                n.stored_units(),
                n.stored_exponent(),
                n.is_negative(),
                AnyScale::from_raw(n.scale()),
            ),
            currency: money.currency().into(),
        }
    }
}

/// An amount of a currency, as an input.
#[derive(InputObject, Clone, Debug, PartialEq, Eq)]
pub struct MoneyInput {
    /// The amount in major units: "1234.56".
    pub number: SignedDecimal,
    /// The currency of the amount.
    pub currency: CurrencyCode,
}

/// Why a [`MoneyInput`] is not a quantity: the field, and what it must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoneyInputError {
    /// The input field that was rejected.
    pub field: &'static str,
    /// What the field must be.
    pub expected: &'static str,
}

impl fmt::Display for MoneyInputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: expected {}", self.field, self.expected)
    }
}

impl std::error::Error for MoneyInputError {}

impl<C, N> TryFrom<MoneyInput> for Quantity<C, N>
where
    C: Currency + UnitWire,
    N: StoredNumber,
{
    type Error = MoneyInputError;

    fn try_from(input: MoneyInput) -> Result<Self, Self::Error> {
        let in_field = |field| move |expected| MoneyInputError { field, expected };
        let n = input.number;
        let magnitude_only = n.is_negative() && !<N::Sign as Sign>::SIGNED;
        if magnitude_only {
            return Err(MoneyInputError {
                field: "number",
                expected: expected_decimal::<N::Sign>(),
            });
        }
        let number = FixedPoint::<AnyScale, N::Sign>::from_stored(
            n.stored_units(),
            n.stored_exponent(),
            n.is_negative(),
            AnyScale::from_raw(n.scale()),
        );
        let unit = C::from_codes([Some(input.currency), None]).map_err(in_field("currency"))?;
        let raw = N::raw_from(number).map_err(in_field("number"))?;
        N::attach(raw, unit).map_err(in_field("number"))
    }
}
