//! The raw core: total functions on plain integers.
//!
//! This file is the code under formal verification. The prover crates under
//! `verification/` hold copies of it, so it follows strict rules that every
//! prover can read:
//!
//! - no dependencies, no `unsafe`, no generics, traits, closures, iterators,
//!   floats or strings;
//! - every function is total: it returns `Option` and never panics;
//! - overflow guards are written by hand (no `checked_*` from `core`);
//! - loops are plain `while` loops with an index;
//! - no `?` operator; `match` is written out.

// The rules above forbid closures and `?`, which is what these lints suggest.
#![allow(clippy::manual_map, clippy::question_mark)]

/// The largest `k` for which `10^k` fits in a `u128` (`10^38 < 2^128 < 10^39`).
pub const MAX_DIGITS: u8 = 38;

/// The largest `i128`, as a `u128`.
const I128_MAX_AS_U128: u128 = 170141183460469231731687303715884105727;

/// The magnitude of the smallest `i128`, as a `u128` (`2^127`).
const I128_MIN_MAGNITUDE: u128 = 170141183460469231731687303715884105728;

/// `POW10[k] = 10^k` for `k` in `0..=38`.
const POW10: [u128; 39] = [
    1,
    10,
    100,
    1000,
    10000,
    100000,
    1000000,
    10000000,
    100000000,
    1000000000,
    10000000000,
    100000000000,
    1000000000000,
    10000000000000,
    100000000000000,
    1000000000000000,
    10000000000000000,
    100000000000000000,
    1000000000000000000,
    10000000000000000000,
    100000000000000000000,
    1000000000000000000000,
    10000000000000000000000,
    100000000000000000000000,
    1000000000000000000000000,
    10000000000000000000000000,
    100000000000000000000000000,
    1000000000000000000000000000,
    10000000000000000000000000000,
    100000000000000000000000000000,
    1000000000000000000000000000000,
    10000000000000000000000000000000,
    100000000000000000000000000000000,
    1000000000000000000000000000000000,
    10000000000000000000000000000000000,
    100000000000000000000000000000000000,
    1000000000000000000000000000000000000,
    10000000000000000000000000000000000000,
    100000000000000000000000000000000000000,
];

/// The side of a ledger entry.
#[derive(Clone, Copy)]
pub enum Direction {
    Debit,
    Credit,
}

/// How a division result is rounded.
#[derive(Clone, Copy)]
pub enum Rounding {
    Down,
    Up,
}

/// One ledger entry: a direction and an amount in integer units.
#[derive(Clone, Copy)]
pub struct RawEntry {
    pub direction: Direction,
    pub units: u128,
}

/// `10^k`. `None` when `k > 38`.
pub fn pow10(k: u8) -> Option<u128> {
    if k > MAX_DIGITS {
        None
    } else {
        Some(POW10[k as usize])
    }
}

/// `a + b`. `None` when the sum does not fit in a `u128`.
pub fn checked_add(a: u128, b: u128) -> Option<u128> {
    if a > u128::MAX - b {
        None
    } else {
        Some(a + b)
    }
}

/// `a - b`. `None` when `b > a`.
pub fn checked_sub(a: u128, b: u128) -> Option<u128> {
    if b > a {
        None
    } else {
        Some(a - b)
    }
}

/// Credits minus debits as a signed value. `None` when it does not fit in an `i128`.
pub fn net(debits: u128, credits: u128) -> Option<i128> {
    if credits >= debits {
        let d = credits - debits;
        if d > I128_MAX_AS_U128 {
            None
        } else {
            Some(d as i128)
        }
    } else {
        let d = debits - credits;
        if d > I128_MIN_MAGNITUDE {
            None
        } else if d == I128_MIN_MAGNITUDE {
            Some(i128::MIN)
        } else {
            Some(-(d as i128))
        }
    }
}

