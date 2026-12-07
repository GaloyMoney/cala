//! Simple interest, rounded once.
//!
//! `principal * rate * days / (100 * days_in_year)` is computed as one
//! multiplication and one division on integers, so the only rounding is the
//! final one. Interest for a period is never derived from a rounded daily
//! amount.

use crate::{
    Amount, AnnualRateRejection, Currency, Decimal, DecimalAmount, InterestDueRejection, Negative,
    Overflow, PrecisionTooFine, Ratio, RoundingSpec, StaticCurrency, raw, raw::Rounding,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*};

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

impl<C: StaticCurrency, const SUB: u8> Amount<C, SUB> {
    /// Simple interest on this principal at `rate` for `days` days:
    /// `self * rate.units * days / (rate.scale * days_in_year)`, rounded once
    /// with `rounding`. `Overflow` exactly when the result does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.units_log() == round_div(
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
            Some(units) => Ok(Self::from_units(units)),
            None => Err(Overflow),
        }
    }

    /// The interest still to post: the interest for `days` days, as
    /// [`Amount::simple_interest`], less what was `posted` before. Posting the
    /// result brings the total posted to exactly the rounded interest, so
    /// rounding never builds up from one period to the next.
    ///
    /// `Overflow` exactly when the interest does not fit, `Negative` exactly
    /// when it fits and is below `posted`.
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
