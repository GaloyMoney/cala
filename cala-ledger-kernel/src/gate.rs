//! The milestone 0 gates (handoff section 5): a contract proved against
//! `cala-money`'s contracts across the crate boundary, and the smallest total
//! accessor. Both are replaced by the double-entry check and `Balance`.

use cala_money::{MoneyRejection, SignedDecimal};

use crate::fit::fit_sub;

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, macros::*};

/// Gate 1: `a + b`, stated with `value38`.
#[cfg_attr(creusot, ensures(match result {
    Ok(sum) => sum.value38() == a.value38() + b.value38(),
    Err(_) => true,
}))]
pub fn gate_add(a: SignedDecimal, b: SignedDecimal) -> Result<SignedDecimal, MoneyRejection> {
    a.checked_add(b)
}

/// Gate 3: two totals whose difference `cr - dr` is known to fit.
#[derive(Clone, Copy, Debug)]
pub struct GatePair {
    cr: SignedDecimal,
    dr: SignedDecimal,
}

#[cfg(creusot)]
impl Invariant for GatePair {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! {
            step_ok(
                self.cr_log().value38(), self.cr_log().exponent_log(),
                -self.dr_log().value38(), self.dr_log().exponent_log(),
            )
        }
    }
}

#[cfg(creusot)]
impl GatePair {
    /// The credit total.
    #[logic]
    pub fn cr_log(self) -> SignedDecimal {
        self.cr
    }

    /// The debit total.
    #[logic]
    pub fn dr_log(self) -> SignedDecimal {
        self.dr
    }
}

impl GatePair {
    /// `Ok` exactly when `cr - dr` fits.
    #[cfg_attr(creusot, ensures(match result {
        Ok(pair) => pair.cr_log() == cr && pair.dr_log() == dr,
        Err(MoneyRejection::Overflow) =>
            !step_ok(cr.value38(), cr.exponent_log(), -dr.value38(), dr.exponent_log()),
        Err(_) => false,
    }))]
    pub fn try_new(cr: SignedDecimal, dr: SignedDecimal) -> Result<Self, MoneyRejection> {
        match fit_sub(cr, dr) {
            Ok(_) => Ok(Self { cr, dr }),
            Err(_) => Err(MoneyRejection::Overflow),
        }
    }

    /// `cr - dr`. Total.
    #[cfg_attr(creusot, ensures(result.value38() == self.cr_log().value38() - self.dr_log().value38()))]
    pub fn net(&self) -> SignedDecimal {
        proof_assert!({
            self.cr.lemma_invariant();
            self.dr.lemma_invariant();
            lemma_add_overflows(
                self.cr.negative_log(),
                self.cr.magnitude_log(),
                !self.dr.negative_log() && self.dr.magnitude_log().units_log() != 0,
                self.dr.magnitude_log(),
            );
            true
        });
        match self.cr.checked_sub(self.dr) {
            Ok(value) => value,
            // Proved unreachable: the invariant says the subtraction fits, and
            // the contract could not hold for this value otherwise.
            Err(_) => SignedDecimal::zero(),
        }
    }
}
