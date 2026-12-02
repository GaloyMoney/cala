//! Kani harnesses, one per property clause (see `verification/REPORT.md`).
//!
//! Kani has no unbounded integers. "Math" results are therefore stated with the
//! standard library's `overflowing_*` operations, whose second component is exactly
//! "the math result does not fit", or with inequalities that cannot overflow.
//! Every harness also checks P1 for the calls it makes: Kani reports any panic,
//! arithmetic overflow, division by zero or out-of-bounds index as a failure.

use crate::raw::*;

/// Maximum slice length for P6. Kani cannot prove properties of loops for
/// unbounded lengths.
const MAX_ENTRIES: usize = 4;

fn any_direction() -> Direction {
    if kani::any::<bool>() {
        Direction::Debit
    } else {
        Direction::Credit
    }
}

fn any_rounding() -> Rounding {
    if kani::any::<bool>() {
        Rounding::Down
    } else {
        Rounding::Up
    }
}

fn any_entry() -> RawEntry {
    RawEntry {
        direction: any_direction(),
        units: kani::any(),
    }
}

// ---------------------------------------------------------------- P2: add / sub

#[kani::proof]
fn p2_checked_add_exact() {
    let a: u128 = kani::any();
    let b: u128 = kani::any();
    let (sum, overflow) = a.overflowing_add(b);
    match checked_add(a, b) {
        Some(s) => {
            assert!(!overflow);
            assert!(s == sum);
        }
        None => assert!(overflow),
    }
}

/// X1: the P1/P2 harness against the standard-library version.
#[kani::proof]
fn x1_checked_add_std_exact() {
    let a: u128 = kani::any();
    let b: u128 = kani::any();
    let (sum, overflow) = a.overflowing_add(b);
    match crate::checked_add_std(a, b) {
        Some(s) => {
            assert!(!overflow);
            assert!(s == sum);
        }
        None => assert!(overflow),
    }
    assert!(crate::checked_add_std(a, b) == checked_add(a, b));
}

#[kani::proof]
fn p2_checked_sub_exact() {
    let a: u128 = kani::any();
    let b: u128 = kani::any();
    match checked_sub(a, b) {
        Some(d) => {
            assert!(b <= a);
            assert!(d + b == a);
        }
        None => assert!(b > a),
    }
}

#[kani::proof]
fn p2_add_then_sub_round_trips() {
    let a: u128 = kani::any();
    let b: u128 = kani::any();
    if let Some(s) = checked_add(a, b) {
        assert!(checked_sub(s, b) == Some(a));
    }
}

// ---------------------------------------------------------------- P3: pow10

/// The table starts at 1 and each entry is ten times the previous one, so
/// `pow10(k) = 10^k` by induction on `k`.
#[kani::proof]
fn p3_pow10_is_ten_times_previous() {
    assert!(pow10(0) == Some(1));
    let k: u8 = kani::any();
    kani::assume(k >= 1 && k <= MAX_DIGITS);
    match (pow10(k), pow10(k - 1)) {
        (Some(p), Some(q)) => assert!(p == q * 10),
        _ => panic!("pow10 is None for k <= 38"),
    }
}

#[kani::proof]
fn p3_pow10_none_above_38() {
    let k: u8 = kani::any();
    assert!(pow10(k).is_none() == (k > MAX_DIGITS));
}

// ---------------------------------------------------------------- P4: widen / narrow

/// P4 harnesses for one concrete `k` each, with the symbolic operand of `narrow`
/// restricted to at most `$max` and that of `widen` to at most `$wmax`. With a
/// fully symbolic `u128` operand every harness exceeded the 10-minute limit even
/// for a concrete `k` (see the report), so the operand width is reduced; only the
/// stated range is covered. `widen` is the harder one: its overflow guard divides
/// `u128::MAX` by the symbolic operand.
macro_rules! p4_harnesses {
    ($family:ident, $max:expr, $wmax:expr; $($name:ident = $k:literal),* $(,)?) => {
        mod $family {
        use super::*;
        $(
            mod $name {
                use super::*;

                #[kani::proof]
                fn narrow_reconstructs() {
                    let x: u128 = kani::any();
                    kani::assume(x <= $max);
                    let p = match pow10($k) {
                        Some(p) => p,
                        None => panic!("k <= 38"),
                    };
                    match narrow(x, $k) {
                        Some((w, r)) => {
                            assert!(r < p);
                            // Cannot overflow: the result is x.
                            assert!(w * p + r == x);
                        }
                        None => panic!("narrow is None for k <= 38"),
                    }
                }

                #[kani::proof]
                fn widen_exact() {
                    let w: u128 = kani::any();
                    kani::assume(w <= $wmax);
                    let p = match pow10($k) {
                        Some(p) => p,
                        None => panic!("k <= 38"),
                    };
                    let (product, overflow) = w.overflowing_mul(p);
                    match widen(w, $k) {
                        Some(x) => {
                            assert!(!overflow);
                            assert!(x == product);
                            assert!(narrow(x, $k) == Some((w, 0)));
                        }
                        None => assert!(overflow),
                    }
                }

                #[kani::proof]
                fn narrow_exact_agrees() {
                    let x: u128 = kani::any();
                    kani::assume(x <= $max);
                    match narrow(x, $k) {
                        Some((w, 0)) => assert!(narrow_exact(x, $k) == Some(w)),
                        Some(_) => assert!(narrow_exact(x, $k).is_none()),
                        None => panic!("narrow is None for k <= 38"),
                    }
                }
            }
        )*
        }
    };
}

