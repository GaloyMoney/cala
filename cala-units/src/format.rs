//! Text for people: money with its currency.
//!
//! Two forms. `canonical` is `1234.56 USD`: no grouping, the code after the
//! value, so it is unambiguous and stays parseable. `formatted` is localized,
//! e.g. `$1,234.56`, `€1.234,56` or `₹12,34,567.89`: the symbol of the
//! currency, before or after the amount as is usual for it, and the
//! separators and digit grouping of its region (`format_table.rs`).
//!
//! Both show at least the decimal places of the currency (`15` dollars is
//! `15.00`) and every digit the amount holds beyond them. Neither rounds,
//! unless [`FormatMoney::formatted_with`] is asked to: then the amount is
//! rounded first (exactly, by `round_to`) and written with no more places than
//! the rounding scale, not padded to the currency's.
//!
//! This module has no arithmetic and is not proved. The options and
//! `formatted_with` are not in the Creusot build at all (like `CurrencyInfo`):
//! their derives would be proof obligations the module has no use for.

#[cfg(not(creusot))]
use crate::{AnyScale, Overflow, Rounding};
use crate::{
    Currency, CurrencyCode, FixedPoint, Quantity, Scale, Sign,
    format_table::{Region, style},
    raw,
};

#[cfg(creusot)]
use creusot_std::macros::trusted;

/// How many places of the amount are written.
#[cfg(not(creusot))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayPlaces {
    /// Every digit the amount holds, and at least the places of the currency:
    /// `$12,345.67`.
    #[default]
    Exact,
    /// The amount rounded to `scale` (0 is whole units, -3 thousands), written
    /// with `max(0, scale)` places and no padding: `$12,346`, `$12,000`.
    Rounded {
        /// The scale rounded to, in `-38..=38`.
        scale: AnyScale,
        /// How the amount is rounded.
        rounding: Rounding,
    },
}

/// How a negative amount is written.
#[cfg(not(creusot))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
pub enum NegativeStyle {
    /// `-$1,234.56`
    #[default]
    Minus,
    /// `($1,234.56)`, as in accounting statements.
    Parentheses,
}

/// What [`FormatMoney::formatted_with`] writes. The default is `formatted`.
#[cfg(not(creusot))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FormatOptions {
    /// How many places are written.
    pub places: DisplayPlaces,
    /// How a negative amount is written.
    pub negative: NegativeStyle,
}

