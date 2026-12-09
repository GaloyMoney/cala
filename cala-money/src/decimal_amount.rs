//! `DecimalAmount<C>` and `SignedDecimalAmount<C>`: amounts whose precision is
//! known only at runtime, in a currency `C`.
//!
//! `C` is any [`Currency`]. With a static currency (`DecimalAmount<Usd>`) the
//! currency is in the type and mixing two currencies does not compile. With
//! [`AnyCurrency`] ([`AnyAmount`], [`AnySignedAmount`]) the currency is a
//! stored value, and an operation on two currencies is rejected with
//! `CurrencyMismatch`. A balance read produces one: the precision stored is
//! not known in advance.

use core::cmp::Ordering;

use crate::{
    Amount, AmountRejection, AmountSubRejection, AnyCurrency, Currency, CurrencyCode,
    CurrencyMismatch, Decimal, DivRejection, ExactRejection, MulRejection, Overflow,
    PrecisionTooFine, Ratio, RatioRejection, RescaleExactRejection, Rounding, RoundingSpec,
    SignedAmount, SignedDecimal, StaticCurrency, SubRejection,
};

use crate::amount::amount_exponent;
#[cfg(creusot)]
use crate::{
    amount::{amount_exponent_log, unit_exponent_log},
    spec::*,
};
#[cfg(creusot)]
use creusot_std::{
    logic::{
        Int,
        ord::{OrdLogic, PartialOrdLogic},
    },
    macros::*,
    model::DeepModel,
};

/// An amount of currency `C` at a runtime precision. Never negative.
#[derive(Debug)]
pub struct DecimalAmount<C: Currency> {
    value: Decimal,
    currency: C,
}

/// An amount in a runtime currency, at a runtime precision. Never negative.
///
/// There is no `Ord`: amounts in different currencies have no order. Use
/// [`DecimalAmount::try_cmp`].
pub type AnyAmount = DecimalAmount<AnyCurrency>;

impl Decimal {
    /// This value as an amount of `currency`: [`DecimalAmount::new`], written
    /// so a conversion reads left to right, as in
    /// `value.in_currency(code).to_minor()`.
    #[cfg_attr(creusot, ensures(result.value_log() == self && result.currency_log() == currency))]
    pub fn in_currency<C: Currency>(self, currency: C) -> DecimalAmount<C> {
        DecimalAmount::new(self, currency)
    }
}

impl SignedDecimal {
    /// This value as a signed amount of `currency`:
    /// [`SignedDecimalAmount::new`], as [`Decimal::in_currency`].
    #[cfg_attr(creusot, ensures(result.value_log() == self && result.currency_log() == currency))]
    pub fn in_currency<C: Currency>(self, currency: C) -> SignedDecimalAmount<C> {
        SignedDecimalAmount::new(self, currency)
    }
}

impl<C: Currency> Clone for DecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency> Copy for DecimalAmount<C> {}

#[cfg(creusot)]
impl<C: Currency> DecimalAmount<C> {
    /// The value, as a [`Decimal`].
    #[logic]
    pub fn value_log(self) -> Decimal {
        self.value
    }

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

    /// The value multiplied by `10^38`.
    #[logic(open)]
    pub fn value38(self) -> Int {
        self.value_log().value38()
    }
}

/// The model is the value and the currency. For a static currency the second
/// part is the same for every amount.
#[cfg(creusot)]
impl<C: Currency> DeepModel for DecimalAmount<C> {
    type DeepModelTy = (Int, <CurrencyCode as DeepModel>::DeepModelTy);

    #[logic(open)]
    fn deep_model(self) -> Self::DeepModelTy {
        (self.value38(), self.code_log().deep_model())
    }
}

impl<C: Currency> DecimalAmount<C> {
    /// An amount of `value` in `currency`.
    #[cfg_attr(creusot, ensures(result.value_log() == value && result.currency_log() == currency))]
    pub fn new(value: Decimal, currency: C) -> Self {
        Self { value, currency }
    }

    /// The value.
    #[cfg_attr(creusot, ensures(result == self.value_log()))]
    pub fn value(self) -> Decimal {
        self.value
    }

    /// The code of the currency.
    #[cfg_attr(creusot, ensures(result.deep_model() == self.code_log().deep_model()))]
    pub fn currency(self) -> CurrencyCode {
        self.currency.code()
    }

