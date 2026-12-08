//! `AnyRate`: an exchange rate between two currencies known only at run time.
//!
//! The rate is an exact [`Ratio`] of values: one major unit of the base
//! currency is worth `num / den` major units of the quote currency. As with
//! [`Rate`](crate::Rate), nothing is rounded until an amount is converted, and
//! then once, as the [`RoundingSpec`] says. A conversion of an amount in the
//! wrong currency is a rejection.

use core::cmp::Ordering;

use crate::{
    Amount, AmountRejection, AnyAmount, AnyCurrency, CurrencyCode, CurrencyMismatch, Decimal,
    DecimalAmount, DivisionByZero, Overflow, Rate, Ratio, RatioRejection, RoundingSpec,
    StaticCurrency, raw,
};

#[cfg(creusot)]
use crate::amount::amount_exponent_log;
#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{macros::*, model::DeepModel};

/// One major unit of `base` is worth `ratio` major units of `quote`.
#[derive(Clone, Copy, Debug)]
pub struct AnyRate {
    base: CurrencyCode,
    quote: CurrencyCode,
    ratio: Ratio,
}

#[cfg(creusot)]
impl AnyRate {
    /// The base currency.
    #[logic]
    pub fn base_log(self) -> CurrencyCode {
        self.base
    }

    /// The quote currency.
    #[logic]
    pub fn quote_log(self) -> CurrencyCode {
        self.quote
    }

    /// The ratio of quote value to base value.
    #[logic]
    pub fn ratio_log(self) -> Ratio {
        self.ratio
    }
}

