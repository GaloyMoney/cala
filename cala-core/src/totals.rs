//! `BalanceTotals`: the six totals of a balance and their arithmetic, and
//! `NetBalances`: those totals seen from an account's normal side.
//!
//! A *total* is a running sum of debits or of credits on one layer. A
//! *balance* is one net value derived from totals.

use cala_money::{
    AmountRejection, AnyCurrency, Currency, CurrencyMismatch, Overflow, SignedDecimal,
    SignedDecimalAmount, StaticCurrency,
};

use crate::{
    fit::{fit_add, fit_sub, total_add, total_sub},
    primitives::{DebitOrCredit, Layer},
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use cala_money::{CurrencyCode, spec::max_int};
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*, model::DeepModel};

/// The debit and credit totals of the `Settled`, `Pending` and `Encumbrance`
/// layers of one balance, in one currency `C`.
///
/// `C` is any [`Currency`]: a static one (`BalanceTotals<Usd>`), where mixing
/// currencies does not compile, or the default [`AnyCurrency`], where the
/// currency is a stored value and a mismatch is a rejection. The currency is
/// stored once for all six totals, so they cannot differ.
///
/// Each total keeps its own exponent, the finest ever added to it; totals are
/// never normalized. A `BalanceTotals` exists only if every computation an
/// accessor performs fits (the invariant, `balance_ok`), so the accessors are
/// total.
#[derive(Debug)]
pub struct BalanceTotals<C: Currency = AnyCurrency> {
    currency: C,
    settled_dr: SignedDecimal,
    settled_cr: SignedDecimal,
    pending_dr: SignedDecimal,
    pending_cr: SignedDecimal,
    encumbrance_dr: SignedDecimal,
    encumbrance_cr: SignedDecimal,
}

impl<C: Currency> Clone for BalanceTotals<C> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency> Copy for BalanceTotals<C> {}

#[cfg(not(creusot))]
impl<C: Currency> PartialEq for BalanceTotals<C> {
    fn eq(&self, other: &Self) -> bool {
        self.currency.currency_code() == other.currency.currency_code()
            && self.settled_dr == other.settled_dr
            && self.settled_cr == other.settled_cr
            && self.pending_dr == other.pending_dr
            && self.pending_cr == other.pending_cr
            && self.encumbrance_dr == other.encumbrance_dr
            && self.encumbrance_cr == other.encumbrance_cr
    }
}

/// The invariant of the totals, over the `value38` and exponent of each:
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
impl<C: Currency> Invariant for BalanceTotals<C> {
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
impl<C: Currency> BalanceTotals<C> {
    /// The currency.
    #[logic]
    pub fn currency_log(self) -> C {
        self.currency
    }

    /// The code of the currency.
    #[logic(open)]
    pub fn code_log(self) -> CurrencyCode {
        self.currency_log().code_log()
    }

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

    /// The finer exponent of the totals named by `(l, d)` in `self` and
    /// `other`: the exponent of their sum or difference.
    #[logic(open)]
    pub fn joint_exponent(self, other: BalanceTotals<C>, l: Layer, d: DebitOrCredit) -> Int {
        pearlite! {
            max_int(self.total(l, d).exponent_log(), other.total(l, d).exponent_log())
        }
    }

    /// Whether `self + other` fails for the total named by `(l, d)`: the
    /// addition does not fit (exactly when `checked_add` overflows, by
    /// `lemma_add_overflows`).
    #[logic(open)]
    pub fn add_overflows(self, other: BalanceTotals<C>, l: Layer, d: DebitOrCredit) -> bool {
        pearlite! {
            !step_ok(
                self.total(l, d).value38(), self.total(l, d).exponent_log(),
                other.total(l, d).value38(), other.total(l, d).exponent_log(),
            )
        }
    }

    /// Whether `self - since` fails for the total named by `(l, d)`: the
    /// subtraction does not fit (exactly when `checked_sub` overflows, by
    /// `lemma_add_overflows`).
    #[logic(open)]
    pub fn sub_overflows(self, since: BalanceTotals<C>, l: Layer, d: DebitOrCredit) -> bool {
        pearlite! {
            !step_ok(
                self.total(l, d).value38(), self.total(l, d).exponent_log(),
                -since.total(l, d).value38(), since.total(l, d).exponent_log(),
            )
        }
    }

    /// Whether the invariant holds for the six sums `self + other`, each at
    /// the finer exponent of its operands.
    #[logic(open)]
    pub fn sum_ok(self, other: BalanceTotals<C>) -> bool {
        pearlite! {
            balance_ok(
                self.total(Layer::Settled, DebitOrCredit::Debit).value38()
                    + other.total(Layer::Settled, DebitOrCredit::Debit).value38(),
                self.joint_exponent(other, Layer::Settled, DebitOrCredit::Debit),
                self.total(Layer::Settled, DebitOrCredit::Credit).value38()
                    + other.total(Layer::Settled, DebitOrCredit::Credit).value38(),
                self.joint_exponent(other, Layer::Settled, DebitOrCredit::Credit),
                self.total(Layer::Pending, DebitOrCredit::Debit).value38()
                    + other.total(Layer::Pending, DebitOrCredit::Debit).value38(),
                self.joint_exponent(other, Layer::Pending, DebitOrCredit::Debit),
                self.total(Layer::Pending, DebitOrCredit::Credit).value38()
                    + other.total(Layer::Pending, DebitOrCredit::Credit).value38(),
                self.joint_exponent(other, Layer::Pending, DebitOrCredit::Credit),
                self.total(Layer::Encumbrance, DebitOrCredit::Debit).value38()
                    + other.total(Layer::Encumbrance, DebitOrCredit::Debit).value38(),
                self.joint_exponent(other, Layer::Encumbrance, DebitOrCredit::Debit),
                self.total(Layer::Encumbrance, DebitOrCredit::Credit).value38()
                    + other.total(Layer::Encumbrance, DebitOrCredit::Credit).value38(),
                self.joint_exponent(other, Layer::Encumbrance, DebitOrCredit::Credit),
            )
        }
    }

