//! The rejection types of the crate.

use cala_money::{CurrencyCode, Overflow, SignedDecimal};

use crate::primitives::Layer;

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
