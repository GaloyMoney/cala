//! `Rate`: an exchange rate between two currencies, as an exact ratio of two
//! unit counts.
//!
//! A rate says that `base_units` units of `Base` are worth `quote_units` units
//! of `Quote`. It is never rounded: building one from two amounts, or from a
//! decimal price, is exact, and so is inverting it. Rounding happens once,
//! when an amount is converted.

use core::cmp::Ordering;
use core::marker::PhantomData;

use crate::{
    Amount, AnyRate, Decimal, DivRejection, DivisionByZero, Overflow, Ratio, RescaleRejection,
    StaticCurrency, raw, raw::Rounding,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*, model::DeepModel};

/// `base_units` units of `Amount<Base, BSUB>` are worth `quote_units` units of
/// `Amount<Quote, QSUB>`. `base_units` is never zero.
///
/// The precisions are part of the type, so a conversion is one multiplication
/// and one division on the unit counts, with nothing to rescale.
#[derive(Debug)]
pub struct Rate<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8 = 0, const QSUB: u8 = 0>
{
    quote_units: u128,
    base_units: u128,
    _pair: PhantomData<(Base, Quote)>,
}

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> Clone
    for Rate<Base, Quote, BSUB, QSUB>
{
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> Copy
    for Rate<Base, Quote, BSUB, QSUB>
{
}

#[cfg(creusot)]
impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> Invariant
    for Rate<Base, Quote, BSUB, QSUB>
{
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { self.base_log() != 0 }
    }
}

