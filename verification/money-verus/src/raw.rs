//! The raw core, rewritten inside `verus!` with a contract on every function.
//!
//! Executable code follows `cala-money/src/raw.rs`; every difference is listed
//! in `verification/REPORT.md`. Properties are numbered as in the report.
//! P1 (no panics, no overflow, no out-of-bounds) is checked by Verus for all
//! executable code without any annotation.

#![allow(clippy::manual_map, clippy::question_mark)]

use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse};
use vstd::prelude::*;

verus! {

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
pub open spec fn pow10_spec(k: nat) -> nat
    decreases k,
{
    if k == 0 {
        1
    } else {
        10 * pow10_spec((k - 1) as nat)
    }
}

/// Math sum of the debit units of `s`.
pub open spec fn debit_sum(s: Seq<RawEntry>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        debit_sum(s.drop_last()) + match s.last().direction {
            Direction::Debit => s.last().units as nat,
            Direction::Credit => 0,
        }
    }
}

/// Math sum of the credit units of `s`.
pub open spec fn credit_sum(s: Seq<RawEntry>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        credit_sum(s.drop_last()) + match s.last().direction {
            Direction::Debit => 0,
            Direction::Credit => s.last().units as nat,
        }
    }
}

pub open spec fn fits_u128(x: int) -> bool {
    0 <= x <= u128::MAX
}

/// `floor(a / d)` for `d > 0`.
pub open spec fn floor_div(a: int, d: int) -> int {
    a / d
}

/// `ceil(a / d)` for `d > 0`.
pub open spec fn ceil_div(a: int, d: int) -> int {
    if a % d == 0 {
        a / d
    } else {
        a / d + 1
    }
}

// ------------------------------------------------------------------ lemmas

/// The table holds `10^k`, and `10^k` fits in a `u128` for `k <= 38`.
proof fn lemma_pow10_table(k: nat)
    requires
        k <= 38,
    ensures
        POW10@[k as int] as nat == pow10_spec(k),
        pow10_spec(k) <= u128::MAX,
        pow10_spec(k) >= 1,
{
    reveal_with_fuel(pow10_spec, 39);
    assert(POW10@[k as int] as nat == pow10_spec(k));
}