p4_harnesses!(
    p4_x32, u32::MAX as u128, u8::MAX as u128;
    p4_k00 = 0, p4_k01 = 1, p4_k02 = 2, p4_k03 = 3, p4_k04 = 4, p4_k05 = 5,
    p4_k06 = 6, p4_k07 = 7, p4_k08 = 8, p4_k09 = 9, p4_k10 = 10, p4_k11 = 11,
    p4_k12 = 12, p4_k13 = 13, p4_k14 = 14, p4_k15 = 15, p4_k16 = 16, p4_k17 = 17,
    p4_k18 = 18, p4_k19 = 19, p4_k20 = 20, p4_k21 = 21, p4_k22 = 22, p4_k23 = 23,
    p4_k24 = 24, p4_k25 = 25, p4_k26 = 26, p4_k27 = 27, p4_k28 = 28, p4_k29 = 29,
    p4_k30 = 30, p4_k31 = 31, p4_k32 = 32, p4_k33 = 33, p4_k34 = 34, p4_k35 = 35,
    p4_k36 = 36, p4_k37 = 37, p4_k38 = 38,
);

#[kani::proof]
fn p4_none_above_38() {
    let x: u128 = kani::any();
    let k: u8 = kani::any();
    kani::assume(k > MAX_DIGITS);
    assert!(narrow(x, k).is_none());
    assert!(narrow_exact(x, k).is_none());
    assert!(widen(x, k).is_none());
}

// ---------------------------------------------------------------- P5: net

#[kani::proof]
fn p5_net_exact() {
    let d: u128 = kani::any();
    let c: u128 = kani::any();
    let result = net(d, c);
    if c >= d {
        let m = c - d;
        match result {
            Some(n) => {
                assert!(n >= 0);
                assert!(n as u128 == m);
            }
            None => assert!(m > i128::MAX as u128),
        }
    } else {
        let m = d - c;
        match result {
            Some(n) => {
                assert!(n < 0);
                assert!(n.unsigned_abs() == m);
            }
            None => assert!(m > i128::MIN.unsigned_abs()),
        }
    }
}

// ---------------------------------------------------------------- P6: totals

/// Reference sums: units are non-negative, so a sum overflows exactly when some
/// prefix sum overflows.
fn reference_totals(entries: &[RawEntry]) -> ((u128, bool), (u128, bool)) {
    let mut debits = (0u128, false);
    let mut credits = (0u128, false);
    let mut i = 0;
    while i < entries.len() {
        let e = entries[i];
        match e.direction {
            Direction::Debit => {
                let (s, o) = debits.0.overflowing_add(e.units);
                debits = (s, debits.1 || o);
            }
            Direction::Credit => {
                let (s, o) = credits.0.overflowing_add(e.units);
                credits = (s, credits.1 || o);
            }
        }
        i += 1;
    }
    (debits, credits)
}

#[kani::proof]
#[kani::unwind(6)]
fn p6_totals_and_balance_bounded() {
    let entries: [RawEntry; MAX_ENTRIES] = [any_entry(), any_entry(), any_entry(), any_entry()];
    let len: usize = kani::any();
    kani::assume(len <= MAX_ENTRIES);
    let slice = &entries[..len];
    let ((d, d_overflow), (c, c_overflow)) = reference_totals(slice);
    match totals(slice) {
        Some((td, tc)) => {
            assert!(!d_overflow && !c_overflow);
            assert!(td == d && tc == c);
        }
        None => assert!(d_overflow || c_overflow),
    }
    let fits = !d_overflow && !c_overflow;
    assert!((is_balanced(slice) == Some(true)) == (fits && d == c));
    assert!(is_balanced(slice).is_none() == !fits);
}

// ---------------------------------------------------------------- P7: mul_div_64

