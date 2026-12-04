//! The text form of [`Decimal`] and [`SignedDecimal`]: a plain decimal with
//! exactly `exponent` digits after the point, no point when `exponent == 0`,
//! and a leading `-` for negatives. `Decimal { units: 150, exponent: 2 }` prints
//! `1.50`, and the exponent survives a round trip.
//!
//! Parsing accepts an optional `-`, at least one digit, and optionally a `.`
//! followed by at least one digit. Nothing else: no `+`, no exponent notation,
//! no whitespace, no underscores. `-0` parses to zero.

use core::fmt;
use core::str::FromStr;

use crate::{Decimal, ParseMoneyRejection, SignedDecimal, raw};

#[cfg(creusot)]
use creusot_std::macros::trusted;

/// Parses a decimal into its sign, units and exponent. Works on bytes and does
/// not allocate. More than 38 fractional digits, or units that do not fit in a
/// `u128`, are `InvalidDecimal`.
///
/// Not trusted: Creusot checks it for panics and overflow. It carries no
/// contract, as string content cannot be specified.
pub(crate) fn parse_decimal(input: &[u8]) -> Result<(bool, u128, u8), ParseMoneyRejection> {
    let mut i: usize = 0;
    let mut negative = false;
    if let Some(&b'-') = input.first() {
        negative = true;
        i = 1;
    }
    let mut units: u128 = 0;
    let mut seen_digit = false;
    // The integer digits, up to the point or the end.
    loop {
        let byte = match input.get(i) {
            Some(&byte) if byte != b'.' => byte,
            _ => break,
        };
        match push_digit(units, byte) {
            Some(u) => units = u,
            None => return Err(ParseMoneyRejection::InvalidDecimal),
        }
        seen_digit = true;
        i = match i.checked_add(1) {
            Some(next) => next,
            None => return Err(ParseMoneyRejection::InvalidDecimal),
        };
    }
    if !seen_digit {
        return Err(ParseMoneyRejection::InvalidDecimal);
    }
    let mut exponent: u8 = 0;
    if i < input.len() {
        // `input[i]` is the point; at least one digit must follow.
        i = match i.checked_add(1) {
            Some(next) => next,
            None => return Err(ParseMoneyRejection::InvalidDecimal),
        };
        if i == input.len() {
            return Err(ParseMoneyRejection::InvalidDecimal);
        }
        while let Some(&byte) = input.get(i) {
            if exponent >= raw::MAX_DIGITS {
                return Err(ParseMoneyRejection::InvalidDecimal);
            }
            match push_digit(units, byte) {
                Some(u) => units = u,
                None => return Err(ParseMoneyRejection::InvalidDecimal),
            }
            exponent = match exponent.checked_add(1) {
                Some(next) => next,
                None => return Err(ParseMoneyRejection::InvalidDecimal),
            };
            i = match i.checked_add(1) {
                Some(next) => next,
                None => return Err(ParseMoneyRejection::InvalidDecimal),
            };
        }
    }
    Ok((negative, units, exponent))
}

/// `units * 10 + digit`, or `None` when `byte` is not an ASCII digit or the
/// result does not fit.
// Plain comparisons, which Creusot reads without a library specification.
#[allow(clippy::manual_range_contains)]
fn push_digit(units: u128, byte: u8) -> Option<u128> {
    if byte < b'0' || byte > b'9' {
        return None;
    }
    match raw::widen(units, 1) {
        // `byte >= b'0'`, so `abs_diff` is the digit.
        Some(shifted) => raw::checked_add(shifted, byte.abs_diff(b'0') as u128),
        None => None,
    }
}

/// Writes `units / 10^exponent` in the text form, without the sign.
#[cfg_attr(creusot, trusted)]
fn write_unsigned(f: &mut fmt::Formatter<'_>, units: u128, exponent: u8) -> fmt::Result {
    match raw::narrow(units, exponent) {
        Some((whole, fraction)) if exponent > 0 => {
            write!(f, "{whole}.{fraction:0width$}", width = exponent as usize)
        }
        _ => write!(f, "{units}"),
    }
}

impl fmt::Display for Decimal {
    #[cfg_attr(creusot, trusted)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_unsigned(f, self.units(), self.exponent())
    }
}