/// Sums only grow as entries are appended.
proof fn lemma_sums_monotone(s: Seq<RawEntry>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        debit_sum(s.take(i)) <= debit_sum(s),
        credit_sum(s.take(i)) <= credit_sum(s),
    decreases s.len() - i,
{
    if i < s.len() {
        lemma_sums_monotone(s, i + 1);
        assert(s.take(i + 1).drop_last() =~= s.take(i));
    } else {
        assert(s.take(i) =~= s);
    }
}

/// P2: adding then subtracting `b` gives back `a`.
pub proof fn p2_add_sub_round_trip(a: u128, b: u128)
    requires
        a + b <= u128::MAX,
    ensures
        checked_add_spec(a, b) matches Some(s) && checked_sub_spec(s, b) == Some(a),
{
}

pub open spec fn checked_add_spec(a: u128, b: u128) -> Option<u128> {
    if a + b <= u128::MAX {
        Some((a + b) as u128)
    } else {
        None
    }
}

pub open spec fn checked_sub_spec(a: u128, b: u128) -> Option<u128> {
    if b <= a {
        Some((a - b) as u128)
    } else {
        None
    }
}

/// P4: `x = w * p + r` with `r < p` determines `w` and `r`.
proof fn lemma_div_mod_unique(x: int, p: int, w: int, r: int)
    requires
        p > 0,
        0 <= r < p,
        x == w * p + r,
    ensures
        x / p == w,
        x % p == r,
{
    lemma_fundamental_div_mod_converse(x, p, w, r);
}

/// P7 split conservation, over math integers (port of the lana-bank
/// `SplitShare.lean` argument): `ceil(v*n/d) + floor(v*(d-n)/d) = v`.
pub proof fn lemma_split_conserves(v: int, n: int, d: int)
    requires
        v >= 0,
        d > 0,
        0 <= n <= d,
    ensures
        ceil_div(v * n, d) + floor_div(v * (d - n), d) == v,
        0 <= ceil_div(v * n, d) <= v,
        0 <= floor_div(v * (d - n), d) <= v,
{
    let a: int = v * n;
    let b: int = v * (d - n);
    assert(b >= 0) by (nonlinear_arith)
        requires
            b == v * (d - n),
            v >= 0,
            d - n >= 0,
    ;
    assert(a + b == v * d) by (nonlinear_arith)
        requires
            a == v * n,
            b == v * (d - n),
            n <= d,
    ;
    lemma_fundamental_div_mod(a as int, d as int);
    lemma_fundamental_div_mod(b as int, d as int);
    let qa = a / d;
    let ra = a % d;
    let qb = b / d;
    let rb = b % d;
    assert(d * (qa + qb) + (ra + rb) == d * v) by (nonlinear_arith)
        requires
            a == d * qa + ra,
            b == d * qb + rb,
            a + b == v * d,
    ;
    if ra == 0 {
        // ra + rb < 2d and divisible by d with ra = 0 forces rb = 0.
        assert(rb == 0) by (nonlinear_arith)
            requires
                d * (qa + qb) + rb == d * v,
                0 <= rb < d,
                d > 0,
        {
            assert(rb == d * (v - qa - qb));
        }
        assert(qa + qb == v) by (nonlinear_arith)
            requires
                d * (qa + qb) == d * v,
                d > 0,
        ;
    } else {
        // 0 < ra + rb < 2d and divisible by d, so ra + rb = d.
        assert(ra + rb == d) by (nonlinear_arith)
            requires
                d * (qa + qb) + (ra + rb) == d * v,
                0 < ra < d,
                0 <= rb < d,
                d > 0,
        {
            assert(ra + rb == d * (v - qa - qb));
        }
        assert(qa + qb + 1 == v) by (nonlinear_arith)
            requires
                d * (qa + qb) + d == d * v,
                d > 0,
        ;
    }
}

// ------------------------------------------------------------------ executable code

/// P3: `10^k`. `None` when `k > 38`.
pub fn pow10(k: u8) -> (r: Option<u128>)
    ensures
        k <= MAX_DIGITS ==> r == Some(pow10_spec(k as nat) as u128),
        k <= MAX_DIGITS ==> 1 <= pow10_spec(k as nat) <= u128::MAX,
        k > MAX_DIGITS ==> r is None,
{
    if k > MAX_DIGITS {
        None
    } else {
        proof {
            lemma_pow10_table(k as nat);
        }
        Some(POW10[k as usize])
    }
}

/// P2: `a + b`. `None` when the sum does not fit in a `u128`.
pub fn checked_add(a: u128, b: u128) -> (r: Option<u128>)
    ensures
        r == checked_add_spec(a, b),
{
    if a > u128::MAX - b {
        None
    } else {
        Some(a + b)
    }
}

/// X1: the same contract as `checked_add`, delegating to the standard library.
/// Verifies with no extra annotation: vstd ships a specification for
/// `u128::checked_add`.
pub fn checked_add_std(a: u128, b: u128) -> (r: Option<u128>)
    ensures
        r == checked_add_spec(a, b),
{
    a.checked_add(b)
}

/// P2: `a - b`. `None` when `b > a`.
pub fn checked_sub(a: u128, b: u128) -> (r: Option<u128>)
    ensures
        r == checked_sub_spec(a, b),
{
    if b > a {
        None
    } else {
        Some(a - b)
    }
}

/// P5: credits minus debits as a signed value. `None` when it does not fit in an `i128`.
pub fn net(debits: u128, credits: u128) -> (r: Option<i128>)
    ensures
        r matches Some(n) ==> n == credits - debits,
        r is None <==> (credits - debits > i128::MAX || credits - debits < i128::MIN),
{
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
pub fn widen(units: u128, k: u8) -> (r: Option<u128>)
    ensures
        r is None <==> (k > MAX_DIGITS || units * pow10_spec(k as nat) > u128::MAX),
        r matches Some(x) ==> x == units * pow10_spec(k as nat),
{
    match pow10(k) {
        None => None,
        Some(p) => {
            if units == 0 {
                Some(0)
            } else if p > u128::MAX / units {
                proof {
                    // p > MAX / units  ==>  units * p > MAX
                    lemma_fundamental_div_mod(u128::MAX as int, units as int);
                    assert(units * p > u128::MAX) by (nonlinear_arith)
                        requires
                            p >= u128::MAX / units + 1,
                            u128::MAX == units * (u128::MAX / units) + u128::MAX % units,
                            u128::MAX % units < units,
                            units > 0,
                    ;
                }
                None
            } else {
                proof {
                    // p <= MAX / units  ==>  units * p <= MAX
                    lemma_fundamental_div_mod(u128::MAX as int, units as int);
                    assert(units * p <= u128::MAX) by (nonlinear_arith)
                        requires
                            p <= u128::MAX / units,
                            u128::MAX == units * (u128::MAX / units) + u128::MAX % units,
                            u128::MAX % units >= 0,
                            units > 0,
                    ;
                }
                Some(units * p)
            }
        }
    }
}

/// P4: `(units / 10^k, units % 10^k)`. `None` only when `k > 38`.
pub fn narrow(units: u128, k: u8) -> (r: Option<(u128, u128)>)
    ensures
        r is None <==> k > MAX_DIGITS,
        r matches Some((w, rem)) ==> w * pow10_spec(k as nat) + rem == units && rem
            < pow10_spec(k as nat),
        r matches Some((w, rem)) ==> w == units as nat / pow10_spec(k as nat) && rem == units
            as nat % pow10_spec(k as nat),
{
    match pow10(k) {
        None => None,
        Some(p) => {
            proof {
                lemma_fundamental_div_mod(units as int, p as int);
            }
            Some((units / p, units % p))
        },
    }
}

/// P4: if `widen(w, k) = Some(x)` then `narrow(x, k) = Some((w, 0))`.
pub proof fn p4_widen_then_narrow(w: u128, k: u8, x: u128)
    requires
        k <= MAX_DIGITS,
        x == w * pow10_spec(k as nat),
    ensures
        x as nat / pow10_spec(k as nat) == w,
        x as nat % pow10_spec(k as nat) == 0,
{
    lemma_pow10_table(k as nat);
    lemma_div_mod_unique(x as int, pow10_spec(k as nat) as int, w as int, 0);
}

/// P4: `Some(units / 10^k)` only when the remainder is zero.
pub fn narrow_exact(units: u128, k: u8) -> (r: Option<u128>)
    ensures
        k > MAX_DIGITS ==> r is None,
        k <= MAX_DIGITS ==> (r is Some <==> units as nat % pow10_spec(k as nat) == 0),
        r matches Some(w) ==> w == units as nat / pow10_spec(k as nat),
{
    match narrow(units, k) {
        None => None,
        Some((q, r)) => {
            if r == 0 {
                Some(q)
            } else {
                None
            }
        },
    }
}

/// P6: `(sum of debit units, sum of credit units)`. `None` when either sum overflows.
pub fn totals(entries: &[RawEntry]) -> (r: Option<(u128, u128)>)
    ensures
        r is None <==> (debit_sum(entries@) > u128::MAX || credit_sum(entries@) > u128::MAX),
        r matches Some((d, c)) ==> d == debit_sum(entries@) && c == credit_sum(entries@),
{
    let mut debits: u128 = 0;
    let mut credits: u128 = 0;
    let mut i: usize = 0;
    while i < entries.len()
        invariant
            0 <= i <= entries.len(),
            debits == debit_sum(entries@.take(i as int)),
            credits == credit_sum(entries@.take(i as int)),
        decreases entries.len() - i,
    {
        let units = entries[i].units;
        proof {
            assert(entries@.take(i + 1).drop_last() =~= entries@.take(i as int));
        }
        match entries[i].direction {
            Direction::Debit => match checked_add(debits, units) {
                None => {
                    proof {
                        lemma_sums_monotone(entries@, i + 1);
                    }
                    return None;
                },
                Some(s) => debits = s,
            },
            Direction::Credit => match checked_add(credits, units) {
                None => {
                    proof {
                        lemma_sums_monotone(entries@, i + 1);
                    }
                    return None;
                },
                Some(s) => credits = s,
            },
        }
        i += 1;
    }
    proof {
        assert(entries@.take(i as int) =~= entries@);
    }
    Some((debits, credits))
}

/// P6: `Some(true)` when the debit and credit totals are equal. `None` when `totals` is `None`.
pub fn is_balanced(entries: &[RawEntry]) -> (r: Option<bool>)
    ensures
        r is None <==> (debit_sum(entries@) > u128::MAX || credit_sum(entries@) > u128::MAX),
        r == Some(true) <==> (debit_sum(entries@) <= u128::MAX && credit_sum(entries@)
            <= u128::MAX && debit_sum(entries@) == credit_sum(entries@)),
{
    match totals(entries) {
        None => None,
        Some((debits, credits)) => Some(debits == credits),
    }
}

/// P7: `value * num / den`, rounded down or up, computed with a `u128` intermediate.
/// `None` when `den == 0` or the result does not fit in a `u64`.
pub fn mul_div_64(value: u64, num: u64, den: u64, rounding: Rounding) -> (r: Option<u64>)
    ensures
        den == 0 ==> r is None,
        den != 0 && rounding is Down ==> (r is None <==> floor_div(value * num, den as int)
            > u64::MAX),
        den != 0 && rounding is Down ==> (r matches Some(q) ==> q == floor_div(
            value * num,
            den as int,
        )),
        den != 0 && rounding is Up ==> (r is None <==> ceil_div(value * num, den as int)
            > u64::MAX),
        den != 0 && rounding is Up ==> (r matches Some(q) ==> q == ceil_div(
            value * num,
            den as int,
        )),
{
    if den == 0 {
        return None;
    }
    // (2^64 - 1)^2 < 2^128, so the product cannot overflow.
    proof {
        assert(value * num <= u64::MAX * u64::MAX) by (nonlinear_arith)
            requires
                value <= u64::MAX,
                num <= u64::MAX,
        ;
    }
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
        },
    };
    if rounded > u64::MAX as u128 {
        None
    } else {
        Some(rounded as u64)
    }
}

/// P7 split conservation on the executable function: for `n <= den`, the part
/// rounded up and the rest rounded down add back to `v`, and both fit.
pub proof fn p7_split_conserves(v: u64, n: u64, den: u64)
    requires
        den != 0,
        n <= den,
    ensures
        0 <= ceil_div(v * n, den as int) <= u64::MAX,
        0 <= floor_div(v * (den - n), den as int) <= u64::MAX,
        ceil_div(v * n, den as int) + floor_div(v * (den - n), den as int) == v,
{
    lemma_split_conserves(v as int, n as int, den as int);
}

} // verus!