/// P7 harnesses with every operand restricted to at most `$max`; the function
/// still computes on `u64`/`u128`. With full 64-bit operands (`p7_full`, behind
/// the `full-width` feature) every harness exceeds the 10-minute limit, so the
/// default run covers only the reduced widths instantiated below.
macro_rules! p7_reduced {
    ($name:ident, $max:expr) => {
        mod $name {
            use super::*;

            fn operands() -> (u64, u64, u64) {
                let v: u64 = kani::any();
                let n: u64 = kani::any();
                let den: u64 = kani::any();
                kani::assume(v <= $max && n <= $max && den <= $max);
                (v, n, den)
            }

            #[kani::proof]
            fn down_is_floor() {
                let (v, n, den) = operands();
                let product = v as u128 * n as u128;
                let den128 = den as u128;
                match mul_div_64(v, n, den, Rounding::Down) {
                    Some(q) => {
                        assert!(den != 0);
                        let q = q as u128;
                        // q * den <= v * n < (q + 1) * den; no overflow: both
                        // factors < 2^64.
                        assert!(q * den128 <= product);
                        assert!(product < q * den128 + den128);
                    }
                    // floor(v * n / den) >= 2^64  <=>  v * n >= den * 2^64.
                    None => assert!(den == 0 || product >= den128 << 64),
                }
            }

            #[kani::proof]
            fn up_is_ceiling() {
                let (v, n, den) = operands();
                let product = v as u128 * n as u128;
                let den128 = den as u128;
                match mul_div_64(v, n, den, Rounding::Up) {
                    Some(q) => {
                        assert!(den != 0);
                        let q = q as u128;
                        // (q - 1) * den < v * n <= q * den
                        assert!(product <= q * den128);
                        assert!(q * den128 < product + den128);
                    }
                    // ceil(v * n / den) > 2^64 - 1  <=>  v * n > den * (2^64 - 1).
                    None => assert!(den == 0 || product > den128 * u64::MAX as u128),
                }
            }

            #[kani::proof]
            fn split_conserves() {
                let (v, n, den) = operands();
                kani::assume(den != 0 && n <= den);
                match (
                    mul_div_64(v, n, den, Rounding::Up),
                    mul_div_64(v, den - n, den, Rounding::Down),
                ) {
                    (Some(up), Some(down)) => assert!(up as u128 + down as u128 == v as u128),
                    _ => panic!("both parts fit in u64 when n <= den"),
                }
            }
        }
    };
}

p7_reduced!(p7_u4, 15);

/// Wider harnesses, slow or known to exceed the 10-minute limit (see the report).
/// Run with `make -C verification verify-kani-full-width`.
#[cfg(feature = "full-width")]
mod full_width {
    use super::*;

    p7_reduced!(p7_u8, u8::MAX as u64);
    p7_reduced!(p7_full, u64::MAX);
    p4_harnesses!(p4_full, u128::MAX, u128::MAX; p4_k13 = 13);
}

// ---------------------------------------------------------------- P8: mul_div (stretch)

/// P8 harnesses, behind the `p8` feature (`make -C verification verify-kani-p8`).
/// `div_wide` runs a fixed 128-iteration loop over `u128`, so every harness
/// unrolls 128 rounds of 128-bit shifts, compares and subtractions.
#[cfg(feature = "p8")]
mod p8 {
    use super::*;

    /// P1 for the P8 functions on fully symbolic inputs.
    #[kani::proof]
    #[kani::unwind(129)]
    fn no_panics() {
        let _ = mul_wide(kani::any(), kani::any());
        let _ = div_wide(kani::any(), kani::any(), kani::any());
        let _ = mul_div(kani::any(), kani::any(), kani::any(), any_rounding());
    }

    /// `mul_wide` is exact: `high * 2^128 + low = a * b`, checked for operands
    /// that fit in 64 bits (so the product fits in a `u128`).
    #[kani::proof]
    fn mul_wide_exact_u64() {
        let a: u128 = kani::any();
        let b: u128 = kani::any();
        kani::assume(a <= u64::MAX as u128 && b <= u64::MAX as u128);
        assert!(mul_wide(a, b) == (0, a * b));
    }

    /// P7 for `mul_div` on operands of at most 4 bits, by agreement with
    /// `mul_div_64` (proved above for the same widths).
    #[kani::proof]
    #[kani::unwind(129)]
    fn agrees_with_mul_div_64_u4() {
        let v: u64 = kani::any();
        let n: u64 = kani::any();
        let den: u64 = kani::any();
        kani::assume(v <= 15 && n <= 15 && den <= 15);
        let rounding = any_rounding();
        let wide = mul_div(v as u128, n as u128, den as u128, rounding);
        match mul_div_64(v, n, den, rounding) {
            Some(q) => assert!(wide == Some(q as u128)),
            None => assert!(wide.is_none()),
        }
    }
}

// ---------------------------------------------------------------- P1: no panics

/// P1 for every function on fully symbolic inputs (`totals` and `is_balanced` for
/// slices of up to `MAX_ENTRIES`). Kani fails the harness on any panic, overflow,
/// division by zero or out-of-bounds access inside the calls.
#[kani::proof]
#[kani::unwind(6)]
fn p1_no_panics() {
    let a: u128 = kani::any();
    let b: u128 = kani::any();
    let k: u8 = kani::any();
    let _ = pow10(k);
    let _ = checked_add(a, b);
    let _ = checked_sub(a, b);
    let _ = net(a, b);
    let _ = widen(a, k);
    let _ = narrow(a, k);
    let _ = narrow_exact(a, k);
    let entries: [RawEntry; MAX_ENTRIES] = [any_entry(), any_entry(), any_entry(), any_entry()];
    let len: usize = kani::any();
    kani::assume(len <= MAX_ENTRIES);
    let _ = totals(&entries[..len]);
    let _ = is_balanced(&entries[..len]);
    let _ = mul_div_64(kani::any(), kani::any(), kani::any(), any_rounding());
}
