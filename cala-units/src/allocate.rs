//! Allocation: dividing an amount among weights so that nothing is lost.
//!
//! With `W` the sum of the weights, the exact share of weight `w` is
//! `a * w / W`. Every part is at least its share rounded down, and the parts
//! add up to the amount exactly. [`Leftover`] says where the units go that
//! rounding down leaves over:
//!
//! - [`Leftover::Spread`]: the parts are the differences of running totals.
//!   With `C(i)` the sum of the first `i` weights, part `i` is
//!   `floor(a * C(i + 1) / W) - floor(a * C(i) / W)`. The differences
//!   telescope, and each part is its share rounded down or up.
//! - [`Leftover::ToLast`]: every part is its share rounded down, except the
//!   part of the last weight that is not zero, which takes the rest.

use crate::{
    AllocateRejection, DivisionByZero, FixedPoint, Overflow, Quantity, Scale, Unit, Unsigned, raw,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{
    logic::{Int, Seq},
    macros::*,
};

/// Where an allocation puts the units that are left once every part has its
/// exact share rounded down. There are fewer such units than there are
/// weights that are not zero.
///
/// `100` among the weights `[1, 1, 1, 1, 1, 1]`:
///
/// | | parts |
/// |---|---|
/// | `Spread` | `16, 17, 17, 16, 17, 17` |
/// | `ToLast` | `16, 16, 16, 16, 16, 20` |
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash))]
pub enum Leftover {
    /// Over the parts, one unit at a time: every part is its exact share
    /// rounded down or up, so no part is a whole unit away from it.
    Spread,
    /// To the part of the last weight that is not zero: every other part is
    /// its exact share rounded down. Equal weights give equal parts and one
    /// balancing part, as in a schedule of level instalments.
    ToLast,
}

/// The sum of the weights.
#[cfg(creusot)]
#[logic(open)]
#[variant(weights.len())]
pub fn total_weight(weights: Seq<u128>) -> Int {
    pearlite! {
        if weights.len() <= 0 {
            0
        } else {
            total_weight(weights.subsequence(0, weights.len() - 1))
                + weights[weights.len() - 1]@
        }
    }
}

/// The sum of the counts of the parts.
#[cfg(creusot)]
#[logic(open)]
#[variant(parts.len())]
pub fn sum_units<U: Unit, Sc: Scale>(parts: Seq<Quantity<U, FixedPoint<Sc, Unsigned>>>) -> Int {
    pearlite! {
        if parts.len() <= 0 {
            0
        } else {
            sum_units(parts.subsequence(0, parts.len() - 1))
                + parts[parts.len() - 1].number_log().unscaled_log()
        }
    }
}

/// The exact share of weight `i` before rounding down: `a * C(i) / W`, with
/// `C(i)` the sum of the first `i` weights.
#[cfg(creusot)]
#[logic(open)]
pub fn running_share(units: Int, weights: Seq<u128>, i: Int) -> Int {
    pearlite! { (units * total_weight(weights.subsequence(0, i))) / total_weight(weights) }
}

/// Whether weight `i` is the last one that is not zero: the weights before it
/// sum to less than the total, and with it to the total.
#[cfg(creusot)]
#[logic(open)]
pub fn is_last_weight(weights: Seq<u128>, i: Int) -> bool {
    pearlite! {
        total_weight(weights.subsequence(0, i)) < total_weight(weights)
            && total_weight(weights.subsequence(0, i + 1)) == total_weight(weights)
    }
}

/// Appending a weight adds it to the total.
#[cfg(creusot)]
#[logic]
#[ensures(total_weight(weights.snoc(weight)) == total_weight(weights) + weight@)]
pub fn lemma_total_snoc(weights: Seq<u128>, weight: u128) {
    proof_assert!(weights.snoc(weight).subsequence(0, weights.len()) == weights);
    proof_assert!(weights.snoc(weight)[weights.len()] == weight);
}

