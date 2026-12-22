//! The text form of fixed-point numbers: a plain decimal with exactly `scale`
//! digits after the point, no point when the scale is 0 or below, and a
//! leading `-` for negatives. `1.50` at scale 2 prints `1.50`, and the scale
//! of a [`Decimal`](crate::Decimal) survives a round trip. A negative scale prints the whole
//! number with its trailing zeros: 7 thousands at scale -3 prints `7000`.
//!
//! Parsing accepts an optional `-`, at least one digit, and optionally a `.`
//! followed by at least one digit. Nothing else: no `+`, no exponent notation,
//! no whitespace, no underscores. `-0` parses to zero. Parsed text has a scale
//! from 0 to 38, the number of digits after the point.

use core::fmt;
use core::str::FromStr;

use crate::{AnyScale, AtScale, FixedPoint, ParseRejection, Scale, Sign, Signed, Unsigned, raw};

#[cfg(creusot)]
use crate::spec::{lemma_pow10_add, lemma_pow10_pos, pow10_spec};
#[cfg(creusot)]
use creusot_std::prelude::*;

// The verifier's Rust nightly derives Debug for this five-variant enum using
// a string table that Creusot 0.16 cannot verify. Match the same names directly
// in the proof build, as errlanes does for its fieldless enums.
#[cfg(creusot)]
impl fmt::Debug for crate::Rounding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TowardZero => "TowardZero",
            Self::AwayFromZero => "AwayFromZero",
            Self::HalfAwayFromZero => "HalfAwayFromZero",
            Self::Ceiling => "Ceiling",
            Self::Floor => "Floor",
        })
    }
}

/// An ASCII digit, `0` to `9`.
#[cfg(creusot)]
#[logic(open)]
pub fn is_digit(b: u8) -> bool {
    pearlite! { 48 <= b@ && b@ <= 57 }
}

/// Every byte of `s[i..j]` is a digit.
#[cfg(creusot)]
#[logic(open)]
pub fn all_digits(s: Seq<u8>, i: Int, j: Int) -> bool {
    pearlite! { forall<k: Int> i <= k && k < j ==> is_digit(s[k]) }
}

/// The number the digits `s[i..j]` spell, most significant first.
#[cfg(creusot)]
#[logic(open)]
#[variant(j - i)]
pub fn digits_value(s: Seq<u8>, i: Int, j: Int) -> Int {
    pearlite! {
        if j <= i { 0 } else { digits_value(s, i, j - 1) * 10 + (s[j - 1]@ - 48) }
    }
}

/// The length of the sign: 1 when `s` starts with `-`, else 0.
#[cfg(creusot)]
#[logic(open)]
pub fn sign_len(s: Seq<u8>) -> Int {
    pearlite! { if s.len() > 0 && s[0]@ == 45 { 1 } else { 0 } }
}

/// `s` is the text of `units / 10^exponent` in the parse form (after an
/// optional `-`): digits, or digits, a `.` and `exponent` digits.
#[cfg(creusot)]
#[logic(open)]
pub fn spells(s: Seq<u8>, units: Int, exponent: Int) -> bool {
    pearlite! {
        if exponent == 0 {
            sign_len(s) < s.len()
                && all_digits(s, sign_len(s), s.len())
                && units == digits_value(s, sign_len(s), s.len())
        } else {
            exponent > 0
                && sign_len(s) < s.len() - exponent - 1
                && s[s.len() - exponent - 1]@ == 46
                && all_digits(s, sign_len(s), s.len() - exponent - 1)
                && all_digits(s, s.len() - exponent, s.len())
                && units == digits_value(s, sign_len(s), s.len() - exponent - 1) * pow10_spec(exponent)
                    + digits_value(s, s.len() - exponent, s.len())
        }
    }
}

/// Digits spell a number of at least zero.
#[cfg(creusot)]
#[logic]
#[variant(j - a)]
#[requires(all_digits(s, a, j))]
#[ensures(digits_value(s, a, j) >= 0)]
pub fn lemma_digits_nonneg(s: Seq<u8>, a: Int, j: Int) {
    if j > a {
        lemma_digits_nonneg(s, a, j - 1)
    }
}

/// More digits are worth at least the shorter number shifted by them:
/// `value(a..j) >= value(a..i) * 10^(j - i)`.
#[cfg(creusot)]
#[logic]
#[variant(j - i)]
#[requires(a <= i && i <= j && all_digits(s, a, j))]
#[ensures(digits_value(s, a, j) >= digits_value(s, a, i) * pow10_spec(j - i))]
pub fn lemma_digits_shift(s: Seq<u8>, a: Int, i: Int, j: Int) {
    if j > i {
        lemma_digits_shift(s, a, i, j - 1)
    }
}

