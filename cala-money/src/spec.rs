//! Specifications and lemmas for the Creusot proofs. This module exists only
//! under `cfg(creusot)`: a normal build never sees it, and nothing here is
//! executable. See `VERIFICATION.md`.

use creusot_std::prelude::*;

use crate::raw::{LOW_64, Rounding, TOP_BIT};

/// `10^k` in math, for `k >= 0`. Total: a negative `k` gives 1, so that
/// specifications built on it need no precondition.
#[logic(open)]
#[variant(k)]
pub fn pow10_spec(k: Int) -> Int {
    if k <= 0 { 1 } else { 10 * pow10_spec(k - 1) }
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

/// `a / d` rounded as `rounding`, for `a >= 0` and `d > 0`.
#[logic(open)]
pub fn round_div(a: Int, d: Int, rounding: Rounding) -> Int {
    match rounding {
        Rounding::TowardZero => a / d,
        Rounding::AwayFromZero => ceil_div(a, d),
        Rounding::HalfAwayFromZero => round_half(a, d),
    }
}

/// The larger of two integers.
#[logic(open)]
pub fn max_int(a: Int, b: Int) -> Int {
    if a >= b { a } else { b }
}

// ------------------------------------------------------------ integer lemmas

/// Moving `u2 / 10^e2` to the finer exponent `e` as `u = u2 * 10^(e - e2)`
/// keeps its value at exponent 38.
#[logic]
#[requires(0 <= e2 && e2 <= e && e <= 38)]
#[requires(u == u2 * pow10_spec(e - e2))]
#[ensures(u * pow10_spec(38 - e) == u2 * pow10_spec(38 - e2))]
pub(crate) fn lemma_rescale_value(u: Int, e: Int, u2: Int, e2: Int) {
    lemma_pow10_add(e - e2, 38 - e);
}

/// [`lemma_rescale_value`] as a fact to assert at a call site: asserting
/// `rescaled_value(u, e, u2, e2)` gives the equality for exactly these
/// arguments.
#[logic]
#[requires(0 <= e2 && e2 <= e && e <= 38)]
#[requires(u == u2 * pow10_spec(e - e2))]
#[ensures(result && u * pow10_spec(38 - e) == u2 * pow10_spec(38 - e2))]
pub(crate) fn rescaled_value(u: Int, e: Int, u2: Int, e2: Int) -> bool {
    lemma_rescale_value(u, e, u2, e2);
    true
}

/// `10^k` is positive.
#[logic]
#[variant(k)]
#[requires(k >= 0)]
#[ensures(pow10_spec(k) >= 1)]
pub fn lemma_pow10_pos(k: Int) {
    if k > 0 {
        lemma_pow10_pos(k - 1)
    }
}

/// `10^(a + b) = 10^a * 10^b`.
#[logic]
#[variant(a)]
#[requires(a >= 0 && b >= 0)]
#[ensures(pow10_spec(a + b) == pow10_spec(a) * pow10_spec(b))]
pub fn lemma_pow10_add(a: Int, b: Int) {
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

/// An exact division multiplies back: `a % d == 0` gives `a == (a / d) * d`.
#[logic]
#[requires(d > 0 && a >= 0 && a % d == 0)]
#[ensures(a == (a / d) * d)]
pub(crate) fn lemma_div_exact(a: Int, d: Int) {
    pearlite! {
        proof_assert!(a == d * (a / d) + a % d)
    }
}

/// A multiple of `10^k` for `k >= 1` is a multiple of 10.
#[logic]
#[requires(k >= 1)]
#[ensures((u * pow10_spec(k)) % 10 == 0)]
pub(crate) fn lemma_pow10_mul_mod10(u: Int, k: Int) {
    pearlite! {
        proof_assert!(u * pow10_spec(k) == 10 * (u * pow10_spec(k - 1)))
    }
}

/// `u * 10^k` is a multiple of `10^k`, and dividing gives back `u`.
#[logic]
#[requires(k >= 0 && u >= 0)]
#[ensures((u * pow10_spec(k)) % pow10_spec(k) == 0)]
#[ensures((u * pow10_spec(k)) / pow10_spec(k) == u)]
pub(crate) fn lemma_mul_div_pow10(u: Int, k: Int) {
    lemma_pow10_pos(k);
    lemma_div_unique(u * pow10_spec(k), pow10_spec(k), u, 0)
}

/// Comparing `x * s` with `y * s` for `s > 0` compares `x` with `y`.
#[logic]
#[requires(s > 0)]
#[ensures((x * s < y * s) == (x < y))]
#[ensures((x * s == y * s) == (x == y))]
#[ensures((x * s > y * s) == (x > y))]
pub fn lemma_scale_cmp(x: Int, y: Int, s: Int) {}

/// Multiplication distributes over addition.
#[logic]
#[ensures((x + y) * s == x * s + y * s)]
pub(crate) fn lemma_distrib(x: Int, y: Int, s: Int) {}

/// Multiplying a non-negative value by at least one does not shrink it.
#[logic]
#[requires(x >= 0 && s >= 1)]
#[ensures(x * s >= x)]
pub(crate) fn lemma_mul_grows(x: Int, s: Int) {
    pearlite! {
        proof_assert!(x * s == x + x * (s - 1))
    }
}

/// Multiplying by a non-negative value keeps the order.
#[logic]
#[requires(a <= b && s >= 0)]
#[ensures(a * s <= b * s)]
pub(crate) fn lemma_mul_mono(a: Int, b: Int, s: Int) {
    pearlite! {
        proof_assert!(b * s == a * s + (b - a) * s)
    }
}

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

// ----------------------------------------------------------- rounding lemmas

/// A lower bound on a quotient: `a >= d * m` gives `a / d >= m`.
#[logic]
#[requires(d > 0 && m >= 0 && a >= d * m)]
#[ensures(a / d >= m)]
pub(crate) fn lemma_div_lower(a: Int, d: Int, m: Int) {
    pearlite! {
        proof_assert!(a == d * (a / d) + a % d && 0 <= a % d && a % d < d);
        proof_assert!(a / d <= m - 1 ==> d * (a / d) <= d * (m - 1));
        proof_assert!(a / d >= m)
    }
}

/// An upper bound on a quotient: `0 <= a < d * (m + 1)` gives `a / d <= m`.
#[logic]
#[requires(d > 0 && m >= 0 && 0 <= a && a < d * (m + 1))]
#[ensures(a / d <= m)]
pub(crate) fn lemma_div_upper(a: Int, d: Int, m: Int) {
    pearlite! {
        proof_assert!(a == d * (a / d) + a % d && 0 <= a % d && a % d < d);
        proof_assert!(a / d >= m + 1 ==> d * (a / d) >= d * (m + 1));
        proof_assert!(a / d <= m)
    }
}

/// A common factor cancels in a division, and scales the remainder.
#[logic]
#[requires(n >= 0 && d > 0 && s > 0)]
#[ensures((n * s) / (d * s) == n / d)]
#[ensures((n * s) % (d * s) == (n % d) * s)]
pub(crate) fn lemma_div_cancel(n: Int, d: Int, s: Int) {
    pearlite! {
        proof_assert!(n == d * (n / d) + n % d && 0 <= n % d && n % d < d);
        proof_assert!(n / d >= 0);
        proof_assert!(n * s == (d * s) * (n / d) + (n % d) * s);
        proof_assert!(0 <= (n % d) * s && (n % d) * s < d * s);
        lemma_div_unique(n * s, d * s, n / d, (n % d) * s)
    }
}

/// A common factor cancels in a rounded division.
#[logic]
#[requires(n >= 0 && d > 0 && s > 0)]
#[ensures(round_div(n * s, d * s, rounding) == round_div(n, d, rounding))]
pub(crate) fn lemma_round_div_cancel(n: Int, d: Int, s: Int, rounding: Rounding) {
    pearlite! {
        lemma_div_cancel(n, d, s);
        lemma_div_cancel(2 * n + d, 2 * d, s);
        proof_assert!(n == d * (n / d) + n % d && 0 <= n % d && n % d < d);
        proof_assert!(((n % d) * s == 0) == (n % d == 0));
        proof_assert!(2 * (n * s) + d * s == (2 * n + d) * s);
        proof_assert!(2 * (d * s) == (2 * d) * s)
    }
}

/// Whole multiples of the divisor come out of a rounded division:
/// `round(h * d + t, d) == h + round(t, d)`.
#[logic]
#[requires(d > 0 && h >= 0 && t >= 0)]
#[ensures(round_div(h * d + t, d, rounding) == h + round_div(t, d, rounding))]
pub(crate) fn lemma_round_div_shift(h: Int, t: Int, d: Int, rounding: Rounding) {
    pearlite! {
        proof_assert!(t == d * (t / d) + t % d && 0 <= t % d && t % d < d);
        proof_assert!(t / d >= 0);
        proof_assert!(h * d + t == d * (h + t / d) + t % d);
        lemma_div_unique(h * d + t, d, h + t / d, t % d);
        proof_assert!(
            2 * t + d == (2 * d) * ((2 * t + d) / (2 * d)) + (2 * t + d) % (2 * d)
                && 0 <= (2 * t + d) % (2 * d)
                && (2 * t + d) % (2 * d) < 2 * d
        );
        proof_assert!((2 * t + d) / (2 * d) >= 0);
        proof_assert!(
            2 * (h * d + t) + d
                == (2 * d) * (h + (2 * t + d) / (2 * d)) + (2 * t + d) % (2 * d)
        );
        lemma_div_unique(
            2 * (h * d + t) + d,
            2 * d,
            h + (2 * t + d) / (2 * d),
            (2 * t + d) % (2 * d),
        )
    }
}

/// A lower bound on a rounded quotient: `n >= d * m` gives a result of at
/// least `m`.
#[logic]
#[requires(d > 0 && m >= 0 && n >= d * m)]
#[ensures(round_div(n, d, rounding) >= m)]
pub(crate) fn lemma_round_div_lower(n: Int, d: Int, m: Int, rounding: Rounding) {
    pearlite! {
        lemma_div_lower(n, d, m);
        proof_assert!(2 * n + d >= (2 * d) * m);
        lemma_div_lower(2 * n + d, 2 * d, m)
    }
}

/// An upper bound on a rounded quotient: `0 <= n <= d * m` gives a result of
/// at most `m`.
#[logic]
#[requires(d > 0 && m >= 0 && 0 <= n && n <= d * m)]
#[ensures(round_div(n, d, rounding) <= m)]
pub(crate) fn lemma_round_div_upper(n: Int, d: Int, m: Int, rounding: Rounding) {
    pearlite! {
        proof_assert!(d * (m + 1) == d * m + d);
        lemma_div_upper(n, d, m);
        proof_assert!(n == d * (n / d) + n % d && 0 <= n % d && n % d < d);
        proof_assert!(n % d != 0 ==> d * (n / d) < d * m);
        proof_assert!(n % d != 0 ==> n / d < m);
        proof_assert!(2 * n + d < (2 * d) * (m + 1));
        lemma_div_upper(2 * n + d, 2 * d, m)
    }
}

/// Multiplication is associative.
#[logic]
#[ensures((a * b) * c == a * (b * c))]
pub(crate) fn lemma_mul_assoc(a: Int, b: Int, c: Int) {}

/// The last two factors of a product swap.
#[logic]
#[ensures((a * b) * c == (a * c) * b)]
pub(crate) fn lemma_mul_swap(a: Int, b: Int, c: Int) {}

/// Regrouping for a price widened to the quote exponent: with
/// `k * pe == qe`, `((u * k) * pe) * be == (u * qe) * be`.
#[logic]
#[requires(k * pe == qe)]
#[ensures(((u * k) * pe) * be == (u * qe) * be)]
pub(crate) fn lemma_price_widen(u: Int, k: Int, pe: Int, qe: Int, be: Int) {
    lemma_mul_assoc(u, k, pe)
}

/// Regrouping for a price finer than the quote exponent: with
/// `pe == k * qe`, `(u * pe) * be == (u * qe) * (be * k)`.
#[logic]
#[requires(pe == k * qe)]
#[ensures((u * pe) * be == (u * qe) * (be * k))]
pub(crate) fn lemma_price_narrow(u: Int, k: Int, pe: Int, qe: Int, be: Int) {
    pearlite! {
        proof_assert!(u * pe == (u * qe) * k);
        lemma_mul_swap(u * qe, k, be);
        lemma_mul_assoc(u * qe, be, k)
    }
}

/// Regrouping for a ratio applied at a finer exponent: with
/// `pk * p38 == pa * pe`, `(u * (num * pk)) * p38 == ((u * pa) * num) * pe`.
#[logic]
#[requires(pk * p38 == pa * pe)]
#[ensures((u * (num * pk)) * p38 == ((u * pa) * num) * pe)]
pub(crate) fn lemma_ratio_scale_up(u: Int, num: Int, pk: Int, p38: Int, pa: Int, pe: Int) {
    pearlite! {
        lemma_mul_assoc(u, num * pk, p38);
        lemma_mul_assoc(num, pk, p38);
        proof_assert!((u * (num * pk)) * p38 == u * (num * (pa * pe)));
        lemma_mul_assoc(u * pa, num, pe);
        lemma_mul_assoc(u, pa, num * pe);
        proof_assert!(((u * pa) * num) * pe == u * (pa * (num * pe)));
        lemma_mul_assoc(pa, num, pe);
        lemma_mul_assoc(num, pa, pe);
        proof_assert!(pa * (num * pe) == num * (pa * pe))
    }
}

/// Regrouping for a ratio applied at a coarser exponent: with
/// `pa * pe == s` and `pk * s == p38`, `(u * num) * s == ((u * pa) * num) * pe`
/// and `(den * pk) * s == den * p38`.
#[logic]
#[requires(pa * pe == s && pk * s == p38)]
#[ensures((u * num) * s == ((u * pa) * num) * pe)]
#[ensures((den * pk) * s == den * p38)]
pub(crate) fn lemma_ratio_scale_down(
    u: Int,
    num: Int,
    den: Int,
    pk: Int,
    s: Int,
    pa: Int,
    pe: Int,
    p38: Int,
) {
    pearlite! {
        lemma_mul_assoc(den, pk, s);
        lemma_mul_assoc(u, num, pa * pe);
        proof_assert!((u * num) * s == u * (num * (pa * pe)));
        lemma_mul_assoc(u * pa, num, pe);
        lemma_mul_assoc(u, pa, num * pe);
        proof_assert!(((u * pa) * num) * pe == u * (pa * (num * pe)));
        lemma_mul_assoc(pa, num, pe);
        lemma_mul_assoc(num, pa, pe);
        proof_assert!(pa * (num * pe) == num * (pa * pe))
    }
}

/// A whole multiple of the divisor divides exactly, whatever the rounding.
#[logic]
#[requires(d > 0 && h >= 0)]
#[ensures(round_div(h * d, d, rounding) == h)]
pub(crate) fn lemma_round_div_exact(h: Int, d: Int, rounding: Rounding) {
    pearlite! {
        lemma_div_unique(h * d, d, h, 0);
        proof_assert!(2 * (h * d) + d == (2 * d) * h + d);
        lemma_div_unique(2 * (h * d) + d, 2 * d, h, d)
    }
}

/// Division in two steps. With `p = (v * f) * s` and `v * f = q * d + r`,
/// `0 <= r < d`: `round(p / d) = q * s + round(r * s / d)`, and the second
/// term is between 0 and `s`.
#[logic]
#[requires(d > 0 && s >= 1 && q >= 0 && 0 <= r && r < d)]
#[requires(vf == q * d + r && p == vf * s)]
#[ensures(round_div(p, d, rounding) == q * s + round_div(r * s, d, rounding))]
#[ensures(0 <= round_div(r * s, d, rounding) && round_div(r * s, d, rounding) <= s)]
pub(crate) fn lemma_two_step_div(
    p: Int,
    vf: Int,
    s: Int,
    d: Int,
    q: Int,
    r: Int,
    rounding: Rounding,
) {
    pearlite! {
        proof_assert!((q * d + r) * s == (q * s) * d + r * s);
        proof_assert!(p == (q * s) * d + r * s);
        lemma_mul_mono(r, d, s);
        proof_assert!(0 <= r * s && r * s <= d * s);
        proof_assert!(q * s >= 0);
        lemma_round_div_shift(q * s, r * s, d, rounding);
        lemma_round_div_upper(r * s, d, s, rounding);
        lemma_round_div_lower(r * s, d, 0, rounding)
    }
}

/// When the first step of a two-step division is already at least `m`, so is
/// the whole: `p = vf * s`, `s >= 1` and `vf >= d * m` give `round(p / d) >= m`.
#[logic]
#[requires(d > 0 && s >= 1 && m >= 0 && vf >= d * m && p == vf * s)]
#[ensures(round_div(p, d, rounding) >= m)]
pub(crate) fn lemma_two_step_lower(p: Int, vf: Int, s: Int, d: Int, m: Int, rounding: Rounding) {
    pearlite! {
        proof_assert!(d * m >= 0);
        lemma_mul_grows(vf, s);
        proof_assert!(p >= d * m);
        lemma_round_div_lower(p, d, m, rounding)
    }
}

// Facts by name. A lemma called from program code is used by the provers only
// when they can match every one of its arguments in its conclusion. Each
// function below is opaque, returns `true`, and states its fact as a second
// postcondition. Program code asserts the call: the call carries all the
// arguments, so the provers find the fact at the assertion and wherever the
// assertion is later a hypothesis.

/// Division in two steps, as a fact about `vf * s`: see
/// [`lemma_two_step_div`].
#[logic]
#[requires(d > 0 && s >= 1 && q >= 0 && 0 <= r && r < d && vf == q * d + r)]
#[ensures(result
    && round_div(vf * s, d, rounding) == q * s + round_div(r * s, d, rounding)
    && 0 <= round_div(r * s, d, rounding) && round_div(r * s, d, rounding) <= s)]