    /// Whether the invariant holds for the six differences `self - since`, each
    /// at the finer exponent of its operands.
    #[logic(open)]
    pub fn diff_ok(self, since: BalanceTotals<C>) -> bool {
        pearlite! {
            balance_ok(
                self.total(Layer::Settled, DebitOrCredit::Debit).value38()
                    - since.total(Layer::Settled, DebitOrCredit::Debit).value38(),
                self.joint_exponent(since, Layer::Settled, DebitOrCredit::Debit),
                self.total(Layer::Settled, DebitOrCredit::Credit).value38()
                    - since.total(Layer::Settled, DebitOrCredit::Credit).value38(),
                self.joint_exponent(since, Layer::Settled, DebitOrCredit::Credit),
                self.total(Layer::Pending, DebitOrCredit::Debit).value38()
                    - since.total(Layer::Pending, DebitOrCredit::Debit).value38(),
                self.joint_exponent(since, Layer::Pending, DebitOrCredit::Debit),
                self.total(Layer::Pending, DebitOrCredit::Credit).value38()
                    - since.total(Layer::Pending, DebitOrCredit::Credit).value38(),
                self.joint_exponent(since, Layer::Pending, DebitOrCredit::Credit),
                self.total(Layer::Encumbrance, DebitOrCredit::Debit).value38()
                    - since.total(Layer::Encumbrance, DebitOrCredit::Debit).value38(),
                self.joint_exponent(since, Layer::Encumbrance, DebitOrCredit::Debit),
                self.total(Layer::Encumbrance, DebitOrCredit::Credit).value38()
                    - since.total(Layer::Encumbrance, DebitOrCredit::Credit).value38(),
                self.joint_exponent(since, Layer::Encumbrance, DebitOrCredit::Credit),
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

impl<C: Currency> BalanceTotals<C> {
    /// Totals of zero in `currency`: every total is zero at exponent 0.
    #[cfg_attr(creusot, ensures(result.currency_log() == currency
        && forall<layer: Layer, direction: DebitOrCredit>
            result.total(layer, direction).value38() == 0
                && result.total(layer, direction).exponent_log() == 0))]
    pub fn zero(currency: C) -> Self {
        proof_assert!({
            cala_money::spec::lemma_pow10_pos(38);
            true
        });
        Self {
            currency,
            settled_dr: SignedDecimal::zero(),
            settled_cr: SignedDecimal::zero(),
            pending_dr: SignedDecimal::zero(),
            pending_cr: SignedDecimal::zero(),
            encumbrance_dr: SignedDecimal::zero(),
            encumbrance_cr: SignedDecimal::zero(),
        }
    }

    /// Totals in `currency` from the six values, kept as given (same value,
    /// same exponent). `Overflow` exactly when the invariant fails for them.
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => b.currency_log() == currency
            && b.total(Layer::Settled, DebitOrCredit::Debit) == settled_dr
            && b.total(Layer::Settled, DebitOrCredit::Credit) == settled_cr
            && b.total(Layer::Pending, DebitOrCredit::Debit) == pending_dr
            && b.total(Layer::Pending, DebitOrCredit::Credit) == pending_cr
            && b.total(Layer::Encumbrance, DebitOrCredit::Debit) == encumbrance_dr
            && b.total(Layer::Encumbrance, DebitOrCredit::Credit) == encumbrance_cr,
        Err(_) => !totals_ok(
            settled_dr, settled_cr, pending_dr, pending_cr, encumbrance_dr, encumbrance_cr),
    }))]
    #[allow(clippy::too_many_arguments)]
    pub fn try_new(
        currency: C,
        settled_dr: SignedDecimal,
        settled_cr: SignedDecimal,
        pending_dr: SignedDecimal,
        pending_cr: SignedDecimal,
        encumbrance_dr: SignedDecimal,
        encumbrance_cr: SignedDecimal,
    ) -> Result<Self, Overflow> {
        if totals_fit(
            settled_dr,
            settled_cr,
            pending_dr,
            pending_cr,
            encumbrance_dr,
            encumbrance_cr,
        ) {
            Ok(Self {
                currency,
                settled_dr,
                settled_cr,
                pending_dr,
                pending_cr,
                encumbrance_dr,
                encumbrance_cr,
            })
        } else {
            Err(Overflow)
        }
    }

    /// The code of the currency.
    #[cfg_attr(creusot, ensures(result.deep_model() == self.code_log().deep_model()))]
    pub fn currency(&self) -> cala_money::CurrencyCode {
        self.currency.currency_code()
    }

    /// The debit total of a layer, as a bare value.
    #[cfg_attr(creusot, ensures(result == self.total(layer, DebitOrCredit::Debit)))]
    fn dr_value(&self, layer: Layer) -> SignedDecimal {
        match layer {
            Layer::Settled => self.settled_dr,
            Layer::Pending => self.pending_dr,
            Layer::Encumbrance => self.encumbrance_dr,
        }
    }

    /// The credit total of a layer, as a bare value.
    #[cfg_attr(creusot, ensures(result == self.total(layer, DebitOrCredit::Credit)))]
    fn cr_value(&self, layer: Layer) -> SignedDecimal {
        match layer {
            Layer::Settled => self.settled_cr,
            Layer::Pending => self.pending_cr,
            Layer::Encumbrance => self.encumbrance_cr,
        }
    }

    /// The net of a layer, as a bare value. Total: the invariant says it fits.
    #[cfg_attr(creusot, ensures(result.value38() == self.net38(layer, direction)
        && result.exponent_log() == self.net_exponent(layer)))]
    fn net_value(&self, layer: Layer, direction: DebitOrCredit) -> SignedDecimal {
        match direction {
            DebitOrCredit::Credit => total_sub(self.cr_value(layer), self.dr_value(layer)),
            DebitOrCredit::Debit => total_sub(self.dr_value(layer), self.cr_value(layer)),
        }
    }

    /// The net of a layer plus the nets of the layers below it, as a bare
    /// value. Total.
    #[cfg_attr(creusot, ensures(result.value38() == self.available38(layer, direction)))]
    fn available_value(&self, layer: Layer, direction: DebitOrCredit) -> SignedDecimal {
        match layer {
            Layer::Settled => self.net_value(Layer::Settled, direction),
            Layer::Pending => total_add(
                self.net_value(Layer::Pending, direction),
                self.net_value(Layer::Settled, direction),
            ),
            Layer::Encumbrance => total_add(
                self.net_value(Layer::Encumbrance, direction),
                total_add(
                    self.net_value(Layer::Pending, direction),
                    self.net_value(Layer::Settled, direction),
                ),
            ),
        }
    }

    /// The debit total of a layer, unchanged.
    #[cfg_attr(creusot, ensures(result.value_log() == self.total(layer, DebitOrCredit::Debit)
        && result.currency_log() == self.currency_log()))]
    pub fn dr(&self, layer: Layer) -> SignedDecimalAmount<C> {
        SignedDecimalAmount::new(self.dr_value(layer), self.currency)
    }

    /// The credit total of a layer, unchanged.
    #[cfg_attr(creusot, ensures(result.value_log() == self.total(layer, DebitOrCredit::Credit)
        && result.currency_log() == self.currency_log()))]
    pub fn cr(&self, layer: Layer) -> SignedDecimalAmount<C> {
        SignedDecimalAmount::new(self.cr_value(layer), self.currency)
    }

    /// The debit and credit totals of a layer, unchanged.
    #[cfg_attr(creusot, ensures(
        result.debit.value_log() == self.total(layer, DebitOrCredit::Debit)
            && result.credit.value_log() == self.total(layer, DebitOrCredit::Credit)
            && result.debit.currency_log() == self.currency_log()
            && result.credit.currency_log() == self.currency_log()
    ))]
    pub fn layer(&self, layer: Layer) -> LayerTotals<C> {
        LayerTotals {
            debit: self.dr(layer),
            credit: self.cr(layer),
        }
    }

    /// The debit and credit totals from `Settled` up to `layer`. Total.
    #[cfg_attr(creusot, ensures(
        result.debit.value38() == self.cumulative_dr38(layer)
            && result.credit.value38() == self.cumulative_cr38(layer)
            && result.debit.currency_log() == self.currency_log()
            && result.credit.currency_log() == self.currency_log()
    ))]
    pub fn cumulative_layer(&self, layer: Layer) -> LayerTotals<C> {
        LayerTotals {
            debit: self.cumulative_dr(layer),
            credit: self.cumulative_cr(layer),
        }
    }

    /// The debit totals from `Settled` up to `layer`. Total.
    #[cfg_attr(creusot, ensures(result.value38() == self.cumulative_dr38(layer)
        && result.currency_log() == self.currency_log()))]
    pub fn cumulative_dr(&self, layer: Layer) -> SignedDecimalAmount<C> {
        let value = match layer {
            Layer::Settled => self.settled_dr,
            Layer::Pending => total_add(self.settled_dr, self.pending_dr),
            Layer::Encumbrance => total_add(
                total_add(self.settled_dr, self.pending_dr),
                self.encumbrance_dr,
            ),
        };
        SignedDecimalAmount::new(value, self.currency)
    }

    /// The credit totals from `Settled` up to `layer`. Total.
    #[cfg_attr(creusot, ensures(result.value38() == self.cumulative_cr38(layer)
        && result.currency_log() == self.currency_log()))]
    pub fn cumulative_cr(&self, layer: Layer) -> SignedDecimalAmount<C> {
        let value = match layer {
            Layer::Settled => self.settled_cr,
            Layer::Pending => total_add(self.settled_cr, self.pending_cr),
            Layer::Encumbrance => total_add(
                total_add(self.settled_cr, self.pending_cr),
                self.encumbrance_cr,
            ),
        };
        SignedDecimalAmount::new(value, self.currency)
    }

    /// These totals seen from `normal_side`: the balances of an account whose
    /// normal side that is.
    #[cfg_attr(creusot, ensures(result.totals_log() == self
        && result.normal_side_log() == normal_side))]
    pub fn normalized(self, normal_side: DebitOrCredit) -> NetBalances<C> {
        NetBalances {
            totals: self,
            normal_side,
        }
    }

    /// Adds `amount` to the total named by `(layer, direction)` (`Debit` is
    /// `dr`, `Credit` is `cr`). The other five totals are unchanged.
    /// `CurrencyMismatch` exactly when `amount` is in another currency (never
    /// for a static currency). `Overflow` exactly when the addition overflows
    /// (`step_ok` fails for it, which is exactly when `checked_add` overflows)
    /// or the result fails the invariant.
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => amount.code_log().deep_model() == self.code_log().deep_model()
            && b.currency_log() == self.currency_log()
            && b.total(layer, direction).value38()
                == self.total(layer, direction).value38() + amount.value38()
            && b.total(layer, direction).exponent_log()
                == max_int(
                    self.total(layer, direction).exponent_log(),
                    amount.value_log().exponent_log())
            && (forall<l: Layer, d: DebitOrCredit> !(l == layer && d == direction)
                ==> b.total(l, d) == self.total(l, d))
            && step_ok(
                self.total(layer, direction).value38(), self.total(layer, direction).exponent_log(),
                amount.value38(), amount.value_log().exponent_log()),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            amount.code_log().deep_model() != self.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            amount.code_log().deep_model() == self.code_log().deep_model()
            && (!step_ok(
                    self.total(layer, direction).value38(),
                    self.total(layer, direction).exponent_log(),
                    amount.value38(), amount.value_log().exponent_log())
                || !self.ok_with(
                    layer, direction,
                    self.total(layer, direction).value38() + amount.value38(),
                    max_int(
                        self.total(layer, direction).exponent_log(),
                        amount.value_log().exponent_log()))),
    }))]
    pub fn try_apply(
        self,
        layer: Layer,
        direction: DebitOrCredit,
        amount: SignedDecimalAmount<C>,
    ) -> Result<Self, AmountRejection> {
        if amount.currency() != self.currency.currency_code() {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        let units = amount.value();
        let current = match direction {
            DebitOrCredit::Debit => self.dr_value(layer),
            DebitOrCredit::Credit => self.cr_value(layer),
        };
        let updated = match fit_add(current, units) {
            Ok(updated) => updated,
            Err(_) => return Err(AmountRejection::Overflow(Overflow)),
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
        let checked = Self::try_new(
            self.currency,
            next.settled_dr,
            next.settled_cr,
            next.pending_dr,
            next.pending_cr,
            next.encumbrance_dr,
            next.encumbrance_cr,
        );
        match checked {
            Ok(totals) => Ok(totals),
            Err(overflow) => Err(AmountRejection::Overflow(overflow)),
        }
    }

    /// The sum of two sets of totals: each total is `self + other`.
    /// `CurrencyMismatch` exactly when the currencies differ (never for a
    /// static currency). `Overflow` when an addition overflows or the result
    /// fails the invariant.
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => self.code_log().deep_model() == other.code_log().deep_model()
            && b.currency_log() == self.currency_log()
            && forall<l: Layer, d: DebitOrCredit>
                b.total(l, d).value38()
                    == self.total(l, d).value38() + other.total(l, d).value38()
                && b.total(l, d).exponent_log() == self.joint_exponent(*other, l, d),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && ((exists<l: Layer, d: DebitOrCredit> self.add_overflows(*other, l, d))
                || !self.sum_ok(*other)),
    }))]
    pub fn try_add(&self, other: &Self) -> Result<Self, AmountRejection> {
        if self.currency.currency_code() != other.currency.currency_code() {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        let settled_dr = match fit_add(self.settled_dr, other.settled_dr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.add_overflows(*other, Layer::Settled, DebitOrCredit::Debit));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let settled_cr = match fit_add(self.settled_cr, other.settled_cr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.add_overflows(*other, Layer::Settled, DebitOrCredit::Credit));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let pending_dr = match fit_add(self.pending_dr, other.pending_dr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.add_overflows(*other, Layer::Pending, DebitOrCredit::Debit));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let pending_cr = match fit_add(self.pending_cr, other.pending_cr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.add_overflows(*other, Layer::Pending, DebitOrCredit::Credit));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let encumbrance_dr = match fit_add(self.encumbrance_dr, other.encumbrance_dr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.add_overflows(*other, Layer::Encumbrance, DebitOrCredit::Debit));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let encumbrance_cr = match fit_add(self.encumbrance_cr, other.encumbrance_cr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.add_overflows(
                    *other,
                    Layer::Encumbrance,
                    DebitOrCredit::Credit
                ));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let checked = Self::try_new(
            self.currency,
            settled_dr,
            settled_cr,
            pending_dr,
            pending_cr,
            encumbrance_dr,
            encumbrance_cr,
        );
        match checked {
            Ok(totals) => Ok(totals),
            Err(overflow) => Err(AmountRejection::Overflow(overflow)),
        }
    }

    /// The totals accumulated since `since`: each total is `self - since`.
    /// `CurrencyMismatch` exactly when the currencies differ (never for a
    /// static currency). `Overflow` when a subtraction overflows or the result
    /// fails the invariant.
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => self.code_log().deep_model() == since.code_log().deep_model()
            && b.currency_log() == self.currency_log()
            && forall<l: Layer, d: DebitOrCredit>
                b.total(l, d).value38()
                    == self.total(l, d).value38() - since.total(l, d).value38()
                && b.total(l, d).exponent_log() == self.joint_exponent(*since, l, d),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != since.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.code_log().deep_model() == since.code_log().deep_model()
            && ((exists<l: Layer, d: DebitOrCredit> self.sub_overflows(*since, l, d))
                || !self.diff_ok(*since)),
    }))]
    pub fn try_diff(&self, since: &Self) -> Result<Self, AmountRejection> {
        if self.currency.currency_code() != since.currency.currency_code() {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        let settled_dr = match fit_sub(self.settled_dr, since.settled_dr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Settled, DebitOrCredit::Debit));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let settled_cr = match fit_sub(self.settled_cr, since.settled_cr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Settled, DebitOrCredit::Credit));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let pending_dr = match fit_sub(self.pending_dr, since.pending_dr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Pending, DebitOrCredit::Debit));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let pending_cr = match fit_sub(self.pending_cr, since.pending_cr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Pending, DebitOrCredit::Credit));
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let encumbrance_dr = match fit_sub(self.encumbrance_dr, since.encumbrance_dr) {
            Ok(v) => v,
            Err(_) => {
                proof_assert!(self.sub_overflows(*since, Layer::Encumbrance, DebitOrCredit::Debit));
                return Err(AmountRejection::Overflow(Overflow));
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
                return Err(AmountRejection::Overflow(Overflow));
            }
        };
        let checked = Self::try_new(
            self.currency,
            settled_dr,
            settled_cr,
            pending_dr,
            pending_cr,
            encumbrance_dr,
            encumbrance_cr,
        );
        match checked {
            Ok(totals) => Ok(totals),
            Err(overflow) => Err(AmountRejection::Overflow(overflow)),
        }
    }

    /// The same totals with the currency carried at run time.
    #[cfg_attr(creusot, ensures(
        result.currency_log().deep_model() == self.code_log().deep_model()
            && forall<l: Layer, d: DebitOrCredit> result.total(l, d) == self.total(l, d)
    ))]
    pub fn into_any(self) -> BalanceTotals<AnyCurrency> {
        BalanceTotals {
            currency: self.currency.currency_code(),
            settled_dr: self.settled_dr,
            settled_cr: self.settled_cr,
            pending_dr: self.pending_dr,
            pending_cr: self.pending_cr,
            encumbrance_dr: self.encumbrance_dr,
            encumbrance_cr: self.encumbrance_cr,
        }
    }
}

