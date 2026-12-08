//! Simple interest, rounded once.
//!
//! `principal * rate * days / (100 * days_in_year)` is computed as one
//! multiplication and one division on integers, so the only rounding is the
//! final one. Interest for a period is never derived from a rounded daily
//! amount.

use crate::{
    AccrualRejection, Amount, AnnualRateRejection, Currency, CurrencyMismatch, Decimal,
    DecimalAmount, InterestDueRejection, Negative, Overflow, PrecisionTooFine, Ratio, RoundingSpec,
    StaticCurrency, raw, raw::Rounding,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*, model::DeepModel};

/// The longest year a day count uses, in days.
const LONGEST_YEAR: u128 = 366;

/// An annual interest rate: `percent` percent a year. `scale` is
/// `100 * 10^exponent` for the exponent of `percent`, so as a fraction of the
/// principal per year the rate is `units / scale`, with `units` the units of
/// `percent`.
///
/// `units` fits in 64 bits and `scale * 366` fits in 128, so the numerator and
/// denominator of an interest computation always fit.
#[derive(Clone, Copy, Debug)]
pub struct AnnualRate {
    percent: Decimal,
    scale: u128,
}

#[cfg(creusot)]
impl Invariant for AnnualRate {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! {
            self.units_log() <= u64::MAX@
                && self.scale_log() >= 1
                && self.scale_log() * 366 <= u128::MAX@
        }
    }
}

#[cfg(creusot)]
impl AnnualRate {
    /// The percentage.
    #[logic]
    pub fn percent_log(self) -> Decimal {
        self.percent
    }

    /// The units of the percentage, as a mathematical integer.
    #[logic(open)]
    pub fn units_log(self) -> Int {
        self.percent_log().units_log()
    }

    /// `100 * 10^exponent`, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn scale_log(self) -> Int {
        pearlite! { self.scale@ }
    }
}

impl AnnualRate {
    /// The rate of `percent` percent a year. Exact: the units are those of
    /// `percent` and the scale is `10^(exponent + 2)`.
    ///
    /// `PrecisionTooFine` exactly when `10^(exponent + 2) * 366` does not fit
    /// in 128 bits (an exponent above 35). `Overflow` exactly when the scale
    /// fits and the units of `percent` do not fit in 64 bits.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.percent_log() == percent
            && r.scale_log() == pow10_spec(percent.exponent_log() + 2),
        Err(AnnualRateRejection::PrecisionTooFine(_)) => percent.exponent_log() > 36
            || pow10_spec(percent.exponent_log() + 2) * 366 > u128::MAX@,
        Err(AnnualRateRejection::Overflow(_)) => percent.exponent_log() <= 36
            && pow10_spec(percent.exponent_log() + 2) * 366 <= u128::MAX@
            && percent.units_log() > u64::MAX@,
    }))]
    pub fn from_percent(percent: Decimal) -> Result<Self, AnnualRateRejection> {
        // The exponent is at most 38, so the sum fits in a `u8`.
        let exponent = match percent.exponent().checked_add(2) {
            Some(exponent) => exponent,
            None => return Err(AnnualRateRejection::PrecisionTooFine(PrecisionTooFine)),
        };
        proof_assert!({
            lemma_pow10_pos(exponent@);
            true
        });
        let scale = match raw::pow10(exponent) {
            Some(scale) => scale,
            None => return Err(AnnualRateRejection::PrecisionTooFine(PrecisionTooFine)),
        };
        if scale.checked_mul(LONGEST_YEAR).is_none() {
            return Err(AnnualRateRejection::PrecisionTooFine(PrecisionTooFine));
        }
        if percent.units() > u128::from(u64::MAX) {
            return Err(AnnualRateRejection::Overflow(Overflow));
        }
        Ok(Self { percent, scale })
    }

    /// A rate of zero.
    #[cfg_attr(creusot, ensures(result.units_log() == 0 && result.scale_log() == 100))]
    pub fn zero() -> Self {
        Self {
            percent: Decimal::zero(),
            scale: 100,
        }
    }

    /// The rate in percent a year, as it was given.
    #[cfg_attr(creusot, ensures(result == self.percent_log()))]
    pub fn percent(self) -> Decimal {
        self.percent
    }

    /// Whether the rate is zero.
    #[cfg_attr(creusot, ensures(result == (self.units_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.percent.units() == 0
    }
}