    /// `self + other`. `CurrencyMismatch` exactly when the currencies differ
    /// (never for a static currency), otherwise as [`Decimal::checked_add`].
    /// The result keeps the currency.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.value38() == self.value38() + other.value38(),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && self.value_log().aligned_units(other.value_log())
                + other.value_log().aligned_units(self.value_log()) > u128::MAX@,
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, AmountRejection> {
        if self.currency.code() != other.currency.code() {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        match self.value.checked_add(other.value) {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(e) => Err(AmountRejection::Overflow(e)),
        }
    }

    /// `self - other`. `CurrencyMismatch` exactly when the currencies differ
    /// (never for a static currency), otherwise as [`Decimal::checked_sub`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.value38() == self.value38() - other.value38(),
        Err(AmountSubRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(AmountSubRejection::Negative(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && other.value38() > self.value38(),
        Err(AmountSubRejection::Overflow(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && other.value38() <= self.value38()
            && self.value_log().aligned_units(other.value_log()) > u128::MAX@,
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, AmountSubRejection> {
        if self.currency.code() != other.currency.code() {
            return Err(AmountSubRejection::CurrencyMismatch(CurrencyMismatch));
        }
        match self.value.checked_sub(other.value) {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(SubRejection::Negative(e)) => Err(AmountSubRejection::Negative(e)),
            Err(SubRejection::Overflow(e)) => Err(AmountSubRejection::Overflow(e)),
        }
    }

    /// The order of the values. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(o) => self.code_log().deep_model() == other.code_log().deep_model()
            && o == self.value38().cmp_log(other.value38()),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_cmp(&self, other: &Self) -> Result<Ordering, CurrencyMismatch> {
        if self.currency.code() != other.currency.code() {
            return Err(CurrencyMismatch);
        }
        Ok(self.value.cmp(&other.value))
    }

    /// The lesser of the two amounts. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && (r.value38() == self.value38() || r.value38() == other.value38())
            && r.value38() <= self.value38()
            && r.value38() <= other.value38(),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_min(self, other: Self) -> Result<Self, CurrencyMismatch> {
        let value = match self.try_cmp(&other)? {
            Ordering::Greater => other.value,
            Ordering::Less | Ordering::Equal => self.value,
        };
        Ok(Self::new(value, self.currency))
    }

    /// The greater of the two amounts. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && (r.value38() == self.value38() || r.value38() == other.value38())
            && r.value38() >= self.value38()
            && r.value38() >= other.value38(),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_max(self, other: Self) -> Result<Self, CurrencyMismatch> {
        let value = match self.try_cmp(&other)? {
            Ordering::Less => other.value,
            Ordering::Greater | Ordering::Equal => self.value,
        };
        Ok(Self::new(value, self.currency))
    }

    /// `self - other`, or zero when `other` is larger: the floor is the
    /// defined result, never a failure. `CurrencyMismatch` exactly when the
    /// currencies differ. `Overflow` only as for [`DecimalAmount::checked_sub`]:
    /// when `other <= self` but lining the two values up at the finer
    /// exponent does not fit 128 bits.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.value38() == if self.value38() >= other.value38() {
                self.value38() - other.value38()
            } else {
                0
            },
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && other.value38() <= self.value38()
            && self.value_log().aligned_units(other.value_log()) > u128::MAX@,
    }))]
    pub fn saturating_sub(self, other: Self) -> Result<Self, AmountRejection> {
        match self.checked_sub(other) {
            Ok(r) => {
                // A value is never negative, so `other <= self` here.
                proof_assert!({
                    lemma_pow10_pos(38 - r.value_log().exponent_log());
                    pow10_spec(38 - r.value_log().exponent_log()) >= 1
                });
                proof_assert!(r.value38() >= 0);
                proof_assert!(self.value38() >= other.value38());
                Ok(r)
            }
            Err(AmountSubRejection::Negative(_)) => {
                proof_assert!(self.value38() < other.value38());
                Ok(Self::new(Decimal::zero(), self.currency))
            }
            Err(AmountSubRejection::CurrencyMismatch(e)) => {
                Err(AmountRejection::CurrencyMismatch(e))
            }
            Err(AmountSubRejection::Overflow(e)) => Err(AmountRejection::Overflow(e)),
        }
    }

    /// `units / 10^exponent` of `currency`. `PrecisionTooFine` exactly when
    /// `exponent > 38`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value_log().units_log() == units@
            && a.value_log().exponent_log() == exponent@
            && a.currency_log() == currency,
        Err(_) => exponent@ > 38,
    }))]
    pub fn from_units(currency: C, units: u128, exponent: u8) -> Result<Self, PrecisionTooFine> {
        match Decimal::try_new(units, exponent) {
            Ok(value) => Ok(Self { value, currency }),
            Err(e) => Err(e),
        }
    }

    /// The units of this amount at `exponent` decimal places, exactly: as
    /// [`Decimal::rescale_exact`]. `Inexact` when digits below `exponent`
    /// would be lost.
    #[cfg_attr(creusot, ensures(match result {
        Ok(units) => exponent@ <= 38
            && units@ * pow10_spec(38 - exponent@) == self.value38(),
        Err(RescaleExactRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(RescaleExactRejection::Overflow(_)) => exponent@ <= 38
            && exponent@ >= self.value_log().exponent_log()
            && self.value_log().units_log()
                * pow10_spec(exponent@ - self.value_log().exponent_log()) > u128::MAX@,
        Err(RescaleExactRejection::Inexact(_)) => exponent@ < self.value_log().exponent_log()
            && self.value_log().units_log()
                % pow10_spec(self.value_log().exponent_log() - exponent@) != 0,
    }))]
    pub fn units_at(self, exponent: u8) -> Result<u128, RescaleExactRejection> {
        match self.value.rescale_exact(exponent) {
            Ok(value) => Ok(value.units()),
            Err(e) => Err(e),
        }
    }

    /// `units` minor units of `currency`: cents for USD, satoshis for BTC.
    /// [`DecimalAmount::from_units`] at the currency's minor exponent.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value_log().units_log() == units@ && a.currency_log() == currency,
        Err(_) => true,
    }))]
    pub fn from_minor_units(currency: C, units: u128) -> Result<Self, PrecisionTooFine> {
        Self::from_units(currency, units, currency.code().minor_exponent())
    }

    /// This amount in minor units of its currency, exactly:
    /// [`DecimalAmount::units_at`] at the currency's minor exponent. `Inexact`
    /// when the amount has digits below the minor unit.
    pub fn minor_units(self) -> Result<u128, RescaleExactRejection> {
        self.units_at(self.currency.code().minor_exponent())
    }

    /// The same value in whole minor units of its currency: cents for USD,
    /// satoshis for BTC, for a static or a runtime currency. As
    /// [`DecimalAmount::to_exact`] with no extra digits: `Inexact` when the
    /// amount has digits below the minor unit, `Overflow` when the units do
    /// not fit. Never rounds; see [`DecimalAmount::to_minor_rounded`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.scaled38() == self.value38() && a.currency_log() == self.currency_log(),
        Err(ExactRejection::Overflow(_)) =>
            amount_exponent_log::<C, 0>(self.currency_log()) >= self.value_log().exponent_log()
            && self.value_log().units_log() * pow10_spec(
                amount_exponent_log::<C, 0>(self.currency_log()) - self.value_log().exponent_log())
                > u128::MAX@,
        Err(ExactRejection::Inexact(_)) =>
            amount_exponent_log::<C, 0>(self.currency_log()) < self.value_log().exponent_log()
            && self.value_log().units_log() % pow10_spec(
                self.value_log().exponent_log() - amount_exponent_log::<C, 0>(self.currency_log()))
                != 0,
    }))]
    pub fn to_minor(self) -> Result<Amount<C>, ExactRejection> {
        match self
            .value
            .rescale_exact(amount_exponent::<C, 0>(self.currency))
        {
            Ok(decimal) => Ok(Amount::of(self.currency, decimal.units())),
            Err(RescaleExactRejection::Inexact(e)) => Err(ExactRejection::Inexact(e)),
            Err(RescaleExactRejection::Overflow(e)) => Err(ExactRejection::Overflow(e)),
            // The exponent of an amount is at most 38, so this arm cannot be
            // reached: the contract is proved for it too.
            Err(RescaleExactRejection::PrecisionTooFine(_)) => {
                Err(ExactRejection::Overflow(Overflow))
            }
        }
    }

    /// As [`DecimalAmount::to_minor`], but rounds with `rounding` where
    /// `to_minor` would return `Inexact`. It can still return `Overflow`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.currency_log() == self.currency_log()
            && (amount_exponent_log::<C, 0>(self.currency_log()) >= self.value_log().exponent_log()
                ==> a.scaled38() == self.value38())
            && (amount_exponent_log::<C, 0>(self.currency_log()) < self.value_log().exponent_log()
                ==> a.units_log() == round_div(
                    self.value_log().units_log(),
                    pow10_spec(self.value_log().exponent_log()
                        - amount_exponent_log::<C, 0>(self.currency_log())),
                    rounding)),
        Err(_) =>
            (amount_exponent_log::<C, 0>(self.currency_log()) >= self.value_log().exponent_log()
                && self.value_log().units_log() * pow10_spec(
                    amount_exponent_log::<C, 0>(self.currency_log())
                        - self.value_log().exponent_log())
                    > u128::MAX@)
            || (amount_exponent_log::<C, 0>(self.currency_log()) < self.value_log().exponent_log()
                && round_div(
                    self.value_log().units_log(),
                    pow10_spec(self.value_log().exponent_log()
                        - amount_exponent_log::<C, 0>(self.currency_log())),
                    rounding) > u128::MAX@),
    }))]
    pub fn to_minor_rounded(self, rounding: Rounding) -> Result<Amount<C>, Overflow> {
        match self
            .value
            .rescale(amount_exponent::<C, 0>(self.currency), rounding)
        {
            Ok(decimal) => Ok(Amount::of(self.currency, decimal.units())),
            // The exponent of an amount is at most 38, so `PrecisionTooFine`
            // cannot be returned: the contract is proved for that arm too.
            Err(_) => Err(Overflow),
        }
    }

    /// `self * factor`, rounded as `spec` says, in the same currency: as
    /// [`Decimal::mul_round`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.currency_log() == self.currency_log()
            && r.value_log().exponent_log() == spec.exponent_log()
            && r.value_log().units_log() == round_div(
                self.value38() * factor.value38(),
                pow10_spec(76 - spec.exponent_log()), spec.rounding_log()),
        Err(MulRejection::Overflow(_)) => round_div(
            self.value38() * factor.value38(),
            pow10_spec(76 - spec.exponent_log()), spec.rounding_log()) > u128::MAX@,
        Err(MulRejection::PrecisionTooFine(_)) =>
            self.value_log().exponent_log() + factor.exponent_log() - spec.exponent_log() > 38,
    }))]
    pub fn mul_round(self, factor: Decimal, spec: RoundingSpec) -> Result<Self, MulRejection> {
        match self
            .value
            .mul_round(factor, spec.exponent(), spec.rounding())
        {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(e) => Err(e),
        }
    }

    /// `self / divisor`, rounded as `spec` says, in the same currency: as
    /// [`Decimal::checked_div`]. `DivisionByZero` exactly when `divisor` is
    /// zero, `Overflow` exactly when the rounded units do not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.currency_log() == self.currency_log()
            && r.value_log().exponent_log() == spec.exponent_log()
            && divisor.value38() != 0
            && r.value_log().units_log() == round_div(
                self.value38() * pow10_spec(spec.exponent_log()),
                divisor.value38(), spec.rounding_log()),
        Err(RatioRejection::DivisionByZero(_)) => divisor.value38() == 0,
        Err(RatioRejection::Overflow(_)) => divisor.value38() != 0 && round_div(
            self.value38() * pow10_spec(spec.exponent_log()),
            divisor.value38(), spec.rounding_log()) > u128::MAX@,
    }))]
    pub fn checked_div(self, divisor: Decimal, spec: RoundingSpec) -> Result<Self, RatioRejection> {
        match self
            .value
            .checked_div(divisor, spec.exponent(), spec.rounding())
        {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(DivRejection::DivisionByZero(e)) => Err(RatioRejection::DivisionByZero(e)),
            Err(DivRejection::Overflow(e)) => Err(RatioRejection::Overflow(e)),
            // Proved unreachable: the exponent of a spec is at most 38.
            Err(DivRejection::PrecisionTooFine(_)) => {
                proof_assert!(false);
                Err(RatioRejection::Overflow(Overflow))
            }
        }
    }

    /// `self * ratio`, rounded as `spec` says, in the same currency: as
    /// [`Decimal::mul_ratio`]. `Overflow` when the rounded units do not fit,
    /// or the ratio cannot be scaled to the exponent of the spec.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.currency_log() == self.currency_log()
            && r.value_log().exponent_log() == spec.exponent_log()
            && r.value_log().units_log() == round_div(
                (self.value38() * ratio.num_log()) * pow10_spec(spec.exponent_log()),
                ratio.den_log() * pow10_spec(38), spec.rounding_log()),
        Err(_) => round_div(
                (self.value38() * ratio.num_log()) * pow10_spec(spec.exponent_log()),
                ratio.den_log() * pow10_spec(38), spec.rounding_log()) > u128::MAX@
            || (spec.exponent_log() >= self.value_log().exponent_log()
                && ratio.num_log() * pow10_spec(
                    spec.exponent_log() - self.value_log().exponent_log()) > u128::MAX@)
            || (spec.exponent_log() < self.value_log().exponent_log()
                && ratio.den_log() * pow10_spec(
                    self.value_log().exponent_log() - spec.exponent_log()) > u128::MAX@),
    }))]
    pub fn mul_ratio(self, ratio: Ratio, spec: RoundingSpec) -> Result<Self, Overflow> {
        match self
            .value
            .mul_ratio(ratio, spec.exponent(), spec.rounding())
        {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(MulRejection::Overflow(e)) => Err(e),
            // Proved unreachable: the exponent of a spec is at most 38.
            Err(MulRejection::PrecisionTooFine(_)) => {
                proof_assert!(false);
                Err(Overflow)
            }
        }
    }
}

