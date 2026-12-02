//! C6: an amount whose currency is known only at run time.

use creusot_std::prelude::*;
// The prelude exports Creusot's own `Clone` and `PartialEq` derives (with
// specifications); name them explicitly to resolve the clash with std's.
use creusot_std::prelude::{Clone, PartialEq};
use money_creusot::raw;

/// A currency chosen at run time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, DeepModel)]
pub enum CurrencyCode {
    Usd,
    Btc,
}

/// An amount in a currency chosen at run time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, DeepModel)]
pub struct AnyAmount {
    pub units: u128,
    pub currency: CurrencyCode,
}

impl AnyAmount {
    /// `self + other`. `None` when the currencies differ or the sum overflows;
    /// the result keeps the currency.
    #[ensures(match result {
        Some(s) => self.currency == other.currency
            && s.currency == self.currency
            && s.units@ == self.units@ + other.units@,
        None => self.currency != other.currency
            || self.units@ + other.units@ > u128::MAX@,
    })]
    pub fn checked_add(self, other: AnyAmount) -> Option<AnyAmount> {
        if self.currency != other.currency {
            return None;
        }
        raw::checked_add(self.units, other.units).map(|units| AnyAmount {
            units,
            currency: self.currency,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_currency_only() {
        let usd = |units| AnyAmount {
            units,
            currency: CurrencyCode::Usd,
        };
        let btc = AnyAmount {
            units: 1,
            currency: CurrencyCode::Btc,
        };
        assert_eq!(usd(2).checked_add(usd(3)), Some(usd(5)));
        assert_eq!(usd(2).checked_add(btc), None);
        assert_eq!(usd(u128::MAX).checked_add(usd(1)), None);
    }
}