impl BalanceTotals<AnyCurrency> {
    /// The same totals in the static currency `S`. `CurrencyMismatch` exactly
    /// when the currency is not `S::CODE`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(b) => forall<l: Layer, d: DebitOrCredit> b.total(l, d) == self.total(l, d),
        Err(_) => self.currency_log().deep_model() != S::CODE.deep_model(),
    }))]
    pub fn try_into_static<S: StaticCurrency>(self) -> Result<BalanceTotals<S>, CurrencyMismatch> {
        if self.currency != S::CODE {
            return Err(CurrencyMismatch);
        }
        Ok(BalanceTotals {
            currency: S::INSTANCE,
            settled_dr: self.settled_dr,
            settled_cr: self.settled_cr,
            pending_dr: self.pending_dr,
            pending_cr: self.pending_cr,
            encumbrance_dr: self.encumbrance_dr,
            encumbrance_cr: self.encumbrance_cr,
        })
    }
}

/// The debit and credit totals of one layer ([`BalanceTotals::layer`]), or of
/// the layers up to one ([`BalanceTotals::cumulative_layer`]), in the
/// currency of the totals.
#[derive(Debug)]
pub struct LayerTotals<C: Currency = AnyCurrency> {
    pub debit: SignedDecimalAmount<C>,
    pub credit: SignedDecimalAmount<C>,
}

