//! Text for people: an amount with its currency.
//!
//! Two forms. `canonical` is `1234.56 USD`: no grouping, the code after the
//! value, so it is unambiguous and stays parseable. `formatted` is localized,
//! e.g. `$1,234.56`, `€1.234,56` or `₹12,34,567.89`: the symbol of the
//! currency, before or after the amount as is usual for it, and the
//! separators and digit grouping of its region (`format_table.rs`).
//!
//! Both show at least the decimal places of the currency (`15` dollars is
//! `15.00`) and every digit the amount holds beyond them. Neither rounds.
//!
//! This module has no arithmetic and is not proved.

use crate::{
    Amount, Currency, CurrencyCode, DecimalAmount, SignedAmount, SignedDecimalAmount,
    format_table::{Region, style},
    raw,
};

#[cfg(creusot)]
use creusot_std::macros::trusted;

/// The whole and fractional digits of `units / 10^exponent`. The fraction has
/// `exponent` digits, padded with zeros to the decimal places of `code` when
/// that is more, and is empty when both are zero.
#[cfg_attr(creusot, trusted)]
fn digits(units: u128, exponent: u8, code: CurrencyCode) -> (String, String) {
    let (whole, mut fraction) = match raw::narrow(units, exponent) {
        Some((whole, fraction)) if exponent > 0 => (
            whole.to_string(),
            format!("{fraction:0width$}", width = exponent as usize),
        ),
        _ => (units.to_string(), String::new()),
    };
    for _ in exponent..code.minor_exponent() {
        fraction.push('0');
    }
    (whole, fraction)
}

/// `whole` with `separator` between groups of digits: the last three, then
/// groups of `step`.
#[cfg_attr(creusot, trusted)]
fn grouped(whole: &str, separator: char, step: usize) -> String {
    let mut reversed = String::new();
    let mut in_group: usize = 0;
    let mut size: usize = 3;
    for digit in whole.chars().rev() {
        if in_group == size {
            reversed.push(separator);
            in_group = 0;
            size = step;
        }
        reversed.push(digit);
        in_group = in_group.saturating_add(1);
    }
    reversed.chars().rev().collect()
}

#[cfg_attr(creusot, trusted)]
fn canonical(negative: bool, units: u128, exponent: u8, code: CurrencyCode) -> String {
    let (whole, fraction) = digits(units, exponent, code);
    let sign = if negative { "-" } else { "" };
    if fraction.is_empty() {
        format!("{sign}{whole} {code}")
    } else {
        format!("{sign}{whole}.{fraction} {code}")
    }
}

#[cfg_attr(creusot, trusted)]
fn formatted(negative: bool, units: u128, exponent: u8, code: CurrencyCode) -> String {
    let (region, symbol, symbol_first) = style(code);
    let (group, point, step) = match region {
        Region::EnUs => (',', '.', 3),
        Region::EnIn => (',', '.', 2),
        Region::EnEu => ('.', ',', 3),
        Region::EnBy => (' ', ',', 3),
    };
    let (whole, fraction) = digits(units, exponent, code);
    let mut amount = grouped(&whole, group, step);
    if !fraction.is_empty() {
        amount.push(point);
        amount.push_str(&fraction);
    }
    let sign = if negative { "-" } else { "" };
    if symbol_first {
        format!("{sign}{symbol}{amount}")
    } else {
        format!("{sign}{amount}{symbol}")
    }
}

/// An amount as text.
pub trait FormatMoney {
    /// The value and the code, e.g. `1234.56 USD`. No grouping and no symbol,
    /// so it is unambiguous across currencies. For logs, payloads and anything
    /// a program may read.
    fn canonical(&self) -> String;

    /// For a person to read, localized to the currency: `$1,234.56`,
    /// `€1.234,56`, `₹12,34,567.89`, `15.000000USDC`. The symbol, its place
    /// and the separators are those of the currency's region.
    fn formatted(&self) -> String;
}