impl<C: StaticCurrency> DecimalAmount<C> {
    /// An amount of `C` from a runtime currency and value. `CurrencyMismatch`
    /// exactly when `currency` is not `C::CODE`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value_log() == value && currency.deep_model() == C::CODE.deep_model(),
        Err(_) =>
            currency.deep_model() != C::CODE.deep_model(),
    }))]
    pub fn try_new(currency: CurrencyCode, value: Decimal) -> Result<Self, CurrencyMismatch> {
        if currency != C::CODE {
            return Err(CurrencyMismatch);
        }
        Ok(Self::new(value, C::INSTANCE))
    }

    /// The same value as an `Amount<C, SUB>`. A stored precision coarser than
    /// (or equal to) `C::MINOR_EXPONENT + SUB` is widened (`Overflow` when it
    /// does not fit); a finer one succeeds only when the extra digits are zero
    /// (`Inexact`).
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value38() == self.value38(),
        Err(ExactRejection::Overflow(_)) =>
            unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
            && self.value_log().units_log() * pow10_spec(
                unit_exponent_log::<C, SUB>() - self.value_log().exponent_log()) > u128::MAX@,
        Err(ExactRejection::Inexact(_)) =>
            unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
            && self.value_log().units_log() % pow10_spec(
                self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()) != 0,
    }))]
    pub fn to_exact<const SUB: u8>(self) -> Result<Amount<C, SUB>, ExactRejection> {
        match self.value.rescale_exact(Amount::<C, SUB>::exponent()) {
            Ok(decimal) => Ok(Amount::from_units(decimal.units())),
            Err(RescaleExactRejection::Inexact(e)) => Err(ExactRejection::Inexact(e)),
            Err(RescaleExactRejection::Overflow(e)) => Err(ExactRejection::Overflow(e)),
            // The exponent of an amount is at most 38, so this arm cannot be
            // reached: the contract is proved for it too.
            Err(RescaleExactRejection::PrecisionTooFine(_)) => {
                Err(ExactRejection::Overflow(Overflow))
            }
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
        Err(_) =>
            (unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
                && self.value_log().units_log() * pow10_spec(
                    unit_exponent_log::<C, SUB>() - self.value_log().exponent_log())
                    > u128::MAX@)
            || (unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
                && round_div(
                    self.value_log().units_log(),
                    pow10_spec(self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()),
                    rounding) > u128::MAX@),
    }))]
    pub fn round_to<const SUB: u8>(self, rounding: Rounding) -> Result<Amount<C, SUB>, Overflow> {
        match self.value.rescale(Amount::<C, SUB>::exponent(), rounding) {
            Ok(decimal) => Ok(Amount::from_units(decimal.units())),
            // The exponent of an amount is at most 38, so `PrecisionTooFine`
            // cannot be returned: the contract is proved for that arm too.
            Err(_) => Err(Overflow),
        }
    }
}