/// How days are counted into a fraction of a year.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash))]
pub enum DayCount {
    /// Actual days over a year of 365 days.
    Actual365Fixed,
    /// Actual days over a year of 360 days.
    Actual360,
}

/// The days in a year under `day_count`, in logic.
#[cfg(creusot)]
#[logic(open)]
pub fn year_days(day_count: DayCount) -> Int {
    match day_count {
        DayCount::Actual365Fixed => 365,
        DayCount::Actual360 => 360,
    }
}

impl DayCount {
    /// The days in a year under this day count.
    #[cfg_attr(creusot, ensures(result@ == year_days(self)))]
    pub fn days_in_year(self) -> u32 {
        match self {
            DayCount::Actual365Fixed => 365,
            DayCount::Actual360 => 360,
        }
    }
}

/// The numerator and denominator of `rate * days / year`: `units * days` and
/// `scale * year`. Both always fit, and the denominator is not zero.
#[cfg_attr(creusot, ensures(
    result.0@ == rate.units_log() * days@
        && result.1@ == rate.scale_log() * year_days(day_count)
        && result.1@ >= 1
))]
// The `match` is written out: its `None` arm carries the `proof_assert`, which
// a normal build erases.
#[allow(clippy::manual_unwrap_or_default)]
fn interest_ratio(rate: AnnualRate, days: u32, day_count: DayCount) -> (u128, u128) {
    proof_assert!({
        lemma_mul_mono(rate.units_log(), 18446744073709551615, days@);
        lemma_mul_mono(days@, 4294967295, 18446744073709551615);
        true
    });
    proof_assert!(rate.units_log() * days@ <= 18446744073709551615 * 4294967295);
    proof_assert!({
        lemma_mul_mono(year_days(day_count), 366, rate.scale_log());
        lemma_mul_grows(rate.scale_log(), year_days(day_count));
        true
    });
    proof_assert!(rate.scale_log() * year_days(day_count) <= rate.scale_log() * 366);
    let num = match rate.percent.units().checked_mul(u128::from(days)) {
        Some(num) => num,
        // Proved unreachable: a 64-bit value times a 32-bit one fits.
        None => {
            proof_assert!(false);
            0
        }
    };
    let den = match rate.scale.checked_mul(u128::from(day_count.days_in_year())) {
        Some(den) => den,
        // Proved unreachable: `scale * 366` fits.
        None => {
            proof_assert!(false);
            1
        }
    };
    (num, den)
}

impl<C: Currency, const SUB: u8> Amount<C, SUB> {
    /// Simple interest on this principal at `rate` for `days` days:
    /// `self * rate.units * days / (rate.scale * days_in_year)`, rounded once
    /// with `rounding`, in the same currency. `Overflow` exactly when the
    /// result does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.currency_log() == self.currency_log()
            && r.units_log() == round_div(
            self.units_log() * (rate.units_log() * days@),
            rate.scale_log() * year_days(day_count),
            rounding),
        Err(_) => round_div(
            self.units_log() * (rate.units_log() * days@),
            rate.scale_log() * year_days(day_count),
            rounding) > u128::MAX@,
    }))]
    pub fn simple_interest(
        self,
        rate: AnnualRate,
        days: u32,
        day_count: DayCount,
        rounding: Rounding,
    ) -> Result<Self, Overflow> {
        let (num, den) = interest_ratio(rate, days, day_count);
        match raw::mul_div(self.units(), num, den, rounding) {
            Some(units) => Ok(Self::of(self.currency_instance(), units)),
            None => Err(Overflow),
        }
    }
}