impl<C: Currency> Clone for LayerTotals<C> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency> Copy for LayerTotals<C> {}

/// [`BalanceTotals`] seen from an account's normal side: every accessor is one
/// balance, positive when the account holds what its normal side says.
///
/// For a `Credit` side a balance is `cr - dr`; for a `Debit` side, `dr - cr`.
/// Every accessor is total: the invariant of the totals says each fits.
#[derive(Debug)]
pub struct NetBalances<C: Currency = AnyCurrency> {
    totals: BalanceTotals<C>,
    normal_side: DebitOrCredit,
}

impl<C: Currency> Clone for NetBalances<C> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency> Copy for NetBalances<C> {}

#[cfg(not(creusot))]
impl<C: Currency> PartialEq for NetBalances<C> {
    fn eq(&self, other: &Self) -> bool {
        self.totals == other.totals && self.normal_side == other.normal_side
    }
}

#[cfg(creusot)]
impl<C: Currency> NetBalances<C> {
    /// The totals.
    #[logic]
    pub fn totals_log(self) -> BalanceTotals<C> {
        self.totals
    }

    /// The normal side.
    #[logic]
    pub fn normal_side_log(self) -> DebitOrCredit {
        self.normal_side
    }
}

impl<C: Currency> NetBalances<C> {
    /// The totals these balances are derived from.
    #[cfg_attr(creusot, ensures(result == self.totals_log()))]
    pub fn totals(&self) -> BalanceTotals<C> {
        self.totals
    }