/// Appending a part adds its units to the sum.
#[cfg(creusot)]
#[logic]
#[ensures(sum_units(parts.snoc(part)) == sum_units(parts) + part.number_log().unscaled_log())]
pub fn lemma_sum_snoc<U: Unit, Sc: Scale>(
    parts: Seq<Quantity<U, FixedPoint<Sc, Unsigned>>>,
    part: Quantity<U, FixedPoint<Sc, Unsigned>>,
) {
    proof_assert!(parts.snoc(part).subsequence(0, parts.len()) == parts);
    proof_assert!(parts.snoc(part)[parts.len()] == part);
}

/// The total of a prefix is between zero and the total of the whole.
#[cfg(creusot)]
#[logic]
#[requires(0 <= i && i <= weights.len())]
#[ensures(0 <= total_weight(weights.subsequence(0, i)))]
#[ensures(total_weight(weights.subsequence(0, i)) <= total_weight(weights))]
#[variant(weights.len() - i)]
pub fn lemma_total_prefix(weights: Seq<u128>, i: Int) {
    pearlite! {
        lemma_total_nonneg(weights.subsequence(0, i));
        if i < weights.len() {
            lemma_total_prefix(weights, i + 1);
            lemma_total_snoc(weights.subsequence(0, i), weights[i]);
            proof_assert!(
                weights.subsequence(0, i + 1) == weights.subsequence(0, i).snoc(weights[i])
            )
        } else {
            proof_assert!(weights.subsequence(0, i) == weights)
        }
    }
}

/// A total is never negative.
#[cfg(creusot)]
#[logic]
#[ensures(0 <= total_weight(weights))]
#[variant(weights.len())]
pub fn lemma_total_nonneg(weights: Seq<u128>) {
    pearlite! {
        if weights.len() > 0 {
            lemma_total_nonneg(weights.subsequence(0, weights.len() - 1))
        }
    }
}

/// The sum of the weights. `None` exactly when it does not fit.
#[cfg_attr(creusot, ensures(match result {
    Some(total) => total@ == total_weight(weights@),
    None => total_weight(weights@) > u128::MAX@,
}))]
// The `match` is written out, as in `raw`.
#[allow(clippy::question_mark)]
fn sum_weights(weights: &[u128]) -> Option<u128> {
    let mut total: u128 = 0;
    let mut i: usize = 0;
    #[cfg_attr(creusot, invariant(i@ <= weights@.len()))]
    #[cfg_attr(creusot, invariant(total@ == total_weight(weights@.subsequence(0, i@))))]
    #[cfg_attr(creusot, variant(weights@.len() - i@))]
    while let Some(weight) = weights.get(i) {
        proof_assert!({
            lemma_total_snoc(weights@.subsequence(0, i@), *weight);
            lemma_total_prefix(weights@, i@ + 1);
            true
        });
        proof_assert!(
            weights@.subsequence(0, i@ + 1) == weights@.subsequence(0, i@).snoc(*weight)
        );
        total = match raw::checked_add(total, *weight) {
            Some(total) => total,
            None => return None,
        };
        i = i.saturating_add(1);
    }
    proof_assert!(weights@.subsequence(0, i@) == weights@);
    Some(total)
}

