//! `Balance`: the six totals of an account balance and their arithmetic.

use cala_money::{MoneyRejection, SignedDecimal};

use crate::{
    fit::{fit_add, fit_sub, total_add, total_sub},
    primitives::{DebitOrCredit, Layer},
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use cala_money::spec::max_int;
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*};

/// The debit and credit totals of the `Settled`, `Pending` and `Encumbrance`
/// layers of one balance.
///
/// Each total keeps its own exponent, the finest ever added to it; totals are
/// never normalized. A `Balance` exists only if every computation an accessor
/// performs fits (the invariant, `balance_ok`), so the accessors are total.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq))]
pub struct Balance {
    settled_dr: SignedDecimal,
    settled_cr: SignedDecimal,
    pending_dr: SignedDecimal,
    pending_cr: SignedDecimal,
    encumbrance_dr: SignedDecimal,
    encumbrance_cr: SignedDecimal,
}

/// The invariant of a balance, over the `value38` and exponent of each total:
/// every computation an accessor performs fits, in the order the accessors
/// perform it.
///
/// 1. For each layer, `cr - dr` (and so `dr - cr`, by symmetry).
/// 2. `net(Pending) + net(Settled)`, then `net(Encumbrance) +` that result.
/// 3. `dr(Settled) + dr(Pending)`, then that result `+ dr(Encumbrance)`; the
///    same for `cr`.
///
/// The `Debit` direction of step 2 negates both operands, so it fits exactly
/// when the `Credit` direction does; only `Credit` is listed.
#[cfg(creusot)]
#[logic(open)]
#[allow(clippy::too_many_arguments)]
pub fn balance_ok(
    sdv: Int,
    sde: Int,
    scv: Int,
    sce: Int,
    pdv: Int,
    pde: Int,
    pcv: Int,
    pce: Int,
    edv: Int,
    ede: Int,
    ecv: Int,
    ece: Int,
) -> bool {
    pearlite! {
        step_ok(scv, sce, -sdv, sde)
            && step_ok(pcv, pce, -pdv, pde)
            && step_ok(ecv, ece, -edv, ede)
            && step_ok(pcv - pdv, max_int(pce, pde), scv - sdv, max_int(sce, sde))
            && step_ok(
                ecv - edv, max_int(ece, ede),
                (pcv - pdv) + (scv - sdv), max_int(max_int(pce, pde), max_int(sce, sde)),
            )
            && step_ok(sdv, sde, pdv, pde)
            && step_ok(sdv + pdv, max_int(sde, pde), edv, ede)
            && step_ok(scv, sce, pcv, pce)
            && step_ok(scv + pcv, max_int(sce, pce), ecv, ece)
    }
}

/// [`balance_ok`] for six totals.
#[cfg(creusot)]
#[logic(open)]
pub fn totals_ok(
    sd: SignedDecimal,
    sc: SignedDecimal,
    pd: SignedDecimal,
    pc: SignedDecimal,
    ed: SignedDecimal,
    ec: SignedDecimal,
) -> bool {
    pearlite! {
        balance_ok(
            sd.value38(), sd.exponent_log(), sc.value38(), sc.exponent_log(),
            pd.value38(), pd.exponent_log(), pc.value38(), pc.exponent_log(),
            ed.value38(), ed.exponent_log(), ec.value38(), ec.exponent_log(),
        )
    }
}

#[cfg(creusot)]
impl Invariant for Balance {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! {
            totals_ok(
                self.total(Layer::Settled, DebitOrCredit::Debit),
                self.total(Layer::Settled, DebitOrCredit::Credit),
                self.total(Layer::Pending, DebitOrCredit::Debit),
                self.total(Layer::Pending, DebitOrCredit::Credit),
                self.total(Layer::Encumbrance, DebitOrCredit::Debit),
                self.total(Layer::Encumbrance, DebitOrCredit::Credit),
            )
        }
    }
}