impl fmt::Display for SignedDecimal {
    #[cfg_attr(creusot, trusted)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_negative() {
            f.write_str("-")?;
        }
        write_unsigned(f, self.units(), self.exponent())
    }
}

impl FromStr for Decimal {
    type Err = ParseMoneyRejection;

    /// A negative value, other than `-0`, is `InvalidDecimal`.
    #[cfg_attr(creusot, trusted)]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (negative, units, exponent) = parse_decimal(s.as_bytes())?;
        if negative && units != 0 {
            return Err(ParseMoneyRejection::InvalidDecimal);
        }
        Decimal::try_new(units, exponent).map_err(|_| ParseMoneyRejection::InvalidDecimal)
    }
}

impl FromStr for SignedDecimal {
    type Err = ParseMoneyRejection;

    #[cfg_attr(creusot, trusted)]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (negative, units, exponent) = parse_decimal(s.as_bytes())?;
        SignedDecimal::try_new(negative, units, exponent)
            .map_err(|_| ParseMoneyRejection::InvalidDecimal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip_signed(text: &str) {
        let value: SignedDecimal = text.parse().unwrap();
        assert_eq!(value.to_string(), text, "round trip of {text:?}");
    }

    #[test]
    fn formats() {
        assert_eq!(Decimal::try_new(150, 2).unwrap().to_string(), "1.50");
        assert_eq!(Decimal::try_new(5, 3).unwrap().to_string(), "0.005");
        assert_eq!(Decimal::try_new(0, 2).unwrap().to_string(), "0.00");
        assert_eq!(Decimal::try_new(7, 0).unwrap().to_string(), "7");
        assert_eq!(
            SignedDecimal::try_new(true, 150, 2).unwrap().to_string(),
            "-1.50"
        );
        assert_eq!(
            SignedDecimal::try_new(true, 0, 2).unwrap().to_string(),
            "0.00"
        );
    }

    #[test]
    fn round_trips_edge_values() {
        let max = u128::MAX.to_string();
        let max_38 = format!("3.{}", &max[1..]);
        let tiny = format!("0.{}1", "0".repeat(37));
        for text in [
            "0",
            "0.0",
            "0.00000000000000000000000000000000000000",
            "1",
            "-1",
            "1.50",
            "-1.50",
            "0.001",
            "-0.001",
            "1000",
            "12345678901234567890.12345678901",
            max.as_str(),
            max_38.as_str(),
            tiny.as_str(),
        ] {
            round_trip_signed(text);
        }
        let decimal: Decimal = "1.500".parse().unwrap();
        assert_eq!((decimal.units(), decimal.exponent()), (1500, 3));
        assert_eq!(decimal.to_string(), "1.500");
    }

    #[test]
    fn leading_zeros_and_negative_zero() {
        let value: SignedDecimal = "007.50".parse().unwrap();
        assert_eq!((value.units(), value.exponent()), (750, 2));
        assert_eq!(value.to_string(), "7.50");
        let zero: SignedDecimal = "-0".parse().unwrap();
        assert!(zero.is_zero());
        assert!(!zero.is_negative());
        let zero: Decimal = "-0.00".parse().unwrap();
        assert_eq!((zero.units(), zero.exponent()), (0, 2));
    }

    #[test]
    fn rejects() {
        let too_big = format!("{}0", u128::MAX);
        let too_fine = format!("0.{}1", "0".repeat(38));
        for text in [
            "",
            "-",
            ".",
            ".5",
            "5.",
            "-.5",
            "+1",
            "1e5",
            "1E5",
            " 1",
            "1 ",
            "1_000",
            "1.2.3",
            "--1",
            "1-",
            "0x10",
            "NaN",
            "Infinity",
            "١",
            too_big.as_str(),
            too_fine.as_str(),
        ] {
            assert!(
                matches!(
                    text.parse::<SignedDecimal>(),
                    Err(ParseMoneyRejection::InvalidDecimal)
                ),
                "{text:?} should be rejected"
            );
        }
        assert!(matches!(
            "-1".parse::<Decimal>(),
            Err(ParseMoneyRejection::InvalidDecimal)
        ));
        // The largest value at 38 places is accepted; one more digit is not.
        let max_places = format!("0.{}", "9".repeat(38));
        assert!(max_places.parse::<Decimal>().is_ok());
    }
}