impl DecimalAmount<AnyCurrency> {
    /// This amount as an amount of the static currency `C`. `CurrencyMismatch`
    /// exactly when the currency is not `C::CODE`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value38() == self.value38(),
        Err(_) =>
            self.currency_log().deep_model() != C::CODE.deep_model(),
    }))]
    pub fn try_into_static<C: StaticCurrency>(self) -> Result<DecimalAmount<C>, CurrencyMismatch> {
        DecimalAmount::try_new(self.currency, self.value)
    }
}

impl<C: StaticCurrency, const SUB: u8> From<Amount<C, SUB>> for DecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: Amount<C, SUB>) -> Self {
        Self::new(value.to_decimal(), C::INSTANCE)
    }
}

impl<C: StaticCurrency> From<DecimalAmount<C>> for DecimalAmount<AnyCurrency> {
    #[cfg_attr(creusot, ensures(
        result.value38() == value.value38()
            && result.currency_log().deep_model() == C::CODE.deep_model()
    ))]
    fn from(value: DecimalAmount<C>) -> Self {
        Self::new(value.value, C::CODE)
    }
}

impl<C: StaticCurrency, const SUB: u8> From<Amount<C, SUB>> for DecimalAmount<AnyCurrency> {
    #[cfg_attr(creusot, ensures(
        result.value38() == value.value38()
            && result.currency_log().deep_model() == C::CODE.deep_model()
    ))]
    fn from(value: Amount<C, SUB>) -> Self {
        Self::new(value.to_decimal(), C::CODE)
    }
}

/// Equal when the currencies are equal and the values are equal by value. For
/// a static currency the currencies are always equal.
impl<C: Currency> PartialEq for DecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.currency.code() == other.currency.code() && self.value == other.value
    }
}

impl<C: Currency> Eq for DecimalAmount<C> {}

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
pub struct SignedDecimalAmount<C: Currency> {
    value: SignedDecimal,
    currency: C,
}

/// A signed amount in a runtime currency, at a runtime precision.
pub type AnySignedAmount = SignedDecimalAmount<AnyCurrency>;

impl<C: Currency> Clone for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency> Copy for SignedDecimalAmount<C> {}

#[cfg(creusot)]
impl<C: Currency> SignedDecimalAmount<C> {
    /// The value, as a [`SignedDecimal`].
    #[logic]
    pub fn value_log(self) -> SignedDecimal {
        self.value
    }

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

    /// The value multiplied by `10^38`.
    #[logic(open)]
    pub fn value38(self) -> Int {
        self.value_log().value38()
    }
}

/// The model is the value and the currency.
#[cfg(creusot)]
impl<C: Currency> DeepModel for SignedDecimalAmount<C> {
    type DeepModelTy = (Int, <CurrencyCode as DeepModel>::DeepModelTy);

    #[logic(open)]
    fn deep_model(self) -> Self::DeepModelTy {
        (self.value38(), self.code_log().deep_model())
    }
}

impl<C: Currency> SignedDecimalAmount<C> {
    /// An amount of `value` in `currency`.
    #[cfg_attr(creusot, ensures(result.value_log() == value && result.currency_log() == currency))]
    pub fn new(value: SignedDecimal, currency: C) -> Self {
        Self { value, currency }
    }

    /// The value.
    #[cfg_attr(creusot, ensures(result == self.value_log()))]
    pub fn value(self) -> SignedDecimal {
        self.value
    }

    /// The code of the currency.
    #[cfg_attr(creusot, ensures(result.deep_model() == self.code_log().deep_model()))]
    pub fn currency(self) -> CurrencyCode {
        self.currency.code()
    }