impl<C: StaticCurrency, const SUB: u8> Amount<C, SUB> {
    /// The interest still to post: the interest for `days` days, as
    /// [`Amount::simple_interest`], less what was `posted` before. Posting the
    /// result brings the total posted to exactly the rounded interest, so
    /// rounding never builds up from one period to the next.
    ///
    /// `Overflow` exactly when the interest does not fit, `Negative` exactly
    /// when it fits and is below `posted`. Where a reversal is a normal
    /// outcome, use [`Amount::signed_diff`] on the interest instead.
    #[cfg_attr(creusot, ensures(match result {
        Ok(due) => due.units_log() + posted.units_log() == round_div(
            self.units_log() * (rate.units_log() * days@),
            rate.scale_log() * year_days(day_count),
            rounding),
        Err(InterestDueRejection::Overflow(_)) => round_div(
            self.units_log() * (rate.units_log() * days@),
            rate.scale_log() * year_days(day_count),
            rounding) > u128::MAX@,
        Err(InterestDueRejection::Negative(_)) => round_div(
            self.units_log() * (rate.units_log() * days@),
            rate.scale_log() * year_days(day_count),
            rounding) < posted.units_log(),
    }))]
    pub fn interest_due(
        self,
        rate: AnnualRate,
        days: u32,
        day_count: DayCount,
        rounding: Rounding,
        posted: Self,
    ) -> Result<Self, InterestDueRejection> {
        let total = match self.simple_interest(rate, days, day_count, rounding) {
            Ok(total) => total,
            Err(e) => return Err(InterestDueRejection::Overflow(e)),
        };
        match raw::checked_sub(total.units(), posted.units()) {
            Some(units) => Ok(Self::from_units(units)),
            None => Err(InterestDueRejection::Negative(Negative)),
        }
    }
}

impl<C: Currency> DecimalAmount<C> {
    /// Simple interest on this principal at `rate` for `days` days, at the
    /// precision and rounding of `spec`: `self * rate.units * days /
    /// (rate.scale * days_in_year)`, rounded once. For a principal whose
    /// precision is known only at run time.
    ///
    /// `Overflow` as [`DecimalAmount::mul_ratio`]: when the rounded units do
    /// not fit, or the ratio cannot be scaled to the exponent of the spec.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.currency_log() == self.currency_log()
            && r.value_log().exponent_log() == spec.exponent_log()
            && r.value_log().units_log() == round_div(
                (self.value38() * (rate.units_log() * days@)) * pow10_spec(spec.exponent_log()),
                (rate.scale_log() * year_days(day_count)) * pow10_spec(38),
                spec.rounding_log()),
        Err(_) => true,
    }))]
    pub fn simple_interest(
        self,
        rate: AnnualRate,
        days: u32,
        day_count: DayCount,
        spec: RoundingSpec,
    ) -> Result<Self, Overflow> {
        let (num, den) = interest_ratio(rate, days, day_count);
        match Ratio::try_new(num, den) {
            Ok(ratio) => self.mul_ratio(ratio, spec),
            // Proved unreachable: the denominator is at least 1.
            Err(_) => {
                proof_assert!(false);
                Err(Overflow)
            }
        }
    }
}

// ------------------------------------------------------------------ accrual

/// Interest accruing over a series of periods, each with its own balance and
/// rate, kept exact and rounded once at the end.
///
/// The accrual holds the numerator of
/// `sum(balance_i * rate_i * days_i) / (100 * days_in_year)` as one integer,
/// with every rate taken at `exponent` decimal places of a percent. Adding a
/// period is exact; [`InterestAccrual::total`] is the only rounding. A daily
/// accrual adds one period of one day for each day.
///
/// `scale` is `10^(exponent + 2)`, and `scale * 366` fits in 128 bits.
#[derive(Debug)]
pub struct InterestAccrual<C: Currency, const SUB: u8 = 0> {
    numerator: u128,
    exponent: u8,
    scale: u128,
    currency: C,
}

impl<C: Currency, const SUB: u8> Clone for InterestAccrual<C, SUB> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency, const SUB: u8> Copy for InterestAccrual<C, SUB> {}

#[cfg(creusot)]
impl<C: Currency, const SUB: u8> Invariant for InterestAccrual<C, SUB> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! {
            self.exponent_log() <= 36
                && self.scale_log() == pow10_spec(self.exponent_log() + 2)
                && self.scale_log() >= 1
                && self.scale_log() * 366 <= u128::MAX@
        }
    }
}

#[cfg(creusot)]
impl<C: Currency, const SUB: u8> InterestAccrual<C, SUB> {
    /// The numerator: the sum of `balance * rate.units * 10^(exponent -
    /// rate.exponent) * days` over the periods added.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn numerator_log(self) -> Int {
        pearlite! { self.numerator@ }
    }

    /// The decimal places of a percent at which rates are taken.
    #[logic]
    #[ensures(0 <= result)]
    pub fn exponent_log(self) -> Int {
        pearlite! { self.exponent@ }
    }

    /// `10^(exponent + 2)`.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn scale_log(self) -> Int {
        pearlite! { self.scale@ }
    }

    /// The currency.
    #[logic]
    pub fn currency_log(self) -> C {
        self.currency
    }
}