    /// The side the balances are seen from.
    #[cfg_attr(creusot, ensures(result == self.normal_side_log()))]
    pub fn normal_side(&self) -> DebitOrCredit {
        self.normal_side
    }

    /// The balance of one layer alone.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.totals_log().net38(layer, self.normal_side_log())
            && result.value_log().exponent_log() == self.totals_log().net_exponent(layer)
            && result.currency_log() == self.totals_log().currency_log()
    ))]
    pub fn net(&self, layer: Layer) -> SignedDecimalAmount<C> {
        SignedDecimalAmount::new(
            self.totals.net_value(layer, self.normal_side),
            self.totals.currency,
        )
    }

    /// The balance of the `Settled` layer.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.totals_log().net38(Layer::Settled, self.normal_side_log())
            && result.currency_log() == self.totals_log().currency_log()
    ))]
    pub fn settled(&self) -> SignedDecimalAmount<C> {
        self.net(Layer::Settled)
    }

    /// The balance of the `Pending` layer.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.totals_log().net38(Layer::Pending, self.normal_side_log())
            && result.currency_log() == self.totals_log().currency_log()
    ))]
    pub fn pending(&self) -> SignedDecimalAmount<C> {
        self.net(Layer::Pending)
    }

    /// The balance of the `Encumbrance` layer.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.totals_log().net38(Layer::Encumbrance, self.normal_side_log())
            && result.currency_log() == self.totals_log().currency_log()
    ))]
    pub fn encumbrance(&self) -> SignedDecimalAmount<C> {
        self.net(Layer::Encumbrance)
    }

    /// The balance of `layer` plus the balances of the layers below it.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.totals_log().available38(layer, self.normal_side_log())
            && result.currency_log() == self.totals_log().currency_log()
    ))]
    pub fn available(&self, layer: Layer) -> SignedDecimalAmount<C> {
        SignedDecimalAmount::new(
            self.totals.available_value(layer, self.normal_side),
            self.totals.currency,
        )
    }

    /// Whether the available balance of `layer` is above `limit`.
    #[cfg_attr(creusot, ensures(
        result == (self.totals_log().available38(layer, self.normal_side_log()) > limit.value38())
    ))]
    pub fn exceeds(&self, layer: Layer, limit: SignedDecimal) -> bool {
        self.totals.available_value(layer, self.normal_side) > limit
    }
}

