//! The raw core with Creusot contracts.
//!
//! Executable code follows `cala-money/src/raw.rs`; every difference is listed
//! in `verification/REPORT.md`. Properties are numbered as in the report.
//! Creusot proves P1 (no overflow, division by zero or out-of-bounds index) for
//! all executable code as part of every function's verification conditions.

#![allow(clippy::manual_map, clippy::question_mark)]

use creusot_std::prelude::*;
// The prelude exports Creusot's own `Clone` derive; name it explicitly.
use creusot_std::prelude::Clone;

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

// ------------------------------------------------------------------ specifications

/// `10^k` in math.
#[logic(open)]
#[variant(k)]
#[requires(k >= 0)]
pub fn pow10_spec(k: Int) -> Int {
    if k == 0 { 1 } else { 10 * pow10_spec(k - 1) }
}

/// Units of `e` if it is a debit, else 0.
#[logic(open)]
pub fn debit_units(e: RawEntry) -> Int {
    pearlite! {
        match e.direction {
            Direction::Debit => e.units@,
            Direction::Credit => 0,
        }
    }
}

/// Units of `e` if it is a credit, else 0.
#[logic(open)]
pub fn credit_units(e: RawEntry) -> Int {
    pearlite! {
        match e.direction {
            Direction::Debit => 0,
            Direction::Credit => e.units@,
        }
    }
}

/// Math sum of the debit units of `s`.
#[logic(open)]
#[variant(s.len())]
pub fn debit_sum(s: Seq<RawEntry>) -> Int {
    pearlite! {
        if s.len() == 0 {
            0
        } else {
            debit_sum(s.subsequence(0, s.len() - 1)) + debit_units(s[s.len() - 1])
        }
    }
}

/// Math sum of the credit units of `s`.
#[logic(open)]
#[variant(s.len())]
pub fn credit_sum(s: Seq<RawEntry>) -> Int {
    pearlite! {
        if s.len() == 0 {
            0
        } else {
            credit_sum(s.subsequence(0, s.len() - 1)) + credit_units(s[s.len() - 1])
        }
    }
}

/// Sums only grow as entries are appended.
#[logic]
#[variant(s.len() - i)]
#[requires(0 <= i && i <= s.len())]
#[ensures(debit_sum(s.subsequence(0, i)) <= debit_sum(s))]
#[ensures(credit_sum(s.subsequence(0, i)) <= credit_sum(s))]
pub fn lemma_sums_monotone(s: Seq<RawEntry>, i: Int) {
    pearlite! {
        if i < s.len() {
            proof_assert!(s.subsequence(0, i + 1).subsequence(0, i) == s.subsequence(0, i));
            lemma_sums_monotone(s, i + 1)
        } else {
            proof_assert!(s.subsequence(0, i) == s);
        }
    }
}

/// `ceil(a / d)` for `d > 0`.
#[logic(open)]
pub fn ceil_div(a: Int, d: Int) -> Int {
    if a % d == 0 { a / d } else { a / d + 1 }
}

// ------------------------------------------------------------------ executable code

/// P3: `10^k`. `None` when `k > 38`.
#[ensures(match result {
    Some(p) => k@ <= 38 && p@ == pow10_spec(k@),
    None => k@ > 38,
})]
pub fn pow10(k: u8) -> Option<u128> {
    if k > MAX_DIGITS {
        None
    } else {
        Some(POW10[k as usize])
    }
}

/// P2: `a + b`. `None` when the sum does not fit in a `u128`.
#[ensures(match result {
    Some(s) => s@ == a@ + b@,
    None => a@ + b@ > u128::MAX@,
})]
pub fn checked_add(a: u128, b: u128) -> Option<u128> {
    if a > u128::MAX - b { None } else { Some(a + b) }
}

/// X1: the same contract as `checked_add`, delegating to the standard library.
/// `creusot-std` ships a specification for `u128::checked_add`.
#[ensures(match result {
    Some(s) => s@ == a@ + b@,
    None => a@ + b@ > u128::MAX@,
})]
pub fn checked_add_std(a: u128, b: u128) -> Option<u128> {
    a.checked_add(b)
}

/// P2: `a - b`. `None` when `b > a`.
#[ensures(match result {
    Some(d) => b@ <= a@ && d@ == a@ - b@,
    None => b@ > a@,
})]
pub fn checked_sub(a: u128, b: u128) -> Option<u128> {
    if b > a { None } else { Some(a - b) }
}