/// `x * p >= x` for `x >= 0` and `p >= 1`.
#[cfg(creusot)]
#[logic]
#[requires(x >= 0 && p >= 1)]
#[ensures(x * p >= x)]
pub fn lemma_mul_ge(x: Int, p: Int) {}

/// With the point at `q` (fraction from `f = q + 1`), the digits up to `n`
/// are worth at least those up to `k`, shifted the same way. `ek` and `en`
/// are the fraction lengths `k - f` and `n - f`, passed so that callers can
/// name them as they please.
#[cfg(creusot)]
#[logic]
#[requires(st <= q && f == q + 1 && f <= k && k <= n && ek == k - f && en == n - f)]
#[requires(all_digits(s, st, q) && all_digits(s, f, n))]
#[ensures(digits_value(s, st, q) * pow10_spec(en) + digits_value(s, f, n)
    >= digits_value(s, st, q) * pow10_spec(ek) + digits_value(s, f, k))]
#[allow(clippy::too_many_arguments)]
pub fn lemma_fraction_grows(s: Seq<u8>, st: Int, q: Int, f: Int, k: Int, n: Int, ek: Int, en: Int) {
    pearlite! {
        lemma_digits_nonneg(s, st, q);
        lemma_digits_nonneg(s, f, k);
        lemma_digits_shift(s, f, k, n);
        lemma_pow10_add(ek, n - k);
        lemma_pow10_pos(ek);
        lemma_pow10_pos(n - k);
        lemma_mul_ge(digits_value(s, st, q), pow10_spec(ek));
        lemma_mul_ge(
            digits_value(s, st, q) * pow10_spec(ek) + digits_value(s, f, k),
            pow10_spec(n - k),
        );
        proof_assert!(pow10_spec(en) == pow10_spec(ek) * pow10_spec(n - k));
        proof_assert!(digits_value(s, st, q) * (pow10_spec(ek) * pow10_spec(n - k))
            == (digits_value(s, st, q) * pow10_spec(ek)) * pow10_spec(n - k));
        proof_assert!((digits_value(s, st, q) * pow10_spec(ek) + digits_value(s, f, k))
            * pow10_spec(n - k)
            == (digits_value(s, st, q) * pow10_spec(ek)) * pow10_spec(n - k)
                + digits_value(s, f, k) * pow10_spec(n - k));
        ()
    }
}

/// A reading with a point, unfolded.
#[cfg(creusot)]
#[logic]
#[requires(spells(s, u, e) && e != 0)]
#[ensures(e > 0 && sign_len(s) < s.len() - e - 1)]
#[ensures(all_digits(s, sign_len(s), s.len() - e - 1) && all_digits(s, s.len() - e, s.len()))]
#[ensures(u == digits_value(s, sign_len(s), s.len() - e - 1) * pow10_spec(e)
    + digits_value(s, s.len() - e, s.len()))]
pub fn lemma_spells_point(s: Seq<u8>, u: Int, e: Int) {}

/// A reading with a point is worth at least its digits up to `k`, read with
/// the same point.
#[cfg(creusot)]
#[logic]
#[requires(spells(s, u, e) && e != 0)]
#[requires(s.len() - e <= k && k <= s.len() && ek == k - (s.len() - e))]
#[ensures(u >= digits_value(s, sign_len(s), s.len() - e - 1) * pow10_spec(ek)
    + digits_value(s, s.len() - e, k))]
pub fn lemma_spells_prefix(s: Seq<u8>, u: Int, e: Int, k: Int, ek: Int) {
    pearlite! {
        lemma_spells_point(s, u, e);
        lemma_fraction_grows(
            s,
            sign_len(s),
            s.len() - e - 1,
            s.len() - e,
            k,
            s.len(),
            ek,
            e,
        )
    }
}

