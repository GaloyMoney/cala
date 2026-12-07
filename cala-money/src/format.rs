//! Text for people: an amount with its currency.
//!
//! Two forms. `canonical` is `1234.56 USD`: no grouping, the code after the
//! value, so it is unambiguous and stays parseable. `formatted` is
//! `$1,234.56`: a symbol where the currency has a common one, and the whole
//! part grouped in threes. Both show every digit the amount holds; neither
//! rounds.
//!
//! This module has no arithmetic and is not proved.

use crate::{
    Amount, Currency, CurrencyCode, DecimalAmount, SignedAmount, SignedDecimalAmount,
    StaticCurrency, raw,
};

#[cfg(creusot)]
use creusot_std::macros::trusted;

/// The symbol written before an amount of `code`, for the currencies that have
/// a widely recognised one.
#[cfg_attr(creusot, trusted)]
fn symbol(code: CurrencyCode) -> Option<&'static str> {
    match code {
        CurrencyCode::Usd => Some("$"),
        CurrencyCode::Eur => Some("€"),
        CurrencyCode::Gbp => Some("£"),
        CurrencyCode::Jpy => Some("¥"),
        CurrencyCode::Inr => Some("₹"),
        CurrencyCode::Btc => Some("₿"),
        _ => None,
    }
}

/// The whole and fractional digits of `units / 10^exponent`. The fraction has
/// exactly `exponent` digits, and is empty for `exponent == 0`.
#[cfg_attr(creusot, trusted)]
fn digits(units: u128, exponent: u8) -> (String, String) {
    match raw::narrow(units, exponent) {
        Some((whole, fraction)) if exponent > 0 => (
            whole.to_string(),
            format!("{fraction:0width$}", width = exponent as usize),
        ),
        _ => (units.to_string(), String::new()),
    }
}

/// `whole` with a comma between each group of three digits.
#[cfg_attr(creusot, trusted)]
fn grouped(whole: &str) -> String {
    let len = whole.len();
    let mut out = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && len.abs_diff(i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg_attr(creusot, trusted)]
fn canonical(negative: bool, units: u128, exponent: u8, code: CurrencyCode) -> String {
    let (whole, fraction) = digits(units, exponent);
    let sign = if negative { "-" } else { "" };
    if fraction.is_empty() {
        format!("{sign}{whole} {code}")
    } else {
        format!("{sign}{whole}.{fraction} {code}")
    }
}

#[cfg_attr(creusot, trusted)]
fn formatted(negative: bool, units: u128, exponent: u8, code: CurrencyCode) -> String {
    let (whole, fraction) = digits(units, exponent);
    let whole = grouped(&whole);
    let sign = if negative { "-" } else { "" };
    let point = if fraction.is_empty() { "" } else { "." };
    match symbol(code) {
        Some(symbol) => format!("{sign}{symbol}{whole}{point}{fraction}"),
        None => format!("{sign}{whole}{point}{fraction} {code}"),
    }
}

/// An amount as text.
pub trait FormatMoney {
    /// The value and the code, e.g. `1234.56 USD`. No grouping and no symbol,
    /// so it is unambiguous across currencies. For logs, payloads and anything
    /// a program may read.
    fn canonical(&self) -> String;

    /// For a person to read, e.g. `$1,234.56`: the symbol of the currency
    /// where it has a common one, the code after the value otherwise, and the
    /// whole part grouped in threes.
    fn formatted(&self) -> String;
}

impl<C: StaticCurrency, const SUB: u8> FormatMoney for Amount<C, SUB> {
    #[cfg_attr(creusot, trusted)]
    fn canonical(&self) -> String {
        canonical(false, self.units(), Self::exponent(), C::CODE)
    }

    #[cfg_attr(creusot, trusted)]
    fn formatted(&self) -> String {
        formatted(false, self.units(), Self::exponent(), C::CODE)
    }
}

impl<C: StaticCurrency, const SUB: u8> FormatMoney for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, trusted)]
    fn canonical(&self) -> String {
        canonical(self.is_negative(), self.units(), Self::exponent(), C::CODE)
    }

    #[cfg_attr(creusot, trusted)]
    fn formatted(&self) -> String {
        formatted(self.is_negative(), self.units(), Self::exponent(), C::CODE)
    }
}