/// P2: adding then subtracting `b` gives back `a`.
#[requires(a@ + b@ <= u128::MAX@)]
#[ensures(result == Some(a))]
pub fn p2_add_sub_round_trip(a: u128, b: u128) -> Option<u128> {
    match checked_add(a, b) {
        Some(s) => checked_sub(s, b),
        None => None,
    }
}

/// P5: credits minus debits as a signed value. `None` when it does not fit in an `i128`.
#[ensures(match result {
    Some(n) => n@ == credits@ - debits@,
    None => credits@ - debits@ > i128::MAX@ || credits@ - debits@ < i128::MIN@,
})]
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

/// P4: `units * 10^k`. `None` when `k > 38` or the product overflows.
#[ensures(match result {
    Some(x) => k@ <= 38 && x@ == units@ * pow10_spec(k@),
    None => k@ > 38 || units@ * pow10_spec(k@) > u128::MAX@,
})]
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

/// P4: `(units / 10^k, units % 10^k)`. `None` only when `k > 38`.
#[ensures(match result {
    Some((w, r)) => k@ <= 38
        && w@ * pow10_spec(k@) + r@ == units@
        && 0 <= r@ && r@ < pow10_spec(k@)
        && w@ == units@ / pow10_spec(k@)
        && r@ == units@ % pow10_spec(k@),
    None => k@ > 38,
})]
pub fn narrow(units: u128, k: u8) -> Option<(u128, u128)> {
    match pow10(k) {
        None => None,
        Some(p) => Some((units / p, units % p)),
    }
}

/// P4: if `widen(w, k) = Some(x)` then `narrow(x, k) = Some((w, 0))`.
#[logic]
#[requires(k@ <= 38)]
#[requires(pow10_spec(k@) > 0)]
#[ensures((w@ * pow10_spec(k@)) / pow10_spec(k@) == w@)]
#[ensures((w@ * pow10_spec(k@)) % pow10_spec(k@) == 0)]
pub fn p4_widen_then_narrow(w: u128, k: u8) {}

/// P4: `Some(units / 10^k)` only when the remainder is zero.
#[ensures(match result {
    Some(w) => k@ <= 38
        && units@ % pow10_spec(k@) == 0
        && w@ == units@ / pow10_spec(k@),
    None => k@ > 38 || units@ % pow10_spec(k@) != 0,
})]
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

/// P6: `(sum of debit units, sum of credit units)`. `None` when either sum overflows.
#[ensures(match result {
    Some((d, c)) => d@ == debit_sum(entries@) && c@ == credit_sum(entries@),
    None => debit_sum(entries@) > u128::MAX@ || credit_sum(entries@) > u128::MAX@,
})]
pub fn totals(entries: &[RawEntry]) -> Option<(u128, u128)> {
    let mut debits: u128 = 0;
    let mut credits: u128 = 0;
    let mut i: usize = 0;
    #[invariant(i@ <= entries@.len())]
    #[invariant(debits@ == debit_sum(entries@.subsequence(0, i@)))]
    #[invariant(credits@ == credit_sum(entries@.subsequence(0, i@)))]
    #[variant(entries@.len() - i@)]
    while i < entries.len() {
        let units = entries[i].units;
        proof_assert!(entries@.subsequence(0, i@ + 1).subsequence(0, i@) == entries@.subsequence(0, i@));
        match entries[i].direction {
            Direction::Debit => match checked_add(debits, units) {
                None => {
                    proof_assert!({ lemma_sums_monotone(entries@, i@ + 1); true });
                    return None;
                }
                Some(s) => debits = s,
            },
            Direction::Credit => match checked_add(credits, units) {
                None => {
                    proof_assert!({ lemma_sums_monotone(entries@, i@ + 1); true });
                    return None;
                }
                Some(s) => credits = s,
            },
        }
        i += 1;
    }
    proof_assert!(entries@.subsequence(0, i@) == entries@);
    Some((debits, credits))
}

