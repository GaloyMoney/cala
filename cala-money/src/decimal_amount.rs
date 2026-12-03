//! `DecimalAmount<C>` and `SignedDecimalAmount<C>`: amounts whose currency is
//! in the type and whose precision is known only at runtime. A balance read
//! produces one: the currency is known, the stored precision is not.

use core::cmp::Ordering;
use core::marker::PhantomData;

use crate::{
    Amount, CurrencyCode, Decimal, MoneyRejection, Rounding, SignedAmount, SignedDecimal,
    StaticCurrency,
};

#[cfg(creusot)]
use crate::{amount::unit_exponent_log, spec::*};
#[cfg(creusot)]
use creusot_std::{
    logic::{
        Int,
        ord::{OrdLogic, PartialOrdLogic},
    },
    macros::*,
    model::DeepModel,
};

/// An amount of currency `C` at a runtime precision.
#[derive(Debug)]
pub struct DecimalAmount<C: StaticCurrency> {
    value: Decimal,
    _currency: PhantomData<C>,
}

impl<C: StaticCurrency> Clone for DecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: StaticCurrency> Copy for DecimalAmount<C> {}

#[cfg(creusot)]
impl<C: StaticCurrency> DecimalAmount<C> {
    /// The value, as a [`Decimal`].
    #[logic]
    pub fn value_log(self) -> Decimal {
        self.value
    }

    /// The value multiplied by `10^38`.
    #[logic(open)]
    pub fn value38(self) -> Int {
        self.value_log().value38()
    }
}

#[cfg(creusot)]
impl<C: StaticCurrency> DeepModel for DecimalAmount<C> {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.value38()
    }
}

impl<C: StaticCurrency> DecimalAmount<C> {
    /// An amount of `C` from a runtime currency and value. `CurrencyMismatch`
    /// exactly when `currency` is not `C::CODE`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value_log() == value && currency.deep_model() == C::CODE.deep_model(),
        Err(MoneyRejection::CurrencyMismatch) =>
            currency.deep_model() != C::CODE.deep_model(),
        Err(_) => false,
    }))]
    pub fn try_new(currency: CurrencyCode, value: Decimal) -> Result<Self, MoneyRejection> {
        if currency != C::CODE {
            return Err(MoneyRejection::CurrencyMismatch);
        }
        Ok(Self::from_value(value))
    }

    /// An amount of `C` with this value.
    #[cfg_attr(creusot, ensures(result.value_log() == value))]
    pub(crate) fn from_value(value: Decimal) -> Self {
        Self {
            value,
            _currency: PhantomData,
        }
    }

    /// The value.
    #[cfg_attr(creusot, ensures(result == self.value_log()))]
    pub fn into_decimal(self) -> Decimal {
        self.value
    }

    /// The currency, `C::CODE`.
    pub fn currency(self) -> CurrencyCode {
        C::CODE
    }

    /// The same value as an `Amount<C, SUB>`. A stored precision coarser than
    /// (or equal to) `C::MINOR_EXPONENT + SUB` is widened (`Overflow` when it
    /// does not fit); a finer one succeeds only when the extra digits are zero
    /// (`Inexact`).
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value38() == self.value38(),
        Err(MoneyRejection::Overflow) =>
            unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
            && self.value_log().units_log() * pow10_spec(
                unit_exponent_log::<C, SUB>() - self.value_log().exponent_log()) > u128::MAX@,
        Err(MoneyRejection::Inexact) =>
            unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
            && self.value_log().units_log() % pow10_spec(
                self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()) != 0,
        Err(_) => false,
    }))]
    pub fn to_exact<const SUB: u8>(self) -> Result<Amount<C, SUB>, MoneyRejection> {
        match self.value.rescale_exact(Amount::<C, SUB>::exponent()) {
            Ok(decimal) => Ok(Amount::from_units(decimal.units())),
            Err(e) => Err(e),
        }
    }

    /// As [`DecimalAmount::to_exact`], but rounds with `rounding` where
    /// `to_exact` would return `Inexact`. It can still return `Overflow`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => (unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
                ==> a.value38() == self.value38())
            && (unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
                ==> a.units_log() == round_div(
                    self.value_log().units_log(),
                    pow10_spec(self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()),
                    rounding)),
        Err(MoneyRejection::Overflow) =>
            (unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
                && self.value_log().units_log() * pow10_spec(
                    unit_exponent_log::<C, SUB>() - self.value_log().exponent_log())
                    > u128::MAX@)
            || (unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
                && round_div(
                    self.value_log().units_log(),
                    pow10_spec(self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()),
                    rounding) > u128::MAX@),
        Err(_) => false,
    }))]
    pub fn round_to<const SUB: u8>(
        self,
        rounding: Rounding,
    ) -> Result<Amount<C, SUB>, MoneyRejection> {
        match self.value.rescale(Amount::<C, SUB>::exponent(), rounding) {
            Ok(decimal) => Ok(Amount::from_units(decimal.units())),
            Err(e) => Err(e),
        }
    }

    /// `self + other`, as [`Decimal::checked_add`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() + other.value38(),
        Err(MoneyRejection::Overflow) => self.value_log().aligned_units(other.value_log())
            + other.value_log().aligned_units(self.value_log()) > u128::MAX@,
        Err(_) => false,
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyRejection> {
        match self.value.checked_add(other.value) {
            Ok(value) => Ok(Self::from_value(value)),
            Err(e) => Err(e),
        }
    }

    /// `self - other`, as [`Decimal::checked_sub`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() - other.value38(),
        Err(MoneyRejection::Negative) => other.value38() > self.value38(),
        Err(MoneyRejection::Overflow) => other.value38() <= self.value38()
            && self.value_log().aligned_units(other.value_log()) > u128::MAX@,
        Err(_) => false,
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyRejection> {
        match self.value.checked_sub(other.value) {
            Ok(value) => Ok(Self::from_value(value)),
            Err(e) => Err(e),
        }
    }
}