/// Any reading of `s` is worth at least its leading integer digits up to `j`.
#[cfg(creusot)]
#[logic]
#[requires(spells(s, u, e))]
#[requires(sign_len(s) <= j)]
#[requires(if e == 0 { j <= s.len() } else { j <= s.len() - e - 1 })]
#[ensures(u >= digits_value(s, sign_len(s), j))]
pub fn lemma_spells_ge(s: Seq<u8>, u: Int, e: Int, j: Int) {
    pearlite! {
        if e == 0 {
            lemma_digits_shift(s, sign_len(s), j, s.len());
            lemma_digits_nonneg(s, sign_len(s), j);
            lemma_pow10_pos(s.len() - j);
            lemma_mul_ge(digits_value(s, sign_len(s), j), pow10_spec(s.len() - j));
            ()
        } else {
            // u == int * 10^e + frac >= int >= value(..j) * 10^(p - j) >= value(..j),
            // with `int` the digits before the point at `p`.
            lemma_spells_point(s, u, e);
            lemma_digits_shift(s, sign_len(s), j, s.len() - e - 1);
            lemma_digits_nonneg(s, sign_len(s), j);
            lemma_digits_nonneg(s, sign_len(s), s.len() - e - 1);
            lemma_digits_nonneg(s, s.len() - e, s.len());
            lemma_pow10_pos(s.len() - e - 1 - j);
            lemma_pow10_pos(e);
            lemma_mul_ge(
                digits_value(s, sign_len(s), j),
                pow10_spec(s.len() - e - 1 - j),
            );
            lemma_mul_ge(digits_value(s, sign_len(s), s.len() - e - 1), pow10_spec(e));
            ()
        }
    }
}

