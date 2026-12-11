//! The conversions behind the Postgres `BIGINT` form (`pg_units.rs`): the
//! count of `10^-N` of a static-scale amount to and from an `i64`. Pure and
//! always compiled, so that `cargo creusot` proves them; the sqlx glue that
//! calls them is behind the `sqlx` feature.
//!
//! The signed form writes a magnitude of at most `i64::MAX`, so `i64::MIN`
//! is read (as the magnitude `2^63`) but never written.

// The casts are range-checked on the line before; `match` is written out so
// the proofs can attach to each arm.
#![allow(clippy::question_mark, clippy::manual_ok_err)]
#![cfg_attr(not(feature = "sqlx"), allow(dead_code))]

use crate::{Negative, Overflow};

#[cfg(creusot)]
use creusot_std::macros::*;

/// The count as a `BIGINT`. `Overflow` exactly when it is above `i64::MAX`.
#[cfg_attr(creusot, ensures(match result {
    Ok(v) => v@ == units@,
    Err(_) => units@ > i64::MAX@,
}))]
// The range is checked on the line before the cast.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(crate) fn unscaled_to_bigint(units: u128) -> Result<i64, Overflow> {
    if units > u128::from(i64::MAX.unsigned_abs()) {
        return Err(Overflow);
    }
    Ok(units as i64)
}

/// The signed count as a `BIGINT`: `-units` when `negative`, else `units`.
/// `Overflow` exactly when the magnitude is above `i64::MAX` (so `i64::MIN`,
/// whose magnitude is `2^63`, is never written).
#[cfg_attr(creusot, ensures(match result {
    Ok(v) => v@ == if negative { -units@ } else { units@ },
    Err(_) => units@ > i64::MAX@,
}))]
pub(crate) fn signed_unscaled_to_bigint(negative: bool, units: u128) -> Result<i64, Overflow> {
    let magnitude = match unscaled_to_bigint(units) {
        Ok(magnitude) => magnitude,
        Err(e) => return Err(e),
    };
    if negative {
        // `checked_neg`, written as `0 - magnitude` (which has a contract).
        match 0i64.checked_sub(magnitude) {
            Some(v) => Ok(v),
            // Not taken: `-magnitude` is at least `-i64::MAX`.
            None => {
                proof_assert!(false);
                Err(Overflow)
            }
        }
    } else {
        Ok(magnitude)
    }
}

/// The count in a `BIGINT`. `Negative` exactly when it is below zero.
#[cfg_attr(creusot, ensures(match result {
    Ok(u) => u@ == value@,
    Err(_) => value@ < 0,
}))]
pub(crate) fn bigint_to_unscaled(value: i64) -> Result<u128, Negative> {
    if value < 0 {
        return Err(Negative);
    }
    Ok(u128::from(value.unsigned_abs()))
}

/// The sign and magnitude in a `BIGINT`.
#[cfg_attr(creusot, ensures(result.0 == (value@ < 0)
    && result.1@ == if value@ < 0 { -value@ } else { value@ }))]
pub(crate) fn bigint_to_signed_unscaled(value: i64) -> (bool, u128) {
    (value < 0, u128::from(value.unsigned_abs()))
}

/// Writing a count and reading it back gives the count, for every count
/// that is written.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, allow(dead_code))]
#[cfg_attr(creusot, ensures(match result {
    Some(u) => u == units,
    None => units@ > i64::MAX@,
}))]
pub(crate) fn unscaled_round_trip(units: u128) -> Option<u128> {
    match unscaled_to_bigint(units) {
        Err(_) => None,
        Ok(v) => match bigint_to_unscaled(v) {
            Ok(u) => Some(u),
            Err(_) => None,
        },
    }
}

/// The same for a signed count: the sign and magnitude come back (zero
/// comes back unsigned).
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, allow(dead_code))]
#[cfg_attr(creusot, ensures(match result {
    Some((n, u)) => u == units && n == (negative && units@ != 0),
    None => units@ > i64::MAX@,
}))]
pub(crate) fn signed_unscaled_round_trip(negative: bool, units: u128) -> Option<(bool, u128)> {
    match signed_unscaled_to_bigint(negative, units) {
        Err(_) => None,
        Ok(v) => Some(bigint_to_signed_unscaled(v)),
    }
}

/// Reading a `BIGINT` and writing it back gives the same `BIGINT`, for every
/// one that can be written: all but `i64::MIN`.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, allow(dead_code))]
#[cfg_attr(creusot, ensures(match result {
    Some(w) => w == value,
    None => value == i64::MIN,
}))]
pub(crate) fn bigint_round_trip(value: i64) -> Option<i64> {
    let (negative, units) = bigint_to_signed_unscaled(value);
    match signed_unscaled_to_bigint(negative, units) {
        Ok(w) => Some(w),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for units in [0, 1, 1050, i64::MAX as u128] {
            assert_eq!(unscaled_round_trip(units), Some(units));
            assert_eq!(
                signed_unscaled_round_trip(true, units),
                Some((units != 0, units))
            );
        }
        assert_eq!(unscaled_round_trip(i64::MAX as u128 + 1), None);
        for value in [i64::MIN + 1, -25, 0, 25, i64::MAX] {
            assert_eq!(bigint_round_trip(value), Some(value));
        }
        assert_eq!(bigint_round_trip(i64::MIN), None);
    }
}