impl<C: StaticCurrency, const SUB: u8> From<Amount<C, SUB>> for DecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: Amount<C, SUB>) -> Self {
        Self::from_value(value.to_decimal())
    }
}

impl<C: StaticCurrency> PartialEq for DecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<C: StaticCurrency> Eq for DecimalAmount<C> {}

impl<C: StaticCurrency> PartialOrd for DecimalAmount<C> {
    #[cfg_attr(creusot, ensures(
        result == (*self).deep_model().partial_cmp_log((*other).deep_model())
    ))]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<C: StaticCurrency> Ord for DecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().cmp_log((*other).deep_model())))]
    fn cmp(&self, other: &Self) -> Ordering {
        self.value.cmp(&other.value)
    }
}

// ------------------------------------------------------------------ signed

/// A signed amount of currency `C` at a runtime precision.
#[derive(Debug)]
pub struct SignedDecimalAmount<C: StaticCurrency> {
    value: SignedDecimal,
    _currency: PhantomData<C>,
}

impl<C: StaticCurrency> Clone for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: StaticCurrency> Copy for SignedDecimalAmount<C> {}

#[cfg(creusot)]
impl<C: StaticCurrency> SignedDecimalAmount<C> {
    /// The value, as a [`SignedDecimal`].
    #[logic]
    pub fn value_log(self) -> SignedDecimal {
        self.value
    }

    /// The value multiplied by `10^38`.
    #[logic(open)]
    pub fn value38(self) -> Int {
        self.value_log().value38()
    }
}

#[cfg(creusot)]
impl<C: StaticCurrency> DeepModel for SignedDecimalAmount<C> {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.value38()
    }
}

