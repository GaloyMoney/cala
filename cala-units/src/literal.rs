//! Decimal literals checked at compile time: [`dec!`](crate::dec),
//! [`sdec!`](crate::sdec) and [`qty!`](crate::qty).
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

/// `units` units of `10^-exponent` as units of `10^-target`: `None` when
/// `target` is negative or above 38, has fewer places than the literal, or
/// the units overflow.
#[cfg_attr(creusot, trusted)]
pub(crate) const fn literal_units_at(units: u128, exponent: u8, target: i8) -> Option<u128> {
    if target < 0 || target > 38 {
        return None;
    }
    #[allow(clippy::cast_sign_loss)]
    let target = target as u8;
    if exponent > target {
        return None;
    }
    let mut units = units;
    let mut places = exponent;
    while places < target {
        units = match units.checked_mul(10) {
            Some(u) => u,
            None => return None,
        };
        places = match places.checked_add(1) {
            Some(p) => p,
            None => return None,
        };
    }
    Some(units)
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
///
/// `scale = N` gives a decimal whose scale is in the type, a
/// [`DecimalAt<N>`](crate::DecimalAt), as `scale = N` does in
/// [`qty!`](crate::qty). A literal with more places does not build:
///
/// ```
/// use cala_units::{dec, DecimalAt};
/// const ONE: DecimalAt<18> = dec!(1, scale = 18);
/// assert_eq!(ONE.unscaled(), 1_000_000_000_000_000_000);
/// assert_eq!(dec!(1.00, scale = 2), DecimalAt::<2>::from_unscaled(100));
/// ```
///
/// ```compile_fail
/// let _ = cala_units::dec!(0.055, scale = 2);
/// ```
///
/// A [`Decimal`](crate::Decimal) with padding is written with the padding:
/// `dec!(0.050000)` has scale 6.
#[macro_export]
macro_rules! dec {
    ($value:literal, scale = $scale:literal $(,)?) => {
        const {
            match <$crate::FixedPoint<$crate::AtScale<$scale>, $crate::Unsigned>>::parse_literal_at(
                stringify!($value),
            ) {
                Some(value) => value,
                None => panic!("not a non-negative decimal literal with at most `scale` places"),
            }
        }
    };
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
///
/// `scale = N` gives a signed decimal whose scale is in the type, a
/// [`DecimalAt<N, Signed>`](crate::DecimalAt), as in [`dec!`](crate::dec):
///
/// ```
/// use cala_units::{sdec, DecimalAt, Signed};
/// const LOSS: DecimalAt<6, Signed> = sdec!(-0.05, scale = 6);
/// assert_eq!((LOSS.unscaled(), LOSS.is_negative()), (50_000, true));
/// ```
///
/// ```compile_fail
/// let _ = cala_units::sdec!(-0.055, scale = 2);
/// ```
#[macro_export]
macro_rules! sdec {
    (- $value:literal, scale = $scale:literal $(,)?) => {
        const {
            match <$crate::FixedPoint<$crate::AtScale<$scale>, $crate::Signed>>::parse_literal_at(
                concat!("-", stringify!($value)),
            ) {
                Some(value) => value,
                None => panic!("not a decimal literal with at most `scale` places"),
            }
        }
    };
    ($value:literal, scale = $scale:literal $(,)?) => {
        const {
            match <$crate::FixedPoint<$crate::AtScale<$scale>, $crate::Signed>>::parse_literal_at(
                stringify!($value),
            ) {
                Some(value) => value,
                None => panic!("not a decimal literal with at most `scale` places"),
            }
        }
    };
    ($($literal:tt)+) => {
        const {
            let parsed =
                $crate::SignedDecimal::parse_literal(stringify!($($literal)+));
            assert!(parsed.is_some(), "not a decimal literal");
            $crate::SignedDecimal::literal_or_zero(parsed)
        }
    };
}

/// A [`Quantity`](crate::Quantity) of a unit fixed by its type, from a
/// literal, checked when the program is built and usable in a `const`: for
/// every such unit, cala's own and one declared with
/// [`define_unit!`](crate::define_unit) alike. The number is at the unit's
/// natural scale (for a unit at any scale, the places written, as
/// [`dec!`](crate::dec)), or at `scale = N`; a literal with more places
/// than the scale does not build.
///
/// ```
/// use cala_units::{qty, AtScale, FixedPoint, Percent, Quantity};
///
/// cala_units::define_unit! {
///     pub struct LtvPercent;
///     name = "ltv_percent";
///     per_one = 100;
///     scale = 12;
/// }
///
/// const RATE: Quantity<Percent> = qty!(5, Percent);
/// assert_eq!((RATE.number().unscaled(), RATE.number().scale()), (5, 0));
/// const LIMIT: Quantity<LtvPercent> = qty!(80, LtvPercent);
/// assert_eq!(LIMIT.number().scale(), 12);
/// const FINE: Quantity<Percent, FixedPoint<AtScale<4>>> = qty!(5.25, Percent, scale = 4);
/// assert_eq!(FINE.number().unscaled(), 52_500);
/// ```
///
/// ```compile_fail
/// let _ = cala_units::qty!(5.125, cala_units::Percent, scale = 2);
/// ```
#[macro_export]
macro_rules! qty {
    ($value:literal, $unit:ty, scale = $scale:literal $(,)?) => {
        const {
            match <$crate::FixedPoint<$crate::AtScale<$scale>>>::parse_literal_at(
                stringify!($value),
            ) {
                Some(number) => $crate::Quantity::from_literal(
                    number,
                    <$unit as $crate::StaticUnit>::INSTANCE,
                ),
                None => panic!("not a non-negative decimal literal with at most `scale` places"),
            }
        }
    };
    ($value:literal, $unit:ty $(,)?) => {
        const {
            match <$crate::FixedPoint<<$unit as $crate::Unit>::NaturalScale>>::parse_literal_at(
                stringify!($value),
            ) {
                Some(number) => $crate::Quantity::from_literal(
                    number,
                    <$unit as $crate::StaticUnit>::INSTANCE,
                ),
                None => panic!(
                    "not a non-negative decimal literal with at most the unit's natural scale of places"
                ),
            }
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