#[cfg(creusot)]
impl Balance {
    /// The total named by a layer and a direction: `Debit` is `dr`, `Credit`
    /// is `cr`.
    #[logic]
    pub fn total(self, layer: Layer, direction: DebitOrCredit) -> SignedDecimal {
        match (layer, direction) {
            (Layer::Settled, DebitOrCredit::Debit) => self.settled_dr,
            (Layer::Settled, DebitOrCredit::Credit) => self.settled_cr,
            (Layer::Pending, DebitOrCredit::Debit) => self.pending_dr,
            (Layer::Pending, DebitOrCredit::Credit) => self.pending_cr,
            (Layer::Encumbrance, DebitOrCredit::Debit) => self.encumbrance_dr,
            (Layer::Encumbrance, DebitOrCredit::Credit) => self.encumbrance_cr,
        }
    }

    /// `cr38 - dr38` of the layer for `Credit`, `dr38 - cr38` for `Debit`.
    #[logic(open)]
    pub fn net38(self, layer: Layer, direction: DebitOrCredit) -> Int {
        pearlite! {
            match direction {
                DebitOrCredit::Credit => self.total(layer, DebitOrCredit::Credit).value38()
                    - self.total(layer, DebitOrCredit::Debit).value38(),
                DebitOrCredit::Debit => self.total(layer, DebitOrCredit::Debit).value38()
                    - self.total(layer, DebitOrCredit::Credit).value38(),
            }
        }
    }

    /// The exponent of a net: the finer of the layer's two exponents.
    #[logic(open)]
    pub fn net_exponent(self, layer: Layer) -> Int {
        pearlite! {
            max_int(
                self.total(layer, DebitOrCredit::Debit).exponent_log(),
                self.total(layer, DebitOrCredit::Credit).exponent_log(),
            )
        }
    }

    /// The net of the layer plus the nets of the layers below it.
    #[logic(open)]
    pub fn available38(self, layer: Layer, direction: DebitOrCredit) -> Int {
        pearlite! {
            match layer {
                Layer::Settled => self.net38(Layer::Settled, direction),
                Layer::Pending => self.net38(Layer::Pending, direction)
                    + self.net38(Layer::Settled, direction),
                Layer::Encumbrance => self.net38(Layer::Encumbrance, direction)
                    + (self.net38(Layer::Pending, direction)
                        + self.net38(Layer::Settled, direction)),
            }
        }
    }

    /// The totals of one direction, summed from `Settled` up to `layer`.
    #[logic(open)]
    pub fn cumulative38(self, layer: Layer, direction: DebitOrCredit) -> Int {
        pearlite! {
            match layer {
                Layer::Settled => self.total(Layer::Settled, direction).value38(),
                Layer::Pending => self.total(Layer::Settled, direction).value38()
                    + self.total(Layer::Pending, direction).value38(),
                Layer::Encumbrance => self.total(Layer::Settled, direction).value38()
                    + self.total(Layer::Pending, direction).value38()
                    + self.total(Layer::Encumbrance, direction).value38(),
            }
        }
    }

    /// `cumulative_dr38(layer)`.
    #[logic(open)]
    pub fn cumulative_dr38(self, layer: Layer) -> Int {
        self.cumulative38(layer, DebitOrCredit::Debit)
    }

    /// `cumulative_cr38(layer)`.
    #[logic(open)]
    pub fn cumulative_cr38(self, layer: Layer) -> Int {
        self.cumulative38(layer, DebitOrCredit::Credit)
    }

    /// The `value38` of the total named by `(l, d)` once the total named by
    /// `(layer, direction)` is replaced by a value `v38`.
    #[logic(open)]
    pub fn value_with(
        self,
        l: Layer,
        d: DebitOrCredit,
        layer: Layer,
        direction: DebitOrCredit,
        v38: Int,
    ) -> Int {
        pearlite! {
            if l == layer && d == direction { v38 } else { self.total(l, d).value38() }
        }
    }

    /// The same for the exponent.
    #[logic(open)]
    pub fn exponent_with(
        self,
        l: Layer,
        d: DebitOrCredit,
        layer: Layer,
        direction: DebitOrCredit,
        e: Int,
    ) -> Int {
        pearlite! {
            if l == layer && d == direction { e } else { self.total(l, d).exponent_log() }
        }
    }

