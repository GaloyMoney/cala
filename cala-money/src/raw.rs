//! The raw core: total functions on plain integers.
//!
//! This is the proved kernel of `cala-money`; the typed layers above it turn
//! its `None` into the right rejection. It follows strict rules so that the
//! prover can read it:
//!
//! - no dependencies, no `unsafe`, no traits, closures, iterators, floats or
//!   strings;
//! - every function is total: it returns `Option` (or a plain value) and never
//!   panics;
//! - overflow guards are written by hand (no `checked_*` from `core`);
//! - loops are plain `while` loops;
//! - no `?` operator; `match` is written out.
//!
//! Every contract is stated in `crate::spec` terms and proved by Creusot for
//! all inputs (`VERIFICATION.md`).

// The rules above forbid closures and `?`, which is what the first two lints
// suggest. `is_multiple_of` has no Creusot specification, so `% 10 == 0` stays.
#![allow(
    clippy::manual_map,
    clippy::question_mark,
    clippy::manual_is_multiple_of
)]

use core::cmp::Ordering;

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::macros::*;

/// The largest `k` for which `10^k` fits in a `u128` (`10^38 < 2^128 < 10^39`).
pub(crate) const MAX_DIGITS: u8 = 38;

/// The low 64 bits of a `u128`.
pub(crate) const LOW_64: u128 = 18446744073709551615;

/// `2^127`, the top bit of a `u128`.
pub(crate) const TOP_BIT: u128 = 170141183460469231731687303715884105728;

/// `POWERS_OF_TEN[k] = 10^k` for `k` in `0..=38`.
///
/// Not named `POW10`: Creusot names a proof theory after its item, and on a
/// case-insensitive filesystem the theories of `POW10` and `pow10` would share
/// one certificate file.
const POWERS_OF_TEN: [u128; 39] = [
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

/// How a division result is rounded, for a non-negative value.
#[derive(Debug, Clone, Copy)]
pub enum Rounding {
    /// Round down (`floor`).
    TowardZero,
    /// Round up (`ceil`) unless the division is exact.
    AwayFromZero,
    /// Round to the nearest integer; exact halves round up.
    HalfAwayFromZero,
}

/// `10^k`. `None` when `k > 38`.
#[cfg_attr(creusot, ensures(match result {
    Some(p) => k@ <= 38 && p@ == pow10_spec(k@),
    None => k@ > 38,
}))]
pub(crate) fn pow10(k: u8) -> Option<u128> {
    if k > MAX_DIGITS {
        None
    } else {
        match POWERS_OF_TEN.get(k as usize) {
            Some(p) => Some(*p),
            // Proved unreachable: `k <= 38` and the table has 39 entries.
            None => None,
        }
    }
}

/// `a + b`. `None` when the sum does not fit in a `u128`.
#[cfg_attr(creusot, ensures(match result {
    Some(s) => s@ == a@ + b@,
    None => a@ + b@ > u128::MAX@,
}))]
pub(crate) fn checked_add(a: u128, b: u128) -> Option<u128> {
    a.checked_add(b)
}

/// `a - b`. `None` when `b > a`.
#[cfg_attr(creusot, ensures(match result {
    Some(d) => b@ <= a@ && d@ == a@ - b@,
    None => b@ > a@,
}))]
pub(crate) fn checked_sub(a: u128, b: u128) -> Option<u128> {
    a.checked_sub(b)
}

/// `units * 10^k`. `None` when `k > 38` or the product overflows.
#[cfg_attr(creusot, ensures(match result {
    Some(x) => k@ <= 38 && x@ == units@ * pow10_spec(k@),
    None => k@ > 38 || units@ * pow10_spec(k@) > u128::MAX@,
}))]
pub(crate) fn widen(units: u128, k: u8) -> Option<u128> {
    match pow10(k) {
        None => None,
        Some(p) => units.checked_mul(p),
    }
}