impl<C: StaticCurrency> SignedDecimalAmount<C> {
    /// A signed amount of `C` from a runtime currency and value.
    /// `CurrencyMismatch` exactly when `currency` is not `C::CODE`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value_log() == value && currency.deep_model() == C::CODE.deep_model(),
        Err(MoneyRejection::CurrencyMismatch) =>
            currency.deep_model() != C::CODE.deep_model(),
        Err(_) => false,
    }))]
    pub fn try_new(currency: CurrencyCode, value: SignedDecimal) -> Result<Self, MoneyRejection> {
        if currency != C::CODE {
            return Err(MoneyRejection::CurrencyMismatch);
        }
        Ok(Self::from_value(value))
    }

    /// A signed amount of `C` with this value.
    #[cfg_attr(creusot, ensures(result.value_log() == value))]
    pub(crate) fn from_value(value: SignedDecimal) -> Self {
        Self {
            value,
            _currency: PhantomData,
        }
    }

    /// The value.
    #[cfg_attr(creusot, ensures(result == self.value_log()))]
    pub fn into_decimal(self) -> SignedDecimal {
        self.value
    }

    /// The currency, `C::CODE`.
    pub fn currency(self) -> CurrencyCode {
        C::CODE
    }

    /// The same value as a `SignedAmount<C, SUB>`; as
    /// [`DecimalAmount::to_exact`] on the magnitude.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value38() == self.value38(),
        Err(MoneyRejection::Overflow) =>
            unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
            && self.value_log().magnitude_log().units_log() * pow10_spec(
                unit_exponent_log::<C, SUB>() - self.value_log().exponent_log()) > u128::MAX@,
        Err(MoneyRejection::Inexact) =>
            unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
            && self.value_log().magnitude_log().units_log() % pow10_spec(
                self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()) != 0,
        Err(_) => false,
    }))]
    pub fn to_exact<const SUB: u8>(self) -> Result<SignedAmount<C, SUB>, MoneyRejection> {
        match self.value.rescale_exact(SignedAmount::<C, SUB>::exponent()) {
            Ok(decimal) => {
                proof_assert!({
                    lemma_pow10_pos(38 - decimal.exponent_log());
                    true
                });
                proof_assert!(decimal.negative_log() == (decimal.value38() < 0));
                Ok(SignedAmount::new(decimal.is_negative(), decimal.units()))
            }
            Err(e) => Err(e),
        }
    }

    /// As [`SignedDecimalAmount::to_exact`], but rounds the magnitude with
    /// `rounding` where `to_exact` would return `Inexact`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => (unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
                ==> a.value38() == self.value38())
            && (unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
                ==> a.magnitude_log() == round_div(
                    self.value_log().magnitude_log().units_log(),
                    pow10_spec(self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()),
                    rounding)
                && a.negative_log()
                    == (self.value_log().negative_log() && a.magnitude_log() != 0)),
        Err(MoneyRejection::Overflow) =>
            (unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
                && self.value_log().magnitude_log().units_log() * pow10_spec(
                    unit_exponent_log::<C, SUB>() - self.value_log().exponent_log())
                    > u128::MAX@)
            || (unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
                && round_div(
                    self.value_log().magnitude_log().units_log(),
                    pow10_spec(self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()),
                    rounding) > u128::MAX@),
        Err(_) => false,
    }))]
    pub fn round_to<const SUB: u8>(
        self,
        rounding: Rounding,
    ) -> Result<SignedAmount<C, SUB>, MoneyRejection> {
        match self
            .value
            .rescale(SignedAmount::<C, SUB>::exponent(), rounding)
        {
            Ok(decimal) => Ok(SignedAmount::new(decimal.is_negative(), decimal.units())),
            Err(e) => Err(e),
        }
    }

    /// `self + other`, as [`SignedDecimal::checked_add`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() + other.value38(),
        Err(MoneyRejection::Overflow) => SignedDecimal::add_overflows(
            self.value_log().negative_log(), self.value_log().magnitude_log(),
            other.value_log().negative_log(), other.value_log().magnitude_log()),
        Err(_) => false,
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyRejection> {
        match self.value.checked_add(other.value) {
            Ok(value) => Ok(Self::from_value(value)),
            Err(e) => Err(e),
        }
    }

    /// `self - other`, as [`SignedDecimal::checked_sub`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == self.value38() - other.value38(),
        Err(MoneyRejection::Overflow) => SignedDecimal::add_overflows(
            self.value_log().negative_log(), self.value_log().magnitude_log(),
            !other.value_log().negative_log()
                && other.value_log().magnitude_log().units_log() != 0,
            other.value_log().magnitude_log()),
        Err(_) => false,
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyRejection> {
        match self.value.checked_sub(other.value) {
            Ok(value) => Ok(Self::from_value(value)),
            Err(e) => Err(e),
        }
    }
}

impl<C: StaticCurrency, const SUB: u8> From<SignedAmount<C, SUB>> for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: SignedAmount<C, SUB>) -> Self {
        Self::from_value(value.to_decimal())
    }
}

impl<C: StaticCurrency> From<DecimalAmount<C>> for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: DecimalAmount<C>) -> Self {
        Self::from_value(SignedDecimal::from(value.value))
    }
}

