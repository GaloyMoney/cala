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
///
/// Text form (feature `strum`, and the serde and schema forms): `toward_zero`,
/// `away_from_zero`, `half_away_from_zero`.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash))]
#[cfg_attr(
    all(feature = "strum", not(creusot)),
    derive(
        strum::Display,
        strum::EnumString,
        strum::VariantNames,
        strum::EnumIter
    ),
    strum(serialize_all = "snake_case")
)]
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

/// The greatest common divisor of `a` and `b`, by Euclid. Zero only when
/// both are zero.
///
/// The contract says only that the result is not zero when `b` is not. That
/// it divides both, and is the greatest such number, is tested and not
/// proved; [`div_exact`] lets a caller check the division instead of
/// relying on it.
#[cfg_attr(creusot, ensures(b@ != 0 ==> result@ != 0))]
// `y != 0` inside the loop, so the remainder is defined; Creusot proves it.
#[allow(clippy::arithmetic_side_effects)]
pub(crate) fn gcd(a: u128, b: u128) -> u128 {
    let mut x = a;
    let mut y = b;
    #[cfg_attr(creusot, invariant(b@ != 0 ==> x@ != 0 || y@ != 0))]
    #[cfg_attr(creusot, variant(y@))]
    while y != 0 {
        let rest = x % y;
        x = y;
        y = rest;
    }
    x
}

/// `a / d` when `d` divides `a`: `Some(q)` gives `q * d == a` and `d != 0`.
#[cfg_attr(creusot, ensures(match result {
    Some(q) => d@ != 0 && q@ * d@ == a@,
    None => true,
}))]
pub(crate) fn div_exact(a: u128, d: u128) -> Option<u128> {
    let q = match a.checked_div(d) {
        Some(q) => q,
        None => return None,
    };
    match q.checked_mul(d) {
        Some(back) => {
            if back == a {
                Some(q)
            } else {
                None
            }
        }
        None => None,
    }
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

/// Compares `a * b` with `c * d`, exactly, on the full 256-bit products.
#[cfg_attr(creusot, ensures(match result {
    Ordering::Less => a@ * b@ < c@ * d@,
    Ordering::Equal => a@ * b@ == c@ * d@,
    Ordering::Greater => a@ * b@ > c@ * d@,
}))]
pub(crate) fn cmp_products(a: u128, b: u128, c: u128, d: u128) -> Ordering {
    let (left_high, left_low) = mul_wide(a, b);
    let (right_high, right_low) = mul_wide(c, d);
    match cmp_units(left_high, right_high) {
        Ordering::Less => Ordering::Less,
        Ordering::Greater => Ordering::Greater,
        Ordering::Equal => cmp_units(left_low, right_low),
    }
}