impl AnyRate {
    /// The rate at which `base` is worth `quote`. Exact:
    /// `num * base.value == den * quote.value`.
    ///
    /// `DivisionByZero` exactly when `base` is zero. `Overflow` exactly when
    /// the coarser of the two values cannot be widened to the exponent of the
    /// other.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.base_log().deep_model() == base.code_log().deep_model()
            && r.quote_log().deep_model() == quote.code_log().deep_model()
            && r.ratio_log().num_log() * base.value38()
                == r.ratio_log().den_log() * quote.value38(),
        Err(RatioRejection::DivisionByZero(_)) => base.value38() == 0,
        Err(RatioRejection::Overflow(_)) => base.value38() != 0
            && (quote.value_log().aligned_units(base.value_log()) > u128::MAX@
                || base.value_log().aligned_units(quote.value_log()) > u128::MAX@),
    }))]
    pub fn try_new(quote: AnyAmount, base: AnyAmount) -> Result<Self, RatioRejection> {
        let (q, b) = (quote.value(), base.value());
        proof_assert!({
            lemma_pow10_pos(38 - b.exponent_log());
            pow10_spec(38 - b.exponent_log()) >= 1
        });
        if b.units() == 0 {
            return Err(RatioRejection::DivisionByZero(DivisionByZero));
        }
        proof_assert!({
            q.lemma_aligned_value(b);
            b.lemma_aligned_value(q);
            q.aligned_units(b) * pow10_spec(38 - q.max_exponent(b)) == q.value38()
                && b.aligned_units(q) * pow10_spec(38 - b.max_exponent(q)) == b.value38()
        });
        // Both values at the finer exponent: their units are in the ratio of
        // the values.
        let (num, den) = if q.exponent() >= b.exponent() {
            match raw::widen(b.units(), q.exponent().abs_diff(b.exponent())) {
                Some(den) => (q.units(), den),
                None => return Err(RatioRejection::Overflow(Overflow)),
            }
        } else {
            match raw::widen(q.units(), b.exponent().abs_diff(q.exponent())) {
                Some(num) => (num, b.units()),
                None => return Err(RatioRejection::Overflow(Overflow)),
            }
        };
        proof_assert!(num@ == q.aligned_units(b) && den@ == b.aligned_units(q));
        proof_assert!(q.max_exponent(b) == b.max_exponent(q));
        proof_assert!({
            lemma_mul_assoc(num@, den@, pow10_spec(38 - q.max_exponent(b)));
            lemma_mul_assoc(den@, num@, pow10_spec(38 - q.max_exponent(b)));
            num@ * (den@ * pow10_spec(38 - q.max_exponent(b)))
                == den@ * (num@ * pow10_spec(38 - q.max_exponent(b)))
        });
        proof_assert!(num@ * b.value38() == den@ * q.value38());
        match Ratio::try_new(num, den) {
            Ok(ratio) => Ok(Self {
                base: base.currency(),
                quote: quote.currency(),
                ratio,
            }),
            // Proved unreachable: the base units are not zero, and widening
            // keeps them so.
            Err(_) => {
                proof_assert!(false);
                Err(RatioRejection::DivisionByZero(DivisionByZero))
            }
        }
    }

    /// The rate for a decimal price: one major unit of `base` is worth `price`
    /// major units of `quote`. Exact, and cannot fail.
    #[cfg_attr(creusot, ensures(
        result.base_log() == base
            && result.quote_log() == quote
            && result.ratio_log().num_log() == price.units_log()
            && result.ratio_log().den_log() == pow10_spec(price.exponent_log())
    ))]
    pub fn from_price(base: CurrencyCode, quote: CurrencyCode, price: Decimal) -> Self {
        Self {
            base,
            quote,
            ratio: Ratio::from_decimal(price),
        }
    }

    /// The rate at which one major unit of `base` is worth `ratio` major
    /// units of `quote`.
    #[cfg_attr(creusot, ensures(
        result.base_log() == base && result.quote_log() == quote && result.ratio_log() == ratio
    ))]
    pub fn from_ratio(base: CurrencyCode, quote: CurrencyCode, ratio: Ratio) -> Self {
        Self { base, quote, ratio }
    }

    /// The base currency.
    #[cfg_attr(creusot, ensures(result == self.base_log()))]
    pub fn base(self) -> CurrencyCode {
        self.base
    }

    /// The quote currency.
    #[cfg_attr(creusot, ensures(result == self.quote_log()))]
    pub fn quote(self) -> CurrencyCode {
        self.quote
    }

    /// The ratio of quote value to base value.
    #[cfg_attr(creusot, ensures(result == self.ratio_log()))]
    pub fn ratio(self) -> Ratio {
        self.ratio
    }

    /// `amount` of the base currency in the quote currency:
    /// `amount * num / den`, rounded once as `spec` says.
    ///
    /// `CurrencyMismatch` exactly when `amount` is not in the base currency.
    /// `Overflow` as [`DecimalAmount::mul_ratio`].
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => amount.code_log().deep_model() == self.base_log().deep_model()
            && r.currency_log() == self.quote_log()
            && r.value_log().exponent_log() == spec.exponent_log()
            && r.value_log().units_log() == round_div(
                (amount.value38() * self.ratio_log().num_log())
                    * pow10_spec(spec.exponent_log()),
                self.ratio_log().den_log() * pow10_spec(38), spec.rounding_log()),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            amount.code_log().deep_model() != self.base_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            amount.code_log().deep_model() == self.base_log().deep_model(),
    }))]
    pub fn convert(
        self,
        amount: AnyAmount,
        spec: RoundingSpec,
    ) -> Result<AnyAmount, AmountRejection> {
        if amount.currency() != self.base {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        match amount.mul_ratio(self.ratio, spec) {
            Ok(converted) => Ok(DecimalAmount::new(converted.value(), self.quote)),
            Err(e) => Err(AmountRejection::Overflow(e)),
        }
    }

    /// The rate in the other direction: the currencies and the two integers of
    /// the ratio swapped. Exact. `DivisionByZero` exactly when the ratio is
    /// zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.base_log() == self.quote_log()
            && r.quote_log() == self.base_log()
            && r.ratio_log().num_log() == self.ratio_log().den_log()
            && r.ratio_log().den_log() == self.ratio_log().num_log(),
        Err(_) => self.ratio_log().num_log() == 0,
    }))]
    pub fn inverse(self) -> Result<Self, DivisionByZero> {
        match self.ratio.inverse() {
            Ok(ratio) => Ok(Self {
                base: self.quote,
                quote: self.base,
                ratio,
            }),
            Err(e) => Err(e),
        }
    }

    /// This rate multiplied by `factor`, between the same currencies. Exact,
    /// as [`Ratio::checked_mul`]. For a price with a spread, multiply by
    /// `1 + spread` as a ratio and convert once.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.base_log() == self.base_log()
            && r.quote_log() == self.quote_log()
            && r.ratio_log().num_log() == self.ratio_log().num_log() * factor.num_log()
            && r.ratio_log().den_log() == self.ratio_log().den_log() * factor.den_log(),
        Err(_) => self.ratio_log().num_log() * factor.num_log() > u128::MAX@
            || self.ratio_log().den_log() * factor.den_log() > u128::MAX@,
    }))]
    pub fn checked_mul_ratio(self, factor: Ratio) -> Result<Self, Overflow> {
        match self.ratio.checked_mul(factor) {
            Ok(ratio) => Ok(Self {
                base: self.base,
                quote: self.quote,
                ratio,
            }),
            Err(e) => Err(e),
        }
    }

    /// The order of the two ratios when both rates are between the same
    /// currencies, exactly, as [`Ratio::cmp_ratio`]; `None` when the base or
    /// the quote differs.
    #[cfg_attr(creusot, ensures(match result {
        Some(o) => self.base_log().deep_model() == other.base_log().deep_model()
            && self.quote_log().deep_model() == other.quote_log().deep_model()
            && match o {
                Ordering::Less => self.ratio_log().num_log() * other.ratio_log().den_log()
                    < other.ratio_log().num_log() * self.ratio_log().den_log(),
                Ordering::Equal => self.ratio_log().num_log() * other.ratio_log().den_log()
                    == other.ratio_log().num_log() * self.ratio_log().den_log(),
                Ordering::Greater => self.ratio_log().num_log() * other.ratio_log().den_log()
                    > other.ratio_log().num_log() * self.ratio_log().den_log(),
            },
        None => self.base_log().deep_model() != other.base_log().deep_model()
            || self.quote_log().deep_model() != other.quote_log().deep_model(),
    }))]
    pub fn partial_cmp_same_pair(&self, other: &Self) -> Option<Ordering> {
        if self.base != other.base || self.quote != other.quote {
            return None;
        }
        Some(self.ratio.cmp_ratio(other.ratio))
    }

    /// `amount` of the base currency, in units, as units of the quote
    /// currency: `amount * num * 10^qe / (den * 10^be)`, rounded once with
    /// `rounding`. `be` is the exponent of a unit of `amount` and `qe` that of
    /// a unit of the result, each the minor exponent of its currency plus the
    /// `SUB` of its type.
    ///
    /// `CurrencyMismatch` exactly when `amount` is not in the base currency.
    /// `Overflow` exactly when the currency matches and `num * 10^qe`,
    /// `den * 10^be` or the rounded result does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => amount.code_log().deep_model() == self.base_log().deep_model()
            && r.currency_log() == self.quote_log()
            && r.units_log() == round_div(
                amount.units_log() * (self.ratio_log().num_log()
                    * pow10_spec(amount_exponent_log::<AnyCurrency, OUT>(self.quote_log()))),
                self.ratio_log().den_log() * pow10_spec(amount.unit_exponent_log()),
                rounding),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            amount.code_log().deep_model() != self.base_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            amount.code_log().deep_model() == self.base_log().deep_model()
            && (self.ratio_log().num_log()
                    * pow10_spec(amount_exponent_log::<AnyCurrency, OUT>(self.quote_log()))
                    > u128::MAX@
                || self.ratio_log().den_log() * pow10_spec(amount.unit_exponent_log())
                    > u128::MAX@
                || round_div(
                    amount.units_log() * (self.ratio_log().num_log()
                        * pow10_spec(amount_exponent_log::<AnyCurrency, OUT>(self.quote_log()))),
                    self.ratio_log().den_log() * pow10_spec(amount.unit_exponent_log()),
                    rounding) > u128::MAX@),
    }))]
    pub fn convert_units<const SUB: u8, const OUT: u8>(
        self,
        amount: Amount<AnyCurrency, SUB>,
        rounding: raw::Rounding,
    ) -> Result<Amount<AnyCurrency, OUT>, AmountRejection> {
        if amount.currency() != self.base {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        let zero = Amount::<AnyCurrency, OUT>::zero_of(self.quote);
        let (be, qe) = (amount.unit_exponent(), zero.unit_exponent());
        proof_assert!(zero.currency_log() == self.quote_log());
        proof_assert!(qe@ == amount_exponent_log::<AnyCurrency, OUT>(self.quote_log()));
        proof_assert!(be@ == amount.unit_exponent_log());
        let num = match raw::widen(self.ratio.num(), qe) {
            Some(num) => num,
            None => return Err(AmountRejection::Overflow(Overflow)),
        };
        let den = match raw::widen(self.ratio.den(), be) {
            Some(den) => den,
            None => return Err(AmountRejection::Overflow(Overflow)),
        };
        proof_assert!({
            lemma_pow10_pos(be@);
            lemma_mul_grows(self.ratio_log().den_log(), pow10_spec(be@));
            den@ >= 1
        });
        proof_assert!(
            num@ == self.ratio_log().num_log()
                * pow10_spec(amount_exponent_log::<AnyCurrency, OUT>(self.quote_log()))
        );
        proof_assert!(
            den@ == self.ratio_log().den_log() * pow10_spec(amount.unit_exponent_log())
        );
        let units = amount.units();
        match raw::mul_div(units, num, den, rounding) {
            Some(converted) => {
                proof_assert!(converted@ == round_div(units@ * num@, den@, rounding));
                Ok(Amount::of(self.quote, converted))
            }
            None => {
                proof_assert!(round_div(units@ * num@, den@, rounding) > u128::MAX@);
                Err(AmountRejection::Overflow(Overflow))
            }
        }
    }

    /// This rate between the static currencies `Base` and `Quote`, in units:
    /// `quote_units = num * 10^qe` and `base_units = den * 10^be`. Exact.
    ///
    /// `CurrencyMismatch` exactly when the base or the quote of this rate is
    /// not that of the type. `Overflow` exactly when they match and one of the
    /// two products does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.base_log().deep_model() == Base::CODE.deep_model()
            && self.quote_log().deep_model() == Quote::CODE.deep_model()
            && r.quote_log() == self.ratio_log().num_log()
                * pow10_spec(Amount::<Quote, QSUB>::exponent_log())
            && r.base_log() == self.ratio_log().den_log()
                * pow10_spec(Amount::<Base, BSUB>::exponent_log()),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.base_log().deep_model() != Base::CODE.deep_model()
            || self.quote_log().deep_model() != Quote::CODE.deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.base_log().deep_model() == Base::CODE.deep_model()
            && self.quote_log().deep_model() == Quote::CODE.deep_model()
            && (self.ratio_log().num_log()
                    * pow10_spec(Amount::<Quote, QSUB>::exponent_log()) > u128::MAX@
                || self.ratio_log().den_log()
                    * pow10_spec(Amount::<Base, BSUB>::exponent_log()) > u128::MAX@),
    }))]
    pub fn try_into_static<
        Base: StaticCurrency,
        Quote: StaticCurrency,
        const BSUB: u8,
        const QSUB: u8,
    >(
        self,
    ) -> Result<Rate<Base, Quote, BSUB, QSUB>, AmountRejection> {
        if self.base != Base::CODE || self.quote != Quote::CODE {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        let be = Amount::<Base, BSUB>::exponent();
        let qe = Amount::<Quote, QSUB>::exponent();
        let quote_units = match raw::widen(self.ratio.num(), qe) {
            Some(quote_units) => quote_units,
            None => return Err(AmountRejection::Overflow(Overflow)),
        };
        let base_units = match raw::widen(self.ratio.den(), be) {
            Some(base_units) => base_units,
            None => return Err(AmountRejection::Overflow(Overflow)),
        };
        proof_assert!({
            lemma_pow10_pos(be@);
            lemma_mul_grows(self.ratio_log().den_log(), pow10_spec(be@));
            base_units@ >= 1
        });
        match Rate::try_from_units(quote_units, base_units) {
            Ok(rate) => Ok(rate),
            // Proved unreachable: the denominator is not zero, and widening
            // keeps it so.
            Err(_) => {
                proof_assert!(false);
                Err(AmountRejection::Overflow(Overflow))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rounding;

    fn d(units: u128, exponent: u8) -> Decimal {
        Decimal::try_new(units, exponent).unwrap()
    }

    fn amount(units: u128, exponent: u8, code: CurrencyCode) -> AnyAmount {
        AnyAmount::new(d(units, exponent), code)
    }

    const USD: CurrencyCode = CurrencyCode::USD;
    const BTC: CurrencyCode = CurrencyCode::BTC;

    #[test]
    fn a_rate_from_two_amounts_is_exact() {
        // 1 BTC is worth 67,123.45 USD.
        let rate = AnyRate::try_new(amount(6_712_345, 2, USD), amount(1, 0, BTC)).unwrap();
        assert_eq!((rate.base(), rate.quote()), (BTC, USD));
        assert_eq!((rate.ratio().num(), rate.ratio().den()), (6_712_345, 100));
        // 0.5 BTC is worth 30,000 USD: the same value ratio as 60,000 for 1.
        let rate = AnyRate::try_new(amount(30_000, 0, USD), amount(5, 1, BTC)).unwrap();
        assert_eq!((rate.ratio().num(), rate.ratio().den()), (300_000, 5));
        assert!(matches!(
            AnyRate::try_new(amount(1, 0, USD), amount(0, 3, BTC)),
            Err(RatioRejection::DivisionByZero(_))
        ));
        assert!(matches!(
            AnyRate::try_new(amount(u128::MAX, 0, USD), amount(1, 1, BTC)),
            Err(RatioRejection::Overflow(_))
        ));
    }

    #[test]
    fn a_conversion_rounds_once_and_checks_the_currency() {
        let rate = AnyRate::from_price(BTC, USD, d(6_712_345, 2));
        let cents = RoundingSpec::try_new(2, Rounding::TowardZero).unwrap();
        // 0.00012345 BTC is 8.2863... USD.
        let usd = rate.convert(amount(12_345, 8, BTC), cents).unwrap();
        assert_eq!(usd.currency(), USD);
        assert_eq!((usd.value().units(), usd.value().exponent()), (828, 2));
        let up = RoundingSpec::try_new(2, Rounding::AwayFromZero).unwrap();
        let usd = rate.convert(amount(12_345, 8, BTC), up).unwrap();
        assert_eq!(usd.value().units(), 829);
        assert!(matches!(
            rate.convert(amount(1, 0, USD), cents),
            Err(AmountRejection::CurrencyMismatch(_))
        ));
    }

    #[test]
    fn inverting_is_exact() {
        let rate = AnyRate::from_price(BTC, USD, d(6_712_345, 2));
        let inverse = rate.inverse().unwrap();
        assert_eq!((inverse.base(), inverse.quote()), (USD, BTC));
        assert_eq!(
            (inverse.ratio().num(), inverse.ratio().den()),
            (100, 6_712_345)
        );
        let sats = RoundingSpec::try_new(8, Rounding::TowardZero).unwrap();
        // 1,000 USD is 0.01489792... BTC.
        let btc = inverse.convert(amount(1_000, 0, USD), sats).unwrap();
        assert_eq!(
            (btc.value().units(), btc.value().exponent()),
            (1_489_792, 8)
        );
        assert!(AnyRate::from_price(BTC, USD, d(0, 0)).inverse().is_err());
    }
}