/// Parses a decimal into its sign, units and exponent. Works on bytes and does
/// not allocate. More than 38 fractional digits, or units that do not fit in a
/// `u128`, are `InvalidDecimal`.
///
/// Proved: a result is the value the text spells, and a rejection means the
/// text spells no value that fits (in the form above, with at most 38 places
/// and units in a `u128`).
#[cfg_attr(creusot, ensures(match result {
    Ok((negative, units, exponent)) => negative == (sign_len(input@) == 1)
        && exponent@ <= 38
        && spells(input@, units@, exponent@),
    Err(_) => forall<u: Int, e: Int> spells(input@, u, e) ==> u > u128::MAX@ || e > 38,
}))]
pub(crate) fn parse_decimal(input: &[u8]) -> Result<(bool, u128, u8), ParseRejection> {
    let mut i: usize = 0;
    let mut negative = false;
    if let Some(&b'-') = input.first() {
        negative = true;
        i = 1;
    }
    let mut units: u128 = 0;
    let mut seen_digit = false;
    // The integer digits, up to the point or the end.
    #[cfg_attr(creusot, invariant(sign_len(input@) <= i@ && i@ <= input@.len()))]
    #[cfg_attr(creusot, invariant(negative == (sign_len(input@) == 1)))]
    #[cfg_attr(creusot, invariant(seen_digit == (i@ > sign_len(input@))))]
    #[cfg_attr(creusot, invariant(all_digits(input@, sign_len(input@), i@)))]
    #[cfg_attr(creusot, invariant(units@ == digits_value(input@, sign_len(input@), i@)))]
    #[cfg_attr(creusot, variant(input@.len() - i@))]
    loop {
        let byte = match input.get(i) {
            Some(&byte) if byte != b'.' => byte,
            _ => break,
        };
        match push_digit(units, byte) {
            Some(u) => units = u,
            None => {
                // Any reading has its point (if any) after `i`, so it is worth
                // at least the digits up to `i + 1`.
                proof_assert!(digits_value(input@, sign_len(input@), i@ + 1)
                    == units@ * 10 + (byte@ - 48));
                proof_assert!(forall<u: Int, e: Int> spells(input@, u, e) ==> {
                    lemma_spells_ge(input@, u, e, i@ + 1);
                    u > u128::MAX@
                });
                return Err(ParseRejection::InvalidDecimal);
            }
        }
        seen_digit = true;
        i = match i.checked_add(1) {
            Some(next) => next,
            None => {
                // Not taken: `i` is below the length of a slice, and the
                // exponent below 38.
                proof_assert!(false);
                return Err(ParseRejection::InvalidDecimal);
            }
        };
    }
    // `i` is the end or the point.
    proof_assert!(i@ == input@.len() || input@[i@]@ == 46);
    if !seen_digit {
        proof_assert!(forall<u: Int, e: Int> !spells(input@, u, e));
        return Err(ParseRejection::InvalidDecimal);
    }
    let mut exponent: u8 = 0;
    if i < input.len() {
        // `input[i]` is the point; at least one digit must follow.
        i = match i.checked_add(1) {
            Some(next) => next,
            None => {
                // Not taken: `i` is below the length of a slice, and the
                // exponent below 38.
                proof_assert!(false);
                return Err(ParseRejection::InvalidDecimal);
            }
        };
        if i == input.len() {
            // The text ends with the point.
            proof_assert!(input@[input@.len() - 1]@ == 46);
            proof_assert!(forall<u: Int, e: Int> !spells(input@, u, e));
            return Err(ParseRejection::InvalidDecimal);
        }
        // The point is at `i - exponent - 1` throughout.
        #[cfg_attr(creusot, invariant(exponent@ <= 38 && i@ <= input@.len()))]
        #[cfg_attr(creusot, invariant(i@ - exponent@ < input@.len()))]
        #[cfg_attr(creusot, invariant(sign_len(input@) < i@ - exponent@ - 1))]
        #[cfg_attr(creusot, invariant(input@[i@ - exponent@ - 1]@ == 46))]
        #[cfg_attr(creusot, invariant(negative == (sign_len(input@) == 1)))]
        #[cfg_attr(creusot, invariant(all_digits(input@, sign_len(input@), i@ - exponent@ - 1)))]
        #[cfg_attr(creusot, invariant(all_digits(input@, i@ - exponent@, i@)))]
        #[cfg_attr(creusot, invariant(units@
            == digits_value(input@, sign_len(input@), i@ - exponent@ - 1) * pow10_spec(exponent@)
                + digits_value(input@, i@ - exponent@, i@)))]
        #[cfg_attr(creusot, variant(input@.len() - i@))]
        while let Some(&byte) = input.get(i) {
            proof_assert!(pow10_spec(exponent@ + 1) == 10 * pow10_spec(exponent@));
            // Any reading has its point where this one does.
            proof_assert!(forall<u: Int, e: Int> spells(input@, u, e)
                ==> e == input@.len() - (i@ - exponent@ - 1) - 1);
            if exponent >= raw::MAX_DIGITS {
                // A 39th digit after the point.
                proof_assert!(forall<u: Int, e: Int> spells(input@, u, e) ==> e > 38);
                return Err(ParseRejection::InvalidDecimal);
            }
            match push_digit(units, byte) {
                Some(u) => units = u,
                None => {
                    proof_assert!(input@[i@] == byte);
                    proof_assert!(digits_value(input@, i@ - exponent@, i@ + 1)
                        == digits_value(input@, i@ - exponent@, i@) * 10 + (byte@ - 48));
                    proof_assert!(units@ * 10 + (byte@ - 48)
                        == digits_value(input@, sign_len(input@), i@ - exponent@ - 1)
                            * pow10_spec(exponent@ + 1)
                            + digits_value(input@, i@ - exponent@, i@ + 1));
                    // Any reading has the point at `i - exponent - 1` and
                    // more fraction digits, so it is worth at least as much.
                    // One step at a time: each assertion is a hypothesis of
                    // the next.
                    proof_assert!(forall<u: Int, e: Int> spells(input@, u, e) ==>
                        e == input@.len() - (i@ - exponent@)
                        && input@.len() - e - 1 == i@ - exponent@ - 1
                        && input@.len() - e == i@ - exponent@);
                    proof_assert!(forall<u: Int, e: Int> spells(input@, u, e) ==> {
                        lemma_spells_point(input@, u, e);
                        e != 0 && all_digits(input@, input@.len() - e, input@.len())
                    });
                    proof_assert!(forall<u: Int, e: Int> spells(input@, u, e) ==>
                        is_digit(input@[i@]));
                    proof_assert!(forall<u: Int, e: Int> spells(input@, u, e) ==> {
                        lemma_spells_prefix(input@, u, e, i@ + 1, exponent@ + 1);
                        u >= digits_value(input@, sign_len(input@), input@.len() - e - 1)
                            * pow10_spec(exponent@ + 1)
                            + digits_value(input@, input@.len() - e, i@ + 1)
                    });
                    proof_assert!(forall<u: Int, e: Int> spells(input@, u, e) ==>
                        u > u128::MAX@);
                    return Err(ParseRejection::InvalidDecimal);
                }
            }
            exponent = match exponent.checked_add(1) {
                Some(next) => next,
                None => {
                    // Not taken: `i` is below the length of a slice, and the
                    // exponent below 38.
                    proof_assert!(false);
                    return Err(ParseRejection::InvalidDecimal);
                }
            };
            i = match i.checked_add(1) {
                Some(next) => next,
                None => {
                    // Not taken: `i` is below the length of a slice, and the
                    // exponent below 38.
                    proof_assert!(false);
                    return Err(ParseRejection::InvalidDecimal);
                }
            };
        }
    }
    Ok((negative, units, exponent))
}