impl<U: Unit, Sc: Scale> Quantity<U, FixedPoint<Sc, Unsigned>> {
    /// Divides this quantity among `weights`, in proportion, losing nothing.
    ///
    /// On success there is one part for each weight, each in the unit and at
    /// the scale of `self`, the counts of the parts add up to the count of
    /// `self` exactly, and each part is at least its exact share
    /// `self * w / W` rounded down (`W` is the sum of the weights). A weight
    /// of zero gets nothing. The result depends on the order of the weights.
    ///
    /// `leftover` places the units that rounding down leaves over:
    ///
    /// - [`Leftover::Spread`]: part `i` is
    ///   `floor(self * C(i + 1) / W) - floor(self * C(i) / W)`, with `C(i)`
    ///   the sum of the first `i` weights, so each part is its exact share
    ///   rounded down or up.
    /// - [`Leftover::ToLast`]: each part is its exact share rounded down,
    ///   except the part of the last weight that is not zero, which is what
    ///   the others leave.
    ///
    /// Equal parts are equal weights: `amount.allocate(&[1; 6], leftover)`.
    ///
    /// `Overflow` exactly when the sum of the weights does not fit,
    /// `DivisionByZero` exactly when it is zero (in particular for no weights).
    #[cfg_attr(creusot, ensures(match result {
        Ok(parts) => parts@.len() == weights@.len()
            && sum_units(parts@) == self.number_log().unscaled_log()
            && (forall<j: Int> 0 <= j && j < weights@.len() ==>
                parts@[j].unit_log() == self.unit_log()
                && parts@[j].number_log().scale_log() == self.number_log().scale_log())
            && (forall<j: Int> 0 <= j && j < weights@.len() ==>
                (self.number_log().unscaled_log() * weights@[j]@) / total_weight(weights@)
                    <= parts@[j].number_log().unscaled_log())
            && match leftover {
                Leftover::Spread =>
                    (forall<j: Int> 0 <= j && j < weights@.len() ==>
                        parts@[j].number_log().unscaled_log()
                            == running_share(self.number_log().unscaled_log(), weights@, j + 1)
                                - running_share(self.number_log().unscaled_log(), weights@, j))
                    && (forall<j: Int> 0 <= j && j < weights@.len() ==>
                        parts@[j].number_log().unscaled_log()
                            <= (self.number_log().unscaled_log() * weights@[j]@)
                                / total_weight(weights@) + 1),
                Leftover::ToLast =>
                    forall<j: Int> 0 <= j && j < weights@.len()
                        && !is_last_weight(weights@, j) ==>
                        parts@[j].number_log().unscaled_log()
                            == (self.number_log().unscaled_log() * weights@[j]@)
                                / total_weight(weights@),
            },
        Err(AllocateRejection::Overflow(_)) => total_weight(weights@) > u128::MAX@,
        Err(AllocateRejection::DivisionByZero(_)) => total_weight(weights@) == 0,
    }))]
    pub fn allocate(
        self,
        weights: &[u128],
        leftover: Leftover,
    ) -> Result<Vec<Self>, AllocateRejection> {
        match leftover {
            Leftover::Spread => self.allocate_spread(weights),
            Leftover::ToLast => self.allocate_to_last(weights),
        }
    }

    /// [`Quantity::allocate`] with [`Leftover::Spread`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(parts) => parts@.len() == weights@.len()
            && sum_units(parts@) == self.number_log().unscaled_log()
            && (forall<j: Int> 0 <= j && j < weights@.len() ==>
                parts@[j].unit_log() == self.unit_log()
                && parts@[j].number_log().scale_log() == self.number_log().scale_log())
            && (forall<j: Int> 0 <= j && j < weights@.len() ==>
                parts@[j].number_log().unscaled_log()
                    == running_share(self.number_log().unscaled_log(), weights@, j + 1)
                        - running_share(self.number_log().unscaled_log(), weights@, j))
            && (forall<j: Int> 0 <= j && j < weights@.len() ==>
                (self.number_log().unscaled_log() * weights@[j]@) / total_weight(weights@)
                    <= parts@[j].number_log().unscaled_log()
                && parts@[j].number_log().unscaled_log()
                    <= (self.number_log().unscaled_log() * weights@[j]@) / total_weight(weights@) + 1),
        Err(AllocateRejection::Overflow(_)) => total_weight(weights@) > u128::MAX@,
        Err(AllocateRejection::DivisionByZero(_)) => total_weight(weights@) == 0,
    }))]
    fn allocate_spread(self, weights: &[u128]) -> Result<Vec<Self>, AllocateRejection> {
        let total = match sum_weights(weights) {
            Some(total) => total,
            None => return Err(AllocateRejection::Overflow(Overflow)),
        };
        if total == 0 {
            return Err(AllocateRejection::DivisionByZero(DivisionByZero));
        }
        let units = self.number().unscaled();
        let mut parts: Vec<Self> = Vec::new();
        // The sum of the weights so far, and the units handed out so far.
        let mut running: u128 = 0;
        let mut handed: u128 = 0;
        let mut i: usize = 0;
        proof_assert!(total@ == total_weight(weights@) && total@ > 0);
        proof_assert!(weights@.subsequence(0, 0) == Seq::empty());
        proof_assert!(total_weight(weights@.subsequence(0, 0)) == 0);
        proof_assert!(exact_quotient(0, total@));
        proof_assert!((0 * total@) / total@ == 0);
        proof_assert!(units@ * 0 == 0 * total@);
        proof_assert!(running_share(units@, weights@, 0) == 0);
        #[cfg_attr(creusot, invariant(i@ <= weights@.len() && parts@.len() == i@))]
        #[cfg_attr(creusot, invariant(running@ == total_weight(weights@.subsequence(0, i@))))]
        #[cfg_attr(creusot, invariant(handed@ == running_share(units@, weights@, i@)))]
        #[cfg_attr(creusot, invariant(sum_units(parts@) == handed@))]
        #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < i@ ==>
            parts@[j].unit_log() == self.unit_log()
            && parts@[j].number_log().scale_log() == self.number_log().scale_log()))]
        #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < i@ ==>
            parts@[j].number_log().unscaled_log()
                == running_share(units@, weights@, j + 1) - running_share(units@, weights@, j)))]
        #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < i@ ==>
            (units@ * weights@[j]@) / total@ <= parts@[j].number_log().unscaled_log()
            && parts@[j].number_log().unscaled_log() <= (units@ * weights@[j]@) / total@ + 1))]
        #[cfg_attr(creusot, variant(weights@.len() - i@))]
        while let Some(weight) = weights.get(i) {
            proof_assert!({
                lemma_total_snoc(weights@.subsequence(0, i@), *weight);
                lemma_total_prefix(weights@, i@ + 1);
                true
            });
            proof_assert!(
                weights@.subsequence(0, i@ + 1) == weights@.subsequence(0, i@).snoc(*weight)
            );
            proof_assert!(running@ + weight@ == total_weight(weights@.subsequence(0, i@ + 1)));
            proof_assert!(running@ + weight@ <= total@);
            let next = match raw::checked_add(running, *weight) {
                Some(next) => next,
                // Proved unreachable: a prefix sums to at most the total.
                None => {
                    proof_assert!(false);
                    return Err(AllocateRejection::Overflow(Overflow));
                }
            };
            proof_assert!(next@ == total_weight(weights@.subsequence(0, i@ + 1)));
            proof_assert!({
                lemma_mul_mono(next@, total@, units@);
                next@ * units@ <= total@ * units@
            });
            proof_assert!(units@ * next@ <= total@ * units@);
            proof_assert!(quotient_at_most(units@ * next@, total@, units@));
            proof_assert!((units@ * next@) / total@ <= units@);
            proof_assert!(units@ * next@ == units@ * running@ + units@ * weight@);
            proof_assert!(floor_step(units@ * running@, units@ * weight@, total@));
            proof_assert!(
                (units@ * running@ + units@ * weight@) / total@
                        - (units@ * running@) / total@
                        >= (units@ * weight@) / total@
                    && (units@ * running@ + units@ * weight@) / total@
                        - (units@ * running@) / total@
                        <= (units@ * weight@) / total@ + 1
                    && (units@ * weight@) / total@ >= 0
            );
            proof_assert!(handed@ == (units@ * running@) / total@);
            proof_assert!(
                (units@ * next@) / total@ - handed@ >= (units@ * weight@) / total@
                    && (units@ * next@) / total@ - handed@ <= (units@ * weight@) / total@ + 1
                    && (units@ * weight@) / total@ >= 0
            );
            let upto = match raw::mul_div(units, next, total, raw::Rounding::TowardZero) {
                Some(upto) => upto,
                // Proved unreachable: the running share is at most `units`.
                None => {
                    proof_assert!(false);
                    return Err(AllocateRejection::Overflow(Overflow));
                }
            };
            proof_assert!(upto@ == (units@ * next@) / total@);
            proof_assert!(upto@ == running_share(units@, weights@, i@ + 1));
            let part = match raw::checked_sub(upto, handed) {
                Some(part) => part,
                // Proved unreachable: the running share never decreases.
                None => {
                    proof_assert!(false);
                    return Err(AllocateRejection::Overflow(Overflow));
                }
            };
            proof_assert!(part@ <= units@);
            let piece = Quantity::pair(self.number().with_unscaled(part), self.unit());
            proof_assert!({
                lemma_sum_snoc(parts@, piece);
                sum_units(parts@.snoc(piece))
                    == sum_units(parts@) + piece.number_log().unscaled_log()
            });
            parts.push(piece);
            running = next;
            handed = upto;
            i = i.saturating_add(1);
        }
        proof_assert!(weights@.subsequence(0, i@) == weights@);
        proof_assert!(handed@ == (units@ * total@) / total@);
        proof_assert!(exact_quotient(units@, total@));
        proof_assert!((units@ * total@) / total@ == units@);
        proof_assert!(handed@ == units@);
        Ok(parts)
    }

    /// [`Quantity::allocate`] with [`Leftover::ToLast`].
    ///
    /// One pass: the last weight that is not zero is the one that brings the
    /// running sum of the weights to their total. Its part is what has not
    /// been handed out; every weight after it is zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(parts) => parts@.len() == weights@.len()
            && sum_units(parts@) == self.number_log().unscaled_log()
            && (forall<j: Int> 0 <= j && j < weights@.len() ==>
                parts@[j].unit_log() == self.unit_log()
                && parts@[j].number_log().scale_log() == self.number_log().scale_log())
            && (forall<j: Int> 0 <= j && j < weights@.len() ==>
                (self.number_log().unscaled_log() * weights@[j]@) / total_weight(weights@)
                    <= parts@[j].number_log().unscaled_log())
            && (forall<j: Int> 0 <= j && j < weights@.len() && !is_last_weight(weights@, j) ==>
                parts@[j].number_log().unscaled_log()
                    == (self.number_log().unscaled_log() * weights@[j]@) / total_weight(weights@)),
        Err(AllocateRejection::Overflow(_)) => total_weight(weights@) > u128::MAX@,
        Err(AllocateRejection::DivisionByZero(_)) => total_weight(weights@) == 0,
    }))]
    fn allocate_to_last(self, weights: &[u128]) -> Result<Vec<Self>, AllocateRejection> {
        let total = match sum_weights(weights) {
            Some(total) => total,
            None => return Err(AllocateRejection::Overflow(Overflow)),
        };
        if total == 0 {
            return Err(AllocateRejection::DivisionByZero(DivisionByZero));
        }
        let units = self.number().unscaled();
        let mut parts: Vec<Self> = Vec::new();
        // The sum of the weights so far, and the units handed out so far.
        let mut running: u128 = 0;
        let mut handed: u128 = 0;
        let mut i: usize = 0;
        proof_assert!(total@ == total_weight(weights@) && total@ > 0);
        proof_assert!(weights@.subsequence(0, 0) == Seq::empty());
        proof_assert!(total_weight(weights@.subsequence(0, 0)) == 0);
        proof_assert!(exact_quotient(0, total@));
        proof_assert!((0 * total@) / total@ == 0);
        proof_assert!(units@ * 0 == 0 * total@);
        #[cfg_attr(creusot, invariant(i@ <= weights@.len() && parts@.len() == i@))]
        #[cfg_attr(creusot, invariant(running@ == total_weight(weights@.subsequence(0, i@))))]
        #[cfg_attr(creusot, invariant(running@ <= total@))]
        #[cfg_attr(creusot, invariant(sum_units(parts@) == handed@))]
        #[cfg_attr(creusot, invariant(
            running@ < total@ ==> handed@ <= (units@ * running@) / total@))]
        #[cfg_attr(creusot, invariant(running@ == total@ ==> handed@ == units@))]
        #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < i@ ==>
            parts@[j].unit_log() == self.unit_log()
            && parts@[j].number_log().scale_log() == self.number_log().scale_log()))]
        #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < i@ ==>
            (units@ * weights@[j]@) / total@ <= parts@[j].number_log().unscaled_log()))]
        #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < i@
            && !is_last_weight(weights@, j) ==>
            parts@[j].number_log().unscaled_log() == (units@ * weights@[j]@) / total@))]
        #[cfg_attr(creusot, variant(weights@.len() - i@))]
        while let Some(weight) = weights.get(i) {
            proof_assert!({
                lemma_total_snoc(weights@.subsequence(0, i@), *weight);
                lemma_total_prefix(weights@, i@ + 1);
                true
            });
            proof_assert!(
                weights@.subsequence(0, i@ + 1) == weights@.subsequence(0, i@).snoc(*weight)
            );
            proof_assert!(running@ + weight@ == total_weight(weights@.subsequence(0, i@ + 1)));
            proof_assert!(running@ + weight@ <= total@);
            let next = match raw::checked_add(running, *weight) {
                Some(next) => next,
                // Proved unreachable: a prefix sums to at most the total.
                None => {
                    proof_assert!(false);
                    return Err(AllocateRejection::Overflow(Overflow));
                }
            };
            proof_assert!(next@ == total_weight(weights@.subsequence(0, i@ + 1)));
            // The share of this weight, rounded down, is at most `units`.
            proof_assert!({
                lemma_mul_mono(weight@, total@, units@);
                weight@ * units@ <= total@ * units@
            });
            proof_assert!(units@ * weight@ <= total@ * units@);
            proof_assert!(quotient_at_most(units@ * weight@, total@, units@));
            proof_assert!((units@ * weight@) / total@ <= units@);
            let floor = match raw::mul_div(units, *weight, total, raw::Rounding::TowardZero) {
                Some(floor) => floor,
                // Proved unreachable: the share is at most `units`.
                None => {
                    proof_assert!(false);
                    return Err(AllocateRejection::Overflow(Overflow));
                }
            };
            proof_assert!(floor@ == (units@ * weight@) / total@);
            // What the running totals give: the shares rounded down so far add
            // up to at most the running share, which is at most `units`.
            proof_assert!({
                lemma_mul_mono(running@, total@, units@);
                running@ * units@ <= total@ * units@
            });
            proof_assert!(units@ * running@ <= total@ * units@);
            proof_assert!(quotient_at_most(units@ * running@, total@, units@));
            proof_assert!((units@ * running@) / total@ <= units@);
            proof_assert!(handed@ <= units@);
            proof_assert!(units@ * next@ == units@ * running@ + units@ * weight@);
            proof_assert!(floor_step(units@ * running@, units@ * weight@, total@));
            proof_assert!((units@ * running@) / total@ + floor@ <= (units@ * next@) / total@);
            proof_assert!({
                lemma_mul_mono(next@, total@, units@);
                next@ * units@ <= total@ * units@
            });
            proof_assert!(units@ * next@ <= total@ * units@);
            proof_assert!(quotient_at_most(units@ * next@, total@, units@));
            proof_assert!((units@ * next@) / total@ <= units@);
            let part = if running < total && next == total {
                proof_assert!(is_last_weight(weights@, i@));
                proof_assert!(exact_quotient(units@, total@));
                proof_assert!((units@ * next@) / total@ == units@);
                match raw::checked_sub(units, handed) {
                    Some(rest) => {
                        proof_assert!(floor@ <= rest@);
                        rest
                    }
                    // Proved unreachable: no more than `units` is handed out.
                    None => {
                        proof_assert!(false);
                        return Err(AllocateRejection::Overflow(Overflow));
                    }
                }
            } else {
                proof_assert!(!is_last_weight(weights@, i@));
                floor
            };
            // After the last weight that is not zero, a share is zero.
            proof_assert!(running@ == total@ ==> weight@ == 0);
            proof_assert!(weight@ == 0 ==> units@ * weight@ == 0);
            proof_assert!(weight@ == 0 ==> floor@ == 0 / total@);
            proof_assert!(exact_quotient(0, total@));
            proof_assert!(0 * total@ == 0 && 0 / total@ == 0);
            proof_assert!(running@ == total@ ==> part@ == 0);
            proof_assert!(running@ < total@ && next@ < total@ ==>
                handed@ + part@ <= (units@ * next@) / total@);
            proof_assert!(next@ == total@ ==> handed@ + part@ == units@);
            proof_assert!(handed@ + part@ <= units@);
            let upto = match raw::checked_add(handed, part) {
                Some(upto) => upto,
                // Proved unreachable: no more than `units` is handed out.
                None => {
                    proof_assert!(false);
                    return Err(AllocateRejection::Overflow(Overflow));
                }
            };
            proof_assert!(part@ <= units@);
            let piece = Quantity::pair(self.number().with_unscaled(part), self.unit());
            proof_assert!({
                lemma_sum_snoc(parts@, piece);
                sum_units(parts@.snoc(piece))
                    == sum_units(parts@) + piece.number_log().unscaled_log()
            });
            parts.push(piece);
            running = next;
            handed = upto;
            i = i.saturating_add(1);
        }
        proof_assert!(weights@.subsequence(0, i@) == weights@);
        proof_assert!(running@ == total@);
        proof_assert!(handed@ == units@);
        Ok(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DecimalAt, Money, currencies::Usd};

    type Cents = Money<Usd>;

    fn units(parts: &[Cents]) -> Vec<u128> {
        parts.iter().map(|part| part.number().unscaled()).collect()
    }

    #[test]
    fn negative_scales_allocate_counts() {
        let thousands = Quantity::new(
            DecimalAt::<-3>::try_from_unscaled(10).unwrap(),
            crate::Percent,
        );
        let parts = thousands.allocate(&[1, 1, 1], Leftover::Spread).unwrap();
        let counts: Vec<u128> = parts.iter().map(|p| p.number().unscaled()).collect();
        assert_eq!(counts, [3, 3, 4]);
        assert_eq!(parts[2].number().scale(), -3);
    }

    #[test]
    fn the_parts_add_up() {
        let amount = Cents::from_minor(100);
        assert_eq!(
            units(&amount.allocate(&[1, 1, 1], Leftover::Spread).unwrap()),
            [33, 33, 34]
        );
        assert_eq!(
            units(&amount.allocate(&[1, 2], Leftover::Spread).unwrap()),
            [33, 67]
        );
        assert_eq!(
            units(&amount.allocate(&[7], Leftover::Spread).unwrap()),
            [100]
        );
        assert_eq!(
            units(&amount.allocate(&[0, 5, 0], Leftover::Spread).unwrap()),
            [0, 100, 0]
        );
        assert_eq!(
            units(&Cents::zero().allocate(&[3, 4], Leftover::Spread).unwrap()),
            [0, 0]
        );
        for amount in [0u128, 1, 2, 99, 100, 101, 1_000_003, u128::MAX] {
            for weights in [
                vec![1u128, 1, 1],
                vec![3, 1, 4, 1, 5, 9, 2, 6],
                vec![u128::MAX / 3, u128::MAX / 3, u128::MAX / 3],
                vec![0, 0, 1],
                vec![1, 1_000_000_000_000],
            ] {
                for leftover in [Leftover::Spread, Leftover::ToLast] {
                    let parts = Cents::from_minor(amount)
                        .allocate(&weights, leftover)
                        .unwrap();
                    assert_eq!(parts.len(), weights.len());
                    let mut sum = 0u128;
                    for part in &parts {
                        sum += part.number().unscaled();
                    }
                    assert_eq!(sum, amount, "{amount} over {weights:?}, {leftover:?}");
                }
            }
        }
    }

    #[test]
    fn each_part_is_its_share_rounded() {
        let amount = Cents::from_minor(1_000_003);
        let weights = [3u128, 1, 4, 1, 5, 9, 2, 6];
        let total: u128 = weights.iter().sum();
        let parts = amount.allocate(&weights, Leftover::Spread).unwrap();
        for (part, weight) in parts.iter().zip(weights) {
            let floor = amount.number().unscaled() * weight / total;
            let units = part.number().unscaled();
            assert!(units == floor || units == floor + 1);
        }
    }

    #[test]
    fn no_weight_is_rejected() {
        let amount = Cents::from_minor(100);
        for leftover in [Leftover::Spread, Leftover::ToLast] {
            assert!(matches!(
                amount.allocate(&[], leftover),
                Err(AllocateRejection::DivisionByZero(_))
            ));
            assert!(matches!(
                amount.allocate(&[0, 0], leftover),
                Err(AllocateRejection::DivisionByZero(_))
            ));
            assert!(matches!(
                amount.allocate(&[u128::MAX, 1], leftover),
                Err(AllocateRejection::Overflow(_))
            ));
        }
    }

    #[test]
    fn the_leftover_goes_where_it_is_sent() {
        let amount = Cents::from_minor(100);
        let spread = amount.allocate(&[1; 6], Leftover::Spread).unwrap();
        assert_eq!(units(&spread), [16, 17, 17, 16, 17, 17]);
        let to_last = amount.allocate(&[1; 6], Leftover::ToLast).unwrap();
        assert_eq!(units(&to_last), [16, 16, 16, 16, 16, 20]);
        // Nothing is left over: both give the same parts.
        for leftover in [Leftover::Spread, Leftover::ToLast] {
            let parts = Cents::from_minor(120).allocate(&[1; 6], leftover).unwrap();
            assert_eq!(units(&parts), [20; 6]);
        }
    }

    #[test]
    fn to_last_rounds_every_other_share_down() {
        let amount = Cents::from_minor(1_000_003);
        let weights = [3u128, 1, 4, 1, 5, 9, 2, 6];
        let total: u128 = weights.iter().sum();
        let parts = amount.allocate(&weights, Leftover::ToLast).unwrap();
        let (last, others) = parts.split_last().unwrap();
        let mut handed = 0u128;
        for (part, weight) in others.iter().zip(weights) {
            assert_eq!(part.number().unscaled(), 1_000_003 * weight / total);
            handed += part.number().unscaled();
        }
        assert_eq!(last.number().unscaled(), 1_000_003 - handed);
        assert!(last.number().unscaled() >= 1_000_003 * 6 / total);
        assert_eq!(
            units(&amount.allocate(&[7], Leftover::ToLast).unwrap()),
            [1_000_003]
        );
        assert_eq!(
            units(
                &Cents::from_minor(100)
                    .allocate(&[1, 2], Leftover::ToLast)
                    .unwrap()
            ),
            [33, 67]
        );
    }

    #[test]
    fn to_last_skips_weights_of_zero() {
        let amount = Cents::from_minor(100);
        assert_eq!(
            units(&amount.allocate(&[1, 1, 1, 0, 0], Leftover::ToLast).unwrap()),
            [33, 33, 34, 0, 0]
        );
        assert_eq!(
            units(&amount.allocate(&[0, 1, 0, 2, 0], Leftover::ToLast).unwrap()),
            [0, 33, 0, 67, 0]
        );
        assert_eq!(
            units(&amount.allocate(&[0, 5, 0], Leftover::ToLast).unwrap()),
            [0, 100, 0]
        );
        assert_eq!(
            units(&Cents::zero().allocate(&[3, 4], Leftover::ToLast).unwrap()),
            [0, 0]
        );
    }
}