impl<C: Currency, const SUB: u8> InterestAccrual<C, SUB> {
    /// An empty accrual in `currency`, taking rates at `rate_exponent` decimal
    /// places of a percent. A rate with more decimal places is rejected when
    /// it is added, so choose the finest precision the rates use.
    ///
    /// `PrecisionTooFine` exactly when `10^(rate_exponent + 2) * 366` does not
    /// fit in 128 bits (a `rate_exponent` above 33).
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.numerator_log() == 0
            && a.exponent_log() == rate_exponent@
            && a.currency_log() == currency,
        Err(_) => rate_exponent@ + 2 > 38
            || pow10_spec(rate_exponent@ + 2) * 366 > u128::MAX@,
    }))]
    pub fn new(currency: C, rate_exponent: u8) -> Result<Self, PrecisionTooFine> {
        let exponent = match rate_exponent.checked_add(2) {
            Some(exponent) => exponent,
            None => return Err(PrecisionTooFine),
        };
        proof_assert!({
            lemma_pow10_pos(exponent@);
            true
        });
        let scale = match raw::pow10(exponent) {
            Some(scale) => scale,
            None => return Err(PrecisionTooFine),
        };
        if scale.checked_mul(LONGEST_YEAR).is_none() {
            return Err(PrecisionTooFine);
        }
        Ok(Self {
            numerator: 0,
            exponent: rate_exponent,
            scale,
            currency,
        })
    }

    /// Adds a period: `balance` outstanding at `rate` for `days` days. Exact:
    /// the numerator grows by
    /// `balance * rate.units * days * 10^(exponent - rate.exponent)`.
    ///
    /// `CurrencyMismatch` exactly when `balance` is in another currency (never
    /// for a static currency). `PrecisionTooFine` exactly when the currency
    /// matches and `rate` has more decimal places than this accrual takes.
    /// `Overflow` exactly when both are fine and the numerator does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => balance.code_log().deep_model() == self.currency_log().code_log().deep_model()
            && rate.percent_log().exponent_log() <= self.exponent_log()
            && a.currency_log() == self.currency_log()
            && a.exponent_log() == self.exponent_log()
            && a.numerator_log() == self.numerator_log()
                + balance.units_log() * ((rate.units_log() * days@)
                    * pow10_spec(self.exponent_log() - rate.percent_log().exponent_log())),
        Err(AccrualRejection::CurrencyMismatch(_)) =>
            balance.code_log().deep_model() != self.currency_log().code_log().deep_model(),
        Err(AccrualRejection::PrecisionTooFine(_)) =>
            balance.code_log().deep_model() == self.currency_log().code_log().deep_model()
            && rate.percent_log().exponent_log() > self.exponent_log(),
        Err(AccrualRejection::Overflow(_)) =>
            balance.code_log().deep_model() == self.currency_log().code_log().deep_model()
            && rate.percent_log().exponent_log() <= self.exponent_log()
            && self.numerator_log()
                + balance.units_log() * ((rate.units_log() * days@)
                    * pow10_spec(self.exponent_log() - rate.percent_log().exponent_log()))
                > u128::MAX@,
    }))]
    pub fn add(
        self,
        balance: Amount<C, SUB>,
        rate: AnnualRate,
        days: u32,
    ) -> Result<Self, AccrualRejection> {
        if balance.currency() != self.currency.currency_code() {
            return Err(AccrualRejection::CurrencyMismatch(CurrencyMismatch));
        }
        let shift = match self.exponent.checked_sub(rate.percent.exponent()) {
            Some(shift) => shift,
            None => return Err(AccrualRejection::PrecisionTooFine(PrecisionTooFine)),
        };
        proof_assert!({
            lemma_pow10_pos(shift@);
            pow10_spec(shift@) >= 1
        });
        // `rate.units * days`: a 64-bit value times a 32-bit one always fits.
        let (per_unit, _) = interest_ratio(rate, days, DayCount::Actual360);
        let units = balance.units();
        // A zero factor makes the period contribute nothing, whatever the
        // other factors are.
        if units == 0 || per_unit == 0 {
            proof_assert!(units@ * (per_unit@ * pow10_spec(shift@)) == 0);
            return Ok(self);
        }
        // Both factors are at least one from here, so a product that does not
        // fit means the whole term does not fit.
        let power = match raw::pow10(shift) {
            Some(power) => power,
            // Proved unreachable: `shift` is at most 33.
            None => {
                proof_assert!(false);
                return Err(AccrualRejection::Overflow(Overflow));
            }
        };
        proof_assert!({
            lemma_mul_grows(per_unit@ * power@, units@);
            (per_unit@ * power@) * units@ >= per_unit@ * power@
        });
        proof_assert!(units@ * (per_unit@ * power@) == (per_unit@ * power@) * units@);
        let scaled = match per_unit.checked_mul(power) {
            Some(scaled) => scaled,
            None => return Err(AccrualRejection::Overflow(Overflow)),
        };
        let term = match units.checked_mul(scaled) {
            Some(term) => term,
            None => return Err(AccrualRejection::Overflow(Overflow)),
        };
        match raw::checked_add(self.numerator, term) {
            Some(numerator) => Ok(Self {
                numerator,
                exponent: self.exponent,
                scale: self.scale,
                currency: self.currency,
            }),
            None => Err(AccrualRejection::Overflow(Overflow)),
        }
    }

    /// The interest accrued: the numerator divided by
    /// `10^(exponent + 2) * days_in_year`, rounded once with `rounding`.
    /// Cannot fail: the result is at most the numerator.
    #[cfg_attr(creusot, ensures(
        result.currency_log() == self.currency_log()
            && result.units_log() == round_div(
                self.numerator_log(),
                self.scale_log() * year_days(day_count),
                rounding)
    ))]
    // The `match` arms are written out: the `None` arms carry the
    // `proof_assert`, which a normal build erases.
    #[allow(clippy::manual_unwrap_or_default)]
    pub fn total(self, day_count: DayCount, rounding: Rounding) -> Amount<C, SUB> {
        proof_assert!({
            lemma_mul_mono(year_days(day_count), 366, self.scale_log());
            lemma_mul_grows(self.scale_log(), year_days(day_count));
            true
        });
        proof_assert!(self.scale_log() * year_days(day_count) <= self.scale_log() * 366);
        let den = match self.scale.checked_mul(u128::from(day_count.days_in_year())) {
            Some(den) => den,
            // Proved unreachable: `scale * 366` fits.
            None => {
                proof_assert!(false);
                1
            }
        };
        proof_assert!({
            lemma_mul_grows(self.numerator_log(), den@);
            self.numerator_log() * 1 <= den@ * self.numerator_log()
        });
        proof_assert!({
            lemma_round_div_upper(self.numerator_log() * 1, den@, self.numerator_log(), rounding);
            true
        });
        let units = match raw::mul_div(self.numerator, 1, den, rounding) {
            Some(units) => units,
            // Proved unreachable: the quotient is at most the numerator.
            None => {
                proof_assert!(false);
                0
            }
        };
        Amount::of(self.currency, units)
    }

    /// Whether nothing has accrued.
    #[cfg_attr(creusot, ensures(result == (self.numerator_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.numerator == 0
    }

    /// The decimal places of a percent at which rates are taken.
    #[cfg_attr(creusot, ensures(result@ == self.exponent_log()))]
    pub fn rate_exponent(self) -> u8 {
        self.exponent
    }
}

