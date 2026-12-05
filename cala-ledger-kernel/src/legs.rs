//! The double-entry check: the legs of a transaction sum to zero in every
//! currency and layer.

use cala_money::{CurrencyCode, Overflow, SignedDecimal};

use crate::primitives::{DebitOrCredit, Layer};

#[cfg(creusot)]
use creusot_std::{
    logic::{Int, Seq},
    macros::*,
    model::DeepModel,
};

/// One entry of a transaction, as the double-entry check sees it.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq))]
pub struct Leg {
    pub currency: CurrencyCode,
    pub layer: Layer,
    pub direction: DebitOrCredit,
    pub units: SignedDecimal,
}

/// Why a set of legs was rejected.
#[derive(Debug, errlanes::Rejection)]
#[rejection(creusot)]
pub enum LegsRejection {
    /// The legs of one (currency, layer) do not sum to zero. `difference` is
    /// their net: credits minus debits.
    #[rejection(code = "LEGS_UNBALANCED")]
    #[error("the legs of a currency and layer do not sum to zero")]
    Unbalanced {
        currency: CurrencyCode,
        layer: Layer,
        difference: SignedDecimal,
    },
    /// A running total did not fit.
    #[error("{0}")]
    #[rejection(delegate, from)]
    Overflow(Overflow),
}

// Equality for tests and callers. A normal build only: no proof compares
// rejections.
#[cfg(not(creusot))]
impl PartialEq for LegsRejection {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Unbalanced {
                    currency,
                    layer,
                    difference,
                },
                Self::Unbalanced {
                    currency: other_currency,
                    layer: other_layer,
                    difference: other_difference,
                },
            ) => {
                currency == other_currency && layer == other_layer && difference == other_difference
            }
            (Self::Overflow(_), Self::Overflow(_)) => true,
            _ => false,
        }
    }
}

/// What one leg adds to the net of the group with currency model `currency`
/// and layer model `layer`: `+units` for a credit, `-units` for a debit, and
/// nothing for a leg of another group (all multiplied by `10^38`).
#[cfg(creusot)]
#[logic(open)]
pub fn contribution38(leg: Leg, currency: Int, layer: Int) -> Int {
    pearlite! {
        if leg.currency.deep_model() == currency && leg.layer.deep_model() == layer {
            match leg.direction {
                DebitOrCredit::Credit => leg.units.value38(),
                DebitOrCredit::Debit => -leg.units.value38(),
            }
        } else {
            0
        }
    }
}

/// The net of the first `n` legs of `legs` for one group, by the models of its
/// currency and layer.
#[cfg(creusot)]
#[logic(open)]
#[variant(n)]
pub fn net38_prefix(legs: Seq<Leg>, n: Int, currency: Int, layer: Int) -> Int {
    pearlite! {
        if n <= 0 {
            0
        } else {
            net38_prefix(legs, n - 1, currency, layer) + contribution38(legs[n - 1], currency, layer)
        }
    }
}

/// `net38(legs, currency, layer)`: the sum, over the legs with that currency
/// and layer, of `+units.value38()` for a credit and `-units.value38()` for a
/// debit.
#[cfg(creusot)]
#[logic(open)]
pub fn net38(legs: Seq<Leg>, currency: CurrencyCode, layer: Layer) -> Int {
    pearlite! { net38_prefix(legs, legs.len(), currency.deep_model(), layer.deep_model()) }
}

/// A group with no leg among the first `n` has a net of zero.
#[cfg(creusot)]
#[logic]
#[variant(n)]
#[requires(0 <= n && n <= legs.len())]
#[ensures(forall<currency: Int, layer: Int>
    (forall<k: Int> 0 <= k && k < n ==>
        !(legs[k].currency.deep_model() == currency && legs[k].layer.deep_model() == layer))
    ==> net38_prefix(legs, n, currency, layer) == 0)]
pub fn lemma_absent_group(legs: Seq<Leg>, n: Int) {
    if n > 0 {
        lemma_absent_group(legs, n - 1)
    }
}

/// Whether two legs are in the same group.
#[cfg_attr(creusot, ensures(result == (a.currency.deep_model() == b.currency.deep_model()
    && a.layer.deep_model() == b.layer.deep_model())))]