/// `units * 10^k`. `None` when `k > 38` or the product overflows.
pub fn widen(units: u128, k: u8) -> Option<u128> {
    match pow10(k) {
        None => None,
        Some(p) => {
            if units == 0 {
                Some(0)
            } else if p > u128::MAX / units {
                None
            } else {
                Some(units * p)
            }
        }
    }
}

/// `(units / 10^k, units % 10^k)`. `None` only when `k > 38`.
pub fn narrow(units: u128, k: u8) -> Option<(u128, u128)> {
    match pow10(k) {
        None => None,
        Some(p) => Some((units / p, units % p)),
    }
}

/// `Some(units / 10^k)` only when the remainder is zero.
pub fn narrow_exact(units: u128, k: u8) -> Option<u128> {
    match narrow(units, k) {
        None => None,
        Some((q, r)) => {
            if r == 0 {
                Some(q)
            } else {
                None
            }
        }
    }
}

/// `(sum of debit units, sum of credit units)`. `None` when either sum overflows.
pub fn totals(entries: &[RawEntry]) -> Option<(u128, u128)> {
    let mut debits: u128 = 0;
    let mut credits: u128 = 0;
    let mut i: usize = 0;
    while i < entries.len() {
        let units = entries[i].units;
        match entries[i].direction {
            Direction::Debit => match checked_add(debits, units) {
                None => return None,
                Some(s) => debits = s,
            },
            Direction::Credit => match checked_add(credits, units) {
                None => return None,
                Some(s) => credits = s,
            },
        }
        i += 1;
    }
    Some((debits, credits))
}

/// `Some(true)` when the debit and credit totals are equal. `None` when `totals` is `None`.
pub fn is_balanced(entries: &[RawEntry]) -> Option<bool> {
    match totals(entries) {
        None => None,
        Some((debits, credits)) => Some(debits == credits),
    }
}

/// `value * num / den`, rounded down or up, computed with a `u128` intermediate.
/// `None` when `den == 0` or the result does not fit in a `u64`.
pub fn mul_div_64(value: u64, num: u64, den: u64, rounding: Rounding) -> Option<u64> {
    if den == 0 {
        return None;
    }
    // (2^64 - 1)^2 < 2^128, so the product cannot overflow.
    let product = (value as u128) * (num as u128);
    let den = den as u128;
    let quotient = product / den;
    let remainder = product % den;
    let rounded = match rounding {
        Rounding::Down => quotient,
        Rounding::Up => {
            if remainder == 0 {
                quotient
            } else {
                match checked_add(quotient, 1) {
                    None => return None,
                    Some(q) => q,
                }
            }
        }
    };
    if rounded > u64::MAX as u128 {
        None
    } else {
        Some(rounded as u64)
    }
}

/// The low 64 bits of a `u128`.
const LOW_64: u128 = 18446744073709551615;

/// `2^127`, the top bit of a `u128`.
const TOP_BIT: u128 = 170141183460469231731687303715884105728;

/// The full 256-bit product `a * b` as `(high, low)` halves, so that
/// `a * b = high * 2^128 + low`. Schoolbook multiplication on 64-bit limbs.
pub fn mul_wide(a: u128, b: u128) -> (u128, u128) {
    let a0 = a & LOW_64;
    let a1 = a >> 64;
    let b0 = b & LOW_64;
    let b1 = b >> 64;
    // Each partial product is below 2^128.
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    // Below 3 * 2^64.
    let mid = (p00 >> 64) + (p01 & LOW_64) + (p10 & LOW_64);
    let low = (p00 & LOW_64) | ((mid & LOW_64) << 64);
    // The full product is below 2^256, so the high half fits.
    let high = p11 + (p01 >> 64) + (p10 >> 64) + (mid >> 64);
    (high, low)
}