/// `value * 10^k / den`, rounded as asked, for `k <= 76`. `None` when
/// `den == 0`, `k > 76`, or the result does not fit in a `u128`.
///
/// For `k > 38` the power of ten does not fit, so the division is done in two
/// steps: `value * 10^38 = q1 * den + r1`, then
/// `value * 10^k / den = q1 * 10^(k-38) + r1 * 10^(k-38) / den`.
#[cfg_attr(creusot, ensures(den@ == 0 || k@ > 76 ==> result == None))]
#[cfg_attr(creusot, ensures(den@ != 0 && k@ <= 76 ==> match result {
    Some(q) => q@ == round_div(value@ * pow10_spec(k@), den@, rounding),
    None => round_div(value@ * pow10_spec(k@), den@, rounding) > u128::MAX@,
}))]
pub(crate) fn div_up(value: u128, k: u8, den: u128, rounding: Rounding) -> Option<u128> {
    if den == 0 {
        return None;
    }
    match pow10(k) {
        Some(p) => {
            proof_assert!(value@ * p@ == value@ * pow10_spec(k@));
            match mul_div(value, p, den, rounding) {
                Some(q) => {
                    proof_assert!(q@ == round_div(value@ * p@, den@, rounding));
                    Some(q)
                }
                None => {
                    proof_assert!(round_div(value@ * p@, den@, rounding) > u128::MAX@);
                    None
                }
            }
        }
        None => {
            // `k > 38`, so the subtraction is defined.
            let j = match k.checked_sub(MAX_DIGITS) {
                Some(j) => j,
                None => return None,
            };
            // `None` exactly when `k > 76`.
            let step = match pow10(j) {
                Some(step) => step,
                None => return None,
            };
            let first = match pow10(MAX_DIGITS) {
                Some(first) => first,
                None => return None,
            };
            proof_assert!({
                lemma_pow10_add(38, j@);
                lemma_pow10_pos(j@);
                true
            });
            proof_assert!(pow10_spec(k@) == first@ * step@ && step@ >= 1);
            let (high, low) = mul_wide(value, first);
            match div_wide(high, low, den) {
                None => {
                    // The first quotient alone is above 128 bits.
                    proof_assert!(
                        value@ * first@ >= den@ * 340282366920938463463374607431768211456
                    );
                    proof_assert!(value@ * pow10_spec(k@) == (value@ * first@) * step@);
                    proof_assert!(two_step_lower(
                        value@ * first@,
                        step@,
                        den@,
                        340282366920938463463374607431768211456,
                        rounding
                    ));
                    proof_assert!(
                        round_div((value@ * first@) * step@, den@, rounding)
                            >= 340282366920938463463374607431768211456
                    );
                    proof_assert!(
                        round_div(value@ * pow10_spec(k@), den@, rounding)
                            >= 340282366920938463463374607431768211456
                    );
                    None
                }
                Some((q1, r1)) => {
                    proof_assert!(value@ * first@ == q1@ * den@ + r1@ && r1@ < den@);
                    proof_assert!(value@ * pow10_spec(k@) == (value@ * first@) * step@);
                    proof_assert!(two_step_div(value@ * first@, step@, den@, q1@, r1@, rounding));
                    proof_assert!(
                        round_div((value@ * first@) * step@, den@, rounding)
                            == q1@ * step@ + round_div(r1@ * step@, den@, rounding)
                            && 0 <= round_div(r1@ * step@, den@, rounding)
                            && round_div(r1@ * step@, den@, rounding) <= step@
                    );
                    proof_assert!(
                        round_div(value@ * pow10_spec(k@), den@, rounding)
                            == q1@ * step@ + round_div(r1@ * step@, den@, rounding)
                            && 0 <= round_div(r1@ * step@, den@, rounding)
                            && round_div(r1@ * step@, den@, rounding) <= step@
                    );
                    let head = match q1.checked_mul(step) {
                        Some(head) => head,
                        None => {
                            proof_assert!(q1@ * step@ > u128::MAX@);
                            proof_assert!(
                                round_div(value@ * pow10_spec(k@), den@, rounding) > u128::MAX@
                            );
                            return None;
                        }
                    };
                    // `r1 < den`, so the rounded tail is at most `step`.
                    let tail = match mul_div(r1, step, den, rounding) {
                        Some(tail) => tail,
                        None => {
                            proof_assert!(false);
                            return None;
                        }
                    };
                    proof_assert!(tail@ == round_div(r1@ * step@, den@, rounding));
                    proof_assert!(
                        head@ + tail@ == round_div(value@ * pow10_spec(k@), den@, rounding)
                    );
                    match checked_add(head, tail) {
                        Some(sum) => {
                            proof_assert!(
                                sum@ == round_div(value@ * pow10_spec(k@), den@, rounding)
                            );
                            Some(sum)
                        }
                        None => {
                            proof_assert!(
                                round_div(value@ * pow10_spec(k@), den@, rounding) > u128::MAX@
                            );
                            None
                        }
                    }
                }
            }
        }
    }
}

