//! Postgres `NUMERIC` for [`Decimal`] and [`SignedDecimal`].
//!
//! The digit conversion (units and exponent to and from base-10000 digit
//! groups, weight and scale) is in pure functions, unit-tested directly; the
//! sqlx glue is behind the `sqlx` feature. The layout follows Postgres'
//! `numeric_send` / `numeric_recv`: a header of four 16-bit fields (number of
//! digit groups, weight, sign, display scale), then the groups, most
//! significant first. The display scale is the exponent, so Postgres keeps it.
//!
//! This module is not part of the Creusot run (it is compiled only with the
//! `sqlx` feature or in tests, neither of which `cargo creusot` enables).

use crate::raw;

/// The most digit groups a `u128` at up to 38 decimal places needs: 39 digits
/// plus up to 3 of padding to align the point to a group boundary.
pub(crate) const MAX_GROUPS: usize = 12;

const SIGN_POSITIVE: u16 = 0x0000;
const SIGN_NEGATIVE: u16 = 0x4000;

/// Why a `NUMERIC` could not be read. Carries no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumericError {
    /// `NaN` or an infinity.
    NotANumber,
    /// An unknown sign field, a digit group outside `0..10000`, or a header
    /// that does not match the payload length.
    Malformed,
    /// More than 38 decimal places.
    ScaleTooLarge,
    /// The value does not fit in 128 bits at its scale.
    Overflow,
}

impl core::fmt::Display for NumericError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            NumericError::NotANumber => "NUMERIC is NaN or infinite",
            NumericError::Malformed => "malformed NUMERIC",
            NumericError::ScaleTooLarge => "NUMERIC has more than 38 decimal places",
            NumericError::Overflow => "NUMERIC does not fit in 128 bits",
        })
    }
}

impl std::error::Error for NumericError {}

/// A `NUMERIC` in the binary layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NumericParts {
    pub negative: bool,
    /// The power of 10000 of the first group.
    pub weight: i16,
    /// The display scale: the number of decimal places.
    pub scale: u16,
    /// The groups, most significant first; `len` of them are used.
    pub groups: [i16; MAX_GROUPS],
    pub len: usize,
}

impl NumericParts {
    /// The groups in use.
    pub fn groups(&self) -> &[i16] {
        self.groups.get(..self.len).unwrap_or(&[])
    }

    /// The binary encoding: header and groups, big-endian.
    pub fn write(&self, out: &mut Vec<u8>) {
        let sign = if self.negative {
            SIGN_NEGATIVE
        } else {
            SIGN_POSITIVE
        };
        // `len <= MAX_GROUPS`, so it fits in a `u16`.
        out.extend_from_slice(&(self.len as u16).to_be_bytes());
        out.extend_from_slice(&self.weight.to_be_bytes());
        out.extend_from_slice(&sign.to_be_bytes());
        out.extend_from_slice(&self.scale.to_be_bytes());
        for group in self.groups() {
            out.extend_from_slice(&group.to_be_bytes());
        }
    }
}

/// `±units / 10^exponent` in the binary layout, for `exponent <= 38`.
///
/// Zero has no groups and keeps its scale. Otherwise the groups are the
/// digits of the value with the point on a group boundary, without leading or
/// trailing zero groups, which is what Postgres itself sends.
pub(crate) fn encode(negative: bool, units: u128, exponent: u8) -> NumericParts {
    let mut parts = NumericParts {
        negative: false,
        weight: 0,
        scale: exponent as u16,
        groups: [0; MAX_GROUPS],
        len: 0,
    };
    if units == 0 {
        return parts;
    }
    parts.negative = negative;

    // Groups from the least significant: first the fractional part, padded on
    // the right to a whole group, then the integer part.
    let (mut whole, mut fraction) = raw::narrow(units, exponent).unwrap_or((units, 0));
    let mut reversed = [0i16; MAX_GROUPS];
    let mut count = 0;
    let mut fraction_digits = exponent as u32;
    if fraction_digits > 0 {
        let lead = match fraction_digits % 4 {
            0 => 4,
            n => n,
        };
        let lead_pow = 10u128.pow(lead);
        let low = fraction % lead_pow;
        fraction /= lead_pow;
        reversed[count] = (low * 10u128.pow(4 - lead)) as i16;
        count += 1;
        fraction_digits -= lead;
        while fraction_digits > 0 {
            reversed[count] = (fraction % 10_000) as i16;
            fraction /= 10_000;
            count += 1;
            fraction_digits -= 4;
        }
    }
    let fraction_groups = count;
    while whole > 0 {
        reversed[count] = (whole % 10_000) as i16;
        whole /= 10_000;
        count += 1;
    }
    let integer_groups = count - fraction_groups;

    // Most significant first, without leading zero groups.
    let mut leading_zeros = 0;
    while leading_zeros < count && reversed[count - 1 - leading_zeros] == 0 {
        leading_zeros += 1;
    }
    let mut len = 0;
    let mut i = count - leading_zeros;
    while i > 0 {
        i -= 1;
        parts.groups[len] = reversed[i];
        len += 1;
    }
    // Without trailing zero groups.
    while len > 0 && parts.groups[len - 1] == 0 {
        len -= 1;
    }
    parts.len = len;
    parts.weight = integer_groups as i16 - 1 - leading_zeros as i16;
    parts
}