/// `(units / 10^k, units % 10^k)`. `None` only when `k > 38`.
#[cfg_attr(creusot, ensures(match result {
    Some((w, r)) => k@ <= 38
        && w@ * pow10_spec(k@) + r@ == units@
        && 0 <= r@ && r@ < pow10_spec(k@)
        && w@ == units@ / pow10_spec(k@)
        && r@ == units@ % pow10_spec(k@),
    None => k@ > 38,
}))]
pub(crate) fn narrow(units: u128, k: u8) -> Option<(u128, u128)> {
    match pow10(k) {
        None => None,
        Some(p) => {
            proof_assert!(p@ >= 1);
            // Proved unreachable: `p >= 1`, so the division is defined and
            // `q * p <= units`.
            let q = match units.checked_div(p) {
                Some(q) => q,
                None => return None,
            };
            let whole = match q.checked_mul(p) {
                Some(whole) => whole,
                None => return None,
            };
            match units.checked_sub(whole) {
                Some(r) => Some((q, r)),
                None => None,
            }
        }
    }
}

/// `Some(units / 10^k)` only when the remainder is zero.
#[cfg_attr(creusot, ensures(match result {
    Some(w) => k@ <= 38
        && units@ % pow10_spec(k@) == 0
        && w@ == units@ / pow10_spec(k@),
    None => k@ > 38 || units@ % pow10_spec(k@) != 0,
}))]
pub(crate) fn narrow_exact(units: u128, k: u8) -> Option<u128> {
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

/// Removes trailing decimal zeros from `units / 10^exponent`: the result
/// `(u, e)` has the same value, `e <= exponent`, and either `e == 0` or `u` is
/// not a multiple of 10. Zero maps to `(0, 0)`.
#[cfg_attr(creusot, ensures(
    result.1@ <= exponent@
        && result.0@ * pow10_spec(exponent@ - result.1@) == units@
        && (result.1@ == 0 || result.0@ % 10 != 0)
        && (units@ == 0 ==> result.0@ == 0 && result.1@ == 0)
))]
pub(crate) fn strip_zeros(units: u128, exponent: u8) -> (u128, u8) {
    if units == 0 {
        return (0, 0);
    }
    let mut u = units;
    let mut e = exponent;
    #[cfg_attr(creusot, invariant(e@ <= exponent@))]
    #[cfg_attr(creusot, invariant(u@ * pow10_spec(exponent@ - e@) == units@))]
    #[cfg_attr(creusot, variant(e@))]
    while e > 0 && u % 10 == 0 {
        proof_assert!(pow10_spec(exponent@ - e@ + 1) == 10 * pow10_spec(exponent@ - e@));
        u /= 10;
        e = match e.checked_sub(1) {
            Some(next) => next,
            // Proved unreachable: the loop runs only while `e > 0`.
            None => break,
        };
    }
    (u, e)
}

/// Compares two plain integers.
#[cfg_attr(creusot, ensures(match result {
    Ordering::Less => a@ < b@,
    Ordering::Equal => a@ == b@,
    Ordering::Greater => a@ > b@,
}))]
fn cmp_units(a: u128, b: u128) -> Ordering {
    if a < b {
        Ordering::Less
    } else if a == b {
        Ordering::Equal
    } else {
        Ordering::Greater
    }
}

