//! Specifications and lemmas for the Creusot proofs. This module exists only
//! under `cfg(creusot)`: a normal build never sees it, and nothing here is
//! executable. See `VERIFICATION.md`.

use creusot_std::{logic::Int, macros::*};

use cala_money::{
    Decimal, SignedDecimal,
    spec::{lemma_pow10_add, lemma_pow10_pos, lemma_scale_cmp, max_int, pow10_spec},
};

/// A value, multiplied by `10^38`, is representable at exponent `e`: its
/// magnitude at that exponent fits in 128 bits,
/// `|v38| <= u128::MAX * 10^(38 - e)`.
#[logic(open)]
pub fn rep(v38: Int, e: Int) -> bool {
    pearlite! {
        -(u128::MAX@ * pow10_spec(38 - e)) <= v38 && v38 <= u128::MAX@ * pow10_spec(38 - e)
    }
}

/// The sum of `a` (at exponent `ea`) and `b` (at exponent `eb`) fits: both
/// operands and the result are representable at the finer exponent. This is
/// exactly when `SignedDecimal::checked_add` succeeds (`lemma_add_overflows`).
#[logic(open)]
pub fn step_ok(va: Int, ea: Int, vb: Int, eb: Int) -> bool {
    pearlite! {
        rep(va, max_int(ea, eb)) && rep(vb, max_int(ea, eb)) && rep(va + vb, max_int(ea, eb))
    }
}

/// The value38 of a sign and a magnitude, as `SignedDecimal::value38` reads it.
#[logic(open)]
pub fn signed(negative: bool, magnitude: Decimal) -> Int {
    pearlite! { if negative { -magnitude.value38() } else { magnitude.value38() } }
}

/// The aligned units of `x` fit exactly when its value is representable at the
/// finer exponent of `x` and `y`.
#[logic]
#[requires(x.exponent_log() <= 38 && y.exponent_log() <= 38)]
#[ensures(rep(x.value38(), x.max_exponent(y)) == (x.aligned_units(y) <= u128::MAX@))]
#[ensures(x.value38() >= 0 && x.aligned_units(y) >= 0)]
#[ensures(pow10_spec(38 - x.max_exponent(y)) >= 1)]
#[ensures(x.aligned_units(y) * pow10_spec(38 - x.max_exponent(y)) == x.value38())]
pub fn lemma_rep_aligned(x: Decimal, y: Decimal) {
    pearlite! {
        x.lemma_aligned_value(y);
        lemma_pow10_pos(x.max_exponent(y) - x.exponent_log());
        lemma_scale_cmp(
            x.aligned_units(y),
            u128::MAX@,
            pow10_spec(38 - x.max_exponent(y)),
        )
    }
}

/// A magnitude is representable at a finer exponent `e` exactly when its units,
/// widened to `e`, fit in 128 bits.
#[logic]
#[requires(x.exponent_log() <= e && e <= 38)]
#[ensures(rep(x.value38(), e)
    == (x.units_log() * pow10_spec(e - x.exponent_log()) <= u128::MAX@))]
pub fn lemma_rep_at(x: Decimal, e: Int) {
    pearlite! {
        lemma_pow10_add(e - x.exponent_log(), 38 - e);
        lemma_pow10_pos(e - x.exponent_log());
        lemma_pow10_pos(38 - e);
        proof_assert!(
            x.value38()
                == (x.units_log() * pow10_spec(e - x.exponent_log())) * pow10_spec(38 - e)
        );
        lemma_scale_cmp(
            x.units_log() * pow10_spec(e - x.exponent_log()),
            u128::MAX@,
            pow10_spec(38 - e),
        )
    }
}

/// Every magnitude is representable at its own exponent.
#[logic]
#[requires(x.exponent_log() <= 38)]
#[ensures(rep(x.value38(), x.exponent_log()))]
pub fn lemma_rep_self(x: Decimal) {
    lemma_rep_at(x, x.exponent_log())
}

/// `SignedDecimal::add_overflows` is exactly the failure of `step_ok`.
#[logic]
#[requires(a.exponent_log() <= 38 && b.exponent_log() <= 38)]
#[ensures(SignedDecimal::add_overflows(na, a, nb, b)
    == !step_ok(signed(na, a), a.exponent_log(), signed(nb, b), b.exponent_log()))]
pub fn lemma_add_overflows(na: bool, a: Decimal, nb: bool, b: Decimal) {
    pearlite! {
        lemma_rep_aligned(a, b);
        lemma_rep_aligned(b, a);
        proof_assert!(b.max_exponent(a) == a.max_exponent(b));
        lemma_scale_cmp(
            a.aligned_units(b) + b.aligned_units(a),
            u128::MAX@,
            pow10_spec(38 - a.max_exponent(b)),
        );
        lemma_scale_cmp(
            a.aligned_units(b) - b.aligned_units(a),
            u128::MAX@,
            pow10_spec(38 - a.max_exponent(b)),
        );
        lemma_scale_cmp(
            b.aligned_units(a) - a.aligned_units(b),
            u128::MAX@,
            pow10_spec(38 - a.max_exponent(b)),
        );
        proof_assert!(
            (a.aligned_units(b) + b.aligned_units(a)) * pow10_spec(38 - a.max_exponent(b))
                == a.value38() + b.value38()
        );
        proof_assert!(
            (a.aligned_units(b) - b.aligned_units(a)) * pow10_spec(38 - a.max_exponent(b))
                == a.value38() - b.value38()
        );
        proof_assert!(
            (b.aligned_units(a) - a.aligned_units(b)) * pow10_spec(38 - a.max_exponent(b))
                == b.value38() - a.value38()
        )
    }
}
