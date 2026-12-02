//! Specifications and lemmas for the Creusot proofs. This module exists only
//! under `cfg(creusot)`: a normal build never sees it, and nothing here is
//! executable. See `VERIFICATION.md`.

use creusot_std::prelude::*;

use crate::raw::{LOW_64, TOP_BIT};

/// `10^k` in math.
#[logic(open)]
#[variant(k)]
#[requires(k >= 0)]
pub fn pow10_spec(k: Int) -> Int {
    if k == 0 { 1 } else { 10 * pow10_spec(k - 1) }
}

/// `2^k` in math.
#[logic(open)]
#[variant(k)]
#[requires(k >= 0)]
pub fn pow2(k: Int) -> Int {
    if k == 0 { 1 } else { 2 * pow2(k - 1) }
}

/// `ceil(a / d)` for `d > 0`.
#[logic(open)]
pub fn ceil_div(a: Int, d: Int) -> Int {
    if a % d == 0 { a / d } else { a / d + 1 }
}

/// `a / d` rounded to the nearest integer, halves away from zero, for `a >= 0`
/// and `d > 0`: `floor((2a + d) / 2d)`.
#[logic(open)]
pub fn round_half(a: Int, d: Int) -> Int {
    (2 * a + d) / (2 * d)
}

// ------------------------------------------------------------ integer lemmas

/// `10^k` is positive.
#[logic]
#[variant(k)]
#[requires(k >= 0)]
#[ensures(pow10_spec(k) >= 1)]
pub(crate) fn lemma_pow10_pos(k: Int) {
    if k > 0 {
        lemma_pow10_pos(k - 1)
    }
}

/// `10^(a + b) = 10^a * 10^b`.
#[logic]
#[variant(a)]
#[requires(a >= 0 && b >= 0)]
#[ensures(pow10_spec(a + b) == pow10_spec(a) * pow10_spec(b))]
pub(crate) fn lemma_pow10_add(a: Int, b: Int) {
    if a > 0 {
        lemma_pow10_add(a - 1, b)
    }
}

/// Division is determined by `a = d * q + r` with `0 <= r < d` (for `q >= 0`,
/// so that `a >= 0` and truncating division is floor division).
#[logic]
#[requires(d > 0 && q >= 0 && 0 <= r && r < d && a == d * q + r)]
#[ensures(a / d == q && a % d == r)]
pub(crate) fn lemma_div_unique(a: Int, d: Int, q: Int, r: Int) {
    pearlite! {
        proof_assert!(a >= 0);
        proof_assert!(a == d * (a / d) + a % d && 0 <= a % d && a % d < d);
        proof_assert!(d * (q - a / d) == a % d - r);
        proof_assert!(q - a / d >= 1 ==> d * (q - a / d) >= d);
        proof_assert!(q - a / d <= -1 ==> d * (q - a / d) <= -d);
        proof_assert!(q == a / d)
    }
}

/// Comparing `x * s` with `y * s` for `s > 0` compares `x` with `y`.
#[logic]
#[requires(s > 0)]
#[ensures((x * s < y * s) == (x < y))]
#[ensures((x * s == y * s) == (x == y))]
#[ensures((x * s > y * s) == (x > y))]
pub(crate) fn lemma_scale_cmp(x: Int, y: Int, s: Int) {}

/// Split conservation over math integers:
/// `ceil(v*n/d) + floor(v*(d-n)/d) = v` for `0 <= n <= d`, `d > 0`.
#[logic]
#[requires(v >= 0 && d > 0 && 0 <= n && n <= d)]
#[ensures(ceil_div(v * n, d) + (v * (d - n)) / d == v)]
#[ensures(ceil_div(v * n, d) >= 0 && (v * (d - n)) / d >= 0)]
pub(crate) fn lemma_split_conserves(v: Int, n: Int, d: Int) {}

/// Rounding half away from zero is the quotient plus one when the remainder is
/// at least half of the denominator: `a = q * d + r`, `0 <= r < d`.
#[logic]
#[requires(d > 0 && q >= 0 && 0 <= r && r < d && a == q * d + r)]
#[ensures(round_half(a, d) == if r >= d - r { q + 1 } else { q })]
pub(crate) fn lemma_round_half(a: Int, d: Int, q: Int, r: Int) {
    pearlite! {
        if r >= d - r {
            proof_assert!(2 * a + d == (2 * d) * (q + 1) + (2 * r - d));
            proof_assert!(0 <= 2 * r - d && 2 * r - d < 2 * d);
            lemma_div_unique(2 * a + d, 2 * d, q + 1, 2 * r - d)
        } else {
            proof_assert!(2 * a + d == (2 * d) * q + (2 * r + d));
            proof_assert!(0 <= 2 * r + d && 2 * r + d < 2 * d);
            lemma_div_unique(2 * a + d, 2 * d, q, 2 * r + d)
        }
    }
}

// ------------------------------------------------------------ 128-bit lemmas