/// Compares `au / 10^ae` with `bu / 10^be` without overflow. For `ae, be <= 38`
/// the result is the ordering of `au * 10^(38 - ae)` and `bu * 10^(38 - be)` as
/// mathematical integers. If widening the coarser operand does not fit in 128
/// bits, that operand is the larger one.
#[cfg_attr(creusot, ensures(ae@ <= 38 && be@ <= 38 ==> match result {
    Ordering::Less => au@ * pow10_spec(38 - ae@) < bu@ * pow10_spec(38 - be@),
    Ordering::Equal => au@ * pow10_spec(38 - ae@) == bu@ * pow10_spec(38 - be@),
    Ordering::Greater => au@ * pow10_spec(38 - ae@) > bu@ * pow10_spec(38 - be@),
}))]
pub(crate) fn cmp_scaled(au: u128, ae: u8, bu: u128, be: u8) -> Ordering {
    if ae == be {
        proof_assert!(ae@ <= 38 ==> {
            lemma_pow10_pos(38 - ae@);
            lemma_scale_cmp(au@, bu@, pow10_spec(38 - ae@));
            true
        });
        cmp_units(au, bu)
    } else if ae < be {
        // Both sides share the factor 10^(38 - be); compare what is left.
        proof_assert!(be@ <= 38 ==> {
            lemma_pow10_add(be@ - ae@, 38 - be@);
            lemma_pow10_pos(38 - be@);
            lemma_scale_cmp(au@ * pow10_spec(be@ - ae@), bu@, pow10_spec(38 - be@));
            true
        });
        proof_assert!(be@ <= 38 ==> au@ * pow10_spec(38 - ae@)
            == (au@ * pow10_spec(be@ - ae@)) * pow10_spec(38 - be@));
        // `ae < be`, so `be.abs_diff(ae) == be - ae`.
        match widen(au, be.abs_diff(ae)) {
            None => Ordering::Greater,
            Some(w) => cmp_units(w, bu),
        }
    } else {
        proof_assert!(ae@ <= 38 ==> {
            lemma_pow10_add(ae@ - be@, 38 - ae@);
            lemma_pow10_pos(38 - ae@);
            lemma_scale_cmp(au@, bu@ * pow10_spec(ae@ - be@), pow10_spec(38 - ae@));
            true
        });
        proof_assert!(ae@ <= 38 ==> bu@ * pow10_spec(38 - be@)
            == (bu@ * pow10_spec(ae@ - be@)) * pow10_spec(38 - ae@));
        // `ae > be`, so `ae.abs_diff(be) == ae - be`.
        match widen(bu, ae.abs_diff(be)) {
            None => Ordering::Less,
            Some(w) => cmp_units(au, w),
        }
    }
}

/// `a * b` where the caller has proved the product fits. The `None` arm is
/// proved unreachable by the precondition; it exists so that no arithmetic
/// operator can overflow.
#[cfg_attr(creusot, requires(a@ * b@ <= u128::MAX@))]
#[cfg_attr(creusot, ensures(result@ == a@ * b@))]
// The `match` is written out: its `None` arm carries the `proof_assert`, which
// a normal build erases.
#[allow(clippy::manual_unwrap_or_default)]
fn mul_fitting(a: u128, b: u128) -> u128 {
    match a.checked_mul(b) {
        Some(product) => product,
        None => {
            proof_assert!(false);
            0
        }
    }
}

/// `a + b` where the caller has proved the sum fits; see `mul_fitting`.
#[cfg_attr(creusot, requires(a@ + b@ <= u128::MAX@))]
#[cfg_attr(creusot, ensures(result@ == a@ + b@))]
#[allow(clippy::manual_unwrap_or_default)] // see `mul_fitting`
fn add_fitting(a: u128, b: u128) -> u128 {
    match a.checked_add(b) {
        Some(sum) => sum,
        None => {
            proof_assert!(false);
            0
        }
    }
}

/// `a - b` where the caller has proved `b <= a`; see `mul_fitting`.
#[cfg_attr(creusot, requires(b@ <= a@))]
#[cfg_attr(creusot, ensures(result@ == a@ - b@))]
#[allow(clippy::manual_unwrap_or_default)] // see `mul_fitting`
fn sub_fitting(a: u128, b: u128) -> u128 {
    match a.checked_sub(b) {
        Some(difference) => difference,
        None => {
            proof_assert!(false);
            0
        }
    }
}

