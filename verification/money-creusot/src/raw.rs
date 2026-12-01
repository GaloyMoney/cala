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