impl<C: StaticCurrency> PartialEq for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<C: StaticCurrency> Eq for SignedDecimalAmount<C> {}

impl<C: StaticCurrency> PartialOrd for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(
        result == (*self).deep_model().partial_cmp_log((*other).deep_model())
    ))]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<C: StaticCurrency> Ord for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().cmp_log((*other).deep_model())))]
    fn cmp(&self, other: &Self) -> Ordering {
        self.value.cmp(&other.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currencies::{Btc, Usd};

    fn s(units: u128, exponent: u8) -> Decimal {
        Decimal::try_new(units, exponent).unwrap()
    }

    #[test]
    fn try_new_checks_the_currency() {
        assert!(DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(150, 2)).is_ok());
        assert!(matches!(
            DecimalAmount::<Usd>::try_new(CurrencyCode::BTC, s(150, 2)),
            Err(MoneyRejection::CurrencyMismatch)
        ));
        assert!(matches!(
            SignedDecimalAmount::<Btc>::try_new(CurrencyCode::USD, SignedDecimal::zero()),
            Err(MoneyRejection::CurrencyMismatch)
        ));
        assert_eq!(
            DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(1, 0))
                .unwrap()
                .currency(),
            CurrencyCode::USD
        );
    }

    #[test]
    fn to_exact() {
        // 1.5 USD stored at exponent 1 is 150 cents.
        let a = DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(15, 1)).unwrap();
        assert_eq!(a.to_exact::<0>().unwrap().units(), 150);
        assert_eq!(a.to_exact::<3>().unwrap().units(), 150_000);
        // 1.505 USD is not a whole number of cents.
        let b = DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(1505, 3)).unwrap();
        assert!(matches!(b.to_exact::<0>(), Err(MoneyRejection::Inexact)));
        assert_eq!(b.to_exact::<1>().unwrap().units(), 1505);
        // Trailing zeros finer than the target are fine.
        let c = DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(1500, 3)).unwrap();
        assert_eq!(c.to_exact::<0>().unwrap().units(), 150);
        let big = DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(u128::MAX, 0)).unwrap();
        assert!(matches!(big.to_exact::<0>(), Err(MoneyRejection::Overflow)));
    }

    #[test]
    fn round_to() {
        let b = DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(1505, 3)).unwrap();
        assert_eq!(b.round_to::<0>(Rounding::TowardZero).unwrap().units(), 150);
        assert_eq!(
            b.round_to::<0>(Rounding::AwayFromZero).unwrap().units(),
            151
        );
        assert_eq!(
            b.round_to::<0>(Rounding::HalfAwayFromZero).unwrap().units(),
            151
        );
        let n = SignedDecimalAmount::<Usd>::try_new(
            CurrencyCode::USD,
            SignedDecimal::try_new(true, 1505, 3).unwrap(),
        )
        .unwrap();
        let r = n.round_to::<0>(Rounding::AwayFromZero).unwrap();
        assert_eq!((r.is_negative(), r.units()), (true, 151));
        let e = n.to_exact::<1>().unwrap();
        assert_eq!((e.is_negative(), e.units()), (true, 1505));
    }

    #[test]
    fn arithmetic_and_conversions() {
        let a = DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(15, 1)).unwrap();
        let b = DecimalAmount::<Usd>::from(Amount::<Usd>::from_units(25));
        assert_eq!(a.checked_add(b).unwrap().into_decimal(), s(175, 2));
        assert_eq!(a.checked_sub(b).unwrap().into_decimal(), s(125, 2));
        assert!(matches!(b.checked_sub(a), Err(MoneyRejection::Negative)));
        assert!(b < a);
        let signed = SignedDecimalAmount::from(b);
        assert_eq!(
            signed.into_decimal(),
            SignedDecimal::try_new(false, 25, 2).unwrap()
        );
        let neg = SignedDecimalAmount::from(SignedAmount::<Usd>::new(true, 25));
        assert!(neg < signed);
        assert!(neg.checked_add(signed).unwrap().into_decimal().is_zero());
        assert_eq!(
            neg.checked_sub(signed).unwrap().into_decimal(),
            SignedDecimal::try_new(true, 50, 2).unwrap()
        );
    }
}