/// P6: `Some(true)` when the debit and credit totals are equal. `None` when `totals` is `None`.
#[ensures(match result {
    Some(b) => debit_sum(entries@) <= u128::MAX@
        && credit_sum(entries@) <= u128::MAX@
        && (b == (debit_sum(entries@) == credit_sum(entries@))),
    None => debit_sum(entries@) > u128::MAX@ || credit_sum(entries@) > u128::MAX@,
})]
pub fn is_balanced(entries: &[RawEntry]) -> Option<bool> {
    match totals(entries) {
        None => None,
        Some((debits, credits)) => Some(debits == credits),
    }
}

/// P7: `value * num / den`, rounded down or up, computed with a `u128` intermediate.
/// `None` when `den == 0` or the result does not fit in a `u64`.
#[ensures(den@ == 0 ==> result == None)]
#[ensures(den@ != 0 ==> match rounding {
    Rounding::Down => match result {
        Some(q) => q@ == (value@ * num@) / den@,
        None => (value@ * num@) / den@ > u64::MAX@,
    },
    Rounding::Up => match result {
        Some(q) => q@ == ceil_div(value@ * num@, den@),
        None => ceil_div(value@ * num@, den@) > u64::MAX@,
    },
})]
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

/// P7 split conservation over math integers:
/// `ceil(v*n/d) + floor(v*(d-n)/d) = v` for `0 <= n <= d`, `d > 0`.
#[logic]
#[requires(v >= 0 && d > 0 && 0 <= n && n <= d)]
#[ensures(ceil_div(v * n, d) + (v * (d - n)) / d == v)]
#[ensures(ceil_div(v * n, d) >= 0 && (v * (d - n)) / d >= 0)]
pub fn lemma_split_conserves(v: Int, n: Int, d: Int) {}

/// P7 split conservation on the executable function: for `n <= den`, the part
/// rounded up and the rest rounded down are both `Some` and add back to `v`.
#[requires(den@ != 0 && n@ <= den@)]
#[ensures(match result {
    Some((u, d)) => u@ + d@ == v@,
    None => false,
})]
pub fn p7_split_conserves(v: u64, n: u64, den: u64) -> Option<(u64, u64)> {
    let up = mul_div_64(v, n, den, Rounding::Up);
    let down = mul_div_64(v, den - n, den, Rounding::Down);
    proof_assert!({
        lemma_split_conserves(v@, n@, den@);
        true
    });
    match (up, down) {
        (Some(u), Some(d)) => Some((u, d)),
        _ => None,
    }
}

// ------------------------------------------------------------------ P8

/// `2^k` in math.
#[logic(open)]
#[variant(k)]
#[requires(k >= 0)]
pub fn pow2(k: Int) -> Int {
    if k == 0 { 1 } else { 2 * pow2(k - 1) }
}

/// The low 64 bits of a `u128`.
const LOW_64: u128 = 18446744073709551615;

/// `2^127`, the top bit of a `u128`.
const TOP_BIT: u128 = 170141183460469231731687303715884105728;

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
pub fn lemma_split_64(x: u128) {}

/// Or-ing a value of at most 64 bits with another shifted left by 64 is addition.
#[logic]
#[bitwise_proof]
#[requires(lo <= LOW_64 && hi <= LOW_64)]
#[ensures(lo | (hi << 64i32) == lo + hi * 18446744073709551616u128)]
pub fn lemma_join_64(lo: u128, hi: u128) {}

/// The full 256-bit product `a * b` as `(high, low)` halves, so that
/// `a * b = high * 2^128 + low`. Schoolbook multiplication on 64-bit limbs.
#[ensures(result.0@ * 340282366920938463463374607431768211456 + result.1@ == a@ * b@)]
pub fn mul_wide(a: u128, b: u128) -> (u128, u128) {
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
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    proof_assert!({
        lemma_split_64(p00);
        lemma_split_64(p01);
        lemma_split_64(p10);
        true
    });
    // Below 3 * 2^64.
    let mid = (p00 >> 64) + (p01 & LOW_64) + (p10 & LOW_64);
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
    let high = p11 + (p01 >> 64) + (p10 >> 64) + (mid >> 64);
    proof_assert!(a@ == a1@ * 18446744073709551616 + a0@);
    proof_assert!(b@ == b1@ * 18446744073709551616 + b0@);
    proof_assert!(low == (p00 & LOW_64) | ((mid & LOW_64) << 64i32));
    proof_assert!(low@ == (p00 & LOW_64)@ + (mid & LOW_64)@ * 18446744073709551616);
    proof_assert!(high@ == p11@ + (p01 >> 64i32)@ + (p10 >> 64i32)@ + (mid >> 64i32)@);
    (high, low)
}

