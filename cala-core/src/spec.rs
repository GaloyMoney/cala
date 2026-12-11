//! Specifications and lemmas for the Creusot proofs. This module exists only
//! under `cfg(creusot)`: a normal build never sees it, and nothing here is
//! executable. See `VERIFICATION.md`.

use creusot_std::{logic::Int, macros::*};

use cala_units::spec::{
    aligned, lemma_aligned_value, lemma_pow10_pos, lemma_scale_cmp, max_int, pow10_spec, v38,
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
/// exactly when `FixedPoint::checked_add` succeeds (`lemma_add_overflows`).
#[logic(open)]
pub fn step_ok(va: Int, ea: Int, vb: Int, eb: Int) -> bool {
    pearlite! {
        rep(va, max_int(ea, eb)) && rep(vb, max_int(ea, eb)) && rep(va + vb, max_int(ea, eb))
    }
}

/// The value38 of a sign and a stored magnitude `units / 10^e`, as
/// `FixedPoint::value38` reads it.
#[logic(open)]
pub fn signed(negative: bool, units: Int, e: Int) -> Int {
    pearlite! { if negative { -v38(units, e) } else { v38(units, e) } }
}

/// The aligned units of `units / 10^e` fit exactly when its value is
/// representable at the finer exponent of `e` and `eo`.
#[logic]
#[requires(0 <= e && e <= 38 && 0 <= eo && eo <= 38 && units >= 0)]
#[ensures(rep(v38(units, e), max_int(e, eo)) == (aligned(units, e, eo) <= u128::MAX@))]
#[ensures(v38(units, e) >= 0 && aligned(units, e, eo) >= 0)]
#[ensures(pow10_spec(38 - max_int(e, eo)) >= 1)]
#[ensures(aligned(units, e, eo) * pow10_spec(38 - max_int(e, eo)) == v38(units, e))]
pub fn lemma_rep_aligned(units: Int, e: Int, eo: Int) {
    pearlite! {
        lemma_aligned_value(units, e, eo);
        lemma_pow10_pos(max_int(e, eo) - e);
        lemma_pow10_pos(38 - e);
        lemma_scale_cmp(aligned(units, e, eo), u128::MAX@, pow10_spec(38 - max_int(e, eo)))
    }
}

/// `add_overflows` of `cala-units` is exactly the failure of `step_ok`.
#[logic]
#[requires(0 <= ae && ae <= 38 && 0 <= be && be <= 38 && au >= 0 && bu >= 0)]
#[ensures(cala_units::add_overflows(na, aligned(au, ae, be), nb, aligned(bu, be, ae))
    == !step_ok(signed(na, au, ae), ae, signed(nb, bu, be), be))]
pub fn lemma_add_overflows(na: bool, au: Int, ae: Int, nb: bool, bu: Int, be: Int) {
    pearlite! {
        lemma_rep_aligned(au, ae, be);
        lemma_rep_aligned(bu, be, ae);
        proof_assert!(max_int(be, ae) == max_int(ae, be));
        lemma_scale_cmp(
            aligned(au, ae, be) + aligned(bu, be, ae),
            u128::MAX@,
            pow10_spec(38 - max_int(ae, be)),
        );
        lemma_scale_cmp(
            aligned(au, ae, be) - aligned(bu, be, ae),
            u128::MAX@,
            pow10_spec(38 - max_int(ae, be)),
        );
        lemma_scale_cmp(
            aligned(bu, be, ae) - aligned(au, ae, be),
            u128::MAX@,
            pow10_spec(38 - max_int(ae, be)),
        );
        proof_assert!(
            (aligned(au, ae, be) + aligned(bu, be, ae)) * pow10_spec(38 - max_int(ae, be))
                == v38(au, ae) + v38(bu, be)
        );
        proof_assert!(
            (aligned(au, ae, be) - aligned(bu, be, ae)) * pow10_spec(38 - max_int(ae, be))
                == v38(au, ae) - v38(bu, be)
        );
        proof_assert!(
            (aligned(bu, be, ae) - aligned(au, ae, be)) * pow10_spec(38 - max_int(ae, be))
                == v38(bu, be) - v38(au, ae)
        )
    }
}