/// The full 256-bit product `a * b` as `(high, low)` halves, so that
/// `a * b = high * 2^128 + low`. Schoolbook multiplication on 64-bit limbs.
#[cfg_attr(creusot, ensures(result.0@ * 340282366920938463463374607431768211456 + result.1@ == a@ * b@))]
pub(crate) fn mul_wide(a: u128, b: u128) -> (u128, u128) {
    proof_assert!({
        lemma_split_64(a);
        lemma_split_64(b);
        true
    });
    let a0 = a & LOW_64;
    let a1 = a >> 64;
    let b0 = b & LOW_64;
    let b1 = b >> 64;
    // Each partial product is below 2^128.
    let p00 = mul_fitting(a0, b0);
    let p01 = mul_fitting(a0, b1);
    let p10 = mul_fitting(a1, b0);
    let p11 = mul_fitting(a1, b1);
    proof_assert!({
        lemma_split_64(p00);
        lemma_split_64(p01);
        lemma_split_64(p10);
        true
    });
    // Below 3 * 2^64.
    let mid = add_fitting(add_fitting(p00 >> 64, p01 & LOW_64), p10 & LOW_64);
    proof_assert!({
        lemma_split_64(mid);
        lemma_join_64(p00 & LOW_64, mid & LOW_64);
        true
    });
    let low = (p00 & LOW_64) | ((mid & LOW_64) << 64);
    proof_assert!({
        lemma_wide_identity(
            a0@,
            a1@,
            b0@,
            b1@,
            (p00 >> 64i32)@,
            (p00 & LOW_64)@,
            (p01 >> 64i32)@,
            (p01 & LOW_64)@,
            (p10 >> 64i32)@,
            (p10 & LOW_64)@,
            (mid >> 64i32)@,
            (mid & LOW_64)@,
        );
        true
    });
    // The full product is below 2^256, so the high half fits.
    let high = add_fitting(
        add_fitting(add_fitting(p11, p01 >> 64), p10 >> 64),
        mid >> 64,
    );
    proof_assert!(a@ == a1@ * 18446744073709551616 + a0@);
    proof_assert!(b@ == b1@ * 18446744073709551616 + b0@);
    proof_assert!(low == (p00 & LOW_64) | ((mid & LOW_64) << 64i32));
    proof_assert!(low@ == (p00 & LOW_64)@ + (mid & LOW_64)@ * 18446744073709551616);
    proof_assert!(high@ == p11@ + (p01 >> 64i32)@ + (p10 >> 64i32)@ + (mid >> 64i32)@);
    (high, low)
}

/// `(high * 2^128 + low) / den` and the remainder, by shift-subtract long
/// division. `None` when `den == 0` or the quotient does not fit in a `u128`
/// (exactly when `high >= den`).
#[cfg_attr(creusot, ensures(match result {
    Some((q, r)) => high@ < den@
        && q@ * den@ + r@ == high@ * 340282366920938463463374607431768211456 + low@
        && r@ < den@,
    None => den@ == 0 || den@ <= high@,
}))]
pub(crate) fn div_wide(high: u128, low: u128, den: u128) -> Option<(u128, u128)> {
    if den == 0 || high >= den {
        return None;
    }
    proof_assert!({
        lemma_shift_ends(low);
        lemma_pow2_values();
        true
    });
    // Invariant: rem < den.
    let mut rem = high;
    let mut quot: u128 = 0;
    let mut i: u32 = 0;
    #[cfg_attr(creusot, invariant(i@ <= 128))]
    #[cfg_attr(creusot, invariant(rem@ < den@))]
    #[cfg_attr(creusot, invariant(quot@ < pow2(i@)))]
    #[cfg_attr(creusot, invariant(quot@ * den@ + rem@ == high@ * pow2(i@) + (low >> (128u32 - i))@))]
    #[cfg_attr(creusot, variant(128 - i@))]
    while i < 128 {
        proof_assert!({
            lemma_pow2_mono(i@, 127);
            lemma_shift_step(low, 127u32 - i);
            lemma_shift_quot(quot);
            true
        });
        proof_assert!((127u32 - i) + 1u32 == 128u32 - i);
        // Ghost snapshots of the state before this round.
        #[cfg(creusot)]
        let old_rem = snapshot!(rem);
        #[cfg(creusot)]
        let old_quot = snapshot!(quot);
        #[cfg(creusot)]
        let top = snapshot!((low >> (128u32 - i))@);
        // Shift the next bit of `low` into `rem`; `carry` is the bit shifted out.
        let carry = rem >= TOP_BIT;
        proof_assert!((127u32 - i)@ == 127 - i@);
        // `i < 128`, so `127.abs_diff(i) == 127 - i`.
        let shift = 127u32.abs_diff(i);
        proof_assert!(shift == 127u32 - i);
        let bit = (low >> shift) & 1;
        proof_assert!(bit == (low >> (127u32 - i)) & 1u128);
        proof_assert!(low >> ((127u32 - i) + 1u32) == low >> (128u32 - i));
        proof_assert!(low >> (127u32 - i) == (low >> (128u32 - i)) * 2u128 + bit);
        proof_assert!((low >> (128u32 - i)) < TOP_BIT && bit <= 1u128);
        proof_assert!(bit@ <= 1 && (low >> (127u32 - i))@ == *top * 2 + bit@);
        proof_assert!({
            lemma_shift_in(rem, bit);
            true
        });
        proof_assert!(
            carry ==> ((rem & (u128::MAX >> 1i32)) << 1i32) | bit == (rem - TOP_BIT) * 2u128 + bit
        );
        proof_assert!(!carry ==> ((rem & (u128::MAX >> 1i32)) << 1i32) | bit == rem * 2u128 + bit);
        rem = ((rem & (u128::MAX >> 1)) << 1) | bit;
        proof_assert!(
            carry ==> rem@ == ((*old_rem)@ - 170141183460469231731687303715884105728) * 2 + bit@
        );
        proof_assert!(!carry ==> rem@ == (*old_rem)@ * 2 + bit@);
        quot = (quot & (u128::MAX >> 1)) << 1;
        proof_assert!(quot@ == (*old_quot)@ * 2);
        proof_assert!(((*old_quot)@ * 2 + 1) * den@ == (*old_quot)@ * den@ * 2 + den@);
        proof_assert!(((*old_quot)@ * 2) * den@ == (*old_quot)@ * den@ * 2);
        if carry {
            // The true remainder is rem + 2^128, which is below 2 * den.
            proof_assert!(rem@ < den@);
            rem = add_fitting(add_fitting(rem, sub_fitting(u128::MAX, den)), 1);
            proof_assert!(rem@ == (*old_rem)@ * 2 + bit@ - den@);
            quot |= 1;
            proof_assert!(quot@ == (*old_quot)@ * 2 + 1);
        } else if rem >= den {
            rem = sub_fitting(rem, den);
            quot |= 1;
            proof_assert!(quot@ == (*old_quot)@ * 2 + 1);
        }
        i = match i.checked_add(1) {
            Some(next) => next,
            // Proved unreachable: `i < 128`.
            None => return None,
        };
    }
    Some((quot, rem))
}

