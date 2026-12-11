//! Postgres `NUMERIC` for [`Decimal`](crate::Decimal) and [`SignedDecimal`](crate::SignedDecimal).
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

/// The most digit groups a received `NUMERIC` may carry: `MAX_GROUPS` plus
/// room for zero groups below the display scale, which are accepted.
const MAX_READ_GROUPS: usize = MAX_GROUPS + 8;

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
    /// At most `MAX_GROUPS`; a `u8` so the header field holds it exactly.
    pub len: u8,
}

impl NumericParts {
    /// The groups in use.
    pub fn groups(&self) -> &[i16] {
        self.groups.get(..usize::from(self.len)).unwrap_or(&[])
    }

    /// The binary encoding: header and groups, big-endian.
    pub fn write(&self, out: &mut Vec<u8>) {
        let sign = if self.negative {
            SIGN_NEGATIVE
        } else {
            SIGN_POSITIVE
        };
        out.extend_from_slice(&u16::from(self.len).to_be_bytes());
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
///
/// `Overflow` is unreachable for `exponent <= 38`, which every stored
/// fixed-point value has: at most `MAX_GROUPS` groups are produced. It is returned instead of
/// panicking should that bound ever be broken.
pub(crate) fn try_encode(
    negative: bool,
    units: u128,
    exponent: u8,
) -> Result<NumericParts, NumericError> {
    let mut parts = NumericParts {
        negative: false,
        weight: 0,
        scale: u16::from(exponent),
        groups: [0; MAX_GROUPS],
        len: 0,
    };
    if units == 0 {
        return Ok(parts);
    }
    parts.negative = negative;

    // Groups from the least significant: first the fractional part, padded on
    // the right to a whole group, then the integer part.
    let (mut whole, mut fraction) = raw::narrow(units, exponent).unwrap_or((units, 0));
    let mut reversed = GroupStack::default();
    let mut fraction_digits = u32::from(exponent);
    if fraction_digits > 0 {
        // The digits of the lowest group; `4 - lead` zeros pad it on the right.
        let (lead, pad) = match fraction_digits % 4 {
            0 => (4, 0),
            1 => (1, 3),
            2 => (2, 2),
            _ => (3, 1),
        };
        let lead_pow = 10u128.pow(lead);
        let low = fraction.checked_rem(lead_pow);
        fraction = fraction
            .checked_div(lead_pow)
            .ok_or(NumericError::Overflow)?;
        reversed.push(low.and_then(|low| low.checked_mul(10u128.pow(pad))))?;
        fraction_digits = fraction_digits.saturating_sub(lead);
        while fraction_digits > 0 {
            reversed.push(Some(fraction % 10_000))?;
            fraction /= 10_000;
            fraction_digits = fraction_digits.saturating_sub(4);
        }
    }
    let fraction_groups = reversed.len;
    while whole > 0 {
        reversed.push(Some(whole % 10_000))?;
        whole /= 10_000;
    }
    let used = reversed
        .groups
        .get(..reversed.len)
        .ok_or(NumericError::Overflow)?;
    let integer_groups = used.len().saturating_sub(fraction_groups);

    // Most significant first, without leading zero groups (the top of `used`)
    // and trailing zero groups (its bottom).
    let leading_zeros = used.iter().rev().take_while(|&&group| group == 0).count();
    let trailing_zeros = used.iter().take_while(|&&group| group == 0).count();
    let significant = used
        .get(trailing_zeros..used.len().saturating_sub(leading_zeros))
        .unwrap_or(&[]);
    for (slot, &group) in parts.groups.iter_mut().zip(significant.iter().rev()) {
        *slot = group;
    }
    parts.len = u8::try_from(significant.len()).map_err(|_| NumericError::Overflow)?;
    // weight = integer_groups - 1 - leading_zeros, all below MAX_GROUPS.
    let integer_groups = i16::try_from(integer_groups).map_err(|_| NumericError::Overflow)?;
    let leading_zeros = i16::try_from(leading_zeros).map_err(|_| NumericError::Overflow)?;
    parts.weight = integer_groups
        .checked_sub(1)
        .and_then(|weight| weight.checked_sub(leading_zeros))
        .ok_or(NumericError::Overflow)?;
    Ok(parts)
}

/// The digit groups of `try_encode`, least significant first.
#[derive(Default)]
struct GroupStack {
    groups: [i16; MAX_GROUPS],
    len: usize,
}

impl GroupStack {
    /// Pushes a group in `0..10000`; `None` (a product that overflowed), a
    /// group out of range or a full stack is `Overflow`.
    fn push(&mut self, group: Option<u128>) -> Result<(), NumericError> {
        let group = group
            .and_then(|group| i16::try_from(group).ok())
            .ok_or(NumericError::Overflow)?;
        let slot = self
            .groups
            .get_mut(self.len)
            .ok_or(NumericError::Overflow)?;
        *slot = group;
        self.len = self.len.checked_add(1).ok_or(NumericError::Overflow)?;
        Ok(())
    }
}

/// Reads a value from the binary layout: `(negative, units, exponent)` with the
/// exponent equal to the display scale.
pub(crate) fn decode(
    negative: bool,
    weight: i16,
    scale: u16,
    groups: &[i16],
) -> Result<(bool, u128, u8), NumericError> {
    if scale > u16::from(raw::MAX_DIGITS) {
        return Err(NumericError::ScaleTooLarge);
    }
    let mut units: u128 = 0;
    for (i, &group) in groups.iter().enumerate() {
        if !(0..10_000).contains(&group) {
            return Err(NumericError::Malformed);
        }
        // `0 <= group < 10000`.
        let group = u128::try_from(group).map_err(|_| NumericError::Malformed)?;
        // This group is worth `group * 10^power` units, with
        // `power = 4 * (weight - i) + scale`.
        let i = i64::try_from(i).map_err(|_| NumericError::Malformed)?;
        let power = i64::from(weight)
            .checked_sub(i)
            .and_then(|groups| groups.checked_mul(4))
            .and_then(|digits| digits.checked_add(i64::from(scale)))
            .ok_or(NumericError::Overflow)?;
        let value = if power >= 0 {
            if group == 0 {
                0
            } else {
                let power = u8::try_from(power).map_err(|_| NumericError::Overflow)?;
                raw::widen(group, power).ok_or(NumericError::Overflow)?
            }
        } else {
            // Digits below the display scale must be zero.
            let below =
                u32::try_from(power.unsigned_abs().min(4)).map_err(|_| NumericError::Malformed)?;
            let divisor = 10u128.pow(below);
            if !group.is_multiple_of(divisor) {
                return Err(NumericError::Malformed);
            }
            group.checked_div(divisor).ok_or(NumericError::Malformed)?
        };
        units = raw::checked_add(units, value).ok_or(NumericError::Overflow)?;
    }
    // `scale <= 38`.
    let scale = u8::try_from(scale).map_err(|_| NumericError::ScaleTooLarge)?;
    Ok((negative && units != 0, units, scale))
}

/// Reads the binary payload of a `NUMERIC`.
pub(crate) fn decode_binary(bytes: &[u8]) -> Result<(bool, u128, u8), NumericError> {
    let (header, payload) = match bytes.split_first_chunk::<8>() {
        Some((header, payload)) => (header, payload),
        None => return Err(NumericError::Malformed),
    };
    let [c0, c1, w0, w1, s0, s1, d0, d1] = *header;
    let count = usize::from(u16::from_be_bytes([c0, c1]));
    let weight = i16::from_be_bytes([w0, w1]);
    let sign = u16::from_be_bytes([s0, s1]);
    let scale = u16::from_be_bytes([d0, d1]);
    let negative = match sign {
        SIGN_POSITIVE => false,
        SIGN_NEGATIVE => true,
        0xC000 | 0xD000 | 0xF000 => return Err(NumericError::NotANumber),
        _ => return Err(NumericError::Malformed),
    };
    let (chunks, rest) = payload.as_chunks::<2>();
    if !rest.is_empty() || chunks.len() != count || count > MAX_READ_GROUPS {
        return Err(NumericError::Malformed);
    }
    let mut groups = [0i16; MAX_READ_GROUPS];
    for (group, &[hi, lo]) in groups.iter_mut().zip(chunks) {
        *group = i16::from_be_bytes([hi, lo]);
    }
    decode(negative, weight, scale, groups.get(..count).unwrap_or(&[]))
}

#[cfg(feature = "sqlx")]
pub(super) mod glue {
    use sqlx::encode::IsNull;
    use sqlx::error::BoxDynError;
    use sqlx::postgres::types::Oid;
    use sqlx::postgres::{
        PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueFormat, PgValueRef, Postgres,
    };
    use sqlx::{Decode, Encode, Type};

    use super::{NumericError, decode_binary, try_encode};
    use crate::{AnyScale, CurrencyCode, FixedPoint, Sign, raw, text::parse_decimal};

    /// `numeric`, declared by its builtin OID. A type declared by name has no
    /// OID until sqlx looks it up in the catalog. For an array argument it
    /// does so after parsing the statement and before binding it, through a
    /// simple query, which drops an unnamed (non-persistent) prepared
    /// statement: the bind then fails with "unnamed prepared statement does
    /// not exist". sqlx's own `PgTypeInfo::NUMERIC` is not public.
    pub(in crate::pg) const NUMERIC: PgTypeInfo = PgTypeInfo::with_oid(Oid(1700));

    /// `numeric[]` (`_numeric`), by OID, for the same reason.
    pub(in crate::pg) const NUMERIC_ARRAY: PgTypeInfo = PgTypeInfo::with_oid(Oid(1231));

    fn decode_value(value: PgValueRef<'_>) -> Result<(bool, u128, u8), BoxDynError> {
        match value.format() {
            PgValueFormat::Binary => Ok(decode_binary(value.as_bytes()?)?),
            PgValueFormat::Text => Ok(parse_decimal(value.as_str()?.as_bytes())?),
        }
    }

    impl<S: Sign> Type<Postgres> for FixedPoint<AnyScale, S> {
        fn type_info() -> PgTypeInfo {
            NUMERIC
        }
    }

    impl<S: Sign> PgHasArrayType for FixedPoint<AnyScale, S> {
        fn array_type_info() -> PgTypeInfo {
            NUMERIC_ARRAY
        }
    }

    impl<S: Sign> Encode<'_, Postgres> for FixedPoint<AnyScale, S> {
        /// The display scale is the scale when it is not negative; a value at
        /// a negative scale is written as the whole number it is.
        fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
            try_encode(
                self.is_negative(),
                self.stored_units(),
                self.stored_exponent(),
            )?
            .write(buf);
            Ok(IsNull::No)
        }
    }