/// The whole and fractional digits of `units / 10^exponent`. The fraction has
/// `exponent` digits, padded with zeros to `pad_to` when that is more, and is
/// empty when both are zero.
#[cfg_attr(creusot, trusted)]
fn digits(units: u128, exponent: u8, pad_to: u8) -> (String, String) {
    let (whole, mut fraction) = match raw::narrow(units, exponent) {
        Some((whole, fraction)) if exponent > 0 => (
            whole.to_string(),
            format!("{fraction:0width$}", width = exponent as usize),
        ),
        _ => (units.to_string(), String::new()),
    };
    for _ in exponent..pad_to {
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
    let (whole, fraction) = digits(units, exponent, code.minor_scale().unsigned_abs());
    let sign = if negative { "-" } else { "" };
    if fraction.is_empty() {
        format!("{sign}{whole} {code}")
    } else {
        format!("{sign}{whole}.{fraction} {code}")
    }
}

#[cfg_attr(creusot, trusted)]
fn formatted(
    negative: bool,
    units: u128,
    exponent: u8,
    pad_to: u8,
    code: CurrencyCode,
    parentheses: bool,
) -> String {
    let (region, symbol, symbol_first) = style(code);
    let (group, point, step) = match region {
        Region::EnUs => (',', '.', 3),
        Region::EnIn => (',', '.', 2),
        Region::EnEu => ('.', ',', 3),
        Region::EnBy => (' ', ',', 3),
    };
    let (whole, fraction) = digits(units, exponent, pad_to);
    let mut amount = grouped(&whole, group, step);
    if !fraction.is_empty() {
        amount.push(point);
        amount.push_str(&fraction);
    }
    let text = if symbol_first {
        format!("{symbol}{amount}")
    } else if symbol == code.as_str() {
        // The code itself, written after the amount: set apart from it.
        format!("{amount} {symbol}")
    } else {
        format!("{amount}{symbol}")
    };
    // A value that is zero has no sign, however it came to be.
    match (negative && units != 0, parentheses) {
        (false, _) => text,
        (true, false) => format!("-{text}"),
        (true, true) => format!("({text})"),
    }
}

/// Money as text.
pub trait FormatMoney {
    /// The value and the code, e.g. `1234.56 USD`. No grouping and no symbol,
    /// so it is unambiguous across currencies. For logs, payloads and anything
    /// a program may read.
    fn canonical(&self) -> String;

    /// For a person to read, localized to the currency: `$1,234.56`,
    /// `€1.234,56`, `₹12,34,567.89`, `15.000000 USDC`. The symbol, its place
    /// and the separators are those of the currency's region. A symbol that
    /// is the currency's own code is written after the amount, with a space.
    fn formatted(&self) -> String;

    /// As [`formatted`](FormatMoney::formatted), rounded and with a negative
    /// written as `options` say. `formatted_with(FormatOptions::default())`
    /// is exactly `formatted()`.
    ///
    /// A rounded amount is written with `max(0, scale)` places, not padded to
    /// the currency's, and a coarse scale prints its zeros in the whole part
    /// (`$12,000`). An amount that rounds to zero has no sign and no
    /// parentheses. `Parentheses` drops the minus sign and encloses the whole
    /// text, symbol included: `($1,234.56)`, `(15.000000 USDC)`.
    ///
    /// `Overflow` only when rounding up does not fit, at the top of the range.
    #[cfg(not(creusot))]
    fn formatted_with(&self, options: FormatOptions) -> Result<String, Overflow>;
}

impl<C: Currency, Sc: Scale, S: Sign> FormatMoney for Quantity<C, FixedPoint<Sc, S>> {
    #[cfg_attr(creusot, trusted)]
    fn canonical(&self) -> String {
        let n = self.number();
        canonical(
            n.is_negative(),
            n.stored_units(),
            n.stored_exponent(),
            self.currency(),
        )
    }

    #[cfg_attr(creusot, trusted)]
    fn formatted(&self) -> String {
        let n = self.number();
        let code = self.currency();
        formatted(
            n.is_negative(),
            n.stored_units(),
            n.stored_exponent(),
            code.minor_scale().unsigned_abs(),
            code,
            false,
        )
    }

    #[cfg(not(creusot))]
    fn formatted_with(&self, options: FormatOptions) -> Result<String, Overflow> {
        let n = self.number();
        let code = self.currency();
        match options.places {
            DisplayPlaces::Exact => Ok(formatted(
                n.is_negative(),
                n.stored_units(),
                n.stored_exponent(),
                code.minor_scale().unsigned_abs(),
                code,
                options.negative == NegativeStyle::Parentheses,
            )),
            DisplayPlaces::Rounded { scale, rounding } => {
                let r = n.round_to(scale, rounding)?;
                Ok(formatted(
                    r.is_negative(),
                    r.stored_units(),
                    r.stored_exponent(),
                    0,
                    code,
                    options.negative == NegativeStyle::Parentheses,
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AnyCurrency, Decimal, DecimalAt, Money, Signed, SignedDecimal,
        currencies::{Btc, Jpy, Usd},
    };

    fn usd(units: u128) -> Money<Usd> {
        Money::from_minor(units)
    }

    fn signed_usd(negative: bool, units: u128) -> Money<Usd, DecimalAt<2, Signed>> {
        let m = Money::<Usd, DecimalAt<2, Signed>>::from_minor(units);
        if negative { -m } else { m }
    }

    fn any(units: u128, scale: i8, code: CurrencyCode) -> Money<AnyCurrency, Decimal> {
        Quantity::new(Decimal::try_new(units, scale).unwrap(), code)
    }

    #[test]
    fn canonical_is_value_then_code() {
        assert_eq!(usd(123_456).canonical(), "1234.56 USD");
        assert_eq!(usd(5).canonical(), "0.05 USD");
        assert_eq!(Money::<Jpy>::from_minor(1500).canonical(), "1500 JPY");
        assert_eq!(Money::<Btc>::from_minor(1).canonical(), "0.00000001 BTC");
        let finer = Quantity::new(DecimalAt::<5>::from_unscaled(123_456), Usd);
        assert_eq!(finer.canonical(), "1.23456 USD");
        assert_eq!(signed_usd(true, 123_456).canonical(), "-1234.56 USD");
        // A coarse static scale is padded to the currency's places.
        let thousands = Quantity::new(DecimalAt::<-3>::try_from_unscaled(7).unwrap(), Usd);
        assert_eq!(thousands.canonical(), "7000.00 USD");
    }

    #[test]
    fn formatted_groups_and_uses_a_symbol() {
        assert_eq!(usd(123_456).formatted(), "$1,234.56");
        assert_eq!(usd(99).formatted(), "$0.99");
        assert_eq!(usd(100_000_000).formatted(), "$1,000,000.00");
        assert_eq!(usd(12_345_678).formatted(), "$123,456.78");
        assert_eq!(Money::<Jpy>::from_minor(1500).formatted(), "¥1,500");
        assert_eq!(
            Money::<Btc>::from_minor(150_000_000).formatted(),
            "₿1.50000000"
        );
        assert_eq!(signed_usd(true, 123_456).formatted(), "-$1,234.56");
        assert_eq!(signed_usd(false, 0).formatted(), "$0.00");
    }

    /// The exact reference strings for the formatter.
    #[test]
    fn formatted_matches_reference() {
        assert_eq!(usd(0).formatted(), "$0.00");
        assert_eq!(usd(1).formatted(), "$0.01");
        assert_eq!(usd(1500).formatted(), "$15.00");
        assert_eq!(Money::<Btc>::from_minor(1).formatted(), "₿0.00000001");
        assert_eq!(
            Money::<Btc>::from_minor(100_000_000).formatted(),
            "₿1.00000000"
        );
        assert_eq!(any(15, 0, CurrencyCode::USD).formatted(), "$15.00");
        assert_eq!(any(1, 0, CurrencyCode::BTC).formatted(), "₿1.00000000");
        assert_eq!(any(15, 0, CurrencyCode::Usdc).formatted(), "15.000000 USDC");
        assert_eq!(signed_usd(true, 500).formatted(), "-$5.00");
        assert_eq!(any(0, 0, CurrencyCode::USD).canonical(), "0.00 USD");
        assert_eq!(
            Money::<Btc>::from_minor(2_100_000_000_000_000).canonical(),
            "21000000.00000000 BTC"
        );
        assert_eq!(signed_usd(true, 500).canonical(), "-5.00 USD");
    }

    #[test]
    fn formatted_follows_the_region_of_the_currency() {
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Eur).formatted(),
            "€1.234.567,89"
        );
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Gbp).formatted(),
            "£1,234,567.89"
        );
        assert_eq!(any(123_456, 2, CurrencyCode::Chf).formatted(), "Fr1,234.56");
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Inr).formatted(),
            "₹12,34,567.89"
        );
        assert_eq!(any(12_345, 2, CurrencyCode::Inr).formatted(), "₹123.45");
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Pln).formatted(),
            "1 234 567,89zł"
        );
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Sek).formatted(),
            "1 234 567,89kr"
        );
        assert_eq!(
            any(123_456_789, 2, CurrencyCode::Dkk).formatted(),
            "1.234.567,89kr."
        );
        let usdc = Quantity::new(
            SignedDecimal::try_from_parts(true, 1_500_000, 6).unwrap(),
            CurrencyCode::Usdc,
        );
        assert_eq!(usdc.formatted(), "-1.500000 USDC");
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

    fn signed(
        units: u128,
        scale: i8,
        negative: bool,
        code: CurrencyCode,
    ) -> Quantity<CurrencyCode, SignedDecimal> {
        Quantity::new(
            SignedDecimal::try_from_parts(negative, units, scale).unwrap(),
            code,
        )
    }

    fn options(scale: Option<i8>, negative: NegativeStyle) -> FormatOptions {
        FormatOptions {
            places: match scale {
                None => DisplayPlaces::Exact,
                Some(s) => DisplayPlaces::Rounded {
                    scale: AnyScale::try_new(s).unwrap(),
                    rounding: Rounding::HalfAwayFromZero,
                },
            },
            negative,
        }
    }

    /// Every row of the table in the handoff, as run.
    #[test]
    fn formatted_with_writes_the_expected_text() {
        use NegativeStyle::{Minus, Parentheses};
        let usd = |units, negative| signed(units, 2, negative, CurrencyCode::USD);
        let eur = |units, negative| signed(units, 2, negative, CurrencyCode::Eur);
        let rows = [
            (usd(1_234_567, false), None, Minus, "$12,345.67"),
            (usd(1_234_567, false), Some(0), Minus, "$12,346"),
            (usd(1_234_567, false), Some(-3), Minus, "$12,000"),
            (usd(1_234_567, true), None, Minus, "-$12,345.67"),
            (usd(1_234_567, true), None, Parentheses, "($12,345.67)"),
            (usd(1_234_567, true), Some(0), Parentheses, "($12,346)"),
            (usd(40, true), Some(0), Minus, "$0"),
            (usd(40, true), Some(0), Parentheses, "$0"),
            (usd(49_999, false), Some(-3), Minus, "$0"),
            (usd(50_000, false), Some(-3), Minus, "$1,000"),
            (
                usd(u128::from(u64::MAX), false),
                Some(-3),
                Minus,
                "$184,467,440,737,096,000",
            ),
            (eur(123_456, false), Some(0), Minus, "€1.235"),
            (eur(123_456, true), None, Parentheses, "(€1.234,56)"),
            (
                signed(1500, 0, false, CurrencyCode::Jpy),
                Some(-3),
                Minus,
                "¥2,000",
            ),
            (
                signed(15, 1, false, CurrencyCode::BTC),
                Some(0),
                Minus,
                "₿2",
            ),
            (
                signed(15, 1, false, CurrencyCode::BTC),
                Some(-3),
                Minus,
                "₿0",
            ),
            (
                signed(15, 0, false, CurrencyCode::Usdc),
                None,
                Minus,
                "15.000000 USDC",
            ),
            (
                signed(15, 0, false, CurrencyCode::Usdc),
                Some(0),
                Minus,
                "15 USDC",
            ),
            (
                signed(15, 0, true, CurrencyCode::Usdc),
                None,
                Parentheses,
                "(15.000000 USDC)",
            ),
        ];
        for (amount, scale, negative, expected) in rows {
            let text = amount.formatted_with(options(scale, negative)).unwrap();
            assert_eq!(text, expected, "{scale:?} {negative:?}");
        }
    }

    #[test]
    fn the_default_options_are_formatted() {
        let amount = signed(1_234_567, 2, true, CurrencyCode::USD);
        assert_eq!(
            amount.formatted_with(FormatOptions::default()).unwrap(),
            amount.formatted()
        );
        for &code in CurrencyCode::ALL {
            let amount = signed(123_456_789, 2, false, code);
            assert_eq!(
                amount.formatted_with(FormatOptions::default()).unwrap(),
                amount.formatted()
            );
        }
    }

    #[test]
    fn rounding_up_at_the_top_of_the_range_overflows() {
        let top = signed(u128::MAX, 0, false, CurrencyCode::USD);
        // Rounding to a finer scale needs digits that do not fit.
        assert!(
            top.formatted_with(options(Some(2), NegativeStyle::Minus))
                .is_err()
        );
        assert!(
            top.formatted_with(options(None, NegativeStyle::Minus))
                .is_ok()
        );
    }

    /// The currencies written with their own code after the amount: the ones
    /// whose `formatted` gains a space.
    #[test]
    fn the_code_suffix_currencies() {
        let spaced: Vec<&str> = CurrencyCode::ALL
            .iter()
            .filter(|&&code| {
                let (_, symbol, first) = style(code);
                !first && symbol == code.as_str()
            })
            .map(|code| code.as_str())
            .collect();
        eprintln!("code suffix currencies: {spaced:?}");
        assert!(spaced.contains(&"USDC"));
        for &code in CurrencyCode::ALL {
            let text = any(123_456, 2, code).formatted();
            assert_eq!(
                text.ends_with(&format!(" {code}")),
                spaced.contains(&code.as_str()),
                "{code}: {text}"
            );
        }
    }

    /// For `Rounded`, the digits of the text are the `round_to` value exactly,
    /// at every scale from -6 to 6, for every rounding, in either style.
    #[test]
    fn rounded_text_reads_back_as_the_rounded_value() {
        let codes = [
            CurrencyCode::USD,
            CurrencyCode::Eur,
            CurrencyCode::Inr,
            CurrencyCode::Pln,
            CurrencyCode::Usdc,
            CurrencyCode::Jpy,
            CurrencyCode::BTC,
        ];
        let roundings = [
            Rounding::TowardZero,
            Rounding::AwayFromZero,
            Rounding::HalfAwayFromZero,
            Rounding::Ceiling,
            Rounding::Floor,
        ];
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut checked = 0;
        for _ in 0..20_000 {
            let digits = u32::try_from(next() % 38).unwrap() + 1;
            let wide = (u128::from(next()) << 64) | u128::from(next());
            let units = wide % 10u128.pow(digits);
            let held = i8::try_from(next() % 13).unwrap();
            let negative = next() % 2 == 0;
            let code = codes[usize::try_from(next()).unwrap() % codes.len()];
            let target = i8::try_from(next() % 13).unwrap() - 6;
            let rounding = roundings[usize::try_from(next()).unwrap() % roundings.len()];
            let style_of = if next() % 2 == 0 {
                NegativeStyle::Minus
            } else {
                NegativeStyle::Parentheses
            };
            let Ok(number) = SignedDecimal::try_from_parts(negative, units, held) else {
                continue;
            };
            let scale = AnyScale::try_new(target).unwrap();
            let Ok(rounded) = number.round_to(scale, rounding) else {
                let amount = Quantity::new(number, code);
                let places = DisplayPlaces::Rounded { scale, rounding };
                assert!(
                    amount
                        .formatted_with(FormatOptions {
                            places,
                            negative: style_of
                        })
                        .is_err()
                );
                continue;
            };
            let amount = Quantity::new(number, code);
            let places = DisplayPlaces::Rounded { scale, rounding };
            let text = amount
                .formatted_with(FormatOptions {
                    places,
                    negative: style_of,
                })
                .unwrap();
            let point = if matches!(style(code).0, Region::EnEu | Region::EnBy) {
                ','
            } else {
                '.'
            };
            let (whole, fraction) = match text.rsplit_once(point) {
                Some((w, f)) => (w.to_owned(), f.to_owned()),
                None => (text.clone(), String::new()),
            };
            let only_digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
            let fraction = only_digits(&fraction);
            let all = format!("{}{}", only_digits(&whole), fraction);
            assert_eq!(
                all.parse::<u128>().unwrap(),
                rounded.stored_units(),
                "{text}"
            );
            assert_eq!(
                fraction.len(),
                usize::from(rounded.stored_exponent()),
                "{text}"
            );
            assert_eq!(
                fraction.len(),
                usize::try_from(target.max(0)).unwrap(),
                "{text}"
            );
            let marked = match style_of {
                NegativeStyle::Minus => text.starts_with('-'),
                NegativeStyle::Parentheses => text.starts_with('('),
            };
            assert_eq!(marked, rounded.is_negative(), "{text}");
            checked += 1;
        }
        assert!(checked > 10_000, "{checked}");
    }

    #[test]
    fn the_largest_value_is_grouped() {
        let max = Money::<Jpy>::from_minor(u128::MAX);
        assert_eq!(
            max.formatted(),
            "¥340,282,366,920,938,463,463,374,607,431,768,211,455"
        );
    }
}
