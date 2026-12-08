//! `NonZeroAmount`: an amount known not to be zero.

use crate::{Amount, Currency};

#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*};

/// An [`Amount`] that is not zero. A function that takes one cannot be handed
/// an empty payment, withdrawal or fee.
#[derive(Debug)]
pub struct NonZeroAmount<C: Currency, const SUB: u8 = 0> {
    amount: Amount<C, SUB>,
}

impl<C: Currency, const SUB: u8> Clone for NonZeroAmount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency, const SUB: u8> Copy for NonZeroAmount<C, SUB> {}

#[cfg(creusot)]
impl<C: Currency, const SUB: u8> Invariant for NonZeroAmount<C, SUB> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { self.units_log() != 0 }
    }
}

#[cfg(creusot)]
impl<C: Currency, const SUB: u8> NonZeroAmount<C, SUB> {
    /// The units, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn units_log(self) -> Int {
        pearlite! { self.amount.units_log() }
    }

    /// The currency.
    #[logic]
    pub fn currency_log(self) -> C {
        self.amount.currency_log()
    }
}

impl<C: Currency, const SUB: u8> NonZeroAmount<C, SUB> {
    /// `amount`, when it is not zero. `None` exactly for zero.
    #[cfg_attr(creusot, ensures(match result {
        Some(n) => n.units_log() == amount.units_log()
            && n.currency_log() == amount.currency_log(),
        None => amount.units_log() == 0,
    }))]
    pub fn new(amount: Amount<C, SUB>) -> Option<Self> {
        if amount.is_zero() {
            None
        } else {
            Some(Self { amount })
        }
    }

    /// The amount. Never zero.
    #[cfg_attr(creusot, ensures(
        result.units_log() == self.units_log()
            && result.units_log() != 0
            && result.currency_log() == self.currency_log()
    ))]
    pub fn get(self) -> Amount<C, SUB> {
        self.amount
    }
}

impl<C: Currency, const SUB: u8> Amount<C, SUB> {
    /// This amount as a [`NonZeroAmount`]. `None` exactly for zero.
    #[cfg_attr(creusot, ensures(match result {
        Some(n) => n.units_log() == self.units_log()
            && n.currency_log() == self.currency_log(),
        None => self.units_log() == 0,
    }))]
    pub fn non_zero(self) -> Option<NonZeroAmount<C, SUB>> {
        NonZeroAmount::new(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currencies::Usd;

    #[test]
    fn zero_has_no_non_zero_form() {
        assert!(Amount::<Usd>::zero().non_zero().is_none());
        assert!(NonZeroAmount::new(Amount::<Usd>::zero()).is_none());
        let one = Amount::<Usd>::from_units(1).non_zero().unwrap();
        assert_eq!(one.get().units(), 1);
        let max = Amount::<Usd, 3>::from_units(u128::MAX).non_zero().unwrap();
        assert_eq!(max.get().units(), u128::MAX);
    }
}