    impl<S: Sign> Decode<'_, Postgres> for FixedPoint<AnyScale, S> {
        /// `NaN`, infinities, a scale above 38, a value that does not fit in
        /// 128 bits, and, for an unsigned value, negatives are errors. The
        /// scale read is the display scale.
        fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
            let (negative, units, exponent) = decode_value(value)?;
            if negative && units != 0 && !S::SIGNED {
                return Err(Box::new(crate::Negative));
            }
            if exponent > raw::MAX_DIGITS {
                return Err(Box::new(NumericError::ScaleTooLarge));
            }
            Ok(FixedPoint::from_stored(
                units,
                exponent,
                negative && S::SIGNED,
                AnyScale::from_exponent(exponent),
            ))
        }
    }

    // A currency code is its text: `TEXT` or `VARCHAR`.

    impl Type<Postgres> for CurrencyCode {
        fn type_info() -> PgTypeInfo {
            <&str as Type<Postgres>>::type_info()
        }

        fn compatible(ty: &PgTypeInfo) -> bool {
            <&str as Type<Postgres>>::compatible(ty)
        }
    }

    impl PgHasArrayType for CurrencyCode {
        fn array_type_info() -> PgTypeInfo {
            <&str as PgHasArrayType>::array_type_info()
        }
    }

    impl Encode<'_, Postgres> for CurrencyCode {
        fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
            <&str as Encode<'_, Postgres>>::encode(self.as_str(), buf)
        }
    }

    impl Decode<'_, Postgres> for CurrencyCode {
        /// A text that is not a code in the table is an error.
        fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
            Ok(<&str as Decode<'_, Postgres>>::decode(value)?.parse::<CurrencyCode>()?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(negative: bool, units: u128, exponent: u8) -> NumericParts {
        try_encode(negative, units, exponent).expect("exponent <= 38 encodes")
    }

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