/// serde for the totals (feature `serde`): a map of the currency code and the
/// six totals. Reading checks the invariant, so stored totals that do not fit
/// are rejected.
#[cfg(feature = "serde")]
mod serde_impls {
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

    use cala_money::{Currency, CurrencyCode, SignedDecimal};

    use super::BalanceTotals;

    #[derive(Serialize, Deserialize)]
    struct Stored {
        currency: CurrencyCode,
        settled_dr: SignedDecimal,
        settled_cr: SignedDecimal,
        pending_dr: SignedDecimal,
        pending_cr: SignedDecimal,
        encumbrance_dr: SignedDecimal,
        encumbrance_cr: SignedDecimal,
    }

    impl<C: Currency> Serialize for BalanceTotals<C> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            Stored {
                currency: self.currency.currency_code(),
                settled_dr: self.settled_dr,
                settled_cr: self.settled_cr,
                pending_dr: self.pending_dr,
                pending_cr: self.pending_cr,
                encumbrance_dr: self.encumbrance_dr,
                encumbrance_cr: self.encumbrance_cr,
            }
            .serialize(serializer)
        }
    }

    impl<'de, C: Currency> Deserialize<'de> for BalanceTotals<C> {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let stored = Stored::deserialize(deserializer)?;
            let currency = C::from_code(stored.currency)
                .map_err(|_| D::Error::custom("balance totals in another currency"))?;
            BalanceTotals::try_new(
                currency,
                stored.settled_dr,
                stored.settled_cr,
                stored.pending_dr,
                stored.pending_cr,
                stored.encumbrance_dr,
                stored.encumbrance_cr,
            )
            .map_err(|_| D::Error::custom("balance totals that do not fit"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use cala_money::{CurrencyCode, currencies::Usd};

    use DebitOrCredit::{Credit, Debit};
    use Layer::{Encumbrance, Pending, Settled};

    const USD: CurrencyCode = CurrencyCode::USD;

    fn ss(value: i128, exponent: u8) -> SignedDecimal {
        SignedDecimal::try_new(value < 0, value.unsigned_abs(), exponent).unwrap()
    }

    fn usd(value: i128, exponent: u8) -> SignedDecimalAmount<AnyCurrency> {
        SignedDecimalAmount::new(ss(value, exponent), USD)
    }

    fn parts(v: SignedDecimalAmount<AnyCurrency>) -> (bool, u128, u8) {
        let v = v.value();
        (v.is_negative(), v.units(), v.exponent())
    }

    /// Which case a rejection is, for each rejection type the totals return.
    trait Case {
        fn is_overflow(&self) -> bool;
        fn is_mismatch(&self) -> bool;
    }

    impl Case for Overflow {
        fn is_overflow(&self) -> bool {
            true
        }
        fn is_mismatch(&self) -> bool {
            false
        }
    }

    impl Case for CurrencyMismatch {
        fn is_overflow(&self) -> bool {
            false
        }
        fn is_mismatch(&self) -> bool {
            true
        }
    }

    impl Case for AmountRejection {
        fn is_overflow(&self) -> bool {
            matches!(self, AmountRejection::Overflow(_))
        }
        fn is_mismatch(&self) -> bool {
            matches!(self, AmountRejection::CurrencyMismatch(_))
        }
    }

    #[test]
    fn layer_pairs_the_debit_and_credit_totals() {
        let totals = sample();
        for layer in [Settled, Pending, Encumbrance] {
            let one = totals.layer(layer);
            assert_eq!(parts(one.debit), parts(totals.dr(layer)));
            assert_eq!(parts(one.credit), parts(totals.cr(layer)));
            let cumulative = totals.cumulative_layer(layer);
            assert_eq!(parts(cumulative.debit), parts(totals.cumulative_dr(layer)));
            assert_eq!(parts(cumulative.credit), parts(totals.cumulative_cr(layer)));
        }
        assert_eq!(parts(totals.layer(Settled).credit), (false, 25, 0));
    }

    fn overflow<T, E: Case>(result: Result<T, E>) -> bool {
        matches!(result, Err(e) if e.is_overflow())
    }

    fn mismatch<T, E: Case>(result: Result<T, E>) -> bool {
        matches!(result, Err(e) if e.is_mismatch())
    }

    fn max() -> SignedDecimal {
        SignedDecimal::try_new(false, u128::MAX, 0).unwrap()
    }

    fn max_usd() -> SignedDecimalAmount<AnyCurrency> {
        SignedDecimalAmount::new(max(), USD)
    }

    fn zero() -> BalanceTotals {
        BalanceTotals::zero(USD)
    }

    /// settled 10 dr / 25 cr, pending 3 dr / 1 cr, encumbrance 0.5 dr / 2 cr.
    fn sample() -> BalanceTotals {
        BalanceTotals::try_new(
            USD,
            ss(10, 0),
            ss(25, 0),
            ss(3, 0),
            ss(1, 0),
            ss(5, 1),
            ss(2, 0),
        )
        .unwrap()
    }

    #[test]
    fn zero_is_zero() {
        let zero = zero();
        assert_eq!(zero.currency(), USD);
        for layer in [Settled, Pending, Encumbrance] {
            assert_eq!(parts(zero.dr(layer)), (false, 0, 0));
            assert_eq!(parts(zero.cr(layer)), (false, 0, 0));
        }
    }

    #[test]
    fn try_new_keeps_the_totals() {
        let b = BalanceTotals::try_new(
            USD,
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
        assert_eq!(b.dr(Settled).currency(), USD);
    }

    #[test]
    fn try_new_rejects_totals_that_do_not_fit() {
        let zero = ss(0, 0);
        // cr - dr does not fit.
        assert!(overflow(BalanceTotals::try_new(
            USD,
            max().neg(),
            max(),
            zero,
            zero,
            zero,
            zero
        )));
        // Each total fits, the cumulative debit does not.
        assert!(overflow(BalanceTotals::try_new(
            USD,
            max(),
            zero,
            max(),
            zero,
            zero,
            zero
        )));
        // The settled net fits, the pending available does not.
        assert!(overflow(BalanceTotals::try_new(
            USD,
            zero,
            max(),
            max().neg(),
            zero,
            zero,
            zero
        )));
        // A coarse total that cannot be widened to the finer exponent.
        assert!(overflow(BalanceTotals::try_new(
            USD,
            max(),
            zero,
            zero,
            ss(1, 1),
            zero,
            zero
        )));
        // Near the limit but every computation fits.
        let half = SignedDecimal::try_new(false, u128::MAX / 4, 0).unwrap();
        assert!(BalanceTotals::try_new(USD, half, half, half, half, half, half).is_ok());
    }

    #[test]
    fn net_available_and_cumulative() {
        let b = sample();
        let credit = b.normalized(Credit);
        let debit = b.normalized(Debit);
        assert_eq!(credit.net(Settled), usd(15, 0));
        assert_eq!(debit.net(Settled), usd(-15, 0));
        assert_eq!(credit.net(Pending), usd(-2, 0));
        assert_eq!(credit.net(Encumbrance), usd(15, 1));
        assert_eq!(parts(credit.net(Encumbrance)), (false, 15, 1));
        assert_eq!(credit.settled(), usd(15, 0));
        assert_eq!(credit.pending(), usd(-2, 0));
        assert_eq!(credit.encumbrance(), usd(15, 1));

        assert_eq!(credit.available(Settled), usd(15, 0));
        assert_eq!(credit.available(Pending), usd(13, 0));
        assert_eq!(credit.available(Encumbrance), usd(145, 1));
        assert_eq!(debit.available(Settled), usd(-15, 0));
        assert_eq!(debit.available(Pending), usd(-13, 0));
        assert_eq!(debit.available(Encumbrance), usd(-145, 1));

        assert_eq!(b.cumulative_dr(Settled), usd(10, 0));
        assert_eq!(b.cumulative_dr(Pending), usd(13, 0));
        assert_eq!(b.cumulative_dr(Encumbrance), usd(135, 1));
        assert_eq!(b.cumulative_cr(Settled), usd(25, 0));
        assert_eq!(b.cumulative_cr(Pending), usd(26, 0));
        assert_eq!(b.cumulative_cr(Encumbrance), usd(28, 0));

        assert!(credit.exceeds(Pending, ss(12, 0)));
        assert!(!credit.exceeds(Pending, ss(13, 0)));
        assert!(debit.exceeds(Settled, ss(-16, 0)));

        assert_eq!(credit.totals(), b);
        assert_eq!(credit.normal_side(), Credit);
    }

    #[test]
    fn try_apply_changes_one_total() {
        for layer in [Settled, Pending, Encumbrance] {
            for direction in [Debit, Credit] {
                let b = zero().try_apply(layer, direction, usd(15, 1)).unwrap();
                let b = b.try_apply(layer, direction, usd(1, 3)).unwrap();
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
        let b = zero().try_apply(Settled, Credit, max_usd()).unwrap();
        assert!(overflow(b.try_apply(Settled, Credit, usd(1, 0))));
        // The total fits, but the cumulative debit would not.
        let b = zero().try_apply(Pending, Debit, max_usd()).unwrap();
        assert!(overflow(b.try_apply(Settled, Debit, usd(1, 0))));
        // A credit of one is still fine.
        assert!(b.try_apply(Settled, Credit, usd(1, 0)).is_ok());
    }

    #[test]
    fn try_apply_rejects_another_currency() {
        let btc = SignedDecimalAmount::new(ss(1, 0), CurrencyCode::BTC);
        assert!(mismatch(zero().try_apply(Settled, Credit, btc)));
    }

    #[test]
    fn try_diff_subtracts_each_total() {
        let since = sample();
        let now = since
            .try_apply(Settled, Credit, usd(5, 0))
            .unwrap()
            .try_apply(Pending, Debit, usd(25, 2))
            .unwrap();
        let d = now.try_diff(&since).unwrap();
        assert_eq!(d.cr(Settled), usd(5, 0));
        assert_eq!(parts(d.dr(Pending)), (false, 25, 2));
        assert_eq!(d.dr(Settled), usd(0, 0));
        assert_eq!(d.cr(Encumbrance), usd(0, 0));
        assert_eq!(since.try_diff(&now).unwrap().cr(Settled), usd(-5, 0));

        let big = zero().try_apply(Settled, Credit, max_usd()).unwrap();
        let low = zero()
            .try_apply(Settled, Credit, SignedDecimalAmount::new(max().neg(), USD))
            .unwrap();
        assert!(overflow(big.try_diff(&low)));
    }

    #[test]
    fn try_add_adds_each_total() {
        let a = sample();
        let b = zero()
            .try_apply(Settled, Credit, usd(5, 0))
            .unwrap()
            .try_apply(Pending, Debit, usd(25, 2))
            .unwrap();
        let sum = a.try_add(&b).unwrap();
        assert_eq!(sum.cr(Settled), usd(30, 0));
        assert_eq!(parts(sum.dr(Pending)), (false, 325, 2));
        assert_eq!(sum.dr(Settled), usd(10, 0));
        assert_eq!(sum.cr(Encumbrance), usd(2, 0));
        // Adding and then subtracting gives the totals back.
        assert_eq!(sum.try_diff(&b).unwrap().cr(Settled), usd(25, 0));

        let big = zero().try_apply(Settled, Credit, max_usd()).unwrap();
        assert!(overflow(big.try_add(&big)));
    }

    #[test]
    fn two_currencies_are_never_combined() {
        let usd_totals = sample();
        let btc_totals = BalanceTotals::zero(CurrencyCode::BTC);
        assert!(mismatch(usd_totals.try_add(&btc_totals)));
        assert!(mismatch(usd_totals.try_diff(&btc_totals)));
    }

    #[test]
    fn static_and_runtime_forms_convert() {
        let any = sample();
        let typed: BalanceTotals<Usd> = any.try_into_static().unwrap();
        assert_eq!(typed.currency(), USD);
        assert_eq!(typed.cr(Settled).value(), ss(25, 0));
        assert_eq!(
            typed.normalized(Credit).available(Pending).value(),
            ss(13, 0)
        );
        assert_eq!(typed.into_any(), any);
        assert!(mismatch(
            BalanceTotals::zero(CurrencyCode::BTC).try_into_static::<Usd>()
        ));
        // The same operations work on the static form.
        let sum = typed.try_add(&typed).unwrap();
        assert_eq!(sum.cr(Settled).value(), ss(50, 0));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_round_trips_and_checks_the_invariant() {
        let totals = sample();
        let json = serde_json::to_value(totals).unwrap();
        assert_eq!(json["currency"], "USD");
        assert_eq!(json["encumbrance_dr"], "0.5");
        let back: BalanceTotals = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, totals);
        let typed: BalanceTotals<Usd> = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(typed.into_any(), totals);
        assert!(
            serde_json::from_value::<BalanceTotals<cala_money::currencies::Btc>>(json.clone())
                .is_err()
        );
        let mut broken = json;
        broken["settled_dr"] = format!("-{}", u128::MAX).into();
        broken["settled_cr"] = u128::MAX.to_string().into();
        assert!(serde_json::from_value::<BalanceTotals>(broken).is_err());
    }
}