pub(crate) fn two_step_div(vf: Int, s: Int, d: Int, q: Int, r: Int, rounding: Rounding) -> bool {
    pearlite! {
        lemma_two_step_div(vf * s, vf, s, d, q, r, rounding);
        true
    }
}

/// A lower bound from the first of two steps, as a fact about `vf * s`: see
/// [`lemma_two_step_lower`].
#[logic]
#[requires(d > 0 && s >= 1 && m >= 0 && vf >= d * m)]
#[ensures(result && round_div(vf * s, d, rounding) >= m)]
pub(crate) fn two_step_lower(vf: Int, s: Int, d: Int, m: Int, rounding: Rounding) -> bool {
    pearlite! {
        lemma_two_step_lower(vf * s, vf, s, d, m, rounding);
        true
    }
}

/// `0 <= a <= d * m` gives `0 <= a / d <= m`.
#[logic]
#[requires(d > 0 && m >= 0 && 0 <= a && a <= d * m)]
#[ensures(result && 0 <= a / d && a / d <= m)]
pub(crate) fn quotient_at_most(a: Int, d: Int, m: Int) -> bool {
    pearlite! {
        proof_assert!(d * (m + 1) == d * m + d);
        lemma_div_upper(a, d, m);
        lemma_div_lower(a, d, 0);
        true
    }
}

