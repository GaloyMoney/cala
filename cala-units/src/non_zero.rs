//! `NonZero<Q>`: a quantity known not to be zero.

use crate::{FixedPoint, Quantity, Scale, Sign, Unit};

#[cfg(creusot)]
use creusot_std::{invariant::Invariant, macros::*, model::DeepModel};

/// A quantity that is not zero. A function that takes one cannot be handed an
/// empty payment, withdrawal or fee.
#[derive(Debug)]
pub struct NonZero<Q> {
    value: Q,
}

impl<Q: Copy> Clone for NonZero<Q> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Q: Copy> Copy for NonZero<Q> {}

#[cfg(creusot)]
impl<U: Unit, Sc: Scale, S: Sign> Invariant for NonZero<Quantity<U, FixedPoint<Sc, S>>> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { self.get_log().number_log().value38() != 0 }
    }
}

#[cfg(creusot)]
impl<Q> NonZero<Q> {
    /// The value.
    #[logic]
    pub fn get_log(self) -> Q {
        self.value
    }
}

impl<Q> NonZero<Q> {
    /// The value, by reference.
    #[cfg_attr(creusot, ensures(*result == self.get_log()))]
    pub(crate) fn value_ref(&self) -> &Q {
        &self.value
    }
}

impl<U: Unit, Sc: Scale, S: Sign> NonZero<Quantity<U, FixedPoint<Sc, S>>> {
    /// `value`, when it is not zero. `None` exactly for zero.
    #[cfg_attr(creusot, ensures(match result {
        Some(n) => n.get_log() == value,
        None => value.number_log().value38() == 0,
    }))]
    pub fn new(value: Quantity<U, FixedPoint<Sc, S>>) -> Option<Self> {
        if value.is_zero() {
            None
        } else {
            Some(Self { value })
        }
    }

    /// The value. Never zero.
    #[cfg_attr(creusot, ensures(result == self.get_log() && result.number_log().value38() != 0))]
    pub fn get(self) -> Quantity<U, FixedPoint<Sc, S>> {
        self.value
    }
}

impl<U: Unit, Sc: Scale, S: Sign> Quantity<U, FixedPoint<Sc, S>> {
    /// This quantity as a [`NonZero`]. `None` exactly for zero.
    #[cfg_attr(creusot, ensures(match result {
        Some(n) => n.get_log() == self,
        None => self.number_log().value38() == 0,
    }))]
    pub fn non_zero(self) -> Option<NonZero<Self>> {
        NonZero::new(self)
    }
}

#[cfg(creusot)]
impl<Q: DeepModel> DeepModel for NonZero<Q> {
    type DeepModelTy = Q::DeepModelTy;

    #[logic(open)]
    fn deep_model(self) -> Q::DeepModelTy {
        self.get_log().deep_model()
    }
}

/// By the value.
#[cfg(not(creusot))]
impl<Q: Copy + PartialEq> PartialEq for NonZero<Q> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

/// The same impl for `cargo creusot`, which needs the model of `Q` named in
/// the bound.
#[cfg(creusot)]
impl<Q: Copy + PartialEq + DeepModel> PartialEq for NonZero<Q> {
    #[ensures(result == ((*self).deep_model() == (*other).deep_model()))]
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

#[cfg(not(creusot))]
impl<Q: Copy + Eq> Eq for NonZero<Q> {}

#[cfg(creusot)]
impl<Q: Copy + Eq + DeepModel> Eq for NonZero<Q> {}

#[cfg(test)]
mod tests {
    use crate::{Money, currencies::Usd};

    #[test]
    fn zero_has_no_non_zero_form() {
        assert!(Money::<Usd>::zero().non_zero().is_none());
        let one = Money::<Usd>::from_minor(1);
        assert_eq!(one.non_zero().unwrap().get(), one);
    }
}