fn same_group(a: &Leg, b: &Leg) -> bool {
    let same_layer = matches!(
        (a.layer, b.layer),
        (Layer::Settled, Layer::Settled)
            | (Layer::Pending, Layer::Pending)
            | (Layer::Encumbrance, Layer::Encumbrance)
    );
    same_layer && a.currency == b.currency
}

/// The net of the group of `of`, summed over all legs in order.
#[cfg_attr(creusot, ensures(match result {
    Ok(total) => total.value38()
        == net38_prefix(legs@, legs@.len(), of.currency.deep_model(), of.layer.deep_model()),
    Err(_) => true,
}))]
// The `match` is written out instead of `?`, as in `check_balanced`.
#[allow(clippy::question_mark)]
fn group_total(legs: &[Leg], of: &Leg) -> Result<SignedDecimal, Overflow> {
    let mut total = SignedDecimal::zero();
    let mut j: usize = 0;
    #[cfg_attr(creusot, invariant(j@ <= legs@.len()))]
    #[cfg_attr(creusot, invariant(total.value38()
        == net38_prefix(legs@, j@, of.currency.deep_model(), of.layer.deep_model())))]
    #[cfg_attr(creusot, variant(legs@.len() - j@))]
    while j < legs.len() {
        let leg = match legs.get(j) {
            Some(leg) => leg,
            // Proved unreachable: `j < legs.len()`.
            None => return Err(Overflow),
        };
        if same_group(leg, of) {
            let next = match leg.direction {
                DebitOrCredit::Credit => total.checked_add(leg.units),
                DebitOrCredit::Debit => total.checked_sub(leg.units),
            };
            total = match next {
                Ok(next) => next,
                Err(overflow) => return Err(overflow),
            };
        }
        j = match j.checked_add(1) {
            Some(next) => next,
            // Proved unreachable: `j < legs.len() <= usize::MAX`.
            None => return Err(Overflow),
        };
    }
    Ok(total)
}