/// `(u * d) / d == u`.
#[logic]
#[requires(d > 0 && u >= 0)]
#[ensures(result && (u * d) / d == u)]
pub(crate) fn exact_quotient(u: Int, d: Int) -> bool {
    pearlite! {
        lemma_div_unique(u * d, d, u, 0);
        true
    }
}

/// Adding to a dividend adds the floor of what was added, or one more, with
/// the quotients non-negative: see [`lemma_floor_step`].
#[logic]
#[requires(d > 0 && x >= 0 && y >= 0)]
#[ensures(result
    && (x + y) / d - x / d >= y / d && (x + y) / d - x / d <= y / d + 1
    && x / d >= 0 && y / d >= 0)]
pub(crate) fn floor_step(x: Int, y: Int, d: Int) -> bool {
    pearlite! {
        lemma_floor_step(x, y, d);
        lemma_div_lower(x, d, 0);
        lemma_div_lower(y, d, 0);
        true
    }
}

/// A larger dividend never rounds to less.
#[logic]
#[requires(d > 0 && 0 <= n1 && n1 <= n2)]
#[ensures(round_div(n1, d, rounding) <= round_div(n2, d, rounding))]
pub(crate) fn lemma_round_div_mono(n1: Int, n2: Int, d: Int, rounding: Rounding) {
    pearlite! {
        proof_assert!(n1 == d * (n1 / d) + n1 % d && 0 <= n1 % d && n1 % d < d);
        proof_assert!(n2 == d * (n2 / d) + n2 % d && 0 <= n2 % d && n2 % d < d);
        proof_assert!(n1 / d >= 0);
        lemma_div_lower(n2, d, n1 / d);
        // Rounding up: with equal quotients, a remainder of `n1` is one of `n2`.
        proof_assert!(n2 / d == n1 / d ==> n2 % d >= n1 % d);
        proof_assert!(ceil_div(n1, d) <= ceil_div(n2, d));
        // Rounding half up is a floor of `2n + d` over `2d`.
        proof_assert!(
            2 * n1 + d == (2 * d) * ((2 * n1 + d) / (2 * d)) + (2 * n1 + d) % (2 * d)
                && 0 <= (2 * n1 + d) % (2 * d)
        );
        proof_assert!((2 * n1 + d) / (2 * d) >= 0);
        lemma_div_lower(2 * n2 + d, 2 * d, (2 * n1 + d) / (2 * d))
    }
}

/// Adding to a dividend adds the floor of what was added, or one more:
/// `floor((x + y) / d) - floor(x / d)` is `floor(y / d)` or `floor(y / d) + 1`.
#[logic]
#[requires(d > 0 && x >= 0 && y >= 0)]
#[ensures((x + y) / d - x / d >= y / d)]
#[ensures((x + y) / d - x / d <= y / d + 1)]
pub(crate) fn lemma_floor_step(x: Int, y: Int, d: Int) {
    pearlite! {
        proof_assert!(x == d * (x / d) + x % d && 0 <= x % d && x % d < d);
        proof_assert!(y == d * (y / d) + y % d && 0 <= y % d && y % d < d);
        proof_assert!(x / d >= 0 && y / d >= 0);
        proof_assert!(x + y == d * (x / d + y / d) + (x % d + y % d));
        if x % d + y % d < d {
            lemma_div_unique(x + y, d, x / d + y / d, x % d + y % d)
        } else {
            proof_assert!(x + y == d * (x / d + y / d + 1) + (x % d + y % d - d));
            lemma_div_unique(x + y, d, x / d + y / d + 1, x % d + y % d - d)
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
