//! `AnyAmount` and `AnySignedAmount`: amounts whose currency and precision are
//! both known only at runtime.

use core::cmp::Ordering;

use crate::{
    Amount, CurrencyCode, Decimal, DecimalAmount, MoneyRejection, SignedAmount, SignedDecimal,
    SignedDecimalAmount, StaticCurrency,
};

#[cfg(creusot)]
use creusot_std::{
    logic::{Int, ord::OrdLogic},
    macros::*,
    model::DeepModel,
};

/// An amount in a runtime currency, at a runtime precision. Never negative.
///
/// There is no `Ord`: amounts in different currencies have no order. Use
/// [`AnyAmount::partial_cmp_same_currency`].
#[derive(Debug, Clone, Copy)]
pub struct AnyAmount {
    value: Decimal,
    currency: CurrencyCode,
}

#[cfg(creusot)]
impl AnyAmount {
    /// The value.
    #[logic]
    pub fn value_log(self) -> Decimal {
        self.value
    }

    /// The currency.
    #[logic]
    pub fn currency_log(self) -> CurrencyCode {
        self.currency
    }

    /// The value multiplied by `10^38`.
    #[logic(open)]
    pub fn value38(self) -> Int {
        self.value_log().value38()
    }
}

#[cfg(creusot)]
impl DeepModel for AnyAmount {
    type DeepModelTy = (Int, <CurrencyCode as DeepModel>::DeepModelTy);

    #[logic(open)]
    fn deep_model(self) -> Self::DeepModelTy {
        (self.value38(), self.currency_log().deep_model())
    }
}

impl AnyAmount {
    /// An amount of `value` in `currency`.
    #[cfg_attr(creusot, ensures(result.value_log() == value && result.currency_log() == currency))]
    pub fn new(value: Decimal, currency: CurrencyCode) -> Self {
        Self { value, currency }
    }

    /// The value.
    #[cfg_attr(creusot, ensures(result == self.value_log()))]
    pub fn value(self) -> Decimal {
        self.value
    }

    /// The currency.
    #[cfg_attr(creusot, ensures(result == self.currency_log()))]
    pub fn currency(self) -> CurrencyCode {
        self.currency
    }

    /// `self + other`. `CurrencyMismatch` exactly when the currencies differ,
    /// otherwise as [`Decimal::checked_add`]. The result keeps the currency.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.currency_log().deep_model() == other.currency_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.value38() == self.value38() + other.value38(),
        Err(MoneyRejection::CurrencyMismatch) =>
            self.currency_log().deep_model() != other.currency_log().deep_model(),
        Err(MoneyRejection::Overflow) =>
            self.currency_log().deep_model() == other.currency_log().deep_model()
            && self.value_log().aligned_units(other.value_log())
                + other.value_log().aligned_units(self.value_log()) > u128::MAX@,
        Err(_) => false,
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyRejection> {
        if self.currency != other.currency {
            return Err(MoneyRejection::CurrencyMismatch);
        }
        match self.value.checked_add(other.value) {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(e) => Err(e),
        }
    }

    /// `self - other`. `CurrencyMismatch` exactly when the currencies differ,
    /// otherwise as [`Decimal::checked_sub`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.currency_log().deep_model() == other.currency_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.value38() == self.value38() - other.value38(),
        Err(MoneyRejection::CurrencyMismatch) =>
            self.currency_log().deep_model() != other.currency_log().deep_model(),
        Err(MoneyRejection::Negative) =>
            self.currency_log().deep_model() == other.currency_log().deep_model()
            && other.value38() > self.value38(),
        Err(MoneyRejection::Overflow) =>
            self.currency_log().deep_model() == other.currency_log().deep_model()
            && other.value38() <= self.value38()
            && self.value_log().aligned_units(other.value_log()) > u128::MAX@,
        Err(_) => false,
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyRejection> {
        if self.currency != other.currency {
            return Err(MoneyRejection::CurrencyMismatch);
        }
        match self.value.checked_sub(other.value) {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(e) => Err(e),
        }
    }

    /// This amount as an amount of `C`. `CurrencyMismatch` exactly when the
    /// currency is not `C::CODE`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value38() == self.value38(),
        Err(MoneyRejection::CurrencyMismatch) =>
            self.currency_log().deep_model() != C::CODE.deep_model(),
        Err(_) => false,
    }))]
    pub fn try_into_static<C: StaticCurrency>(self) -> Result<DecimalAmount<C>, MoneyRejection> {
        DecimalAmount::try_new(self.currency, self.value)
    }

    /// The order of the values when the currencies are equal; `None` when they
    /// differ.
    #[cfg_attr(creusot, ensures(match result {
        Some(o) => self.currency_log().deep_model() == other.currency_log().deep_model()
            && o == self.value38().cmp_log(other.value38()),
        None => self.currency_log().deep_model() != other.currency_log().deep_model(),
    }))]
    pub fn partial_cmp_same_currency(&self, other: &Self) -> Option<Ordering> {
        if self.currency != other.currency {
            return None;
        }
        Some(self.value.cmp(&other.value))
    }
}