    /// Whether the invariant holds once the total named by `(layer, direction)`
    /// is replaced by a value `v38` at exponent `e`.
    #[logic(open)]
    pub fn ok_with(self, layer: Layer, direction: DebitOrCredit, v38: Int, e: Int) -> bool {
        pearlite! {
            balance_ok(
                self.value_with(Layer::Settled, DebitOrCredit::Debit, layer, direction, v38),
                self.exponent_with(Layer::Settled, DebitOrCredit::Debit, layer, direction, e),
                self.value_with(Layer::Settled, DebitOrCredit::Credit, layer, direction, v38),
                self.exponent_with(Layer::Settled, DebitOrCredit::Credit, layer, direction, e),
                self.value_with(Layer::Pending, DebitOrCredit::Debit, layer, direction, v38),
                self.exponent_with(Layer::Pending, DebitOrCredit::Debit, layer, direction, e),
                self.value_with(Layer::Pending, DebitOrCredit::Credit, layer, direction, v38),
                self.exponent_with(Layer::Pending, DebitOrCredit::Credit, layer, direction, e),
                self.value_with(Layer::Encumbrance, DebitOrCredit::Debit, layer, direction, v38),
                self.exponent_with(Layer::Encumbrance, DebitOrCredit::Debit, layer, direction, e),
                self.value_with(Layer::Encumbrance, DebitOrCredit::Credit, layer, direction, v38),
                self.exponent_with(Layer::Encumbrance, DebitOrCredit::Credit, layer, direction, e),
            )
        }
    }

    /// Whether `self - since` fails for the total named by `(l, d)`: the
    /// subtraction does not fit (exactly when `checked_sub` overflows, by
    /// `lemma_add_overflows`).
    #[logic(open)]
    pub fn sub_overflows(self, since: Balance, l: Layer, d: DebitOrCredit) -> bool {
        pearlite! {
            !step_ok(
                self.total(l, d).value38(), self.total(l, d).exponent_log(),
                -since.total(l, d).value38(), since.total(l, d).exponent_log(),
            )
        }
    }

    /// Whether the invariant holds for the six differences `self - since`, each
    /// at the finer exponent of its operands.
    #[logic(open)]
    pub fn diff_ok(self, since: Balance) -> bool {
        pearlite! {
            balance_ok(
                self.total(Layer::Settled, DebitOrCredit::Debit).value38()
                    - since.total(Layer::Settled, DebitOrCredit::Debit).value38(),
                max_int(self.total(Layer::Settled, DebitOrCredit::Debit).exponent_log(),
                    since.total(Layer::Settled, DebitOrCredit::Debit).exponent_log()),
                self.total(Layer::Settled, DebitOrCredit::Credit).value38()
                    - since.total(Layer::Settled, DebitOrCredit::Credit).value38(),
                max_int(self.total(Layer::Settled, DebitOrCredit::Credit).exponent_log(),
                    since.total(Layer::Settled, DebitOrCredit::Credit).exponent_log()),
                self.total(Layer::Pending, DebitOrCredit::Debit).value38()
                    - since.total(Layer::Pending, DebitOrCredit::Debit).value38(),
                max_int(self.total(Layer::Pending, DebitOrCredit::Debit).exponent_log(),
                    since.total(Layer::Pending, DebitOrCredit::Debit).exponent_log()),
                self.total(Layer::Pending, DebitOrCredit::Credit).value38()
                    - since.total(Layer::Pending, DebitOrCredit::Credit).value38(),
                max_int(self.total(Layer::Pending, DebitOrCredit::Credit).exponent_log(),
                    since.total(Layer::Pending, DebitOrCredit::Credit).exponent_log()),
                self.total(Layer::Encumbrance, DebitOrCredit::Debit).value38()
                    - since.total(Layer::Encumbrance, DebitOrCredit::Debit).value38(),
                max_int(self.total(Layer::Encumbrance, DebitOrCredit::Debit).exponent_log(),
                    since.total(Layer::Encumbrance, DebitOrCredit::Debit).exponent_log()),
                self.total(Layer::Encumbrance, DebitOrCredit::Credit).value38()
                    - since.total(Layer::Encumbrance, DebitOrCredit::Credit).value38(),
                max_int(self.total(Layer::Encumbrance, DebitOrCredit::Credit).exponent_log(),
                    since.total(Layer::Encumbrance, DebitOrCredit::Credit).exponent_log()),
            )
        }
    }
}