/// `value * num / den`, rounded as asked, computed with a 256-bit intermediate.
/// `None` when `den == 0` or the result does not fit in a `u128`.
///
/// `HalfAwayFromZero` is `floor((2 * value * num + den) / (2 * den))`.
#[cfg_attr(creusot, ensures(den@ == 0 ==> result == None))]
#[cfg_attr(creusot, ensures(den@ != 0 ==> match rounding {
    Rounding::TowardZero => match result {
        Some(q) => q@ == (value@ * num@) / den@,
        None => (value@ * num@) / den@ > u128::MAX@,
    },
    Rounding::AwayFromZero => match result {
        Some(q) => q@ == ceil_div(value@ * num@, den@),
        None => ceil_div(value@ * num@, den@) > u128::MAX@,
    },
    Rounding::HalfAwayFromZero => match result {
        Some(q) => q@ == round_half(value@ * num@, den@),
        None => round_half(value@ * num@, den@) > u128::MAX@,
    },
}))]
pub(crate) fn mul_div(value: u128, num: u128, den: u128, rounding: Rounding) -> Option<u128> {
    if den == 0 {
        return None;
    }
    let (high, low) = mul_wide(value, num);
    match div_wide(high, low, den) {
        None => None,
        Some((quotient, remainder)) => match rounding {
            Rounding::TowardZero => Some(quotient),
            Rounding::AwayFromZero => {
                if remainder == 0 {
                    Some(quotient)
                } else {
                    checked_add(quotient, 1)
                }
            }
            Rounding::HalfAwayFromZero => {
                proof_assert!({
                    lemma_round_half(value@ * num@, den@, quotient@, remainder@);
                    true
                });
                // `remainder < den`, so `den - remainder` cannot underflow.
                if remainder >= sub_fitting(den, remainder) {
                    checked_add(quotient, 1)
                } else {
                    Some(quotient)
                }
            }
        },
    }
}

// ------------------------------------------------------------------ lemmas
//
// Proof-only functions: Creusot proves their contracts, the unit tests run
// them, and a release build does not contain them.

/// Adding then subtracting `b` gives back `a`.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, allow(dead_code))]
#[cfg_attr(creusot, ensures(a@ + b@ <= u128::MAX@ ==> result == Some(a)))]
pub(crate) fn add_sub_round_trip(a: u128, b: u128) -> Option<u128> {
    match checked_add(a, b) {
        Some(s) => checked_sub(s, b),
        None => None,
    }
}