/// `value / (den * 10^k)`, rounded as asked, for `k <= 38`. The result is at
/// most `value`, so it always fits. `None` exactly when `den == 0` or `k > 38`.
///
/// When `den * 10^k` does not fit it is above `value`, and the result is 0 or
/// 1: for `HalfAwayFromZero` it is 1 exactly when
/// `value >= 5 * den * 10^(k-1)`, half of the divisor.
#[cfg_attr(creusot, ensures(match result {
    Some(q) => den@ != 0 && k@ <= 38
        && q@ == round_div(value@, den@ * pow10_spec(k@), rounding),
    None => den@ == 0 || k@ > 38,
}))]
pub(crate) fn div_down(value: u128, den: u128, k: u8, rounding: Rounding) -> Option<u128> {
    if den == 0 || k > MAX_DIGITS {
        return None;
    }
    proof_assert!({
        lemma_pow10_pos(k@);
        true
    });
    match widen(den, k) {
        Some(full) => {
            proof_assert!(full@ >= 1);
            proof_assert!({
                lemma_round_div_upper(value@, full@, value@, rounding);
                true
            });
            match mul_div(value, 1, full, rounding) {
                Some(q) => Some(q),
                None => {
                    proof_assert!(false);
                    None
                }
            }
        }
        None => {
            // The divisor is above every `u128`, so above `value`.
            proof_assert!(value@ < den@ * pow10_spec(k@));
            proof_assert!({
                lemma_div_unique(value@, den@ * pow10_spec(k@), 0, value@);
                true
            });
            match rounding {
                Rounding::TowardZero => Some(0),
                Rounding::AwayFromZero => {
                    if value == 0 {
                        Some(0)
                    } else {
                        Some(1)
                    }
                }
                Rounding::HalfAwayFromZero => {
                    proof_assert!({
                        lemma_round_half(value@, den@ * pow10_spec(k@), 0, value@);
                        true
                    });
                    // `den` fits and `den * 10^k` does not, so `k >= 1`.
                    let j = match k.checked_sub(1) {
                        Some(j) => j,
                        None => {
                            proof_assert!(false);
                            return None;
                        }
                    };
                    proof_assert!(pow10_spec(k@) == 10 * pow10_spec(j@));
                    proof_assert!({
                        lemma_pow10_pos(j@);
                        true
                    });
                    proof_assert!(
                        den@ * pow10_spec(k@) == 2 * ((5 * den@) * pow10_spec(j@))
                    );
                    let five = match den.checked_mul(5) {
                        Some(five) => five,
                        None => {
                            proof_assert!((5 * den@) * pow10_spec(j@) >= 5 * den@);
                            return Some(0);
                        }
                    };
                    match widen(five, j) {
                        Some(half) => {
                            if value >= half {
                                Some(1)
                            } else {
                                Some(0)
                            }
                        }
                        None => Some(0),
                    }
                }
            }
        }
    }
}