/// Whether six totals satisfy the invariant, decided by performing every
/// computation of [`balance_ok`] in order.
#[cfg_attr(creusot, ensures(result == totals_ok(sd, sc, pd, pc, ed, ec)))]
fn totals_fit(
    sd: SignedDecimal,
    sc: SignedDecimal,
    pd: SignedDecimal,
    pc: SignedDecimal,
    ed: SignedDecimal,
    ec: SignedDecimal,
) -> bool {
    let settled = match fit_sub(sc, sd) {
        Ok(net) => net,
        Err(_) => return false,
    };
    let pending = match fit_sub(pc, pd) {
        Ok(net) => net,
        Err(_) => return false,
    };
    let encumbrance = match fit_sub(ec, ed) {
        Ok(net) => net,
        Err(_) => return false,
    };
    let pending_available = match fit_add(pending, settled) {
        Ok(sum) => sum,
        Err(_) => return false,
    };
    if fit_add(encumbrance, pending_available).is_err() {
        return false;
    }
    let dr = match fit_add(sd, pd) {
        Ok(sum) => sum,
        Err(_) => return false,
    };
    if fit_add(dr, ed).is_err() {
        return false;
    }
    let cr = match fit_add(sc, pc) {
        Ok(sum) => sum,
        Err(_) => return false,
    };
    fit_add(cr, ec).is_ok()
}

impl Balance {
    /// The zero balance. Opaque to proofs (Creusot cannot expose a constant
    /// built from private fields); proofs use [`Balance::zero`].
    #[cfg_attr(creusot, trusted)]
    pub const ZERO: Self = Self {
        settled_dr: SignedDecimal::ZERO,
        settled_cr: SignedDecimal::ZERO,
        pending_dr: SignedDecimal::ZERO,
        pending_cr: SignedDecimal::ZERO,
        encumbrance_dr: SignedDecimal::ZERO,
        encumbrance_cr: SignedDecimal::ZERO,
    };