// ------------------------------------------------------------------ laws

/// No days and no rate both give no interest.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, ensures(result))]
pub fn law_interest_zero<C: StaticCurrency, const SUB: u8>(
    principal: Amount<C, SUB>,
    rate: AnnualRate,
    days: u32,
    day_count: DayCount,
    rounding: Rounding,
) -> bool {
    proof_assert!({
        lemma_round_div_upper(0, rate.scale_log() * year_days(day_count), 0, rounding);
        lemma_round_div_lower(0, rate.scale_log() * year_days(day_count), 0, rounding);
        lemma_round_div_upper(0, 100 * year_days(day_count), 0, rounding);
        lemma_round_div_lower(0, 100 * year_days(day_count), 0, rounding);
        true
    });
    proof_assert!(principal.units_log() * (rate.units_log() * 0) == 0);
    proof_assert!(principal.units_log() * (0 * days@) == 0);
    let no_days = match principal.simple_interest(rate, 0, day_count, rounding) {
        Ok(interest) => interest.units() == 0,
        Err(_) => false,
    };
    let no_rate = match principal.simple_interest(AnnualRate::zero(), days, day_count, rounding) {
        Ok(interest) => interest.units() == 0,
        Err(_) => false,
    };
    no_days && no_rate
}

/// More days never give less interest.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, ensures(result))]
pub fn law_interest_grows_with_days<C: StaticCurrency, const SUB: u8>(
    principal: Amount<C, SUB>,
    rate: AnnualRate,
    fewer: u32,
    more: u32,
    day_count: DayCount,
    rounding: Rounding,
) -> bool {
    if fewer > more {
        return true;
    }
    proof_assert!({
        lemma_mul_mono(fewer@, more@, rate.units_log());
        true
    });
    proof_assert!(rate.units_log() * fewer@ <= rate.units_log() * more@);
    proof_assert!({
        lemma_mul_mono(
            rate.units_log() * fewer@,
            rate.units_log() * more@,
            principal.units_log(),
        );
        true
    });
    proof_assert!(
        principal.units_log() * (rate.units_log() * fewer@)
            <= principal.units_log() * (rate.units_log() * more@)
    );
    proof_assert!({
        lemma_round_div_mono(
            principal.units_log() * (rate.units_log() * fewer@),
            principal.units_log() * (rate.units_log() * more@),
            rate.scale_log() * year_days(day_count),
            rounding,
        );
        true
    });
    match (
        principal.simple_interest(rate, fewer, day_count, rounding),
        principal.simple_interest(rate, more, day_count, rounding),
    ) {
        (Ok(a), Ok(b)) => a.units() <= b.units(),
        // The longer period overflows, or both do.
        (_, Err(_)) => true,
        // The shorter period cannot overflow when the longer one fits.
        (Err(_), Ok(_)) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currencies::Usd;

    type Cents = Amount<Usd>;

    fn d(units: u128, exponent: u8) -> Decimal {
        Decimal::try_new(units, exponent).unwrap()
    }

    const ROUNDINGS: [Rounding; 3] = [
        Rounding::TowardZero,
        Rounding::AwayFromZero,
        Rounding::HalfAwayFromZero,
    ];

    #[test]
    fn a_rate_is_exact() {
        assert!(AnnualRate::from_percent(d(365, 2)).is_ok());
        assert!(AnnualRate::from_percent(d(0, 0)).unwrap().is_zero());
        assert!(AnnualRate::zero().is_zero());
        assert!(AnnualRate::from_percent(d(1, 33)).is_ok());
        assert!(matches!(
            AnnualRate::from_percent(d(1, 36)),
            Err(AnnualRateRejection::PrecisionTooFine(_))
        ));
        assert!(matches!(
            AnnualRate::from_percent(d(1, 38)),
            Err(AnnualRateRejection::PrecisionTooFine(_))
        ));
        assert!(matches!(
            AnnualRate::from_percent(d(u128::from(u64::MAX) + 1, 0)),
            Err(AnnualRateRejection::Overflow(_))
        ));
        assert!(AnnualRate::from_percent(d(u128::from(u64::MAX), 0)).is_ok());
    }

    #[test]
    fn actual_365_fixed() {
        // 1,000.00 at 3.65 % a year is 0.10 a day and 36.50 a year.
        let principal = Cents::from_units(100_000);
        let rate = AnnualRate::from_percent(d(365, 2)).unwrap();
        let day = DayCount::Actual365Fixed;
        for rounding in ROUNDINGS {
            assert_eq!(
                principal
                    .simple_interest(rate, 1, day, rounding)
                    .unwrap()
                    .units(),
                10
            );
            assert_eq!(
                principal
                    .simple_interest(rate, 365, day, rounding)
                    .unwrap()
                    .units(),
                3_650
            );
        }
    }

    #[test]
    fn interest_is_rounded_once() {
        // 1,000.00 at 5 % for 30 days is 4.1095...: 410 or 411 cents. A daily
        // amount rounded to the cent first would give 30 * 14 = 420 or
        // 30 * 13 = 390.
        let principal = Cents::from_units(100_000);
        let rate = AnnualRate::from_percent(d(5, 0)).unwrap();
        let day = DayCount::Actual365Fixed;
        let down = principal.simple_interest(rate, 30, day, Rounding::TowardZero);
        assert_eq!(down.unwrap().units(), 410);
        let up = principal.simple_interest(rate, 30, day, Rounding::AwayFromZero);
        assert_eq!(up.unwrap().units(), 411);
        let half = principal.simple_interest(rate, 30, day, Rounding::HalfAwayFromZero);
        assert_eq!(half.unwrap().units(), 411);
        // Actual/360: 1,000.00 at 5 % for 30 days is 4.1666...
        let half =
            principal.simple_interest(rate, 30, DayCount::Actual360, Rounding::HalfAwayFromZero);
        assert_eq!(half.unwrap().units(), 417);
    }

    #[test]
    fn overflow_is_reported() {
        let rate = AnnualRate::from_percent(d(u128::from(u64::MAX), 0)).unwrap();
        assert!(
            Cents::from_units(u128::MAX)
                .simple_interest(rate, u32::MAX, DayCount::Actual360, Rounding::TowardZero)
                .is_err()
        );
    }

    #[test]
    fn postings_add_up_to_the_rounded_interest() {
        let principal = Cents::from_units(123_457);
        let rate = AnnualRate::from_percent(d(1175, 2)).unwrap();
        let day = DayCount::Actual365Fixed;
        for rounding in ROUNDINGS {
            let mut posted = Cents::zero();
            for days in [1u32, 2, 3, 30, 31, 59, 90, 365, 366, 1000] {
                let due = principal
                    .interest_due(rate, days, day, rounding, posted)
                    .unwrap();
                posted = posted.checked_add(due).unwrap();
                assert_eq!(
                    posted.units(),
                    principal
                        .simple_interest(rate, days, day, rounding)
                        .unwrap()
                        .units()
                );
            }
        }
        assert!(matches!(
            principal.interest_due(
                rate,
                1,
                day,
                Rounding::TowardZero,
                Cents::from_units(u128::MAX)
            ),
            Err(InterestDueRejection::Negative(_))
        ));
    }

    #[test]
    fn interest_at_a_runtime_precision() {
        use crate::{AnyAmount, CurrencyCode};
        // 1,000.00 at 5 % for 30 days is 4.109589041...
        let principal = AnyAmount::new(d(100_000, 2), CurrencyCode::USD);
        let rate = AnnualRate::from_percent(d(5, 0)).unwrap();
        let day = DayCount::Actual365Fixed;
        let six = RoundingSpec::try_new(6, Rounding::TowardZero).unwrap();
        let interest = principal.simple_interest(rate, 30, day, six).unwrap();
        assert_eq!(interest.value().units(), 4_109_589);
        assert_eq!(interest.value().exponent(), 6);
        assert_eq!(interest.currency(), CurrencyCode::USD);
        let cents = RoundingSpec::try_new(2, Rounding::HalfAwayFromZero).unwrap();
        let interest = principal.simple_interest(rate, 30, day, cents).unwrap();
        assert_eq!(interest.value().units(), 411);
        // The same as the fixed-precision computation.
        let fixed = Cents::from_units(100_000)
            .simple_interest(rate, 30, day, Rounding::HalfAwayFromZero)
            .unwrap();
        assert_eq!(fixed.units(), interest.value().units());
    }

    #[test]
    fn laws_hold_on_samples() {
        let rate = AnnualRate::from_percent(d(1175, 2)).unwrap();
        for units in [0u128, 1, 99, 123_457, u128::from(u64::MAX)] {
            for day in [DayCount::Actual365Fixed, DayCount::Actual360] {
                for rounding in ROUNDINGS {
                    let principal = Cents::from_units(units);
                    assert!(law_interest_zero(principal, rate, 17, day, rounding));
                    for (fewer, more) in [(0u32, 1u32), (1, 2), (29, 30), (364, 365), (5, 5)] {
                        assert!(law_interest_grows_with_days(
                            principal, rate, fewer, more, day, rounding
                        ));
                    }
                }
            }
        }
    }
}
