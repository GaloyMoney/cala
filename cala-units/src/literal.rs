//! Decimal literals checked at compile time: [`dec!`](crate::dec) and
//! [`sdec!`](crate::sdec).
//!
//! The parser is a `const fn`, so a literal is parsed while the program is
//! built and a bad one does not build. It accepts what `FromStr` accepts
//! (an optional `-`, digits, and optionally a point followed by digits) plus
//! `_` between digits, as in a Rust number.

#[cfg(creusot)]
use creusot_std::macros::trusted;

/// The sign, units and exponent of a decimal literal. `None` when the text is
/// not a decimal, has more than 38 fractional digits, or its units do not fit
/// in a `u128`.
///
/// It has no contract: string content cannot be specified. It is total, and
/// its callers check the exponent themselves.
#[cfg_attr(creusot, trusted)]
pub(crate) const fn parse_literal(text: &str) -> Option<(bool, u128, u8)> {
    let mut rest = text.as_bytes();
    let mut negative = false;
    if let Some((b'-', tail)) = rest.split_first() {
        negative = true;
        rest = tail;
    }
    let mut units: u128 = 0;
    let mut exponent: u8 = 0;
    let mut whole_digits = false;
    let mut point = false;
    let mut fraction_digits = false;
    while let Some((&byte, tail)) = rest.split_first() {
        rest = tail;
        match byte {
            b'_' => {
                if !whole_digits {
                    return None;
                }
            }
            b'.' => {
                if point || !whole_digits {
                    return None;
                }
                point = true;
            }
            b'0'..=b'9' => {
                let shifted = match units.checked_mul(10) {
                    Some(shifted) => shifted,
                    None => return None,
                };
                units = match shifted.checked_add(byte.abs_diff(b'0') as u128) {
                    Some(units) => units,
                    None => return None,
                };
                if point {
                    exponent = match exponent.checked_add(1) {
                        Some(exponent) => exponent,
                        None => return None,
                    };
                    if exponent > crate::raw::MAX_DIGITS {
                        return None;
                    }
                    fraction_digits = true;
                } else {
                    whole_digits = true;
                }
            }
            _ => return None,
        }
    }
    if !whole_digits || (point && !fraction_digits) {
        return None;
    }
    Some((negative, units, exponent))
}

/// An unsigned [`Decimal`](crate::Decimal) from a literal, checked when the
/// program is built. The scale is the number of digits written after the
/// point.
///
/// ```
/// use cala_units::{dec, Decimal};
/// let rate: Decimal = dec!(3.65);
/// assert_eq!((rate.unscaled(), rate.scale()), (365, 2));
/// assert_eq!(dec!(1_000).unscaled(), 1000);
/// const FEE: Decimal = dec!(0.50);
/// assert_eq!((FEE.unscaled(), FEE.scale()), (50, 2));
/// ```
///
/// A literal that is not a non-negative decimal does not build:
///
/// ```compile_fail
/// let _ = cala_units::dec!(-1.5);
/// ```
///
/// ```compile_fail
/// let _ = cala_units::dec!(1e5);
/// ```
#[macro_export]
macro_rules! dec {
    ($($literal:tt)+) => {
        const {
            let parsed =
                $crate::Decimal::parse_literal(stringify!($($literal)+));
            assert!(parsed.is_some(), "not a non-negative decimal literal");
            $crate::Decimal::literal_or_zero(parsed)
        }
    };
}

/// A [`SignedDecimal`](crate::SignedDecimal) from a literal, checked when the
/// program is built.
///
/// ```
/// use cala_units::{sdec, SignedDecimal};
/// let loss: SignedDecimal = sdec!(-12.5);
/// assert!(loss.is_negative());
/// assert_eq!((loss.unscaled(), loss.scale()), (125, 1));
/// assert!(!sdec!(-0).is_negative());
/// ```
///
/// ```compile_fail
/// let _ = cala_units::sdec!(1.2.3);
/// ```
#[macro_export]
macro_rules! sdec {
    ($($literal:tt)+) => {
        const {
            let parsed =
                $crate::SignedDecimal::parse_literal(stringify!($($literal)+));
            assert!(parsed.is_some(), "not a decimal literal");
            $crate::SignedDecimal::literal_or_zero(parsed)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::{Decimal, SignedDecimal};

    #[test]
    fn literals_parse_like_text() {
        for text in [
            "0",
            "7",
            "1.5",
            "1.50",
            "0.000001",
            "67123.45",
            "-0",
            "-1.5",
            "",
            "-",
            ".",
            "1.",
            ".5",
            "1..2",
            "1.2.3",
            "+1",
            "1e5",
            " 1",
            "1 ",
            "abc",
            "340282366920938463463374607431768211455",
            "340282366920938463463374607431768211456",
            "0.00000000000000000000000000000000000001",
            "0.000000000000000000000000000000000000001",
        ] {
            let literal = parse_literal(text);
            let parsed = crate::text::parse_decimal(text.as_bytes()).ok();
            assert_eq!(literal, parsed, "{text:?}");
        }
    }

    #[test]
    fn underscores_separate_digits() {
        assert_eq!(parse_literal("1_000.50"), Some((false, 100_050, 2)));
        assert_eq!(parse_literal("1_000_000"), Some((false, 1_000_000, 0)));
        assert_eq!(parse_literal("_1"), None);
        assert_eq!(parse_literal("-_1"), None);
    }

    #[test]
    fn the_macros_build_constants() {
        const RATE: Decimal = crate::dec!(3.65);
        assert_eq!((RATE.unscaled(), RATE.scale()), (365, 2));
        assert_eq!(crate::dec!(1_000).unscaled(), 1000);
        assert_eq!(crate::dec!(0.50).scale(), 2);
        const LOSS: SignedDecimal = crate::sdec!(-12.5);
        assert!(LOSS.is_negative());
        assert_eq!((LOSS.unscaled(), LOSS.scale()), (125, 1));
        assert!(!crate::sdec!(-0).is_negative());
        assert_eq!(crate::sdec!(7).unscaled(), 7);
        assert_eq!(RATE, "3.65".parse::<Decimal>().unwrap());
    }
}