/// Equal when the currencies are equal and the values are equal by value.
impl PartialEq for AnyAmount {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.currency == other.currency && self.value == other.value
    }
}

impl Eq for AnyAmount {}

impl<C: StaticCurrency> From<DecimalAmount<C>> for AnyAmount {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: DecimalAmount<C>) -> Self {
        Self::new(value.into_decimal(), C::CODE)
    }
}

impl<C: StaticCurrency, const SUB: u8> From<Amount<C, SUB>> for AnyAmount {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: Amount<C, SUB>) -> Self {
        Self::new(value.to_decimal(), C::CODE)
    }
}

// ------------------------------------------------------------------ signed

/// A signed amount in a runtime currency, at a runtime precision.
#[derive(Debug, Clone, Copy)]
pub struct AnySignedAmount {
    value: SignedDecimal,
    currency: CurrencyCode,
}

#[cfg(creusot)]
impl AnySignedAmount {
    /// The value.
    #[logic]
    pub fn value_log(self) -> SignedDecimal {
        self.value
    }

    /// The currency.
    #[logic]
    pub fn currency_log(self) -> CurrencyCode {
        self.currency
    }

    /// The value multiplied by `10^38`.
    #[logic(open)]
    pub fn value38(self) -> Int {
        self.value_log().value38()
    }
}

#[cfg(creusot)]
impl DeepModel for AnySignedAmount {
    type DeepModelTy = (Int, <CurrencyCode as DeepModel>::DeepModelTy);

    #[logic(open)]
    fn deep_model(self) -> Self::DeepModelTy {
        (self.value38(), self.currency_log().deep_model())
    }
}

impl AnySignedAmount {
    /// An amount of `value` in `currency`.
    #[cfg_attr(creusot, ensures(result.value_log() == value && result.currency_log() == currency))]
    pub fn new(value: SignedDecimal, currency: CurrencyCode) -> Self {
        Self { value, currency }
    }

    /// The value.
    #[cfg_attr(creusot, ensures(result == self.value_log()))]
    pub fn value(self) -> SignedDecimal {
        self.value
    }

    /// The currency.
    #[cfg_attr(creusot, ensures(result == self.currency_log()))]
    pub fn currency(self) -> CurrencyCode {
        self.currency
    }

    /// `self + other`. `CurrencyMismatch` exactly when the currencies differ,
    /// otherwise as [`SignedDecimal::checked_add`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.currency_log().deep_model() == other.currency_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.value38() == self.value38() + other.value38(),
        Err(MoneyRejection::CurrencyMismatch) =>
            self.currency_log().deep_model() != other.currency_log().deep_model(),
        Err(MoneyRejection::Overflow) =>
            self.currency_log().deep_model() == other.currency_log().deep_model()
            && SignedDecimal::add_overflows(
                self.value_log().negative_log(), self.value_log().magnitude_log(),
                other.value_log().negative_log(), other.value_log().magnitude_log()),
        Err(_) => false,
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyRejection> {
        if self.currency != other.currency {
            return Err(MoneyRejection::CurrencyMismatch);
        }
        match self.value.checked_add(other.value) {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(e) => Err(e),
        }
    }

    /// `self - other`. `CurrencyMismatch` exactly when the currencies differ,
    /// otherwise as [`SignedDecimal::checked_sub`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.currency_log().deep_model() == other.currency_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.value38() == self.value38() - other.value38(),
        Err(MoneyRejection::CurrencyMismatch) =>
            self.currency_log().deep_model() != other.currency_log().deep_model(),
        Err(MoneyRejection::Overflow) =>
            self.currency_log().deep_model() == other.currency_log().deep_model()
            && SignedDecimal::add_overflows(
                self.value_log().negative_log(), self.value_log().magnitude_log(),
                !other.value_log().negative_log()
                    && other.value_log().magnitude_log().units_log() != 0,
                other.value_log().magnitude_log()),
        Err(_) => false,
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyRejection> {
        if self.currency != other.currency {
            return Err(MoneyRejection::CurrencyMismatch);
        }
        match self.value.checked_sub(other.value) {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(e) => Err(e),
        }
    }