/// The schoolbook identity behind `mul_wide`, over `Int` with `X = 2^64`
/// (Lean: `wide_identity`).
#[logic]
#[requires(18446744073709551616 * q00 + r00 == a0 * b0)]
#[requires(18446744073709551616 * q01 + r01 == a0 * b1)]
#[requires(18446744073709551616 * q10 + r10 == a1 * b0)]
#[requires(18446744073709551616 * qm + rm == q00 + r01 + r10)]
#[ensures((a1 * b1 + q01 + q10 + qm) * 340282366920938463463374607431768211456
    + (r00 + rm * 18446744073709551616)
    == (a1 * 18446744073709551616 + a0) * (b1 * 18446744073709551616 + b0))]
pub fn lemma_wide_identity(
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

/// `2^127` and `2^128` as literals.
#[logic]
#[ensures(pow2(127) == 170141183460469231731687303715884105728)]
#[ensures(pow2(128) == 340282366920938463463374607431768211456)]
pub fn lemma_pow2_values() {}

/// `pow2` is positive.
#[logic]
#[variant(i)]
#[requires(0 <= i)]
#[ensures(1 <= pow2(i))]
pub fn lemma_pow2_pos(i: Int) {
    if i > 0 {
        lemma_pow2_pos(i - 1)
    }
}

/// `pow2` is positive and monotone.
#[logic]
#[variant(j - i)]
#[requires(0 <= i && i <= j)]
#[ensures(1 <= pow2(i) && pow2(i) <= pow2(j))]
pub fn lemma_pow2_mono(i: Int, j: Int) {
    lemma_pow2_pos(i);
    if i < j {
        lemma_pow2_mono(i + 1, j)
    }
}

/// Reading `low` from the top, one bit at a time: `low >> s` is `low >> (s + 1)`
/// shifted left by one, plus the bit `(low >> s) & 1`.
#[logic]
#[bitwise_proof]
#[requires(s <= 127u32)]
#[ensures(low >> s == (low >> (s + 1u32)) * 2u128 + ((low >> s) & 1u128))]
#[ensures((low >> s) & 1u128 <= 1u128)]
#[ensures(low >> (s + 1u32) < TOP_BIT)]
pub fn lemma_shift_step(low: u128, s: u32) {}

/// The ends of the shift: nothing is left after 128 bits, everything after 0.
#[logic]
#[bitwise_proof]
#[ensures(low >> 128u32 == 0u128)]
#[ensures(low >> 0u32 == low)]
pub fn lemma_shift_ends(low: u128) {}

/// Shifting `r` left by one, dropping its top bit, and or-ing in a bit `b`.
#[logic]
#[bitwise_proof]
#[requires(b <= 1u128)]
#[ensures(r < TOP_BIT ==> ((r & (u128::MAX >> 1i32)) << 1i32) | b == r * 2u128 + b)]
#[ensures(r >= TOP_BIT ==> ((r & (u128::MAX >> 1i32)) << 1i32) | b == (r - TOP_BIT) * 2u128 + b)]
pub fn lemma_shift_in(r: u128, b: u128) {}

/// Shifting `q < 2^127` left by one is doubling; or-ing 1 into the result adds 1.
#[logic]
#[bitwise_proof]
#[requires(q < TOP_BIT)]
#[ensures((q & (u128::MAX >> 1i32)) << 1i32 == q * 2u128)]
#[ensures(((q & (u128::MAX >> 1i32)) << 1i32) | 1u128 == q * 2u128 + 1u128)]
pub fn lemma_shift_quot(q: u128) {}

/// `(high * 2^128 + low) / den` and the remainder, by shift-subtract long
/// division. `None` when `den == 0` or the quotient does not fit in a `u128`
/// (exactly when `high >= den`).
#[ensures(match result {
    Some((q, r)) => high@ < den@
        && q@ * den@ + r@ == high@ * 340282366920938463463374607431768211456 + low@
        && r@ < den@,
    None => den@ == 0 || den@ <= high@,
})]
pub fn div_wide(high: u128, low: u128, den: u128) -> Option<(u128, u128)> {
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
    #[invariant(i@ <= 128)]
    #[invariant(rem@ < den@)]
    #[invariant(quot@ < pow2(i@))]
    #[invariant(quot@ * den@ + rem@ == high@ * pow2(i@) + (low >> (128u32 - i))@)]
    #[variant(128 - i@)]
    while i < 128 {
        proof_assert!({
            lemma_pow2_mono(i@, 127);
            lemma_shift_step(low, 127u32 - i);
            lemma_shift_quot(quot);
            true
        });
        proof_assert!((127u32 - i) + 1u32 == 128u32 - i);
        // Ghost snapshots; `_` because on stable they are only read by erased code.
        let _old_rem = snapshot!(rem);
        let _old_quot = snapshot!(quot);
        let _top = snapshot!((low >> (128u32 - i))@);
        // Shift the next bit of `low` into `rem`; `carry` is the bit shifted out.
        let carry = rem >= TOP_BIT;
        proof_assert!((127u32 - i)@ == 127 - i@);
        let bit = (low >> (127 - i)) & 1;
        proof_assert!(bit == (low >> (127u32 - i)) & 1u128);
        proof_assert!(low >> ((127u32 - i) + 1u32) == low >> (128u32 - i));
        proof_assert!(low >> (127u32 - i) == (low >> (128u32 - i)) * 2u128 + bit);
        proof_assert!((low >> (128u32 - i)) < TOP_BIT && bit <= 1u128);
        proof_assert!(bit@ <= 1 && (low >> (127u32 - i))@ == *_top * 2 + bit@);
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
            carry ==> rem@ == ((*_old_rem)@ - 170141183460469231731687303715884105728) * 2 + bit@
        );
        proof_assert!(!carry ==> rem@ == (*_old_rem)@ * 2 + bit@);
        quot = (quot & (u128::MAX >> 1)) << 1;
        proof_assert!(quot@ == (*_old_quot)@ * 2);
        proof_assert!(((*_old_quot)@ * 2 + 1) * den@ == (*_old_quot)@ * den@ * 2 + den@);
        proof_assert!(((*_old_quot)@ * 2) * den@ == (*_old_quot)@ * den@ * 2);
        if carry {
            // The true remainder is rem + 2^128, which is below 2 * den.
            proof_assert!(rem@ < den@);
            rem = rem + (u128::MAX - den) + 1;
            proof_assert!(rem@ == (*_old_rem)@ * 2 + bit@ - den@);
            quot |= 1;
            proof_assert!(quot@ == (*_old_quot)@ * 2 + 1);
        } else if rem >= den {
            rem -= den;
            quot |= 1;
            proof_assert!(quot@ == (*_old_quot)@ * 2 + 1);
        }
        i += 1;
    }
    Some((quot, rem))
}