    /// `self + other`. `CurrencyMismatch` exactly when the currencies differ
    /// (never for a static currency), otherwise as
    /// [`SignedDecimal::checked_add`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.value38() == self.value38() + other.value38(),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && SignedDecimal::add_overflows(
                self.value_log().negative_log(), self.value_log().magnitude_log(),
                other.value_log().negative_log(), other.value_log().magnitude_log()),
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, AmountRejection> {
        if self.currency.code() != other.currency.code() {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        match self.value.checked_add(other.value) {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(e) => Err(AmountRejection::Overflow(e)),
        }
    }

    /// `self - other`. `CurrencyMismatch` exactly when the currencies differ
    /// (never for a static currency), otherwise as
    /// [`SignedDecimal::checked_sub`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.value38() == self.value38() - other.value38(),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && SignedDecimal::add_overflows(
                self.value_log().negative_log(), self.value_log().magnitude_log(),
                !other.value_log().negative_log()
                    && other.value_log().magnitude_log().units_log() != 0,
                other.value_log().magnitude_log()),
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, AmountRejection> {
        if self.currency.code() != other.currency.code() {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        match self.value.checked_sub(other.value) {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(e) => Err(AmountRejection::Overflow(e)),
        }
    }

    /// The order of the values. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(o) => self.code_log().deep_model() == other.code_log().deep_model()
            && o == self.value38().cmp_log(other.value38()),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_cmp(&self, other: &Self) -> Result<Ordering, CurrencyMismatch> {
        if self.currency.code() != other.currency.code() {
            return Err(CurrencyMismatch);
        }
        Ok(self.value.cmp(&other.value))
    }

    /// The lesser of the two amounts. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && (r.value38() == self.value38() || r.value38() == other.value38())
            && r.value38() <= self.value38()
            && r.value38() <= other.value38(),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_min(self, other: Self) -> Result<Self, CurrencyMismatch> {
        let value = match self.try_cmp(&other)? {
            Ordering::Greater => other.value,
            Ordering::Less | Ordering::Equal => self.value,
        };
        Ok(Self::new(value, self.currency))
    }

    /// The greater of the two amounts. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && (r.value38() == self.value38() || r.value38() == other.value38())
            && r.value38() >= self.value38()
            && r.value38() >= other.value38(),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_max(self, other: Self) -> Result<Self, CurrencyMismatch> {
        let value = match self.try_cmp(&other)? {
            Ordering::Less => other.value,
            Ordering::Greater | Ordering::Equal => self.value,
        };
        Ok(Self::new(value, self.currency))
    }

    /// `self * factor`, rounded as `spec` says, in the same currency: as
    /// [`SignedDecimal::mul_round`]. Rounding is toward or away from zero,
    /// whatever the sign.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.currency_log() == self.currency_log()
            && r.value_log().exponent_log() == spec.exponent_log()
            && r.value_log().magnitude_log().units_log() == round_div(
                self.value_log().magnitude_log().value38() * factor.magnitude_log().value38(),
                pow10_spec(76 - spec.exponent_log()), spec.rounding_log())
            && r.value_log().negative_log()
                == (self.value_log().negative_log() != factor.negative_log()
                    && r.value_log().magnitude_log().units_log() != 0),
        Err(MulRejection::Overflow(_)) => round_div(
            self.value_log().magnitude_log().value38() * factor.magnitude_log().value38(),
            pow10_spec(76 - spec.exponent_log()), spec.rounding_log()) > u128::MAX@,
        Err(MulRejection::PrecisionTooFine(_)) =>
            self.value_log().exponent_log() + factor.exponent_log() - spec.exponent_log() > 38,
    }))]
    pub fn mul_round(
        self,
        factor: SignedDecimal,
        spec: RoundingSpec,
    ) -> Result<Self, MulRejection> {
        match self
            .value
            .mul_round(factor, spec.exponent(), spec.rounding())
        {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(e) => Err(e),
        }
    }

    /// `self / divisor`, rounded as `spec` says, in the same currency: as
    /// [`SignedDecimal::checked_div`]. `DivisionByZero` exactly when
    /// `divisor` is zero, `Overflow` exactly when the rounded units do not
    /// fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.currency_log() == self.currency_log()
            && r.value_log().exponent_log() == spec.exponent_log()
            && divisor.value38() != 0
            && r.value_log().magnitude_log().units_log() == round_div(
                self.value_log().magnitude_log().value38() * pow10_spec(spec.exponent_log()),
                divisor.magnitude_log().value38(), spec.rounding_log())
            && r.value_log().negative_log()
                == (self.value_log().negative_log() != divisor.negative_log()
                    && r.value_log().magnitude_log().units_log() != 0),
        Err(RatioRejection::DivisionByZero(_)) => divisor.value38() == 0,
        Err(RatioRejection::Overflow(_)) => divisor.value38() != 0 && round_div(
            self.value_log().magnitude_log().value38() * pow10_spec(spec.exponent_log()),
            divisor.magnitude_log().value38(), spec.rounding_log()) > u128::MAX@,
    }))]
    pub fn checked_div(
        self,
        divisor: SignedDecimal,
        spec: RoundingSpec,
    ) -> Result<Self, RatioRejection> {
        match self
            .value
            .checked_div(divisor, spec.exponent(), spec.rounding())
        {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(DivRejection::DivisionByZero(e)) => Err(RatioRejection::DivisionByZero(e)),
            Err(DivRejection::Overflow(e)) => Err(RatioRejection::Overflow(e)),
            // Proved unreachable: the exponent of a spec is at most 38.
            Err(DivRejection::PrecisionTooFine(_)) => {
                proof_assert!(false);
                Err(RatioRejection::Overflow(Overflow))
            }
        }
    }

    /// `self * ratio`, rounded as `spec` says, in the same currency: as
    /// [`SignedDecimal::mul_ratio`]. The sign is kept unless the result
    /// rounds to zero. `Overflow` when the rounded units do not fit, or the
    /// ratio cannot be scaled to the exponent of the spec.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.currency_log() == self.currency_log()
            && r.value_log().exponent_log() == spec.exponent_log()
            && r.value_log().magnitude_log().units_log() == round_div(
                (self.value_log().magnitude_log().value38() * ratio.num_log())
                    * pow10_spec(spec.exponent_log()),
                ratio.den_log() * pow10_spec(38), spec.rounding_log())
            && r.value_log().negative_log()
                == (self.value_log().negative_log()
                    && r.value_log().magnitude_log().units_log() != 0),
        Err(_) => round_div(
                (self.value_log().magnitude_log().value38() * ratio.num_log())
                    * pow10_spec(spec.exponent_log()),
                ratio.den_log() * pow10_spec(38), spec.rounding_log()) > u128::MAX@
            || (spec.exponent_log() >= self.value_log().exponent_log()
                && ratio.num_log() * pow10_spec(
                    spec.exponent_log() - self.value_log().exponent_log()) > u128::MAX@)
            || (spec.exponent_log() < self.value_log().exponent_log()
                && ratio.den_log() * pow10_spec(
                    self.value_log().exponent_log() - spec.exponent_log()) > u128::MAX@),
    }))]
    pub fn mul_ratio(self, ratio: Ratio, spec: RoundingSpec) -> Result<Self, Overflow> {
        match self
            .value
            .mul_ratio(ratio, spec.exponent(), spec.rounding())
        {
            Ok(value) => Ok(Self {
                value,
                currency: self.currency,
            }),
            Err(MulRejection::Overflow(e)) => Err(e),
            // Proved unreachable: the exponent of a spec is at most 38.
            Err(MulRejection::PrecisionTooFine(_)) => {
                proof_assert!(false);
                Err(Overflow)
            }
        }
    }
}