/// Widening then narrowing by the same `k` gives back the value, with no
/// remainder.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, allow(dead_code))]
#[cfg_attr(creusot, ensures(match result {
    Some(w) => w == units,
    None => k@ > 38 || units@ * pow10_spec(k@) > u128::MAX@,
}))]
pub(crate) fn widen_narrow_round_trip(units: u128, k: u8) -> Option<u128> {
    match widen(units, k) {
        None => None,
        Some(x) => {
            proof_assert!({
                lemma_pow10_pos(k@);
                lemma_div_unique(x@, pow10_spec(k@), units@, 0);
                true
            });
            narrow_exact(x, k)
        }
    }
}

/// Split conservation: for `n <= den`, the `TowardZero` share of `n / den` and
/// the `AwayFromZero` share of `(den - n) / den` add back to `v`.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, allow(dead_code))]
#[cfg_attr(creusot, ensures(den@ != 0 && n@ <= den@ ==> match result {
    Some((u, d)) => u@ + d@ == v@,
    None => false,
}))]
pub(crate) fn split_conserves(v: u128, n: u128, den: u128) -> Option<(u128, u128)> {
    match checked_sub(den, n) {
        None => None,
        Some(rest) => {
            let down = mul_div(v, n, den, Rounding::TowardZero);
            let up = mul_div(v, rest, den, Rounding::AwayFromZero);
            proof_assert!({
                lemma_split_conserves(v@, den@ - n@, den@);
                true
            });
            match (down, up) {
                (Some(d), Some(u)) => Some((d, u)),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn add_then_sub_round_trips() {
        assert_eq!(add_sub_round_trip(5, 7), Some(5));
        assert_eq!(add_sub_round_trip(u128::MAX - 7, 7), Some(u128::MAX - 7));
        assert_eq!(add_sub_round_trip(u128::MAX, 1), None);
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
        assert_eq!(widen_narrow_round_trip(42, 5), Some(42));
        assert_eq!(widen_narrow_round_trip(u128::MAX, 1), None);
        assert_eq!(widen_narrow_round_trip(1, 39), None);
    }

    #[test]
    fn strip_zeros_cases() {
        assert_eq!(strip_zeros(0, 0), (0, 0));
        assert_eq!(strip_zeros(0, 38), (0, 0));
        assert_eq!(strip_zeros(150, 2), (15, 1));
        assert_eq!(strip_zeros(1500, 2), (15, 0));
        assert_eq!(strip_zeros(1500, 0), (1500, 0));
        assert_eq!(strip_zeros(123, 3), (123, 3));
        assert_eq!(strip_zeros(10u128.pow(38), 38), (1, 0));
        assert_eq!(strip_zeros(u128::MAX, 38), (u128::MAX, 38));
        // Exponents above 38 are still handled; the value is unchanged.
        assert_eq!(strip_zeros(100, 200), (1, 198));
    }

    #[test]
    fn cmp_scaled_cases() {
        use core::cmp::Ordering::*;
        // 1.0 == 1
        assert_eq!(cmp_scaled(10, 1, 1, 0), Equal);
        assert_eq!(cmp_scaled(1, 0, 10, 1), Equal);
        // 1.5 > 1.49
        assert_eq!(cmp_scaled(15, 1, 149, 2), Greater);
        assert_eq!(cmp_scaled(149, 2, 15, 1), Less);
        assert_eq!(cmp_scaled(7, 3, 7, 3), Equal);
        assert_eq!(cmp_scaled(6, 3, 7, 3), Less);
        // The coarser operand does not fit once widened: it is the larger one.
        assert_eq!(cmp_scaled(u128::MAX, 0, u128::MAX, 38), Greater);
        assert_eq!(cmp_scaled(u128::MAX, 38, u128::MAX, 0), Less);
        assert_eq!(cmp_scaled(4, 0, u128::MAX, 38), Greater);
        // 3 * 10^38 at exponent 38 is 3; widening 3 by 38 still fits.
        assert_eq!(cmp_scaled(3, 0, 3 * 10u128.pow(38), 38), Equal);
        assert_eq!(cmp_scaled(0, 0, 0, 38), Equal);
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
        use Rounding::*;
        assert_eq!(mul_div(10, 1, 0, TowardZero), None);
        assert_eq!(mul_div(10, 1, 0, HalfAwayFromZero), None);
        assert_eq!(mul_div(10, 1, 3, TowardZero), Some(3));
        assert_eq!(mul_div(10, 1, 3, AwayFromZero), Some(4));
        assert_eq!(
            mul_div(u128::MAX, u128::MAX, u128::MAX, AwayFromZero),
            Some(u128::MAX)
        );
        assert_eq!(mul_div(u128::MAX, 2, 2, TowardZero), Some(u128::MAX));
        assert_eq!(mul_div(u128::MAX, 2, 1, TowardZero), None);
        assert_eq!(mul_div(u128::MAX, 3, 2, AwayFromZero), None);
        assert_eq!(mul_div(1 << 127, 4, 8, TowardZero), Some(1 << 126));
        // Rounding up overflows only when the floor is u128::MAX.
        assert_eq!(
            mul_div(u128::MAX, u128::MAX - 1, u128::MAX - 2, TowardZero),
            None
        );
    }

    #[test]
    fn mul_div_half_away_from_zero() {
        use Rounding::HalfAwayFromZero as H;
        assert_eq!(mul_div(10, 1, 4, H), Some(3)); // 2.5 -> 3
        assert_eq!(mul_div(9, 1, 4, H), Some(2)); // 2.25 -> 2
        assert_eq!(mul_div(11, 1, 4, H), Some(3)); // 2.75 -> 3
        assert_eq!(mul_div(1, 1, 2, H), Some(1)); // 0.5 -> 1
        assert_eq!(mul_div(1, 1, 3, H), Some(0)); // 0.33 -> 0
        assert_eq!(mul_div(2, 1, 3, H), Some(1)); // 0.67 -> 1
        assert_eq!(mul_div(0, 5, 7, H), Some(0));
        assert_eq!(mul_div(u128::MAX, 1, 1, H), Some(u128::MAX));
        // u128::MAX + 0.5 rounds to u128::MAX + 1.
        assert_eq!(mul_div(u128::MAX, 2, 1, H), None);
        assert_eq!(mul_div(u128::MAX, 3, 3, H), Some(u128::MAX));
        // (2^128 - 1) / 2 = 2^127 - 0.5 rounds to 2^127.
        assert_eq!(mul_div(u128::MAX, 1, 2, H), Some(1 << 127));
    }

    #[test]
    fn mul_div_agrees_with_u128_arithmetic() {
        // For small operands the product fits in a u128, so the reference
        // computation is plain integer arithmetic.
        let values: [u128; 7] = [0, 1, 2, 3, 7, 1000, u64::MAX as u128];
        for v in values {
            for n in values {
                for den in values {
                    let expected = (v * n).checked_div(den);
                    let floor = mul_div(v, n, den, Rounding::TowardZero);
                    let ceil = mul_div(v, n, den, Rounding::AwayFromZero);
                    let half = mul_div(v, n, den, Rounding::HalfAwayFromZero);
                    match expected {
                        None => {
                            assert_eq!(floor, None);
                            assert_eq!(ceil, None);
                            assert_eq!(half, None);
                        }
                        Some(q) => {
                            let r = (v * n) % den;
                            assert_eq!(floor, Some(q));
                            assert_eq!(ceil, Some(if r == 0 { q } else { q + 1 }));
                            assert_eq!(half, Some(if 2 * r >= den { q + 1 } else { q }));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn mul_div_split_conserves() {
        let cases: [(u128, u128, u128); 5] = [
            (u128::MAX, 1, 3),
            (u128::MAX, u128::MAX / 3, u128::MAX),
            (1 << 100, 7, 9),
            (12345, 0, 1),
            (100, 1, 3),
        ];
        for (v, n, den) in cases {
            let (down, up) = split_conserves(v, n, den).unwrap();
            assert_eq!(down.checked_add(up), Some(v));
        }
        assert_eq!(split_conserves(10, 4, 3), None);
        assert_eq!(split_conserves(10, 0, 0), None);
    }
}