/// Same contract as `mul_div_64` on `u128`, using a 256-bit intermediate:
/// `value * num / den`, rounded down or up. `None` when `den == 0` or the result
/// does not fit in a `u128`.
#[ensures(den@ == 0 ==> result == None)]
#[ensures(den@ != 0 ==> match rounding {
    Rounding::Down => match result {
        Some(q) => q@ == (value@ * num@) / den@,
        None => (value@ * num@) / den@ > u128::MAX@,
    },
    Rounding::Up => match result {
        Some(q) => q@ == ceil_div(value@ * num@, den@),
        None => ceil_div(value@ * num@, den@) > u128::MAX@,
    },
})]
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

/// P7 split conservation for the 128-bit `mul_div`: for `n <= den`, the part
/// rounded up and the rest rounded down are both `Some` and add back to `v`.
#[requires(den@ != 0 && n@ <= den@)]
#[ensures(match result {
    Some((u, d)) => u@ + d@ == v@,
    None => false,
})]
pub fn p8_split_conserves(v: u128, n: u128, den: u128) -> Option<(u128, u128)> {
    let up = mul_div(v, n, den, Rounding::Up);
    let down = mul_div(v, den - n, den, Rounding::Down);
    proof_assert!({
        lemma_split_conserves(v@, n@, den@);
        true
    });
    match (up, down) {
        (Some(u), Some(d)) => Some((u, d)),
        _ => None,
    }
}

// Copied unchanged from `cala-money/src/raw.rs` (the tests for functions present here).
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