impl<C: Currency> FormatMoney for DecimalAmount<C> {
    #[cfg_attr(creusot, trusted)]
    fn canonical(&self) -> String {
        let value = self.value();
        canonical(false, value.units(), value.exponent(), self.currency())
    }

    #[cfg_attr(creusot, trusted)]
    fn formatted(&self) -> String {
        let value = self.value();
        formatted(false, value.units(), value.exponent(), self.currency())
    }
}

impl<C: Currency> FormatMoney for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, trusted)]
    fn canonical(&self) -> String {
        let value = self.value();
        canonical(
            value.is_negative(),
            value.units(),
            value.exponent(),
            self.currency(),
        )
    }

    #[cfg_attr(creusot, trusted)]
    fn formatted(&self) -> String {
        let value = self.value();
        formatted(
            value.is_negative(),
            value.units(),
            value.exponent(),
            self.currency(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AnyAmount, AnySignedAmount, Decimal, SignedDecimal,
        currencies::{Btc, Jpy, Usd},
    };

    #[test]
    fn canonical_is_value_then_code() {
        assert_eq!(
            Amount::<Usd>::from_units(123_456).canonical(),
            "1234.56 USD"
        );
        assert_eq!(Amount::<Usd>::from_units(5).canonical(), "0.05 USD");
        assert_eq!(Amount::<Jpy>::from_units(1500).canonical(), "1500 JPY");
        assert_eq!(Amount::<Btc>::from_units(1).canonical(), "0.00000001 BTC");
        assert_eq!(
            Amount::<Usd, 3>::from_units(123_456).canonical(),
            "1.23456 USD"
        );
        assert_eq!(
            SignedAmount::<Usd>::new(true, 123_456).canonical(),
            "-1234.56 USD"
        );
    }

    #[test]
    fn formatted_groups_and_uses_a_symbol() {
        assert_eq!(Amount::<Usd>::from_units(123_456).formatted(), "$1,234.56");
        assert_eq!(Amount::<Usd>::from_units(99).formatted(), "$0.99");
        assert_eq!(
            Amount::<Usd>::from_units(100_000_000).formatted(),
            "$1,000,000.00"
        );
        assert_eq!(
            Amount::<Usd>::from_units(12_345_678).formatted(),
            "$123,456.78"
        );
        assert_eq!(Amount::<Jpy>::from_units(1500).formatted(), "¥1,500");
        assert_eq!(
            Amount::<Btc>::from_units(150_000_000).formatted(),
            "₿1.50000000"
        );
        assert_eq!(
            SignedAmount::<Usd>::new(true, 123_456).formatted(),
            "-$1,234.56"
        );
        assert_eq!(SignedAmount::<Usd>::new(false, 0).formatted(), "$0.00");
    }

    #[test]
    fn a_currency_without_a_symbol_shows_its_code() {
        let chf = AnyAmount::new(Decimal::try_new(123_456, 2).unwrap(), CurrencyCode::Chf);
        assert_eq!(chf.formatted(), "1,234.56 CHF");
        assert_eq!(chf.canonical(), "1234.56 CHF");
        let usdc = AnySignedAmount::new(
            SignedDecimal::try_new(true, 1_500_000, 6).unwrap(),
            CurrencyCode::Usdc,
        );
        assert_eq!(usdc.formatted(), "-1.500000 USDC");
        assert_eq!(usdc.canonical(), "-1.500000 USDC");
    }

    #[test]
    fn the_largest_value_is_grouped() {
        let max = Amount::<Jpy>::from_units(u128::MAX);
        assert_eq!(
            max.formatted(),
            "¥340,282,366,920,938,463,463,374,607,431,768,211,455"
        );
    }
}