impl<C: Currency> SignedDecimalAmount<C> {
    /// The same value in whole minor units of its currency, for a static or a
    /// runtime currency; as [`DecimalAmount::to_minor`] on the magnitude.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.scaled38() == self.value38() && a.currency_log() == self.currency_log(),
        Err(ExactRejection::Overflow(_)) =>
            amount_exponent_log::<C, 0>(self.currency_log()) >= self.value_log().exponent_log()
            && self.value_log().magnitude_log().units_log() * pow10_spec(
                amount_exponent_log::<C, 0>(self.currency_log()) - self.value_log().exponent_log())
                > u128::MAX@,
        Err(ExactRejection::Inexact(_)) =>
            amount_exponent_log::<C, 0>(self.currency_log()) < self.value_log().exponent_log()
            && self.value_log().magnitude_log().units_log() % pow10_spec(
                self.value_log().exponent_log() - amount_exponent_log::<C, 0>(self.currency_log()))
                != 0,
    }))]
    pub fn to_minor(self) -> Result<SignedAmount<C>, ExactRejection> {
        match self
            .value
            .rescale_exact(amount_exponent::<C, 0>(self.currency))
        {
            Ok(decimal) => {
                proof_assert!({
                    lemma_pow10_pos(38 - decimal.exponent_log());
                    true
                });
                proof_assert!(decimal.negative_log() == (decimal.value38() < 0));
                Ok(SignedAmount::of(
                    self.currency,
                    decimal.is_negative(),
                    decimal.units(),
                ))
            }
            Err(RescaleExactRejection::Inexact(e)) => Err(ExactRejection::Inexact(e)),
            Err(RescaleExactRejection::Overflow(e)) => Err(ExactRejection::Overflow(e)),
            // Unreachable, as in `DecimalAmount::to_minor`.
            Err(RescaleExactRejection::PrecisionTooFine(_)) => {
                Err(ExactRejection::Overflow(Overflow))
            }
        }
    }

    /// As [`SignedDecimalAmount::to_minor`], but rounds the magnitude with
    /// `rounding` where `to_minor` would return `Inexact`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.currency_log() == self.currency_log()
            && (amount_exponent_log::<C, 0>(self.currency_log()) >= self.value_log().exponent_log()
                ==> a.scaled38() == self.value38())
            && (amount_exponent_log::<C, 0>(self.currency_log()) < self.value_log().exponent_log()
                ==> a.magnitude_log() == round_div(
                    self.value_log().magnitude_log().units_log(),
                    pow10_spec(self.value_log().exponent_log()
                        - amount_exponent_log::<C, 0>(self.currency_log())),
                    rounding)
                && a.negative_log()
                    == (self.value_log().negative_log() && a.magnitude_log() != 0)),
        Err(_) =>
            (amount_exponent_log::<C, 0>(self.currency_log()) >= self.value_log().exponent_log()
                && self.value_log().magnitude_log().units_log() * pow10_spec(
                    amount_exponent_log::<C, 0>(self.currency_log())
                        - self.value_log().exponent_log())
                    > u128::MAX@)
            || (amount_exponent_log::<C, 0>(self.currency_log()) < self.value_log().exponent_log()
                && round_div(
                    self.value_log().magnitude_log().units_log(),
                    pow10_spec(self.value_log().exponent_log()
                        - amount_exponent_log::<C, 0>(self.currency_log())),
                    rounding) > u128::MAX@),
    }))]
    pub fn to_minor_rounded(self, rounding: Rounding) -> Result<SignedAmount<C>, Overflow> {
        match self
            .value
            .rescale(amount_exponent::<C, 0>(self.currency), rounding)
        {
            Ok(decimal) => Ok(SignedAmount::of(
                self.currency,
                decimal.is_negative(),
                decimal.units(),
            )),
            // Unreachable for `PrecisionTooFine`, as in `DecimalAmount::to_minor_rounded`.
            Err(_) => Err(Overflow),
        }
    }
}

impl<C: StaticCurrency> SignedDecimalAmount<C> {
    /// A signed amount of `C` from a runtime currency and value.
    /// `CurrencyMismatch` exactly when `currency` is not `C::CODE`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value_log() == value && currency.deep_model() == C::CODE.deep_model(),
        Err(_) =>
            currency.deep_model() != C::CODE.deep_model(),
    }))]
    pub fn try_new(currency: CurrencyCode, value: SignedDecimal) -> Result<Self, CurrencyMismatch> {
        if currency != C::CODE {
            return Err(CurrencyMismatch);
        }
        Ok(Self::new(value, C::INSTANCE))
    }

    /// The same value as a `SignedAmount<C, SUB>`; as
    /// [`DecimalAmount::to_exact`] on the magnitude.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value38() == self.value38(),
        Err(ExactRejection::Overflow(_)) =>
            unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
            && self.value_log().magnitude_log().units_log() * pow10_spec(
                unit_exponent_log::<C, SUB>() - self.value_log().exponent_log()) > u128::MAX@,
        Err(ExactRejection::Inexact(_)) =>
            unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
            && self.value_log().magnitude_log().units_log() % pow10_spec(
                self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()) != 0,
    }))]
    pub fn to_exact<const SUB: u8>(self) -> Result<SignedAmount<C, SUB>, ExactRejection> {
        match self.value.rescale_exact(SignedAmount::<C, SUB>::exponent()) {
            Ok(decimal) => {
                proof_assert!({
                    lemma_pow10_pos(38 - decimal.exponent_log());
                    true
                });
                proof_assert!(decimal.negative_log() == (decimal.value38() < 0));
                Ok(SignedAmount::new(decimal.is_negative(), decimal.units()))
            }
            Err(RescaleExactRejection::Inexact(e)) => Err(ExactRejection::Inexact(e)),
            Err(RescaleExactRejection::Overflow(e)) => Err(ExactRejection::Overflow(e)),
            // Unreachable, as in `DecimalAmount::to_exact`.
            Err(RescaleExactRejection::PrecisionTooFine(_)) => {
                Err(ExactRejection::Overflow(Overflow))
            }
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
        Err(_) =>
            (unit_exponent_log::<C, SUB>() >= self.value_log().exponent_log()
                && self.value_log().magnitude_log().units_log() * pow10_spec(
                    unit_exponent_log::<C, SUB>() - self.value_log().exponent_log())
                    > u128::MAX@)
            || (unit_exponent_log::<C, SUB>() < self.value_log().exponent_log()
                && round_div(
                    self.value_log().magnitude_log().units_log(),
                    pow10_spec(self.value_log().exponent_log() - unit_exponent_log::<C, SUB>()),
                    rounding) > u128::MAX@),
    }))]
    pub fn round_to<const SUB: u8>(
        self,
        rounding: Rounding,
    ) -> Result<SignedAmount<C, SUB>, Overflow> {
        match self
            .value
            .rescale(SignedAmount::<C, SUB>::exponent(), rounding)
        {
            Ok(decimal) => Ok(SignedAmount::new(decimal.is_negative(), decimal.units())),
            // Unreachable for `PrecisionTooFine`, as in `DecimalAmount::round_to`.
            Err(_) => Err(Overflow),
        }
    }
}