#[cfg(creusot)]
impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8>
    Rate<Base, Quote, BSUB, QSUB>
{
    /// The quote units, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn quote_log(self) -> Int {
        pearlite! { self.quote_units@ }
    }

    /// The base units, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn base_log(self) -> Int {
        pearlite! { self.base_units@ }
    }
}

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8>
    Rate<Base, Quote, BSUB, QSUB>
{
    /// The rate at which `base` is worth `quote`. Exact. `DivisionByZero`
    /// exactly when `base` is zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.quote_log() == quote.units_log() && r.base_log() == base.units_log(),
        Err(_) => base.units_log() == 0,
    }))]
    pub fn try_new(
        quote: Amount<Quote, QSUB>,
        base: Amount<Base, BSUB>,
    ) -> Result<Self, DivisionByZero> {
        if base.units() == 0 {
            return Err(DivisionByZero);
        }
        Ok(Self {
            quote_units: quote.units(),
            base_units: base.units(),
            _pair: PhantomData,
        })
    }

    /// The rate for a decimal price: one major unit of `Base` is worth `price`
    /// major units of `Quote`. Exact: with `pe` the exponent of `price`, `qe`
    /// the exponent of a quote unit and `be` that of a base unit,
    /// `quote_units * 10^pe * 10^be == price.units * 10^qe * base_units`.
    ///
    /// `Overflow` when the two integers do not fit: exactly when `qe >= pe`
    /// and `price.units * 10^(qe - pe)` is above 128 bits, or `qe < pe` and
    /// `be + pe - qe > 38`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.quote_log() * pow10_spec(price.exponent_log())
                * pow10_spec(Amount::<Base, BSUB>::exponent_log())
            == price.units_log() * pow10_spec(Amount::<Quote, QSUB>::exponent_log())
                * r.base_log(),
        Err(_) => (Amount::<Quote, QSUB>::exponent_log() >= price.exponent_log()
                && price.units_log() * pow10_spec(
                    Amount::<Quote, QSUB>::exponent_log() - price.exponent_log()) > u128::MAX@)
            || (Amount::<Quote, QSUB>::exponent_log() < price.exponent_log()
                && Amount::<Base, BSUB>::exponent_log() + price.exponent_log()
                    - Amount::<Quote, QSUB>::exponent_log() > 38),
    }))]
    pub fn from_price(price: Decimal) -> Result<Self, Overflow> {
        let qe = Amount::<Quote, QSUB>::exponent();
        let be = Amount::<Base, BSUB>::exponent();
        let pe = price.exponent();
        proof_assert!({
            lemma_pow10_pos(be@);
            lemma_pow10_pos(pe@);
            lemma_pow10_pos(qe@);
            true
        });
        if qe >= pe {
            // quote = price.units * 10^(qe - pe), base = 10^be.
            let k = qe.abs_diff(pe);
            proof_assert!({
                lemma_pow10_add(k@, pe@);
                pow10_spec(k@) * pow10_spec(pe@) == pow10_spec(qe@)
            });
            let base_units = match raw::pow10(be) {
                Some(base_units) => base_units,
                // Proved unreachable: the exponent of an amount is at most 38.
                None => {
                    proof_assert!(false);
                    return Err(Overflow);
                }
            };
            match raw::widen(price.units(), k) {
                Some(quote_units) => {
                    proof_assert!({
                        lemma_price_widen(
                            price.units_log(),
                            pow10_spec(k@),
                            pow10_spec(pe@),
                            pow10_spec(qe@),
                            pow10_spec(be@),
                        );
                        ((price.units_log() * pow10_spec(k@)) * pow10_spec(pe@)) * pow10_spec(be@)
                            == (price.units_log() * pow10_spec(qe@)) * pow10_spec(be@)
                    });
                    proof_assert!(
                        quote_units@ * pow10_spec(pe@) * pow10_spec(be@)
                            == price.units_log() * pow10_spec(qe@) * base_units@
                    );
                    let rate = Self {
                        quote_units,
                        base_units,
                        _pair: PhantomData,
                    };
                    proof_assert!(
                        rate.quote_log() == quote_units@ && rate.base_log() == base_units@
                    );
                    Ok(rate)
                }
                None => Err(Overflow),
            }
        } else {
            // quote = price.units, base = 10^(be + pe - qe).
            let k = pe.abs_diff(qe);
            // Both are at most 38, so the sum fits in a `u8`.
            let up = match be.checked_add(k) {
                Some(up) => up,
                None => {
                    proof_assert!(false);
                    return Err(Overflow);
                }
            };
            proof_assert!({
                lemma_pow10_add(k@, qe@);
                pow10_spec(pe@) == pow10_spec(k@) * pow10_spec(qe@)
            });
            proof_assert!({
                lemma_pow10_add(be@, k@);
                pow10_spec(up@) == pow10_spec(be@) * pow10_spec(k@)
            });
            proof_assert!({
                lemma_pow10_pos(up@);
                pow10_spec(up@) >= 1
            });
            match raw::pow10(up) {
                Some(base_units) => {
                    proof_assert!({
                        lemma_price_narrow(
                            price.units_log(),
                            pow10_spec(k@),
                            pow10_spec(pe@),
                            pow10_spec(qe@),
                            pow10_spec(be@),
                        );
                        (price.units_log() * pow10_spec(pe@)) * pow10_spec(be@)
                            == (price.units_log() * pow10_spec(qe@))
                                * (pow10_spec(be@) * pow10_spec(k@))
                    });
                    let quote_units = price.units();
                    proof_assert!(
                        quote_units@ * pow10_spec(pe@) * pow10_spec(be@)
                            == price.units_log() * pow10_spec(qe@) * base_units@
                    );
                    let rate = Self {
                        quote_units,
                        base_units,
                        _pair: PhantomData,
                    };
                    proof_assert!(
                        rate.quote_log() == quote_units@ && rate.base_log() == base_units@
                    );
                    Ok(rate)
                }
                None => Err(Overflow),
            }
        }
    }

    /// The rate at which `base_units` units of `Base` are worth `quote_units`
    /// units of `Quote`. `DivisionByZero` exactly when `base_units == 0`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.quote_log() == quote_units@ && r.base_log() == base_units@,
        Err(_) => base_units@ == 0,
    }))]
    pub fn try_from_units(quote_units: u128, base_units: u128) -> Result<Self, DivisionByZero> {
        if base_units == 0 {
            return Err(DivisionByZero);
        }
        Ok(Self {
            quote_units,
            base_units,
            _pair: PhantomData,
        })
    }

    /// Compares this rate with `other`, exactly: the order of
    /// `quote_units * other.base_units` against
    /// `other.quote_units * base_units`, on the full 256-bit products. Both
    /// base counts are positive, so that is the order of the two prices.
    #[cfg_attr(creusot, ensures(match result {
        Ordering::Less =>
            self.quote_log() * other.base_log() < other.quote_log() * self.base_log(),
        Ordering::Equal =>
            self.quote_log() * other.base_log() == other.quote_log() * self.base_log(),
        Ordering::Greater =>
            self.quote_log() * other.base_log() > other.quote_log() * self.base_log(),
    }))]
    pub fn cmp_rate(self, other: Self) -> Ordering {
        raw::cmp_products(
            self.quote_units,
            other.base_units,
            other.quote_units,
            self.base_units,
        )
    }

    /// This rate multiplied by `ratio`: `quote_units * num` over
    /// `base_units * den`. Exact. For a price with a spread, multiply by
    /// `1 + spread` as a ratio and convert once.
    ///
    /// `Overflow` exactly when one of the two products does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.quote_log() == self.quote_log() * ratio.num_log()
            && r.base_log() == self.base_log() * ratio.den_log(),
        Err(_) => self.quote_log() * ratio.num_log() > u128::MAX@
            || self.base_log() * ratio.den_log() > u128::MAX@,
    }))]
    pub fn checked_mul_ratio(self, ratio: Ratio) -> Result<Self, Overflow> {
        let quote_units = match self.quote_units.checked_mul(ratio.num()) {
            Some(quote_units) => quote_units,
            None => return Err(Overflow),
        };
        let base_units = match self.base_units.checked_mul(ratio.den()) {
            Some(base_units) => base_units,
            None => return Err(Overflow),
        };
        proof_assert!({
            lemma_mul_grows(self.base_log(), ratio.den_log());
            self.base_log() * ratio.den_log() >= 1
        });
        Ok(Self {
            quote_units,
            base_units,
            _pair: PhantomData,
        })
    }

    /// The same rate between the two currencies as values, for use with
    /// amounts whose currency is carried at run time: one major unit of
    /// `Base` is worth `num / den` major units of `Quote`, with
    /// `num = quote_units * 10^be` and `den = base_units * 10^qe` (`be` and
    /// `qe` the exponents of a base and a quote unit). Exact.
    ///
    /// `Overflow` exactly when one of the two products does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.base_log().deep_model() == Base::CODE.deep_model()
            && r.quote_log().deep_model() == Quote::CODE.deep_model()
            && r.ratio_log().num_log() == self.quote_log()
                * pow10_spec(Amount::<Base, BSUB>::exponent_log())
            && r.ratio_log().den_log() == self.base_log()
                * pow10_spec(Amount::<Quote, QSUB>::exponent_log()),
        Err(_) => self.quote_log() * pow10_spec(Amount::<Base, BSUB>::exponent_log())
                > u128::MAX@
            || self.base_log() * pow10_spec(Amount::<Quote, QSUB>::exponent_log())
                > u128::MAX@,
    }))]
    pub fn to_any(self) -> Result<AnyRate, Overflow> {
        let be = Amount::<Base, BSUB>::exponent();
        let qe = Amount::<Quote, QSUB>::exponent();
        let num = match raw::widen(self.quote_units, be) {
            Some(num) => num,
            None => return Err(Overflow),
        };
        let den = match raw::widen(self.base_units, qe) {
            Some(den) => den,
            None => return Err(Overflow),
        };
        proof_assert!({
            lemma_pow10_pos(qe@);
            lemma_mul_grows(self.base_log(), pow10_spec(qe@));
            den@ >= 1
        });
        match Ratio::try_new(num, den) {
            Ok(ratio) => Ok(AnyRate::from_ratio(Base::CODE, Quote::CODE, ratio)),
            // Proved unreachable: the base units are not zero, and widening
            // keeps them so.
            Err(_) => {
                proof_assert!(false);
                Err(Overflow)
            }
        }
    }

    /// The quote units.
    #[cfg_attr(creusot, ensures(result@ == self.quote_log()))]
    pub fn quote_units(self) -> u128 {
        self.quote_units
    }

    /// The base units. Never zero.
    #[cfg_attr(creusot, ensures(result@ == self.base_log() && result@ != 0))]
    pub fn base_units(self) -> u128 {
        self.base_units
    }

    /// The rate as a plain ratio of unit counts.
    #[cfg_attr(creusot, ensures(
        result.num_log() == self.quote_log() && result.den_log() == self.base_log()
    ))]
    pub fn ratio(self) -> Ratio {
        match Ratio::try_new(self.quote_units, self.base_units) {
            Ok(ratio) => ratio,
            // Proved unreachable: `base_units` is never zero.
            Err(_) => {
                proof_assert!(false);
                Ratio::from_decimal(Decimal::zero())
            }
        }
    }

    /// `amount` of `Base` in `Quote`: `amount * quote_units / base_units`,
    /// rounded once with `rounding`. `Overflow` exactly when the result does
    /// not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.units_log() == round_div(
            amount.units_log() * self.quote_log(), self.base_log(), rounding),
        Err(_) => round_div(
            amount.units_log() * self.quote_log(), self.base_log(), rounding) > u128::MAX@,
    }))]
    pub fn convert(
        self,
        amount: Amount<Base, BSUB>,
        rounding: Rounding,
    ) -> Result<Amount<Quote, QSUB>, Overflow> {
        match raw::mul_div(amount.units(), self.quote_units, self.base_units, rounding) {
            Some(units) => Ok(Amount::from_units(units)),
            None => Err(Overflow),
        }
    }

    /// The rate in the other direction: the two unit counts swapped. Exact.
    /// `DivisionByZero` exactly when `quote_units` is zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.quote_log() == self.base_log() && r.base_log() == self.quote_log(),
        Err(_) => self.quote_log() == 0,
    }))]
    pub fn inverse(self) -> Result<Rate<Quote, Base, QSUB, BSUB>, DivisionByZero> {
        if self.quote_units == 0 {
            return Err(DivisionByZero);
        }
        Ok(Rate {
            quote_units: self.base_units,
            base_units: self.quote_units,
            _pair: PhantomData,
        })
    }

    /// The price as a decimal, for display: major units of `Quote` per major
    /// unit of `Base`, at `exponent` decimal places, rounded with `rounding`.
    /// This is the one place a rate is rounded; do not compute with the result.
    ///
    /// `PrecisionTooFine` exactly when `exponent > 38`, `Overflow` exactly
    /// when the rounded units do not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.exponent_log() == exponent@
            && r.units_log() == round_div(
                self.quote_log()
                    * pow10_spec(38 - Amount::<Quote, QSUB>::exponent_log())
                    * pow10_spec(exponent@),
                self.base_log() * pow10_spec(38 - Amount::<Base, BSUB>::exponent_log()),
                rounding),
        Err(RescaleRejection::PrecisionTooFine(_)) => exponent@ > 38,
        Err(RescaleRejection::Overflow(_)) => exponent@ <= 38 && round_div(
            self.quote_log()
                * pow10_spec(38 - Amount::<Quote, QSUB>::exponent_log())
                * pow10_spec(exponent@),
            self.base_log() * pow10_spec(38 - Amount::<Base, BSUB>::exponent_log()),
            rounding) > u128::MAX@,
    }))]
    pub fn price(self, exponent: u8, rounding: Rounding) -> Result<Decimal, RescaleRejection> {
        let quote = Decimal::from_raw(self.quote_units, Amount::<Quote, QSUB>::exponent());
        let base = Decimal::from_raw(self.base_units, Amount::<Base, BSUB>::exponent());
        proof_assert!({
            lemma_pow10_pos(38 - base.exponent_log());
            true
        });
        proof_assert!(base.value38() != 0);
        match quote.checked_div(base, exponent, rounding) {
            Ok(price) => Ok(price),
            Err(DivRejection::PrecisionTooFine(e)) => Err(RescaleRejection::PrecisionTooFine(e)),
            Err(DivRejection::Overflow(e)) => Err(RescaleRejection::Overflow(e)),
            // Proved unreachable: `base_units` is never zero.
            Err(DivRejection::DivisionByZero(_)) => {
                proof_assert!(false);
                Err(RescaleRejection::Overflow(Overflow))
            }
        }
    }

    /// Compares how well `collateral` covers `debt` with `limit`, exactly: the
    /// value of `collateral` at this rate, divided by `debt`, against `limit`.
    /// The result is the order of
    /// `collateral * quote_units * limit.den` against
    /// `limit.num * base_units * debt`. Nothing is divided or rounded.
    ///
    /// `Overflow` exactly when `collateral * quote_units` or
    /// `base_units * debt` is above 128 bits. It is a rejection, never a wrong
    /// answer.
    #[cfg_attr(creusot, ensures(match result {
        Ok(Ordering::Less) =>
            collateral.units_log() * self.quote_log() * limit.den_log()
                < limit.num_log() * (self.base_log() * debt.units_log()),
        Ok(Ordering::Equal) =>
            collateral.units_log() * self.quote_log() * limit.den_log()
                == limit.num_log() * (self.base_log() * debt.units_log()),
        Ok(Ordering::Greater) =>
            collateral.units_log() * self.quote_log() * limit.den_log()
                > limit.num_log() * (self.base_log() * debt.units_log()),
        Err(_) => collateral.units_log() * self.quote_log() > u128::MAX@
            || self.base_log() * debt.units_log() > u128::MAX@,
    }))]
    pub fn cmp_cover(
        self,
        collateral: Amount<Base, BSUB>,
        debt: Amount<Quote, QSUB>,
        limit: Ratio,
    ) -> Result<Ordering, Overflow> {
        let value = match collateral.units().checked_mul(self.quote_units) {
            Some(value) => value,
            None => return Err(Overflow),
        };
        let owed = match self.base_units.checked_mul(debt.units()) {
            Some(owed) => owed,
            None => return Err(Overflow),
        };
        Ok(limit.cmp_fraction(value, owed))
    }
}