    /// This amount as a signed amount of `C`. `CurrencyMismatch` exactly when
    /// the currency is not `C::CODE`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value38() == self.value38(),
        Err(MoneyRejection::CurrencyMismatch) =>
            self.currency_log().deep_model() != C::CODE.deep_model(),
        Err(_) => false,
    }))]
    pub fn try_into_static<C: StaticCurrency>(
        self,
    ) -> Result<SignedDecimalAmount<C>, MoneyRejection> {
        SignedDecimalAmount::try_new(self.currency, self.value)
    }

    /// The order of the values when the currencies are equal; `None` when they
    /// differ.
    #[cfg_attr(creusot, ensures(match result {
        Some(o) => self.currency_log().deep_model() == other.currency_log().deep_model()
            && o == self.value38().cmp_log(other.value38()),
        None => self.currency_log().deep_model() != other.currency_log().deep_model(),
    }))]
    pub fn partial_cmp_same_currency(&self, other: &Self) -> Option<Ordering> {
        if self.currency != other.currency {
            return None;
        }
        Some(self.value.cmp(&other.value))
    }
}

/// Equal when the currencies are equal and the values are equal by value.
impl PartialEq for AnySignedAmount {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.currency == other.currency && self.value == other.value
    }
}

impl Eq for AnySignedAmount {}

impl From<AnyAmount> for AnySignedAmount {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: AnyAmount) -> Self {
        Self::new(SignedDecimal::from(value.value), value.currency)
    }
}

impl<C: StaticCurrency> From<SignedDecimalAmount<C>> for AnySignedAmount {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: SignedDecimalAmount<C>) -> Self {
        Self::new(value.into_decimal(), C::CODE)
    }
}

impl<C: StaticCurrency, const SUB: u8> From<SignedAmount<C, SUB>> for AnySignedAmount {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: SignedAmount<C, SUB>) -> Self {
        Self::new(value.to_decimal(), C::CODE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currencies::{Btc, Usd};

    fn usd(units: u128, exponent: u8) -> AnyAmount {
        AnyAmount::new(
            Decimal::try_new(units, exponent).unwrap(),
            CurrencyCode::USD,
        )
    }

    fn btc(units: u128, exponent: u8) -> AnyAmount {
        AnyAmount::new(
            Decimal::try_new(units, exponent).unwrap(),
            CurrencyCode::BTC,
        )
    }

    #[test]
    fn same_currency_arithmetic() {
        let sum = usd(15, 1).checked_add(usd(1, 3)).unwrap();
        assert_eq!(sum, usd(1501, 3));
        assert_eq!(sum.currency(), CurrencyCode::USD);
        assert_eq!(usd(15, 1).checked_sub(usd(5, 1)).unwrap(), usd(1, 0));
        assert!(matches!(
            usd(1, 1).checked_sub(usd(5, 1)),
            Err(MoneyRejection::Negative)
        ));
        assert!(matches!(
            usd(u128::MAX, 0).checked_add(usd(1, 0)),
            Err(MoneyRejection::Overflow)
        ));
    }

    #[test]
    fn mismatch_exactly_when_currencies_differ() {
        assert!(matches!(
            usd(1, 0).checked_add(btc(1, 0)),
            Err(MoneyRejection::CurrencyMismatch)
        ));
        assert!(matches!(
            usd(1, 0).checked_sub(btc(1, 0)),
            Err(MoneyRejection::CurrencyMismatch)
        ));
        assert_eq!(usd(1, 0).partial_cmp_same_currency(&btc(1, 0)), None);
        assert_eq!(
            usd(2, 0).partial_cmp_same_currency(&usd(15, 1)),
            Some(Ordering::Greater)
        );
        assert_ne!(usd(1, 0), btc(1, 0));
        assert_eq!(usd(10, 1), usd(1, 0));
    }

    #[test]
    fn static_conversions() {
        assert!(usd(1, 0).try_into_static::<Usd>().is_ok());
        assert!(matches!(
            usd(1, 0).try_into_static::<Btc>(),
            Err(MoneyRejection::CurrencyMismatch)
        ));
        let from_amount = AnyAmount::from(Amount::<Usd>::from_units(150));
        assert_eq!(from_amount, usd(150, 2));
        let from_decimal =
            AnyAmount::from(DecimalAmount::<Btc>::from(Amount::<Btc, 3>::from_units(7)));
        assert_eq!(from_decimal, btc(7, 11));
        let signed = AnySignedAmount::from(SignedAmount::<Usd>::new(true, 150));
        assert_eq!(signed.currency(), CurrencyCode::USD);
        assert!(signed.value().is_negative());
        let total = signed
            .checked_add(AnySignedAmount::from(usd(2, 0)))
            .unwrap();
        assert_eq!(total.value(), SignedDecimal::try_new(false, 50, 2).unwrap());
        assert!(matches!(
            signed.checked_sub(AnySignedAmount::from(btc(1, 0))),
            Err(MoneyRejection::CurrencyMismatch)
        ));
        assert!(signed.try_into_static::<Usd>().is_ok());
        assert_eq!(
            signed.partial_cmp_same_currency(&AnySignedAmount::from(usd(0, 0))),
            Some(Ordering::Less)
        );
    }
}