    /// The zero balance: every total is zero at exponent 0.
    #[cfg_attr(creusot, ensures(forall<layer: Layer, direction: DebitOrCredit>
        result.total(layer, direction).value38() == 0
            && result.total(layer, direction).exponent_log() == 0))]
    pub fn zero() -> Self {
        proof_assert!({
            cala_money::spec::lemma_pow10_pos(38);
            true
        });
        Self {
            settled_dr: SignedDecimal::zero(),
            settled_cr: SignedDecimal::zero(),
            pending_dr: SignedDecimal::zero(),
            pending_cr: SignedDecimal::zero(),
            encumbrance_dr: SignedDecimal::zero(),
            encumbrance_cr: SignedDecimal::zero(),
        }
    }

    /// A balance from its six totals, kept as given (same value, same
    /// exponent). `Overflow` exactly when the invariant fails for them.
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => b.total(Layer::Settled, DebitOrCredit::Debit) == settled_dr
            && b.total(Layer::Settled, DebitOrCredit::Credit) == settled_cr
            && b.total(Layer::Pending, DebitOrCredit::Debit) == pending_dr
            && b.total(Layer::Pending, DebitOrCredit::Credit) == pending_cr
            && b.total(Layer::Encumbrance, DebitOrCredit::Debit) == encumbrance_dr
            && b.total(Layer::Encumbrance, DebitOrCredit::Credit) == encumbrance_cr,
        Err(MoneyRejection::Overflow) => !totals_ok(
            settled_dr, settled_cr, pending_dr, pending_cr, encumbrance_dr, encumbrance_cr),
        Err(_) => false,
    }))]
    pub fn try_new(
        settled_dr: SignedDecimal,
        settled_cr: SignedDecimal,
        pending_dr: SignedDecimal,
        pending_cr: SignedDecimal,
        encumbrance_dr: SignedDecimal,
        encumbrance_cr: SignedDecimal,
    ) -> Result<Self, MoneyRejection> {
        if totals_fit(
            settled_dr,
            settled_cr,
            pending_dr,
            pending_cr,
            encumbrance_dr,
            encumbrance_cr,
        ) {
            Ok(Self {
                settled_dr,
                settled_cr,
                pending_dr,
                pending_cr,
                encumbrance_dr,
                encumbrance_cr,
            })
        } else {
            Err(MoneyRejection::Overflow)
        }
    }

    /// The debit total of a layer, unchanged.
    #[cfg_attr(creusot, ensures(result == self.total(layer, DebitOrCredit::Debit)))]
    pub fn dr(&self, layer: Layer) -> SignedDecimal {
        match layer {
            Layer::Settled => self.settled_dr,
            Layer::Pending => self.pending_dr,
            Layer::Encumbrance => self.encumbrance_dr,
        }
    }

    /// The credit total of a layer, unchanged.
    #[cfg_attr(creusot, ensures(result == self.total(layer, DebitOrCredit::Credit)))]
    pub fn cr(&self, layer: Layer) -> SignedDecimal {
        match layer {
            Layer::Settled => self.settled_cr,
            Layer::Pending => self.pending_cr,
            Layer::Encumbrance => self.encumbrance_cr,
        }
    }

    /// The net of a layer: `cr - dr` for `Credit`, `dr - cr` for `Debit`.
    /// Total: the invariant says it fits.
    #[cfg_attr(creusot, ensures(result.value38() == self.net38(layer, direction)
        && result.exponent_log() == self.net_exponent(layer)))]
    pub fn net(&self, layer: Layer, direction: DebitOrCredit) -> SignedDecimal {
        match direction {
            DebitOrCredit::Credit => total_sub(self.cr(layer), self.dr(layer)),
            DebitOrCredit::Debit => total_sub(self.dr(layer), self.cr(layer)),
        }
    }

    /// The net of a layer plus the nets of the layers below it. Total.
    #[cfg_attr(creusot, ensures(result.value38() == self.available38(layer, direction)))]
    pub fn available(&self, layer: Layer, direction: DebitOrCredit) -> SignedDecimal {
        match layer {
            Layer::Settled => self.net(Layer::Settled, direction),
            Layer::Pending => total_add(
                self.net(Layer::Pending, direction),
                self.net(Layer::Settled, direction),
            ),
            Layer::Encumbrance => total_add(
                self.net(Layer::Encumbrance, direction),
                total_add(
                    self.net(Layer::Pending, direction),
                    self.net(Layer::Settled, direction),
                ),
            ),
        }
    }

    /// The debit totals from `Settled` up to `layer`. Total.
    #[cfg_attr(creusot, ensures(result.value38() == self.cumulative_dr38(layer)))]
    pub fn cumulative_dr(&self, layer: Layer) -> SignedDecimal {
        match layer {
            Layer::Settled => self.settled_dr,
            Layer::Pending => total_add(self.settled_dr, self.pending_dr),
            Layer::Encumbrance => total_add(
                total_add(self.settled_dr, self.pending_dr),
                self.encumbrance_dr,
            ),
        }
    }

    /// The credit totals from `Settled` up to `layer`. Total.
    #[cfg_attr(creusot, ensures(result.value38() == self.cumulative_cr38(layer)))]
    pub fn cumulative_cr(&self, layer: Layer) -> SignedDecimal {
        match layer {
            Layer::Settled => self.settled_cr,
            Layer::Pending => total_add(self.settled_cr, self.pending_cr),
            Layer::Encumbrance => total_add(
                total_add(self.settled_cr, self.pending_cr),
                self.encumbrance_cr,
            ),
        }
    }

    /// Whether the available balance is above `limit`.
    #[cfg_attr(creusot, ensures(result == (self.available38(layer, direction) > limit.value38())))]
    pub fn exceeds(&self, layer: Layer, direction: DebitOrCredit, limit: SignedDecimal) -> bool {
        self.available(layer, direction) > limit
    }

    /// Adds `units` to the total named by `(layer, direction)` (`Debit` is
    /// `dr`, `Credit` is `cr`). The other five totals are unchanged.
    /// `Overflow` exactly when the addition overflows (`step_ok` fails for it,
    /// which is exactly when `checked_add` overflows) or the result fails the
    /// invariant.
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => b.total(layer, direction).value38()
                == self.total(layer, direction).value38() + units.value38()
            && b.total(layer, direction).exponent_log()
                == max_int(self.total(layer, direction).exponent_log(), units.exponent_log())
            && (forall<l: Layer, d: DebitOrCredit> !(l == layer && d == direction)
                ==> b.total(l, d) == self.total(l, d))
            && step_ok(
                self.total(layer, direction).value38(), self.total(layer, direction).exponent_log(),
                units.value38(), units.exponent_log()),
        Err(MoneyRejection::Overflow) =>
            !step_ok(
                self.total(layer, direction).value38(), self.total(layer, direction).exponent_log(),
                units.value38(), units.exponent_log())
            || !self.ok_with(
                layer, direction,
                self.total(layer, direction).value38() + units.value38(),
                max_int(self.total(layer, direction).exponent_log(), units.exponent_log())),
        Err(_) => false,
    }))]
    pub fn try_apply(
        self,
        layer: Layer,
        direction: DebitOrCredit,
        units: SignedDecimal,
    ) -> Result<Self, MoneyRejection> {
        let current = match direction {
            DebitOrCredit::Debit => self.dr(layer),
            DebitOrCredit::Credit => self.cr(layer),
        };
        let updated = match fit_add(current, units) {
            Ok(updated) => updated,
            Err(_) => return Err(MoneyRejection::Overflow),
        };
        let mut next = self;
        match (layer, direction) {
            (Layer::Settled, DebitOrCredit::Debit) => next.settled_dr = updated,
            (Layer::Settled, DebitOrCredit::Credit) => next.settled_cr = updated,
            (Layer::Pending, DebitOrCredit::Debit) => next.pending_dr = updated,
            (Layer::Pending, DebitOrCredit::Credit) => next.pending_cr = updated,
            (Layer::Encumbrance, DebitOrCredit::Debit) => next.encumbrance_dr = updated,
            (Layer::Encumbrance, DebitOrCredit::Credit) => next.encumbrance_cr = updated,
        }
        Self::try_new(
            next.settled_dr,
            next.settled_cr,
            next.pending_dr,
            next.pending_cr,
            next.encumbrance_dr,
            next.encumbrance_cr,
        )
    }

    /// The balance accumulated since `since`: each total is `self - since`.
    /// `Overflow` when a subtraction overflows or the result fails the
    /// invariant.
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => forall<l: Layer, d: DebitOrCredit>
            b.total(l, d).value38() == self.total(l, d).value38() - since.total(l, d).value38()
                && b.total(l, d).exponent_log()
                    == max_int(self.total(l, d).exponent_log(), since.total(l, d).exponent_log()),
        Err(MoneyRejection::Overflow) =>
            (exists<l: Layer, d: DebitOrCredit> self.sub_overflows(*since, l, d))
                || !self.diff_ok(*since),
        Err(_) => false,
    }))]
    pub fn try_diff(&self, since: &Self) -> Result<Self, MoneyRejection> {
        let settled_dr = match fit_sub(self.settled_dr, since.settled_dr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Settled, DebitOrCredit::Debit));
                return Err(MoneyRejection::Overflow);
            }
        };
        let settled_cr = match fit_sub(self.settled_cr, since.settled_cr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Settled, DebitOrCredit::Credit));
                return Err(MoneyRejection::Overflow);
            }
        };
        let pending_dr = match fit_sub(self.pending_dr, since.pending_dr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Pending, DebitOrCredit::Debit));
                return Err(MoneyRejection::Overflow);
            }
        };
        let pending_cr = match fit_sub(self.pending_cr, since.pending_cr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Pending, DebitOrCredit::Credit));
                return Err(MoneyRejection::Overflow);
            }
        };
        let encumbrance_dr = match fit_sub(self.encumbrance_dr, since.encumbrance_dr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Encumbrance, DebitOrCredit::Debit));
                return Err(MoneyRejection::Overflow);
            }
        };
        let encumbrance_cr = match fit_sub(self.encumbrance_cr, since.encumbrance_cr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(
                    *since,
                    Layer::Encumbrance,
                    DebitOrCredit::Credit
                ));
                return Err(MoneyRejection::Overflow);
            }
        };
        Self::try_new(
            settled_dr,
            settled_cr,
            pending_dr,
            pending_cr,
            encumbrance_dr,
            encumbrance_cr,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use DebitOrCredit::{Credit, Debit};
    use Layer::{Encumbrance, Pending, Settled};

    fn ss(value: i128, exponent: u8) -> SignedDecimal {
        SignedDecimal::try_new(value < 0, value.unsigned_abs(), exponent).unwrap()
    }

    fn parts(v: SignedDecimal) -> (bool, u128, u8) {
        (v.is_negative(), v.units(), v.exponent())
    }

    fn overflow(result: Result<Balance, MoneyRejection>) -> bool {
        matches!(result, Err(MoneyRejection::Overflow))
    }

    fn max() -> SignedDecimal {
        SignedDecimal::try_new(false, u128::MAX, 0).unwrap()
    }

    /// settled 10 dr / 25 cr, pending 3 dr / 1 cr, encumbrance 0.5 dr / 2 cr.
    fn sample() -> Balance {
        Balance::try_new(ss(10, 0), ss(25, 0), ss(3, 0), ss(1, 0), ss(5, 1), ss(2, 0)).unwrap()
    }

    #[test]
    fn zero_is_zero() {
        let zero = Balance::zero();
        assert_eq!(zero, Balance::ZERO);
        for layer in [Settled, Pending, Encumbrance] {
            assert_eq!(parts(zero.dr(layer)), (false, 0, 0));
            assert_eq!(parts(zero.cr(layer)), (false, 0, 0));
        }
    }

    #[test]
    fn try_new_keeps_the_totals() {
        let b = Balance::try_new(
            ss(100, 2),
            ss(1, 0),
            ss(0, 0),
            ss(-3, 1),
            ss(7, 3),
            ss(0, 5),
        )
        .unwrap();
        assert_eq!(parts(b.dr(Settled)), (false, 100, 2));
        assert_eq!(parts(b.cr(Settled)), (false, 1, 0));
        assert_eq!(parts(b.cr(Pending)), (true, 3, 1));
        assert_eq!(parts(b.dr(Encumbrance)), (false, 7, 3));
        assert_eq!(parts(b.cr(Encumbrance)), (false, 0, 5));
    }

    #[test]
    fn try_new_rejects_totals_that_do_not_fit() {
        let zero = ss(0, 0);
        // cr - dr does not fit.
        assert!(overflow(Balance::try_new(
            max().neg(),
            max(),
            zero,
            zero,
            zero,
            zero
        )));
        // Each total fits, the cumulative debit does not.
        assert!(overflow(Balance::try_new(
            max(),
            zero,
            max(),
            zero,
            zero,
            zero
        )));
        // The settled net fits, the pending available does not.
        assert!(overflow(Balance::try_new(
            zero,
            max(),
            max().neg(),
            zero,
            zero,
            zero
        )));
        // A coarse total that cannot be widened to the finer exponent.
        assert!(overflow(Balance::try_new(
            max(),
            zero,
            zero,
            ss(1, 1),
            zero,
            zero
        )));
        // Near the limit but every computation fits.
        let half = SignedDecimal::try_new(false, u128::MAX / 4, 0).unwrap();
        assert!(Balance::try_new(half, half, half, half, half, half).is_ok());
    }

    #[test]
    fn net_available_and_cumulative() {
        let b = sample();
        assert_eq!(b.net(Settled, Credit), ss(15, 0));
        assert_eq!(b.net(Settled, Debit), ss(-15, 0));
        assert_eq!(b.net(Pending, Credit), ss(-2, 0));
        assert_eq!(b.net(Encumbrance, Credit), ss(15, 1));
        assert_eq!(parts(b.net(Encumbrance, Credit)), (false, 15, 1));

        assert_eq!(b.available(Settled, Credit), ss(15, 0));
        assert_eq!(b.available(Pending, Credit), ss(13, 0));
        assert_eq!(b.available(Encumbrance, Credit), ss(145, 1));
        assert_eq!(b.available(Settled, Debit), ss(-15, 0));
        assert_eq!(b.available(Pending, Debit), ss(-13, 0));
        assert_eq!(b.available(Encumbrance, Debit), ss(-145, 1));

        assert_eq!(b.cumulative_dr(Settled), ss(10, 0));
        assert_eq!(b.cumulative_dr(Pending), ss(13, 0));
        assert_eq!(b.cumulative_dr(Encumbrance), ss(135, 1));
        assert_eq!(b.cumulative_cr(Settled), ss(25, 0));
        assert_eq!(b.cumulative_cr(Pending), ss(26, 0));
        assert_eq!(b.cumulative_cr(Encumbrance), ss(28, 0));

        assert!(b.exceeds(Pending, Credit, ss(12, 0)));
        assert!(!b.exceeds(Pending, Credit, ss(13, 0)));
        assert!(b.exceeds(Settled, Debit, ss(-16, 0)));
    }

    #[test]
    fn try_apply_changes_one_total() {
        for layer in [Settled, Pending, Encumbrance] {
            for direction in [Debit, Credit] {
                let b = Balance::zero()
                    .try_apply(layer, direction, ss(15, 1))
                    .unwrap();
                let b = b.try_apply(layer, direction, ss(1, 3)).unwrap();
                for l in [Settled, Pending, Encumbrance] {
                    let (dr, cr) = (b.dr(l), b.cr(l));
                    let (changed, other) = match direction {
                        Debit => (dr, cr),
                        Credit => (cr, dr),
                    };
                    if l == layer {
                        assert_eq!(parts(changed), (false, 1501, 3));
                    } else {
                        assert_eq!(parts(changed), (false, 0, 0));
                    }
                    assert_eq!(parts(other), (false, 0, 0));
                }
            }
        }
    }

    #[test]
    fn try_apply_rejects_at_the_limit() {
        let b = Balance::zero().try_apply(Settled, Credit, max()).unwrap();
        assert!(overflow(b.try_apply(Settled, Credit, ss(1, 0))));
        // The total fits, but the cumulative debit would not.
        let b = Balance::zero().try_apply(Pending, Debit, max()).unwrap();
        assert!(overflow(b.try_apply(Settled, Debit, ss(1, 0))));
        // A credit of one is still fine.
        assert!(b.try_apply(Settled, Credit, ss(1, 0)).is_ok());
    }

    #[test]
    fn try_diff_subtracts_each_total() {
        let since = sample();
        let now = since
            .try_apply(Settled, Credit, ss(5, 0))
            .unwrap()
            .try_apply(Pending, Debit, ss(25, 2))
            .unwrap();
        let d = now.try_diff(&since).unwrap();
        assert_eq!(d.cr(Settled), ss(5, 0));
        assert_eq!(parts(d.dr(Pending)), (false, 25, 2));
        assert_eq!(d.dr(Settled), ss(0, 0));
        assert_eq!(d.cr(Encumbrance), ss(0, 0));
        assert_eq!(since.try_diff(&now).unwrap().cr(Settled), ss(-5, 0));

        let big = Balance::zero().try_apply(Settled, Credit, max()).unwrap();
        let low = Balance::zero()
            .try_apply(Settled, Credit, max().neg())
            .unwrap();
        assert!(overflow(big.try_diff(&low)));
    }
}