/// `a * b / 10^(38 + j)`, rounded as asked, for `j` in `1..=38`. The result
/// always fits. `None` when `j` is out of range, or when `a * b / 10^38` is
/// above 128 bits, which this function does not handle.
///
/// With `a * b = q1 * 10^38 + r1` and `q1 = w * 10^j + m`, the result is `w`,
/// plus one when the rest `m * 10^38 + r1` calls for it.
#[cfg_attr(creusot, ensures(match result {
    Some(q) => 1 <= j@ && j@ <= 38
        && q@ == round_div(a@ * b@, pow10_spec(38) * pow10_spec(j@), rounding),
    None => true,
}))]
pub(crate) fn mul_down_wide(a: u128, b: u128, j: u8, rounding: Rounding) -> Option<u128> {
    if j == 0 {
        return None;
    }
    let first = match pow10(MAX_DIGITS) {
        Some(first) => first,
        None => return None,
    };
    let (high, low) = mul_wide(a, b);
    let (q1, r1) = match div_wide(high, low, first) {
        Some(parts) => parts,
        None => return None,
    };
    // `None` exactly when `j > 38`.
    let (whole, rest) = match narrow(q1, j) {
        Some(parts) => parts,
        None => return None,
    };
    proof_assert!({
        lemma_pow10_pos(j@);
        lemma_pow10_pos(38);
        true
    });
    proof_assert!(a@ * b@ == q1@ * first@ + r1@ && r1@ < first@);
    proof_assert!(q1@ == whole@ * pow10_spec(j@) + rest@ && rest@ < pow10_spec(j@));
    proof_assert!(
        a@ * b@
            == whole@ * (first@ * pow10_spec(j@)) + (rest@ * first@ + r1@)
    );
    proof_assert!(rest@ * first@ + r1@ < (rest@ + 1) * first@);
    proof_assert!((rest@ + 1) * first@ <= pow10_spec(j@) * first@);
    proof_assert!(rest@ * first@ + r1@ < first@ * pow10_spec(j@));
    proof_assert!({
        lemma_div_unique(
            a@ * b@,
            first@ * pow10_spec(j@),
            whole@,
            rest@ * first@ + r1@,
        );
        lemma_round_half(
            a@ * b@,
            first@ * pow10_spec(j@),
            whole@,
            rest@ * first@ + r1@,
        );
        true
    });
    match rounding {
        Rounding::TowardZero => Some(whole),
        Rounding::AwayFromZero => {
            proof_assert!((rest@ * first@ + r1@ == 0) == (rest@ == 0 && r1@ == 0));
            if rest == 0 && r1 == 0 {
                Some(whole)
            } else {
                // `whole <= q1 / 10`, so the increment fits.
                checked_add(whole, 1)
            }
        }
        Rounding::HalfAwayFromZero => {
            // Half of `10^j`, as `5 * 10^(j-1)`.
            let half = match pow10(j.abs_diff(1)) {
                Some(p) => match p.checked_mul(5) {
                    Some(half) => half,
                    None => return None,
                },
                None => return None,
            };
            proof_assert!(pow10_spec(j@) == 10 * pow10_spec(j@ - 1));
            proof_assert!(2 * half@ == pow10_spec(j@));
            proof_assert!(first@ * pow10_spec(j@) == 2 * (half@ * first@));
            // The rest is at least half the divisor exactly when `rest >= half`:
            // `r1 < 10^38` cannot bridge a whole step of `10^38`.
            proof_assert!(rest@ >= half@ ==> rest@ * first@ >= half@ * first@);
            proof_assert!(rest@ < half@ ==> (rest@ + 1) * first@ <= half@ * first@);
            proof_assert!(
                (2 * (rest@ * first@ + r1@) >= first@ * pow10_spec(j@)) == (rest@ >= half@)
            );
            if rest >= half {
                checked_add(whole, 1)
            } else {
                Some(whole)
            }
        }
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

    /// `n / d` rounded, for operands whose arithmetic fits in a `u128`.
    fn reference(n: u128, d: u128, rounding: Rounding) -> u128 {
        match rounding {
            Rounding::TowardZero => n / d,
            Rounding::AwayFromZero => n / d + u128::from(n % d != 0),
            Rounding::HalfAwayFromZero => (2 * n + d) / (2 * d),
        }
    }

    const ROUNDINGS: [Rounding; 3] = [
        Rounding::TowardZero,
        Rounding::AwayFromZero,
        Rounding::HalfAwayFromZero,
    ];

    #[test]
    fn div_up_agrees_with_u128_arithmetic() {
        for value in [0u128, 1, 2, 7, 999, 123_456_789] {
            for k in [0u8, 1, 5, 12] {
                for den in [1u128, 2, 3, 7, 1000, 999_983] {
                    for rounding in ROUNDINGS {
                        assert_eq!(
                            div_up(value, k, den, rounding),
                            Some(reference(value * 10u128.pow(k as u32), den, rounding)),
                            "{value} * 10^{k} / {den}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn div_up_above_38_digits() {
        use Rounding::*;
        let p38 = 10u128.pow(38);
        // 1 * 10^76 / 10^38 = 10^38.
        assert_eq!(div_up(1, 76, p38, TowardZero), Some(p38));
        // 1 * 10^39 / 3 = 333...3.33 (39 threes).
        let thirds = 333_333_333_333_333_333_333_333_333_333_333_333_333u128;
        assert_eq!(div_up(1, 39, 3, TowardZero), Some(thirds));
        assert_eq!(div_up(1, 39, 3, AwayFromZero), Some(thirds + 1));
        assert_eq!(div_up(1, 39, 3, HalfAwayFromZero), Some(thirds));
        // 2 * 10^39 / 7 = 285714...285.71: the half rounds up.
        let sevenths = 285_714_285_714_285_714_285_714_285_714_285_714_285u128;
        assert_eq!(div_up(2, 39, 7, TowardZero), Some(sevenths));
        assert_eq!(div_up(2, 39, 7, HalfAwayFromZero), Some(sevenths + 1));
        // 2 * 10^39 / 3 is above 128 bits.
        assert_eq!(div_up(2, 39, 3, HalfAwayFromZero), None);
        // 1 * 10^56 / (10^28 / 3, as 28 threes) is 3 * 10^28 and a little.
        let third28 = 3_333_333_333_333_333_333_333_333_333u128;
        assert_eq!(
            div_up(1, 56, third28, TowardZero),
            Some(30_000_000_000_000_000_000_000_000_003)
        );
        // The largest divisor: 10^39 / (2^128 - 1) = 2.9.
        assert_eq!(div_up(1, 39, u128::MAX, TowardZero), Some(2));
        assert_eq!(div_up(1, 39, u128::MAX, AwayFromZero), Some(3));
        assert_eq!(div_up(1, 39, u128::MAX, HalfAwayFromZero), Some(3));
        // Too large: 10^39 does not fit.
        assert_eq!(div_up(1, 39, 1, TowardZero), None);
        assert_eq!(div_up(u128::MAX, 76, 1, TowardZero), None);
        // Zero is zero at any scale.
        assert_eq!(div_up(0, 76, 7, AwayFromZero), Some(0));
        // Out of range.
        assert_eq!(div_up(1, 77, u128::MAX, TowardZero), None);
        assert_eq!(div_up(1, 3, 0, TowardZero), None);
    }

    #[test]
    fn div_down_agrees_with_u128_arithmetic() {
        for value in [0u128, 1, 49, 50, 51, 999, 123_456_789, u64::MAX as u128] {
            for den in [1u128, 2, 3, 7, 1000] {
                for k in [0u8, 1, 2, 9] {
                    for rounding in ROUNDINGS {
                        assert_eq!(
                            div_down(value, den, k, rounding),
                            Some(reference(value, den * 10u128.pow(k as u32), rounding)),
                            "{value} / ({den} * 10^{k})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn div_down_with_a_divisor_above_128_bits() {
        use Rounding::*;
        // The divisor is 4 * 10^38, above 2^128; half of it is 2 * 10^38.
        let half = 2 * 10u128.pow(38);
        assert_eq!(div_down(half - 1, 4, 38, TowardZero), Some(0));
        assert_eq!(div_down(half - 1, 4, 38, AwayFromZero), Some(1));
        assert_eq!(div_down(0, 4, 38, AwayFromZero), Some(0));
        assert_eq!(div_down(half - 1, 4, 38, HalfAwayFromZero), Some(0));
        assert_eq!(div_down(half, 4, 38, HalfAwayFromZero), Some(1));
        assert_eq!(div_down(u128::MAX, 4, 38, HalfAwayFromZero), Some(1));
        // Half of the divisor does not fit either.
        assert_eq!(
            div_down(u128::MAX, u128::MAX, 38, HalfAwayFromZero),
            Some(0)
        );
        assert_eq!(div_down(u128::MAX, u128::MAX, 1, HalfAwayFromZero), Some(0));
        // Out of range.
        assert_eq!(div_down(1, 0, 0, TowardZero), None);
        assert_eq!(div_down(1, 1, 39, TowardZero), None);
    }

    #[test]
    fn mul_down_wide_rounds_once() {
        use Rounding::*;
        let p19 = 10u128.pow(19);
        let p38 = 10u128.pow(38);
        // 10^38 * 15 / 10^39 = 1.5.
        assert_eq!(mul_down_wide(p38, 15, 1, TowardZero), Some(1));
        assert_eq!(mul_down_wide(p38, 15, 1, AwayFromZero), Some(2));
        assert_eq!(mul_down_wide(p38, 15, 1, HalfAwayFromZero), Some(2));
        // 10^38 * 14 / 10^39 = 1.4.
        assert_eq!(mul_down_wide(p38, 14, 1, HalfAwayFromZero), Some(1));
        assert_eq!(mul_down_wide(p38, 14, 1, AwayFromZero), Some(2));
        // An exact result is not rounded up.
        assert_eq!(mul_down_wide(p38, 20, 1, AwayFromZero), Some(2));
        // The low part alone decides: (15 * 10^38 + 1) is not reachable as a
        // product, so use 10^19 * (5 * 10^19 + 1) / 10^39 = 0.5 and a little.
        assert_eq!(mul_down_wide(p19, 5 * p19, 1, HalfAwayFromZero), Some(1));
        assert_eq!(
            mul_down_wide(p19, 5 * p19 - 1, 1, HalfAwayFromZero),
            Some(0)
        );
        assert_eq!(mul_down_wide(p19, 5 * p19 - 1, 1, AwayFromZero), Some(1));
        // Everything rounded away.
        assert_eq!(mul_down_wide(3, 3, 38, TowardZero), Some(0));
        assert_eq!(mul_down_wide(3, 3, 38, AwayFromZero), Some(1));
        assert_eq!(mul_down_wide(0, 3, 38, AwayFromZero), Some(0));
        // Out of range, or a first quotient above 128 bits.
        assert_eq!(mul_down_wide(1, 1, 0, TowardZero), None);
        assert_eq!(mul_down_wide(1, 1, 39, TowardZero), None);
        assert_eq!(mul_down_wide(u128::MAX, u128::MAX, 38, TowardZero), None);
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