/// `pow2` is positive.
#[logic]
#[variant(i)]
#[requires(0 <= i)]
#[ensures(1 <= pow2(i))]
pub(crate) fn lemma_pow2_pos(i: Int) {
    if i > 0 {
        lemma_pow2_pos(i - 1)
    }
}

/// `pow2` is positive and monotone.
#[logic]
#[variant(j - i)]
#[requires(0 <= i && i <= j)]
#[ensures(1 <= pow2(i) && pow2(i) <= pow2(j))]
pub(crate) fn lemma_pow2_mono(i: Int, j: Int) {
    lemma_pow2_pos(i);
    if i < j {
        lemma_pow2_mono(i + 1, j)
    }
}

/// `2^127` and `2^128` as literals.
#[logic]
#[ensures(pow2(127) == 170141183460469231731687303715884105728)]
#[ensures(pow2(128) == 340282366920938463463374607431768211456)]
pub(crate) fn lemma_pow2_values() {}

// Bridging lemmas. Outside `#[bitwise_proof]`, Creusot models `&`, `|`, `<<`
// and `>>` on integers as uninterpreted functions, so these lemmas are proved in
// bit-vector mode. They are stated as `u128` equalities using only `+`, `*` and
// comparisons, which integer mode interprets (stating them over `Int` directly
// asks the bit-vector solvers for bv-to-int conversions, which they did not prove).

/// `x` splits into `x >> 64` and `x & LOW_64`, both at most `LOW_64`.
#[logic]
#[bitwise_proof]
#[ensures(x == (x >> 64i32) * 18446744073709551616u128 + (x & LOW_64))]
#[ensures(x & LOW_64 <= LOW_64 && x >> 64i32 <= LOW_64)]
pub(crate) fn lemma_split_64(x: u128) {}

/// Or-ing a value of at most 64 bits with another shifted left by 64 is addition.
#[logic]
#[bitwise_proof]
#[requires(lo <= LOW_64 && hi <= LOW_64)]
#[ensures(lo | (hi << 64i32) == lo + hi * 18446744073709551616u128)]
pub(crate) fn lemma_join_64(lo: u128, hi: u128) {}

/// The schoolbook identity behind `mul_wide`, over `Int` with `X = 2^64`.
#[logic]
#[requires(18446744073709551616 * q00 + r00 == a0 * b0)]
#[requires(18446744073709551616 * q01 + r01 == a0 * b1)]
#[requires(18446744073709551616 * q10 + r10 == a1 * b0)]
#[requires(18446744073709551616 * qm + rm == q00 + r01 + r10)]
#[ensures((a1 * b1 + q01 + q10 + qm) * 340282366920938463463374607431768211456
    + (r00 + rm * 18446744073709551616)
    == (a1 * 18446744073709551616 + a0) * (b1 * 18446744073709551616 + b0))]
pub(crate) fn lemma_wide_identity(
    a0: Int,
    a1: Int,
    b0: Int,
    b1: Int,
    q00: Int,
    r00: Int,
    q01: Int,
    r01: Int,
    q10: Int,
    r10: Int,
    qm: Int,
    rm: Int,
) {
}

/// Reading `low` from the top, one bit at a time: `low >> s` is `low >> (s + 1)`
/// shifted left by one, plus the bit `(low >> s) & 1`.
#[logic]
#[bitwise_proof]
#[requires(s <= 127u32)]
#[ensures(low >> s == (low >> (s + 1u32)) * 2u128 + ((low >> s) & 1u128))]
#[ensures((low >> s) & 1u128 <= 1u128)]
#[ensures(low >> (s + 1u32) < TOP_BIT)]
pub(crate) fn lemma_shift_step(low: u128, s: u32) {}

/// The ends of the shift: nothing is left after 128 bits, everything after 0.
#[logic]
#[bitwise_proof]
#[ensures(low >> 128u32 == 0u128)]
#[ensures(low >> 0u32 == low)]
pub(crate) fn lemma_shift_ends(low: u128) {}

/// Shifting `r` left by one, dropping its top bit, and or-ing in a bit `b`.
#[logic]
#[bitwise_proof]
#[requires(b <= 1u128)]
#[ensures(r < TOP_BIT ==> ((r & (u128::MAX >> 1i32)) << 1i32) | b == r * 2u128 + b)]
#[ensures(r >= TOP_BIT ==> ((r & (u128::MAX >> 1i32)) << 1i32) | b == (r - TOP_BIT) * 2u128 + b)]
pub(crate) fn lemma_shift_in(r: u128, b: u128) {}

/// Shifting `q < 2^127` left by one is doubling; or-ing 1 into the result adds 1.
#[logic]
#[bitwise_proof]
#[requires(q < TOP_BIT)]
#[ensures((q & (u128::MAX >> 1i32)) << 1i32 == q * 2u128)]
#[ensures(((q & (u128::MAX >> 1i32)) << 1i32) | 1u128 == q * 2u128 + 1u128)]
pub(crate) fn lemma_shift_quot(q: u128) {}