/// Checks that the legs balance: in every currency and layer, the credits
/// minus the debits are zero. Units are signed and may be negative.
///
/// When several groups are unbalanced, the first in leg order is reported.
/// `Overflow` carries no claim: whether a running total fits depends on the
/// order of the legs.
#[cfg_attr(creusot, ensures(match result {
    Ok(()) => forall<currency: CurrencyCode, layer: Layer> net38(legs@, currency, layer) == 0,
    Err(LegsRejection::Unbalanced { currency, layer, difference }) =>
        difference.value38() == net38(legs@, currency, layer) && difference.value38() != 0,
    Err(LegsRejection::Overflow(_)) => true,
}))]
// The `match` is written out instead of `?`, as `cala-money` does: Creusot
// gives the `Try` desugaring no specification to reason with.
#[allow(clippy::question_mark)]
pub fn check_balanced(legs: &[Leg]) -> Result<(), LegsRejection> {
    let mut i: usize = 0;
    #[cfg_attr(creusot, invariant(i@ <= legs@.len()))]
    #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < i@ ==>
        net38_prefix(legs@, legs@.len(), legs@[k].currency.deep_model(), legs@[k].layer.deep_model())
            == 0))]
    #[cfg_attr(creusot, variant(legs@.len() - i@))]
    while i < legs.len() {
        let leg = match legs.get(i) {
            Some(leg) => leg,
            // Proved unreachable: `i < legs.len()`.
            None => return Err(LegsRejection::Overflow(Overflow)),
        };
        let total = match group_total(legs, leg) {
            Ok(total) => total,
            Err(overflow) => return Err(LegsRejection::Overflow(overflow)),
        };
        if !total.is_zero() {
            return Err(LegsRejection::Unbalanced {
                currency: leg.currency,
                layer: leg.layer,
                difference: total,
            });
        }
        i = match i.checked_add(1) {
            Some(next) => next,
            // Proved unreachable: `i < legs.len() <= usize::MAX`.
            None => return Err(LegsRejection::Overflow(Overflow)),
        };
    }
    proof_assert!({
        lemma_absent_group(legs@, legs@.len());
        true
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ss(value: i128, exponent: u8) -> SignedDecimal {
        SignedDecimal::try_new(value < 0, value.unsigned_abs(), exponent).unwrap()
    }

    fn leg(
        currency: CurrencyCode,
        layer: Layer,
        direction: DebitOrCredit,
        units: SignedDecimal,
    ) -> Leg {
        Leg {
            currency,
            layer,
            direction,
            units,
        }
    }

    use DebitOrCredit::{Credit, Debit};
    const USD: CurrencyCode = CurrencyCode::USD;
    const BTC: CurrencyCode = CurrencyCode::BTC;

    #[test]
    fn no_legs_balance() {
        assert_eq!(check_balanced(&[]), Ok(()));
    }

    #[test]
    fn mixed_currencies_and_layers_balance() {
        let legs = [
            leg(USD, Layer::Settled, Debit, ss(100, 0)),
            leg(BTC, Layer::Pending, Credit, ss(5, 8)),
            leg(USD, Layer::Settled, Credit, ss(100, 0)),
            leg(USD, Layer::Pending, Credit, ss(7, 1)),
            leg(BTC, Layer::Pending, Debit, ss(5, 8)),
            leg(USD, Layer::Pending, Debit, ss(7, 1)),
        ];
        assert_eq!(check_balanced(&legs), Ok(()));
    }

    #[test]
    fn reports_the_first_unbalanced_group() {
        let legs = [
            leg(USD, Layer::Settled, Debit, ss(100, 0)),
            leg(BTC, Layer::Pending, Credit, ss(5, 8)),
            leg(USD, Layer::Settled, Credit, ss(100, 0)),
            leg(USD, Layer::Pending, Credit, ss(7, 1)),
            leg(BTC, Layer::Pending, Debit, ss(4, 8)),
            leg(USD, Layer::Settled, Credit, ss(3, 0)),
        ];
        match check_balanced(&legs) {
            Err(LegsRejection::Unbalanced {
                currency,
                layer,
                difference,
            }) => {
                // The USD settled group (first leg) is off by +3; the BTC
                // pending group, also unbalanced, comes later in leg order.
                assert_eq!(currency, USD);
                assert_eq!(layer, Layer::Settled);
                assert_eq!(difference, ss(3, 0));
            }
            other => panic!("expected an unbalanced group, got {other:?}"),
        }
    }

    #[test]
    fn same_currency_on_two_layers_is_two_groups() {
        let legs = [
            leg(USD, Layer::Settled, Debit, ss(10, 0)),
            leg(USD, Layer::Pending, Credit, ss(10, 0)),
        ];
        assert_eq!(
            check_balanced(&legs),
            Err(LegsRejection::Unbalanced {
                currency: USD,
                layer: Layer::Settled,
                difference: ss(-10, 0),
            })
        );
    }

    #[test]
    fn a_single_leg_is_unbalanced() {
        let legs = [leg(USD, Layer::Encumbrance, Credit, ss(25, 1))];
        assert_eq!(
            check_balanced(&legs),
            Err(LegsRejection::Unbalanced {
                currency: USD,
                layer: Layer::Encumbrance,
                difference: ss(25, 1),
            })
        );
    }

    #[test]
    fn negative_units_are_accepted() {
        let legs = [
            leg(USD, Layer::Settled, Debit, ss(-10, 0)),
            leg(USD, Layer::Settled, Credit, ss(-10, 0)),
        ];
        assert_eq!(check_balanced(&legs), Ok(()));
        let legs = [
            leg(USD, Layer::Settled, Debit, ss(-10, 0)),
            leg(USD, Layer::Settled, Debit, ss(10, 0)),
        ];
        assert_eq!(check_balanced(&legs), Ok(()));
    }

    #[test]
    fn different_exponents_cancel() {
        let legs = [
            leg(USD, Layer::Settled, Credit, ss(150, 2)),
            leg(USD, Layer::Settled, Debit, ss(15, 1)),
        ];
        assert_eq!(check_balanced(&legs), Ok(()));
    }

    #[test]
    fn a_running_total_that_does_not_fit_is_overflow() {
        let max = SignedDecimal::try_new(false, u128::MAX, 0).unwrap();
        let legs = [
            leg(USD, Layer::Settled, Credit, max),
            leg(USD, Layer::Settled, Credit, max),
            leg(USD, Layer::Settled, Debit, max),
            leg(USD, Layer::Settled, Debit, max),
        ];
        assert_eq!(
            check_balanced(&legs),
            Err(LegsRejection::Overflow(Overflow))
        );
    }
}