impl SignedDecimalAmount<AnyCurrency> {
    /// This amount as a signed amount of the static currency `C`.
    /// `CurrencyMismatch` exactly when the currency is not `C::CODE`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.value38() == self.value38(),
        Err(_) =>
            self.currency_log().deep_model() != C::CODE.deep_model(),
    }))]
    pub fn try_into_static<C: StaticCurrency>(
        self,
    ) -> Result<SignedDecimalAmount<C>, CurrencyMismatch> {
        SignedDecimalAmount::try_new(self.currency, self.value)
    }
}

impl<C: StaticCurrency, const SUB: u8> From<SignedAmount<C, SUB>> for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result.value38() == value.value38()))]
    fn from(value: SignedAmount<C, SUB>) -> Self {
        Self::new(value.to_decimal(), C::INSTANCE)
    }
}

impl<C: Currency> From<DecimalAmount<C>> for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(
        result.value38() == value.value38() && result.currency_log() == value.currency_log()
    ))]
    fn from(value: DecimalAmount<C>) -> Self {
        Self::new(SignedDecimal::from(value.value), value.currency)
    }
}

impl<C: StaticCurrency> From<SignedDecimalAmount<C>> for SignedDecimalAmount<AnyCurrency> {
    #[cfg_attr(creusot, ensures(
        result.value38() == value.value38()
            && result.currency_log().deep_model() == C::CODE.deep_model()
    ))]
    fn from(value: SignedDecimalAmount<C>) -> Self {
        Self::new(value.value, C::CODE)
    }
}

impl<C: StaticCurrency, const SUB: u8> From<SignedAmount<C, SUB>>
    for SignedDecimalAmount<AnyCurrency>
{
    #[cfg_attr(creusot, ensures(
        result.value38() == value.value38()
            && result.currency_log().deep_model() == C::CODE.deep_model()
    ))]
    fn from(value: SignedAmount<C, SUB>) -> Self {
        Self::new(value.to_decimal(), C::CODE)
    }
}

/// Equal when the currencies are equal and the values are equal by value. For
/// a static currency the currencies are always equal.
impl<C: Currency> PartialEq for SignedDecimalAmount<C> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.currency.code() == other.currency.code() && self.value == other.value
    }
}