/// `units * 10 + digit`, or `None` when `byte` is not an ASCII digit or the
/// result does not fit.
// Plain comparisons, which Creusot reads without a library specification.
#[allow(clippy::manual_range_contains)]
#[cfg_attr(creusot, ensures(match result {
    Some(u) => is_digit(byte) && u@ == units@ * 10 + (byte@ - 48),
    None => !is_digit(byte) || units@ * 10 + (byte@ - 48) > u128::MAX@,
}))]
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

impl<Sc: Scale, S: Sign> fmt::Display for FixedPoint<Sc, S> {
    #[cfg_attr(creusot, trusted)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_negative() {
            f.write_str("-")?;
        }
        write_unsigned(f, self.stored_units(), self.stored_exponent())
    }
}

/// The parsed text as a floating value. A negative value, other than `-0`,
/// is `InvalidDecimal` for an unsigned number.
#[cfg_attr(creusot, trusted)]
pub(crate) fn parse_floating<S: Sign>(s: &str) -> Result<FixedPoint<AnyScale, S>, ParseRejection> {
    let (negative, units, exponent) = parse_decimal(s.as_bytes())?;
    if negative && units != 0 && !S::SIGNED {
        return Err(ParseRejection::InvalidDecimal);
    }
    Ok(FixedPoint::from_stored(
        units,
        exponent,
        negative && S::SIGNED,
        AnyScale::from_exponent(exponent),
    ))
}

impl FromStr for FixedPoint<AnyScale, Unsigned> {
    type Err = ParseRejection;

    /// A negative value, other than `-0`, is `InvalidDecimal`.
    #[cfg_attr(creusot, trusted)]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_floating(s)
    }
}

impl FromStr for FixedPoint<AnyScale, Signed> {
    type Err = ParseRejection;

    #[cfg_attr(creusot, trusted)]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_floating(s)
    }
}

impl<const N: i8, S: Sign> FromStr for FixedPoint<AtScale<N>, S> {
    type Err = ParseRejection;

    /// The text at scale `N`, exactly: text with digits that `N` cannot hold,
    /// or a value that does not fit, is `InvalidDecimal`.
    #[cfg_attr(creusot, trusted)]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let () = AtScale::<N>::VALID;
        parse_floating::<S>(s)?
            .rescale_in(AtScale::<N>)
            .map_err(|_| ParseRejection::InvalidDecimal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::{Decimal, SignedDecimal};

    #[test]
    fn negative_and_static_scales() {
        let thousands = crate::DecimalAt::<-3>::try_from_unscaled(7).unwrap();
        assert_eq!(thousands.to_string(), "7000");
        let cents: crate::DecimalAt<2> = "1.5".parse().unwrap();
        assert_eq!(
            (cents.unscaled(), cents.to_string()),
            (150, "1.50".to_string())
        );
        assert!("1.505".parse::<crate::DecimalAt<2>>().is_err());
        let whole: crate::DecimalAt<-3> = "7000".parse().unwrap();
        assert_eq!(whole.unscaled(), 7);
        assert!("7001".parse::<crate::DecimalAt<-3>>().is_err());
    }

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
            SignedDecimal::try_from_parts(true, 150, 2)
                .unwrap()
                .to_string(),
            "-1.50"
        );
        assert_eq!(
            SignedDecimal::try_from_parts(true, 0, 2)
                .unwrap()
                .to_string(),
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
        assert_eq!((decimal.unscaled(), decimal.scale()), (1500, 3));
        assert_eq!(decimal.to_string(), "1.500");
    }

    #[test]
    fn leading_zeros_and_negative_zero() {
        let value: SignedDecimal = "007.50".parse().unwrap();
        assert_eq!((value.unscaled(), value.scale()), (750, 2));
        assert_eq!(value.to_string(), "7.50");
        let zero: SignedDecimal = "-0".parse().unwrap();
        assert!(zero.is_zero());
        assert!(!zero.is_negative());
        let zero: Decimal = "-0.00".parse().unwrap();
        assert_eq!((zero.unscaled(), zero.scale()), (0, 2));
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
                    Err(ParseRejection::InvalidDecimal)
                ),
                "{text:?} should be rejected"
            );
        }
        assert!(matches!(
            "-1".parse::<Decimal>(),
            Err(ParseRejection::InvalidDecimal)
        ));
        // The largest value at 38 places is accepted; one more digit is not.
        let max_places = format!("0.{}", "9".repeat(38));
        assert!(max_places.parse::<Decimal>().is_ok());
    }
}