impl<C: Currency, const SUB: u8> FormatMoney for Amount<C, SUB> {
    #[cfg_attr(creusot, trusted)]
    fn canonical(&self) -> String {
        canonical(false, self.units(), self.unit_exponent(), self.currency())
    }

    #[cfg_attr(creusot, trusted)]
    fn formatted(&self) -> String {
        formatted(false, self.units(), self.unit_exponent(), self.currency())
    }
}

impl<C: Currency, const SUB: u8> FormatMoney for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, trusted)]
    fn canonical(&self) -> String {
        canonical(
            self.is_negative(),
            self.units(),
            self.unit_exponent(),
            self.currency(),
        )
    }

    #[cfg_attr(creusot, trusted)]
    fn formatted(&self) -> String {
        formatted(
            self.is_negative(),
            self.units(),
            self.unit_exponent(),
            self.currency(),
        )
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

    fn any(units: u128, exponent: u8, code: CurrencyCode) -> AnyAmount {
        AnyAmount::new(Decimal::try_new(units, exponent).unwrap(), code)
    }

    /// The exact strings lana-bank's tests pinned for its formatter.
    #[test]
    fn formatted_matches_lana_bank() {
        assert_eq!(Amount::<Usd>::from_units(0).formatted(), "$0.00");
        assert_eq!(Amount::<Usd>::from_units(1).formatted(), "$0.01");
        assert_eq!(Amount::<Usd>::from_units(1500).formatted(), "$15.00");
        assert_eq!(Amount::<Btc>::from_units(1).formatted(), "₿0.00000001");
        assert_eq!(
            Amount::<Btc>::from_units(100_000_000).formatted(),
            "₿1.00000000"
        );
        // 15 major units, held at exponent 0: padded to the currency's places.
        assert_eq!(any(15, 0, CurrencyCode::USD).formatted(), "$15.00");
        assert_eq!(any(1, 0, CurrencyCode::BTC).formatted(), "₿1.00000000");
        assert_eq!(any(15, 0, CurrencyCode::Usdc).formatted(), "15.000000USDC");
        assert_eq!(SignedAmount::<Usd>::new(true, 500).formatted(), "-$5.00");
        assert_eq!(any(0, 0, CurrencyCode::USD).canonical(), "0.00 USD");
        assert_eq!(
            Amount::<Btc>::from_units(2_100_000_000_000_000).canonical(),
            "21000000.00000000 BTC"
        );
        assert_eq!(SignedAmount::<Usd>::new(true, 500).canonical(), "-5.00 USD");
    }

    #[test]
    fn formatted_follows_the_region_of_the_currency() {
        // EnEu: a point between groups, a comma before the fraction.
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Eur).formatted(),
            "€1.234.567,89"
        );
        // EnUs with the symbol first.
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Gbp).formatted(),
            "£1,234,567.89"
        );
        assert_eq!(any(123_456, 2, CurrencyCode::Chf).formatted(), "Fr1,234.56");
        // EnIn: the last three digits, then groups of two.
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Inr).formatted(),
            "₹12,34,567.89"
        );
        assert_eq!(any(12_345, 2, CurrencyCode::Inr).formatted(), "₹123.45");
        // EnBy: a space between groups, a comma, and the symbol after.
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Pln).formatted(),
            "1 234 567,89zł"
        );
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Sek).formatted(),
            "1 234 567,89kr"
        );
        // EnEu with the symbol after.
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Dkk).formatted(),
            "1.234.567,89kr."
        );
        // A symbol after the amount, with no space.
        let usdc = AnySignedAmount::new(
            SignedDecimal::try_new(true, 1_500_000, 6).unwrap(),
            CurrencyCode::Usdc,
        );
        assert_eq!(usdc.formatted(), "-1.500000USDC");
        assert_eq!(usdc.canonical(), "-1.500000 USDC");
    }

    #[test]
    fn every_currency_formats() {
        for &code in CurrencyCode::ALL {
            let text = any(123_456_789, 2, code).formatted();
            assert!(text.contains('1') && text.contains("567"), "{code}: {text}");
            assert!(!any(1, 0, code).canonical().is_empty());
        }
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