/// Reads a value from the binary layout: `(negative, units, exponent)` with the
/// exponent equal to the display scale.
pub(crate) fn decode(
    negative: bool,
    weight: i16,
    scale: u16,
    groups: &[i16],
) -> Result<(bool, u128, u8), NumericError> {
    if scale > raw::MAX_DIGITS as u16 {
        return Err(NumericError::ScaleTooLarge);
    }
    let mut units: u128 = 0;
    for (i, &group) in groups.iter().enumerate() {
        if !(0..10_000).contains(&group) {
            return Err(NumericError::Malformed);
        }
        // This group is worth `group * 10^power` units.
        let power = 4 * (weight as i64 - i as i64) + scale as i64;
        let value = if power >= 0 {
            if group == 0 {
                0
            } else {
                let power = u8::try_from(power).map_err(|_| NumericError::Overflow)?;
                raw::widen(group as u128, power).ok_or(NumericError::Overflow)?
            }
        } else {
            // Digits below the display scale must be zero.
            let divisor = 10u128.pow((-power).min(4) as u32);
            if !(group as u128).is_multiple_of(divisor) {
                return Err(NumericError::Malformed);
            }
            group as u128 / divisor
        };
        units = raw::checked_add(units, value).ok_or(NumericError::Overflow)?;
    }
    // `scale <= 38`.
    Ok((negative && units != 0, units, scale as u8))
}

/// Reads the binary payload of a `NUMERIC`.
pub(crate) fn decode_binary(bytes: &[u8]) -> Result<(bool, u128, u8), NumericError> {
    let field = |at: usize| -> Result<u16, NumericError> {
        match bytes.get(at..at + 2) {
            Some(&[hi, lo]) => Ok(u16::from_be_bytes([hi, lo])),
            _ => Err(NumericError::Malformed),
        }
    };
    let count = field(0)? as usize;
    let weight = field(2)? as i16;
    let sign = field(4)?;
    let scale = field(6)?;
    let negative = match sign {
        SIGN_POSITIVE => false,
        SIGN_NEGATIVE => true,
        0xC000 | 0xD000 | 0xF000 => return Err(NumericError::NotANumber),
        _ => return Err(NumericError::Malformed),
    };
    if bytes.len() != 8 + 2 * count || count > MAX_GROUPS + 8 {
        return Err(NumericError::Malformed);
    }
    let mut groups = [0i16; MAX_GROUPS + 8];
    for (i, group) in groups.iter_mut().enumerate().take(count) {
        *group = field(8 + 2 * i)? as i16;
    }
    decode(negative, weight, scale, groups.get(..count).unwrap_or(&[]))
}

#[cfg(feature = "sqlx")]
mod glue {
    use sqlx::encode::IsNull;
    use sqlx::error::BoxDynError;
    use sqlx::postgres::{
        PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueFormat, PgValueRef, Postgres,
    };
    use sqlx::{Decode, Encode, Type};

    use super::{NumericError, decode_binary, encode};
    use crate::{Decimal, SignedDecimal, text::parse_decimal};

    fn decode_value(value: PgValueRef<'_>) -> Result<(bool, u128, u8), BoxDynError> {
        match value.format() {
            PgValueFormat::Binary => Ok(decode_binary(value.as_bytes()?)?),
            PgValueFormat::Text => Ok(parse_decimal(value.as_str()?.as_bytes())?),
        }
    }

    impl Type<Postgres> for Decimal {
        fn type_info() -> PgTypeInfo {
            PgTypeInfo::with_name("numeric")
        }
    }

    impl PgHasArrayType for Decimal {
        fn array_type_info() -> PgTypeInfo {
            PgTypeInfo::with_name("_numeric")
        }
    }