// ------------------------------------------------------------------ laws

/// Converting down and back down never returns more than the start: with both
/// conversions rounded toward zero, `back <= amount`.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, ensures(result))]
pub fn law_rate_round_trip<
    Base: StaticCurrency,
    Quote: StaticCurrency,
    const BSUB: u8,
    const QSUB: u8,
>(
    rate: Rate<Base, Quote, BSUB, QSUB>,
    amount: Amount<Base, BSUB>,
) -> bool {
    let there = match rate.convert(amount, Rounding::TowardZero) {
        Ok(there) => there,
        Err(_) => return true,
    };
    let inverse = match rate.inverse() {
        Ok(inverse) => inverse,
        Err(_) => return true,
    };
    proof_assert!(
        amount.units_log() * rate.quote_log()
            == rate.base_log() * there.units_log()
                + (amount.units_log() * rate.quote_log()) % rate.base_log()
    );
    proof_assert!(there.units_log() * rate.base_log() <= amount.units_log() * rate.quote_log());
    proof_assert!(
        there.units_log() * rate.base_log() < rate.quote_log() * (amount.units_log() + 1)
    );
    proof_assert!({
        lemma_div_upper(
            there.units_log() * rate.base_log(),
            rate.quote_log(),
            amount.units_log(),
        );
        true
    });
    match inverse.convert(there, Rounding::TowardZero) {
        Ok(back) => back.units() <= amount.units(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currencies::{Btc, Usd};

    type Sats = Amount<Btc>;
    type Cents = Amount<Usd>;
    type SatsToCents = Rate<Btc, Usd>;

    fn d(units: u128, exponent: u8) -> Decimal {
        Decimal::try_new(units, exponent).unwrap()
    }

    #[test]
    fn a_rate_from_two_amounts_is_exact() {
        let rate =
            SatsToCents::try_new(Cents::from_units(6_712_345), Sats::from_units(100_000_000))
                .unwrap();
        assert_eq!(rate.quote_units(), 6_712_345);
        assert_eq!(rate.base_units(), 100_000_000);
        assert!(SatsToCents::try_new(Cents::from_units(1), Sats::zero()).is_err());
    }

    #[test]
    fn a_rate_from_a_price_is_exact() {
        // 67,123.45 USD per BTC: 6_712_345 cents per 10^8 sats.
        let rate = SatsToCents::from_price(d(6_712_345, 2)).unwrap();
        assert_eq!(
            (rate.quote_units(), rate.base_units()),
            (6_712_345, 100_000_000)
        );
        // A coarser price is widened: 67,123 USD.
        let rate = SatsToCents::from_price(d(67_123, 0)).unwrap();
        assert_eq!(
            (rate.quote_units(), rate.base_units()),
            (6_712_300, 100_000_000)
        );
        // A finer price moves the digits to the base side: 67,123.456 USD.
        let rate = SatsToCents::from_price(d(67_123_456, 3)).unwrap();
        assert_eq!(
            (rate.quote_units(), rate.base_units()),
            (67_123_456, 1_000_000_000)
        );
        // The other way: 0.00001489 BTC per USD.
        let rate = Rate::<Usd, Btc>::from_price(d(1489, 8)).unwrap();
        assert_eq!((rate.quote_units(), rate.base_units()), (1489, 100));
        assert!(SatsToCents::from_price(d(u128::MAX, 0)).is_err());
        assert!(SatsToCents::from_price(d(1, 38)).is_err());
    }

    #[test]
    fn a_conversion_rounds_once() {
        let rate = SatsToCents::from_price(d(6_712_345, 2)).unwrap();
        // 1 sat is 0.06712345 cents.
        let one = Sats::from_units(1);
        assert_eq!(rate.convert(one, Rounding::TowardZero).unwrap().units(), 0);
        assert_eq!(
            rate.convert(one, Rounding::AwayFromZero).unwrap().units(),
            1
        );
        // 12,345 sats is 828.63... cents.
        let some = Sats::from_units(12_345);
        assert_eq!(
            rate.convert(some, Rounding::TowardZero).unwrap().units(),
            828
        );
        assert_eq!(
            rate.convert(some, Rounding::HalfAwayFromZero)
                .unwrap()
                .units(),
            829
        );
        // One whole coin converts exactly.
        let coin = Sats::from_units(100_000_000);
        assert_eq!(
            rate.convert(coin, Rounding::AwayFromZero).unwrap().units(),
            6_712_345
        );
        assert!(
            SatsToCents::try_new(Cents::from_units(2), Sats::from_units(1))
                .unwrap()
                .convert(Sats::from_units(u128::MAX), Rounding::TowardZero)
                .is_err()
        );
    }

    #[test]
    fn inverting_is_exact_and_a_round_trip_never_gains() {
        let rate = SatsToCents::from_price(d(6_712_345, 2)).unwrap();
        let inverse = rate.inverse().unwrap();
        assert_eq!(
            (inverse.quote_units(), inverse.base_units()),
            (100_000_000, 6_712_345)
        );
        let twice = inverse.inverse().unwrap();
        assert_eq!(
            (twice.quote_units(), twice.base_units()),
            (6_712_345, 100_000_000)
        );
        assert!(
            SatsToCents::try_new(Cents::zero(), Sats::from_units(1))
                .unwrap()
                .inverse()
                .is_err()
        );
        for units in [0u128, 1, 14, 15, 12_345, 100_000_000, 987_654_321] {
            assert!(law_rate_round_trip(rate, Sats::from_units(units)));
        }
    }

    #[test]
    fn the_price_is_for_display() {
        let rate =
            SatsToCents::try_new(Cents::from_units(6_712_345), Sats::from_units(100_000_000))
                .unwrap();
        let price = rate.price(2, Rounding::TowardZero).unwrap();
        assert_eq!((price.units(), price.exponent()), (6_712_345, 2));
        let price = rate.price(0, Rounding::HalfAwayFromZero).unwrap();
        assert_eq!((price.units(), price.exponent()), (67_123, 0));
        let inverse = rate
            .inverse()
            .unwrap()
            .price(8, Rounding::TowardZero)
            .unwrap();
        assert_eq!((inverse.units(), inverse.exponent()), (1489, 8));
        assert!(rate.price(39, Rounding::TowardZero).is_err());
    }

    #[test]
    fn cover_is_compared_without_dividing() {
        // 1 BTC of collateral at 60,000 USD against a debt of 40,000 USD is
        // covered 150 %.
        let rate = SatsToCents::from_price(d(60_000, 0)).unwrap();
        let collateral = Sats::from_units(100_000_000);
        let limit = Ratio::from_percent(d(150, 0)).unwrap();
        let at = Cents::from_units(4_000_000);
        assert_eq!(
            rate.cmp_cover(collateral, at, limit).unwrap(),
            Ordering::Equal
        );
        // One cent more debt is below the limit; one cent less is above.
        let more = Cents::from_units(4_000_001);
        assert_eq!(
            rate.cmp_cover(collateral, more, limit).unwrap(),
            Ordering::Less
        );
        let less = Cents::from_units(3_999_999);
        assert_eq!(
            rate.cmp_cover(collateral, less, limit).unwrap(),
            Ordering::Greater
        );
        // No debt is covered by anything.
        assert_eq!(
            rate.cmp_cover(collateral, Cents::zero(), limit).unwrap(),
            Ordering::Greater
        );
        assert!(
            rate.cmp_cover(Sats::from_units(u128::MAX), at, limit)
                .is_err()
        );
    }
}