impl<C: Currency> Eq for SignedDecimalAmount<C> {}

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

    fn parts<C: Currency>(amount: DecimalAmount<C>) -> (u128, u8) {
        (amount.value().units(), amount.value().exponent())
    }

    #[test]
    fn minor_units_round_trip() {
        let cents = AnyAmount::from_minor_units(CurrencyCode::USD, 1050).unwrap();
        assert_eq!(parts(cents), (1050, 2));
        assert_eq!(cents.minor_units().unwrap(), 1050);
        let sats = AnyAmount::from_minor_units(CurrencyCode::BTC, 1).unwrap();
        assert_eq!(parts(sats), (1, 8));
        // A coarser stored precision widens; a finer one must be exact.
        assert_eq!(usd(7, 0).minor_units().unwrap(), 700);
        assert_eq!(usd(10500, 3).minor_units().unwrap(), 1050);
        assert!(matches!(
            usd(10501, 3).minor_units(),
            Err(RescaleExactRejection::Inexact(_))
        ));
        assert_eq!(usd(10501, 3).units_at(3).unwrap(), 10501);
        assert!(AnyAmount::from_units(CurrencyCode::USD, 1, 39).is_err());
        let typed = DecimalAmount::from_minor_units(Usd, 5).unwrap();
        assert_eq!(parts(typed), (5, 2));
    }

    #[test]
    fn signed_calculations_round_the_magnitude() {
        fn sd(negative: bool, units: u128, exponent: u8) -> SignedDecimal {
            SignedDecimal::try_new(negative, units, exponent).unwrap()
        }
        fn parts(amount: AnySignedAmount) -> (bool, u128, u8) {
            let value = amount.value();
            (value.is_negative(), value.units(), value.exponent())
        }
        let down = RoundingSpec::try_new(2, Rounding::TowardZero).unwrap();
        let up = RoundingSpec::try_new(2, Rounding::AwayFromZero).unwrap();
        // -10.00
        let loss = AnySignedAmount::new(sd(true, 1000, 2), CurrencyCode::USD);
        // -10.00 * 0.333 = -3.33; away from zero is -3.34.
        assert_eq!(
            parts(loss.mul_round(sd(false, 333, 3), down).unwrap()),
            (true, 333, 2)
        );
        assert_eq!(
            parts(loss.mul_round(sd(false, 3333, 4), up).unwrap()),
            (true, 334, 2)
        );
        // Two negatives give a positive.
        assert_eq!(
            parts(loss.mul_round(sd(true, 5, 1), down).unwrap()),
            (false, 500, 2)
        );
        // -10.00 / 3 = -3.33...
        assert_eq!(
            parts(loss.checked_div(sd(false, 3, 0), down).unwrap()),
            (true, 333, 2)
        );
        assert_eq!(
            parts(loss.checked_div(sd(true, 3, 0), up).unwrap()),
            (false, 334, 2)
        );
        assert!(matches!(
            loss.checked_div(sd(false, 0, 0), down),
            Err(RatioRejection::DivisionByZero(_))
        ));
        // -10.00 * 2/3 = -6.66...
        let two_thirds = Ratio::try_new(2, 3).unwrap();
        assert_eq!(
            parts(loss.mul_ratio(two_thirds, down).unwrap()),
            (true, 666, 2)
        );
        assert_eq!(
            parts(loss.mul_ratio(two_thirds, up).unwrap()),
            (true, 667, 2)
        );
        // A result that rounds to zero is not negative.
        let tiny = AnySignedAmount::new(sd(true, 1, 2), CurrencyCode::USD);
        assert_eq!(
            parts(tiny.mul_ratio(Ratio::try_new(1, 3).unwrap(), down).unwrap()),
            (false, 0, 2)
        );
        assert_eq!(
            loss.mul_ratio(two_thirds, down).unwrap().currency(),
            CurrencyCode::USD
        );
    }

    #[test]
    fn calculations_round_as_the_spec_says() {
        let down = RoundingSpec::try_new(2, Rounding::TowardZero).unwrap();
        let up = RoundingSpec::try_new(2, Rounding::AwayFromZero).unwrap();
        let fine = RoundingSpec::try_new(6, Rounding::HalfAwayFromZero).unwrap();
        // 10.00 * 0.333 = 3.33
        let ten = usd(1000, 2);
        assert_eq!(parts(ten.mul_round(s(333, 3), down).unwrap()), (333, 2));
        assert_eq!(parts(ten.mul_round(s(3333, 4), up).unwrap()), (334, 2));
        assert_eq!(
            ten.mul_round(s(333, 3), down).unwrap().currency(),
            CurrencyCode::USD
        );
        // 10.00 / 3 = 3.333333...
        assert_eq!(parts(ten.checked_div(s(3, 0), down).unwrap()), (333, 2));
        assert_eq!(parts(ten.checked_div(s(3, 0), up).unwrap()), (334, 2));
        assert_eq!(
            parts(ten.checked_div(s(3, 0), fine).unwrap()),
            (3_333_333, 6)
        );
        assert!(matches!(
            ten.checked_div(s(0, 0), down),
            Err(RatioRejection::DivisionByZero(_))
        ));
        // 10.00 * 2/3 = 6.666...
        let two_thirds = Ratio::try_new(2, 3).unwrap();
        assert_eq!(parts(ten.mul_ratio(two_thirds, down).unwrap()), (666, 2));
        assert_eq!(parts(ten.mul_ratio(two_thirds, up).unwrap()), (667, 2));
        assert_eq!(
            parts(ten.mul_ratio(two_thirds, fine).unwrap()),
            (6_666_667, 6)
        );
        // A coarser spec than the amount: 1.2345 * 1/2 = 0.61725 to two places.
        let fine_amount = usd(12_345, 4);
        let half = Ratio::try_new(1, 2).unwrap();
        assert_eq!(parts(fine_amount.mul_ratio(half, down).unwrap()), (61, 2));
        assert_eq!(parts(fine_amount.mul_ratio(half, up).unwrap()), (62, 2));
        assert!(
            usd(u128::MAX, 0)
                .mul_ratio(Ratio::try_new(2, 1).unwrap(), down)
                .is_err()
        );
    }

    #[test]
    fn try_new_checks_the_currency() {
        assert!(DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(150, 2)).is_ok());
        assert!(matches!(
            DecimalAmount::<Usd>::try_new(CurrencyCode::BTC, s(150, 2)),
            Err(CurrencyMismatch)
        ));
        assert!(matches!(
            SignedDecimalAmount::<Btc>::try_new(CurrencyCode::USD, SignedDecimal::zero()),
            Err(CurrencyMismatch)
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
        assert!(matches!(b.to_exact::<0>(), Err(ExactRejection::Inexact(_))));
        assert_eq!(b.to_exact::<1>().unwrap().units(), 1505);
        // Trailing zeros finer than the target are fine.
        let c = DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(1500, 3)).unwrap();
        assert_eq!(c.to_exact::<0>().unwrap().units(), 150);
        let big = DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(u128::MAX, 0)).unwrap();
        assert!(matches!(
            big.to_exact::<0>(),
            Err(ExactRejection::Overflow(_))
        ));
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
        assert_eq!(a.checked_add(b).unwrap().value(), s(175, 2));
        assert_eq!(a.checked_sub(b).unwrap().value(), s(125, 2));
        assert!(matches!(
            b.checked_sub(a),
            Err(AmountSubRejection::Negative(_))
        ));
        assert!(b < a);
        let signed = SignedDecimalAmount::from(b);
        assert_eq!(
            signed.value(),
            SignedDecimal::try_new(false, 25, 2).unwrap()
        );
        let neg = SignedDecimalAmount::from(SignedAmount::<Usd>::new(true, 25));
        assert!(neg < signed);
        assert!(neg.checked_add(signed).unwrap().value().is_zero());
        assert_eq!(
            neg.checked_sub(signed).unwrap().value(),
            SignedDecimal::try_new(true, 50, 2).unwrap()
        );
    }

    #[test]
    fn same_currency_arithmetic() {
        let sum = usd(15, 1).checked_add(usd(1, 3)).unwrap();
        assert_eq!(sum, usd(1501, 3));
        assert_eq!(sum.currency(), CurrencyCode::USD);
        assert_eq!(usd(15, 1).checked_sub(usd(5, 1)).unwrap(), usd(1, 0));
        assert!(matches!(
            usd(1, 1).checked_sub(usd(5, 1)),
            Err(AmountSubRejection::Negative(_))
        ));
        assert!(matches!(
            usd(u128::MAX, 0).checked_add(usd(1, 0)),
            Err(AmountRejection::Overflow(_))
        ));
    }

    #[test]
    fn mismatch_exactly_when_currencies_differ() {
        assert!(matches!(
            usd(1, 0).checked_add(btc(1, 0)),
            Err(AmountRejection::CurrencyMismatch(_))
        ));
        assert!(matches!(
            usd(1, 0).checked_sub(btc(1, 0)),
            Err(AmountSubRejection::CurrencyMismatch(_))
        ));
        assert_eq!(usd(1, 0).try_cmp(&btc(1, 0)).ok(), None);
        assert_eq!(usd(2, 0).try_cmp(&usd(15, 1)).ok(), Some(Ordering::Greater));
        assert_ne!(usd(1, 0), btc(1, 0));
        assert_eq!(usd(10, 1), usd(1, 0));
    }

    #[test]
    fn static_conversions() {
        assert!(usd(1, 0).try_into_static::<Usd>().is_ok());
        assert!(matches!(
            usd(1, 0).try_into_static::<Btc>(),
            Err(CurrencyMismatch)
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
            Err(AmountRejection::CurrencyMismatch(_))
        ));
        assert!(signed.try_into_static::<Usd>().is_ok());
        assert_eq!(
            signed.try_cmp(&AnySignedAmount::from(usd(0, 0))).ok(),
            Some(Ordering::Less)
        );
    }

    #[test]
    fn one_type_serves_both_currency_forms() {
        // The same generic function works on a static and a runtime currency.
        fn double<C: Currency>(a: DecimalAmount<C>) -> DecimalAmount<C> {
            a.checked_add(a).unwrap()
        }
        let typed = DecimalAmount::<Usd>::try_new(CurrencyCode::USD, s(15, 1)).unwrap();
        assert_eq!(double(typed).value(), s(30, 1));
        assert_eq!(double(usd(15, 1)), usd(30, 1));
        // A static amount round-trips through the runtime form.
        let any = AnyAmount::from(typed);
        assert_eq!(any.try_into_static::<Usd>().unwrap(), typed);
    }
}