    impl Encode<'_, Postgres> for Decimal {
        fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
            encode(false, self.units(), self.exponent()).write(buf);
            Ok(IsNull::No)
        }
    }

    impl Decode<'_, Postgres> for Decimal {
        /// `NaN`, infinities, a scale above 38, a value that does not fit in
        /// 128 bits, and negatives are errors.
        fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
            let (negative, units, exponent) = decode_value(value)?;
            if negative {
                return Err(Box::new(crate::MoneyRejection::Negative));
            }
            Ok(Decimal::try_new(units, exponent).map_err(|_| NumericError::ScaleTooLarge)?)
        }
    }

    impl Type<Postgres> for SignedDecimal {
        fn type_info() -> PgTypeInfo {
            PgTypeInfo::with_name("numeric")
        }
    }

    impl PgHasArrayType for SignedDecimal {
        fn array_type_info() -> PgTypeInfo {
            PgTypeInfo::with_name("_numeric")
        }
    }

    impl Encode<'_, Postgres> for SignedDecimal {
        fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
            encode(self.is_negative(), self.units(), self.exponent()).write(buf);
            Ok(IsNull::No)
        }
    }

    impl Decode<'_, Postgres> for SignedDecimal {
        /// `NaN`, infinities, a scale above 38 and a value that does not fit in
        /// 128 bits are errors.
        fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
            let (negative, units, exponent) = decode_value(value)?;
            Ok(SignedDecimal::try_new(negative, units, exponent)
                .map_err(|_| NumericError::ScaleTooLarge)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(negative: bool, units: u128, exponent: u8) -> Vec<u8> {
        let mut out = Vec::new();
        encode(negative, units, exponent).write(&mut out);
        out
    }

    #[test]
    fn encodes_groups_weight_and_scale() {
        let p = encode(false, 125, 1); // 12.5
        assert_eq!((p.groups(), p.weight, p.scale), (&[12, 5000][..], 0, 1));
        let p = encode(false, 1, 8); // 0.00000001
        assert_eq!((p.groups(), p.weight, p.scale), (&[1][..], -2, 8));
        let p = encode(false, 1, 9); // 0.000000001
        assert_eq!((p.groups(), p.weight, p.scale), (&[1000][..], -3, 9));
        let p = encode(true, 1_000_000, 0); // -1000000
        assert_eq!((p.groups(), p.weight, p.negative), (&[100][..], 1, true));
        let p = encode(false, 150, 2); // 1.50
        assert_eq!((p.groups(), p.weight, p.scale), (&[1, 5000][..], 0, 2));
        let p = encode(true, 0, 3); // zero keeps its scale and is not negative
        assert_eq!(
            (p.groups(), p.weight, p.scale, p.negative),
            (&[][..], 0, 3, false)
        );
    }

    #[test]
    fn round_trips() {
        let cases = [
            (false, 0, 0),
            (false, 0, 11),
            (false, 1, 0),
            (true, 1, 0),
            (false, 150, 2),
            (true, 150, 2),
            (false, 123_456_789, 8),
            (false, 123_456_789_123, 11),
            (false, 1, 38),
            (false, u128::MAX, 0),
            (true, u128::MAX, 38),
            (false, u128::MAX, 37),
            (false, 10u128.pow(38), 38),
            (false, 10_000, 4),
            (false, 100_000_000, 0),
        ];
        for (negative, units, exponent) in cases {
            let encoded = bytes(negative, units, exponent);
            assert_eq!(
                decode_binary(&encoded),
                Ok((negative && units != 0, units, exponent)),
                "{negative} {units} {exponent}"
            );
        }
    }

    #[test]
    fn decode_rejects() {
        // NaN, +Infinity, -Infinity.
        for sign in [0xC000u16, 0xD000, 0xF000] {
            let mut raw = vec![0, 0, 0, 0];
            raw.extend_from_slice(&sign.to_be_bytes());
            raw.extend_from_slice(&[0, 0]);
            assert_eq!(decode_binary(&raw), Err(NumericError::NotANumber));
        }
        assert_eq!(decode(false, 0, 39, &[1]), Err(NumericError::ScaleTooLarge));
        assert_eq!(decode(false, 0, 0, &[10_000]), Err(NumericError::Malformed));
        assert_eq!(decode(false, 0, 0, &[-1]), Err(NumericError::Malformed));
        // 10^40 does not fit.
        assert_eq!(decode(false, 10, 0, &[1]), Err(NumericError::Overflow));
        // A nonzero digit below the display scale.
        assert_eq!(decode(false, -1, 1, &[1234]), Err(NumericError::Malformed));
        assert_eq!(decode_binary(&[0, 1, 0, 0]), Err(NumericError::Malformed));
        assert_eq!(
            decode_binary(&[0, 2, 0, 0, 0, 0, 0, 0, 0, 1]),
            Err(NumericError::Malformed)
        );
    }

    #[test]
    fn decodes_what_postgres_sends() {
        // 1.50: one integer group, one fractional group padded to 5000.
        assert_eq!(decode(false, 0, 2, &[1, 5000]), Ok((false, 150, 2)));
        // 0.001 at scale 3.
        assert_eq!(decode(false, -1, 3, &[10]), Ok((false, 1, 3)));
        // 20000 at scale 2: trailing zero groups are omitted.
        assert_eq!(decode(false, 1, 2, &[2]), Ok((false, 2_000_000, 2)));
        // Zero at scale 5.
        assert_eq!(decode(false, 0, 5, &[]), Ok((false, 0, 5)));
        // Negative zero is zero.
        assert_eq!(decode(true, 0, 0, &[]), Ok((false, 0, 0)));
    }
}