/// `(high * 2^128 + low) / den` and the remainder, by shift-subtract long
/// division. `None` when `den == 0` or the quotient does not fit in a `u128`
/// (exactly when `high >= den`).
pub fn div_wide(high: u128, low: u128, den: u128) -> Option<(u128, u128)> {
    if den == 0 || high >= den {
        return None;
    }
    // Invariant: rem < den.
    let mut rem = high;
    let mut quot: u128 = 0;
    let mut i: u32 = 0;
    while i < 128 {
        // Shift the next bit of `low` into `rem`; `carry` is the bit shifted out.
        let carry = rem >= TOP_BIT;
        let bit = (low >> (127 - i)) & 1;
        rem = ((rem & (u128::MAX >> 1)) << 1) | bit;
        quot = (quot & (u128::MAX >> 1)) << 1;
        if carry {
            // The true remainder is rem + 2^128, which is below 2 * den.
            rem = rem + (u128::MAX - den) + 1;
            quot |= 1;
        } else if rem >= den {
            rem -= den;
            quot |= 1;
        }
        i += 1;
    }
    Some((quot, rem))
}

/// Same contract as `mul_div_64` on `u128`, using a 256-bit intermediate:
/// `value * num / den`, rounded down or up. `None` when `den == 0` or the result
/// does not fit in a `u128`.
pub fn mul_div(value: u128, num: u128, den: u128, rounding: Rounding) -> Option<u128> {
    if den == 0 {
        return None;
    }
    let (high, low) = mul_wide(value, num);
    match div_wide(high, low, den) {
        None => None,
        Some((quotient, remainder)) => match rounding {
            Rounding::Down => Some(quotient),
            Rounding::Up => {
                if remainder == 0 {
                    Some(quotient)
                } else {
                    checked_add(quotient, 1)
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: Direction = Direction::Debit;
    const C: Direction = Direction::Credit;

    fn entry(direction: Direction, units: u128) -> RawEntry {
        RawEntry { direction, units }
    }

    #[test]
    fn pow10_table() {
        assert_eq!(pow10(0), Some(1));
        assert_eq!(pow10(1), Some(10));
        assert_eq!(pow10(38), Some(10u128.pow(38)));
        assert_eq!(pow10(39), None);
        assert_eq!(pow10(u8::MAX), None);
        let mut k = 0;
        while k <= MAX_DIGITS {
            assert_eq!(pow10(k), Some(10u128.pow(k as u32)));
            k += 1;
        }
    }

    #[test]
    fn add_and_sub() {
        assert_eq!(checked_add(0, 0), Some(0));
        assert_eq!(checked_add(1, 2), Some(3));
        assert_eq!(checked_add(u128::MAX, 0), Some(u128::MAX));
        assert_eq!(checked_add(u128::MAX, 1), None);
        assert_eq!(checked_add(u128::MAX - 1, 1), Some(u128::MAX));
        assert_eq!(checked_sub(0, 0), Some(0));
        assert_eq!(checked_sub(0, 1), None);
        assert_eq!(checked_sub(u128::MAX, u128::MAX), Some(0));
        assert_eq!(checked_sub(u128::MAX, 1), Some(u128::MAX - 1));
    }

    #[test]
    fn net_range() {
        assert_eq!(net(0, 0), Some(0));
        assert_eq!(net(1, 3), Some(2));
        assert_eq!(net(3, 1), Some(-2));
        assert_eq!(net(0, i128::MAX as u128), Some(i128::MAX));
        assert_eq!(net(0, i128::MAX as u128 + 1), None);
        assert_eq!(net(i128::MAX as u128 + 1, 0), Some(i128::MIN));
        assert_eq!(net(i128::MAX as u128 + 2, 0), None);
        assert_eq!(net(u128::MAX, 0), None);
        assert_eq!(net(0, u128::MAX), None);
        assert_eq!(net(u128::MAX, u128::MAX), Some(0));
    }

    #[test]
    fn widen_edges() {
        assert_eq!(widen(0, 38), Some(0));
        assert_eq!(widen(0, 39), None);
        assert_eq!(widen(1, 38), Some(10u128.pow(38)));
        assert_eq!(widen(3, 38), Some(3 * 10u128.pow(38)));
        assert_eq!(widen(4, 38), None);
        assert_eq!(widen(u128::MAX, 0), Some(u128::MAX));
        assert_eq!(widen(u128::MAX, 1), None);
        assert_eq!(widen(u128::MAX / 10, 1), Some(u128::MAX / 10 * 10));
        assert_eq!(widen(u128::MAX / 10 + 1, 1), None);
    }

    #[test]
    fn narrow_edges() {
        assert_eq!(narrow(0, 0), Some((0, 0)));
        assert_eq!(narrow(1234, 2), Some((12, 34)));
        assert_eq!(narrow(1234, 38), Some((0, 1234)));
        assert_eq!(narrow(1234, 39), None);
        assert_eq!(
            narrow(u128::MAX, 38),
            Some((u128::MAX / 10u128.pow(38), u128::MAX % 10u128.pow(38)))
        );
        assert_eq!(narrow_exact(1200, 2), Some(12));
        assert_eq!(narrow_exact(1201, 2), None);
        assert_eq!(narrow_exact(0, 38), Some(0));
        assert_eq!(narrow_exact(0, 39), None);
        assert_eq!(narrow_exact(u128::MAX, 0), Some(u128::MAX));
    }

    #[test]
    fn widen_then_narrow_round_trips() {
        let x = widen(42, 5).unwrap();
        assert_eq!(narrow(x, 5), Some((42, 0)));
        assert_eq!(narrow_exact(x, 5), Some(42));
    }

    #[test]
    fn totals_and_balance() {
        assert_eq!(totals(&[]), Some((0, 0)));
        assert_eq!(is_balanced(&[]), Some(true));
        let es = [entry(D, 5), entry(C, 3), entry(C, 2)];
        assert_eq!(totals(&es), Some((5, 5)));
        assert_eq!(is_balanced(&es), Some(true));
        let es = [entry(D, 5), entry(C, 4)];
        assert_eq!(is_balanced(&es), Some(false));
        let es = [entry(D, u128::MAX), entry(D, 1), entry(C, 1)];
        assert_eq!(totals(&es), None);
        assert_eq!(is_balanced(&es), None);
        let es = [entry(C, u128::MAX), entry(C, 1)];
        assert_eq!(totals(&es), None);
        let es = [entry(D, u128::MAX), entry(C, u128::MAX)];
        assert_eq!(is_balanced(&es), Some(true));
    }

    #[test]
    fn mul_div_64_cases() {
        assert_eq!(mul_div_64(10, 1, 0, Rounding::Down), None);
        assert_eq!(mul_div_64(10, 1, 0, Rounding::Up), None);
        assert_eq!(mul_div_64(10, 3, 5, Rounding::Down), Some(6));
        assert_eq!(mul_div_64(10, 3, 5, Rounding::Up), Some(6));
        assert_eq!(mul_div_64(10, 1, 3, Rounding::Down), Some(3));
        assert_eq!(mul_div_64(10, 1, 3, Rounding::Up), Some(4));
        assert_eq!(mul_div_64(0, 0, 1, Rounding::Up), Some(0));
        assert_eq!(
            mul_div_64(u64::MAX, u64::MAX, u64::MAX, Rounding::Up),
            Some(u64::MAX)
        );
        assert_eq!(mul_div_64(u64::MAX, 2, 1, Rounding::Down), None);
        assert_eq!(mul_div_64(u64::MAX, 3, 2, Rounding::Down), None);
        assert_eq!(mul_div_64(u64::MAX, u64::MAX, 1, Rounding::Down), None);
    }

    #[test]
    fn mul_wide_cases() {
        assert_eq!(mul_wide(0, u128::MAX), (0, 0));
        assert_eq!(mul_wide(1, u128::MAX), (0, u128::MAX));
        assert_eq!(mul_wide(u128::MAX, u128::MAX), (u128::MAX - 1, 1));
        assert_eq!(mul_wide(1 << 64, 1 << 64), (1, 0));
        assert_eq!(mul_wide(u128::MAX, 2), (1, u128::MAX - 1));
        assert_eq!(mul_wide(123456789, 987654321), (0, 123456789 * 987654321));
    }

    #[test]
    fn div_wide_cases() {
        assert_eq!(div_wide(0, 100, 0), None);
        assert_eq!(div_wide(5, 0, 5), None);
        assert_eq!(div_wide(0, 100, 7), Some((14, 2)));
        assert_eq!(div_wide(1, 0, 2), Some((1 << 127, 0)));
        assert_eq!(div_wide(u128::MAX - 1, 1, u128::MAX), Some((u128::MAX, 0)));
        assert_eq!(
            div_wide(u128::MAX - 1, 0, u128::MAX),
            Some((u128::MAX - 1, u128::MAX - 1))
        );
    }

    #[test]
    fn mul_div_cases() {
        assert_eq!(mul_div(10, 1, 0, Rounding::Down), None);
        assert_eq!(mul_div(10, 1, 3, Rounding::Down), Some(3));
        assert_eq!(mul_div(10, 1, 3, Rounding::Up), Some(4));
        assert_eq!(
            mul_div(u128::MAX, u128::MAX, u128::MAX, Rounding::Up),
            Some(u128::MAX)
        );
        assert_eq!(mul_div(u128::MAX, 2, 2, Rounding::Down), Some(u128::MAX));
        assert_eq!(mul_div(u128::MAX, 2, 1, Rounding::Down), None);
        assert_eq!(mul_div(u128::MAX, 3, 2, Rounding::Up), None);
        assert_eq!(mul_div(1 << 127, 4, 8, Rounding::Down), Some(1 << 126));
        // Rounding up overflows only when the floor is u128::MAX.
        assert_eq!(
            mul_div(u128::MAX, u128::MAX - 1, u128::MAX - 2, Rounding::Down),
            None
        );
    }

    #[test]
    fn mul_div_agrees_with_mul_div_64() {
        let values: [u64; 6] = [0, 1, 7, 1000, u32::MAX as u64, u64::MAX];
        for v in values {
            for n in values {
                for den in values {
                    for rounding in [Rounding::Down, Rounding::Up] {
                        let wide = mul_div(v as u128, n as u128, den as u128, rounding);
                        let narrow = mul_div_64(v, n, den, rounding);
                        match narrow {
                            Some(q) => assert_eq!(wide, Some(q as u128)),
                            // Only None when den == 0 or the result exceeds u64.
                            None => assert!(wide.is_none_or(|q| q > u64::MAX as u128)),
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn mul_div_split_conserves() {
        let cases: [(u128, u128, u128); 4] = [
            (u128::MAX, 1, 3),
            (u128::MAX, u128::MAX / 3, u128::MAX),
            (1 << 100, 7, 9),
            (12345, 0, 1),
        ];
        for (v, n, den) in cases {
            let up = mul_div(v, n, den, Rounding::Up).unwrap();
            let down = mul_div(v, den - n, den, Rounding::Down).unwrap();
            assert_eq!(up.checked_add(down), Some(v));
        }
    }

    #[test]
    fn mul_div_64_split_conserves() {
        let cases: [(u64, u64, u64); 5] = [
            (100, 1, 3),
            (101, 2, 7),
            (u64::MAX, 1, 2),
            (u64::MAX, 0, 9),
            (7, 9, 9),
        ];
        for (v, n, den) in cases {
            let up = mul_div_64(v, n, den, Rounding::Up).unwrap();
            let down = mul_div_64(v, den - n, den, Rounding::Down).unwrap();
            assert_eq!(up as u128 + down as u128, v as u128);
        }
    }
}
