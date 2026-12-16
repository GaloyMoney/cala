//! Simple interest, exact, and an accrual that rounds each day.
//!
//! An [`AnnualRate`] carries its day-count convention ([`DayCount`]), and each
//! computation is given the days it covers as a first [`Day`] and a number of
//! days. A day earns the annual rate over the divisor of its convention: 360,
//! 365, or, under [`DayCount::ActualActualIsda`], the days in the calendar
//! year the day falls in. That length follows from the `Day`; no function
//! takes it from the caller. [`Quantity::simple_interest`] is the interest of
//! a period, exact: the primitive. An [`InterestAccrual`] is built on it: each
//! day's interest is rounded to a scale the caller chooses ([`AtScale`],
//! [`SubUnitScale`] or [`AnyScale`]) and added to a running total. To post
//! what is still due, round the total to minor units
//! ([`InterestAccrual::to_minor`]) and compare it with what was posted before
//! ([`InterestAccrual::posting_delta`]), so rounding never builds up.
#![allow(clippy::manual_map, clippy::question_mark)]

use crate::{
    AccrualRejection, AccrualScale, AnnualRateRejection, AnyScale, AtScale, Currency, Day,
    FixedPoint, InterestRejection, Money, Number, NumericUnit, Overflow, Percent, PeriodTooLong,
    Polarity, Quantity, QuantityRejection, Rational, RescaleRejection, Rounding, Scale,
    ScaleOutOfRange, ScaleTooCoarse, StaticScale, SubUnitScale, Unit, UnitMismatch, Unsigned,
    calendar::YearLength, raw,
};

#[cfg(creusot)]
use crate::{
    Addend, Remainder, ScaleFor, calendar::year_length_days, rescale_overflows, rescaled_magnitude,
    rounded_to, spec::*, year_length_log,
};
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*, model::DeepModel};

/// The longest year a day count uses, in days.
const LONGEST_YEAR: u128 = 366;

/// The most days one computation covers under a day count that follows the
/// calendar year. Such a period touches at most two calendar years.
const LONGEST_CALENDAR_PERIOD: u32 = 366;

/// How days are counted into a fraction of a year: what one day earns of the
/// annual rate.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash))]
pub enum DayCount {
    /// Each day earns 1/365 of the annual rate, in leap years too.
    Actual365Fixed,
    /// Each day earns 1/360 of the annual rate.
    Actual360,
    /// Each day earns 1/365 of the annual rate, or 1/366 when it falls in a
    /// leap year, so a full calendar year earns exactly the annual rate
    /// (ISDA Actual/Actual). Which of the two follows from the [`Day`] the
    /// period starts on. One computation covers at most 366 days.
    ActualActualIsda,
}

/// The days in a year of length `year` under `day_count`, in logic.
#[cfg(creusot)]
#[logic(open(crate))]
pub(crate) fn year_days(day_count: DayCount, year: YearLength) -> Int {
    match day_count {
        DayCount::Actual365Fixed => 365,
        DayCount::Actual360 => 360,
        DayCount::ActualActualIsda => year_length_days(year),
    }
}

/// What a day in the calendar year `year` divides the annual rate by under
/// `day_count`, in logic: 365, 360, or the days in `year`.
#[cfg(creusot)]
#[logic(open)]
pub fn divisor_log(day_count: DayCount, year: Int) -> Int {
    match day_count {
        DayCount::Actual365Fixed => 365,
        DayCount::Actual360 => 360,
        DayCount::ActualActualIsda => year_length_log(year),
    }
}

/// The days of a period of `days` days from `first` that are counted in the
/// calendar year of `first`, in logic: under a day count that follows the
/// calendar year, those up to 31 December; under a fixed one, all of them.
#[cfg(creusot)]
#[logic(open)]
pub fn days_in_first_year_log(day_count: DayCount, first: Day, days: Int) -> Int {
    pearlite! {
        if day_count == DayCount::ActualActualIsda && days > first.days_left_log() {
            first.days_left_log()
        } else {
            days
        }
    }
}

/// Whether a period of `days` days is too long for `day_count`, in logic.
#[cfg(creusot)]
#[logic(open)]
pub fn period_too_long_log(day_count: DayCount, days: Int) -> bool {
    pearlite! { day_count == DayCount::ActualActualIsda && days > 366 }
}

/// The tag of a day count, in logic: one per convention.
#[cfg(creusot)]
#[logic(open)]
pub fn day_count_tag(day_count: DayCount) -> Int {
    match day_count {
        DayCount::Actual365Fixed => 0,
        DayCount::Actual360 => 1,
        DayCount::ActualActualIsda => 2,
    }
}

impl DayCount {
    /// The divisor for a day in a year of length `year`.
    #[cfg_attr(creusot, ensures(result@ == year_days(self, year)))]
    fn days_in_year(self, year: YearLength) -> u32 {
        match self {
            DayCount::Actual365Fixed => 365,
            DayCount::Actual360 => 360,
            DayCount::ActualActualIsda => year.days(),
        }
    }

    /// Whether the divisor depends on the calendar year.
    #[cfg_attr(creusot, ensures(result == (self == DayCount::ActualActualIsda)))]
    fn follows_calendar(self) -> bool {
        match self {
            DayCount::Actual365Fixed => false,
            DayCount::Actual360 => false,
            DayCount::ActualActualIsda => true,
        }
    }

    /// The tag of the convention, for equality under `cargo creusot`.
    #[cfg(creusot)]
    #[ensures(result@ == day_count_tag(self))]
    fn tag(self) -> u8 {
        match self {
            DayCount::Actual365Fixed => 0,
            DayCount::Actual360 => 1,
            DayCount::ActualActualIsda => 2,
        }
    }
}

/// Under `cargo creusot` the derives are off; a day count is modelled by its
/// tag, which tells the three apart.
#[cfg(creusot)]
impl DeepModel for DayCount {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        day_count_tag(self)
    }
}

#[cfg(creusot)]
impl PartialEq for DayCount {
    #[ensures(result == (self.deep_model() == other.deep_model()))]
    fn eq(&self, other: &Self) -> bool {
        self.tag() == other.tag()
    }
}

/// An annual interest rate in percent, with its day-count convention.
///
/// As a fraction of the principal per year the rate is `units / scale`, with
/// `units` the stored units of the percentage and `scale` equal to
/// `100 * 10^exponent` for its stored exponent. `units` fits in 64 bits and
/// `scale * 366` in 128, so the numerator and denominator of an interest
/// computation always fit.
#[derive(Clone, Copy, Debug)]
pub struct AnnualRate {
    percent: FixedPoint<AnyScale, Unsigned>,
    scale: u128,
    day_count: DayCount,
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
    pub fn percent_log(self) -> FixedPoint<AnyScale, Unsigned> {
        self.percent
    }

    /// The stored units of the percentage.
    #[logic(open)]
    pub fn units_log(self) -> Int {
        self.percent_log().units_log()
    }

    /// `100 * 10^exponent`.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn scale_log(self) -> Int {
        pearlite! { self.scale@ }
    }

    /// The day count.
    #[logic]
    pub fn day_count_log(self) -> DayCount {
        self.day_count
    }
}

impl AnnualRate {
    /// The rate of `percent` percent a year under `day_count`. Exact.
    ///
    /// `ScaleOutOfRange` exactly when `10^(exponent + 2) * 366` does not fit
    /// in 128 bits, for the stored exponent of `percent` (above 35).
    /// `Overflow` exactly when it fits and the stored units of `percent` do
    /// not fit in 64 bits.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.percent_log() == percent.number_log()
            && r.scale_log() == pow10_spec(percent.number_log().exponent_log() + 2)
            && r.day_count_log() == day_count,
        Err(AnnualRateRejection::ScaleOutOfRange(_)) =>
            percent.number_log().exponent_log() > 36
            || pow10_spec(percent.number_log().exponent_log() + 2) * 366 > u128::MAX@,
        Err(AnnualRateRejection::Overflow(_)) => percent.number_log().exponent_log() <= 36
            && pow10_spec(percent.number_log().exponent_log() + 2) * 366 <= u128::MAX@
            && percent.number_log().units_log() > u64::MAX@,
        Err(AnnualRateRejection::Inexact(_)) => false,
    }))]
    pub fn from_percent(
        percent: Quantity<Percent, FixedPoint<AnyScale, Unsigned>>,
        day_count: DayCount,
    ) -> Result<Self, AnnualRateRejection> {
        let value = percent.number();
        let exponent = match value.stored_exponent().checked_add(2) {
            Some(exponent) => exponent,
            None => return Err(AnnualRateRejection::ScaleOutOfRange(ScaleOutOfRange)),
        };
        proof_assert!({
            value.lemma_invariant();
            lemma_pow10_pos(exponent@);
            true
        });
        let scale = match raw::pow10(exponent) {
            Some(scale) => scale,
            None => return Err(AnnualRateRejection::ScaleOutOfRange(ScaleOutOfRange)),
        };
        if scale.checked_mul(LONGEST_YEAR).is_none() {
            return Err(AnnualRateRejection::ScaleOutOfRange(ScaleOutOfRange));
        }
        if value.stored_units() > u128::from(u64::MAX) {
            return Err(AnnualRateRejection::Overflow(Overflow));
        }
        Ok(Self {
            percent: value,
            scale,
            day_count,
        })
    }

    /// The rate of `rate` a year under `day_count`, for a rate in any numeric
    /// unit ([`NumericUnit`]): `500` [`BasisPoints`](crate::BasisPoints) is
    /// 5 %. The value is kept exactly: it is converted to a percent (`count *
    /// 100 / PER_ONE`), written at the fewest decimal places that hold it,
    /// and taken as [`AnnualRate::from_percent`] takes it. `Inexact` when the
    /// value is not a decimal percent of at most 36 places, `Overflow` when
    /// it does not fit, `ScaleOutOfRange` as for `from_percent`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.day_count_log() == day_count
            && r.percent_log().value38() * U::per_one_log() == rate.number_log().value38() * 100,
        Err(_) => true,
    }))]
    pub fn from_rate<U: NumericUnit>(
        rate: Quantity<U, FixedPoint<AnyScale, Unsigned>>,
        day_count: DayCount,
    ) -> Result<Self, AnnualRateRejection> {
        // The value in percent: `count * (100 / PER_ONE)`.
        let a = Number::<Unsigned>::to_rational(rate.number());
        let per_one = U::per_one();
        let factor = match Rational::<Unsigned>::try_new(100, per_one) {
            Ok(factor) => factor,
            Err(_) => return Err(AnnualRateRejection::Overflow(Overflow)),
        };
        proof_assert!(factor.num_log() * per_one@ == 100 * factor.den_log());
        proof_assert!({
            factor.lemma_invariant();
            factor.snum_log() == factor.num_log() && per_one@ == U::per_one_log()
        });
        let percent = match a.mul_core(factor) {
            Ok(percent) => percent,
            Err(e) => return Err(AnnualRateRejection::Overflow(e)),
        };
        proof_assert!({
            a.lemma_invariant();
            factor.lemma_invariant();
            percent.lemma_invariant();
            lemma_pow10_38();
            a.den_log() >= 1 && factor.den_log() >= 1 && percent.den_log() >= 1
        });
        // The finest scale a rate can have (or, for a rate too large to be
        // written there, a coarser one), then the fewest places.
        // Each arm states `percent * 10^scale == unscaled`, from
        // `rounded_exactly` at its own scale.
        let decimal = match percent.rescale_to(AnyScale::from_raw(36)) {
            Ok(decimal) => {
                proof_assert!({
                    decimal.lemma_invariant();
                    !decimal.negative_log() && decimal.scale_log() == 36
                });
                proof_assert!(max_int(0, 36) == 36 && max_int(0, -36) == 0 && pow10_spec(0) == 1);
                proof_assert!(decimal.signed_unscaled_log() == decimal.unscaled_log());
                proof_assert!(
                    percent.snum_log() * pow10_spec(36)
                        == decimal.unscaled_log() * percent.den_log()
                );
                decimal
            }
            Err(RescaleRejection::Inexact(e)) => return Err(AnnualRateRejection::Inexact(e)),
            Err(RescaleRejection::Overflow(_)) => {
                match percent.rescale_to(AnyScale::from_raw(18)) {
                    Ok(decimal) => {
                        proof_assert!({
                            decimal.lemma_invariant();
                            !decimal.negative_log() && decimal.scale_log() == 18
                        });
                        proof_assert!(
                            max_int(0, 18) == 18 && max_int(0, -18) == 0 && pow10_spec(0) == 1
                        );
                        proof_assert!(decimal.signed_unscaled_log() == decimal.unscaled_log());
                        proof_assert!(
                            percent.snum_log() * pow10_spec(18)
                                == decimal.unscaled_log() * percent.den_log()
                        );
                        decimal
                    }
                    Err(RescaleRejection::Overflow(e)) => {
                        return Err(AnnualRateRejection::Overflow(e));
                    }
                    Err(RescaleRejection::Inexact(e)) => {
                        return Err(AnnualRateRejection::Inexact(e));
                    }
                }
            }
        };
        // `d38 = percent * 10^38`.
        proof_assert!(decimal.scale_log() == 36 || decimal.scale_log() == 18);
        proof_assert!({
            decimal.lemma_invariant();
            decimal.lemma_unscaled_value();
            !decimal.negative_log()
                && decimal.value38()
                    == decimal.unscaled_log() * pow10_spec(38 - decimal.scale_log())
        });
        proof_assert!(
            percent.snum_log() * pow10_spec(decimal.scale_log())
                == decimal.unscaled_log() * percent.den_log()
        );
        proof_assert!({
            lemma_pow10_add(decimal.scale_log(), 38 - decimal.scale_log());
            pow10_spec(38) == pow10_spec(decimal.scale_log()) * pow10_spec(38 - decimal.scale_log())
        });
        proof_assert!(
            decimal.value38() * percent.den_log()
                == (decimal.unscaled_log() * percent.den_log())
                    * pow10_spec(38 - decimal.scale_log())
        );
        proof_assert!(
            (decimal.unscaled_log() * percent.den_log()) * pow10_spec(38 - decimal.scale_log())
                == (percent.snum_log() * pow10_spec(decimal.scale_log()))
                    * pow10_spec(38 - decimal.scale_log())
        );
        proof_assert!(
            (percent.snum_log() * pow10_spec(decimal.scale_log()))
                * pow10_spec(38 - decimal.scale_log())
                == percent.snum_log() * pow10_spec(38)
        );
        proof_assert!(decimal.value38() * percent.den_log() == percent.snum_log() * pow10_spec(38));
        // `d38 * K == v38 * 100`: multiply by `percent.den * a.den *
        // factor.den`, substitute each step, and cancel.
        #[cfg(creusot)]
        let d38 = snapshot!(decimal.value38());
        #[cfg(creusot)]
        let v38 = snapshot!(rate.number_log().value38());
        #[cfg(creusot)]
        let k = snapshot!(U::per_one_log());
        #[cfg(creusot)]
        let t = snapshot!(pow10_spec(38));
        #[cfg(creusot)]
        let den = snapshot!(percent.den_log() * a.den_log() * factor.den_log());
        proof_assert!(a.snum_log() * *t == *v38 * a.den_log());
        proof_assert!(factor.snum_log() * *k == 100 * factor.den_log());
        proof_assert!(
            percent.snum_log() * (a.den_log() * factor.den_log())
                == (a.snum_log() * factor.snum_log()) * percent.den_log()
        );
        proof_assert!(
            (*d38 * *k) * *den == (percent.snum_log() * *t) * *k * (a.den_log() * factor.den_log())
        );
        proof_assert!(
            (percent.snum_log() * *t) * *k * (a.den_log() * factor.den_log())
                == (*t * *k) * ((a.snum_log() * factor.snum_log()) * percent.den_log())
        );
        proof_assert!(
            (*t * *k) * ((a.snum_log() * factor.snum_log()) * percent.den_log())
                == (a.snum_log() * *t) * (factor.snum_log() * *k) * percent.den_log()
        );
        proof_assert!(
            (a.snum_log() * *t) * (factor.snum_log() * *k) * percent.den_log()
                == (*v38 * a.den_log()) * (100 * factor.den_log()) * percent.den_log()
        );
        proof_assert!(
            (*v38 * a.den_log()) * (100 * factor.den_log()) * percent.den_log()
                == (*v38 * 100) * *den
        );
        proof_assert!(percent.den_log() * a.den_log() >= 1);
        proof_assert!(*den >= 1);
        proof_assert!((*d38 * *k) * *den == (*v38 * 100) * *den);
        proof_assert!({
            lemma_scale_cmp(*d38 * *k, *v38 * 100, *den);
            *d38 * *k == *v38 * 100
        });
        let normal = decimal.normalize();
        match Self::from_percent(Quantity::pair(normal, Percent), day_count) {
            Ok(r) => {
                proof_assert!(r.percent_log().value38() == *d38);
                Ok(r)
            }
            Err(e) => Err(e),
        }
    }

    /// A rate of zero under `day_count`.
    #[cfg_attr(creusot, ensures(result.units_log() == 0 && result.scale_log() == 100
        && result.day_count_log() == day_count))]
    pub fn zero(day_count: DayCount) -> Self {
        Self {
            percent: FixedPoint::zero_in(AnyScale::from_raw(0)),
            scale: 100,
            day_count,
        }
    }

    /// The rate in percent a year, as it was given.
    #[cfg_attr(creusot, ensures(result.number_log() == self.percent_log()))]
    pub fn percent(self) -> Quantity<Percent, FixedPoint<AnyScale, Unsigned>> {
        Quantity::pair(self.percent, Percent)
    }

    /// The day-count convention.
    #[cfg_attr(creusot, ensures(result == self.day_count_log()))]
    pub fn day_count(self) -> DayCount {
        self.day_count
    }

    /// Whether the rate is zero.
    #[cfg_attr(creusot, ensures(result == (self.units_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.percent.stored_units() == 0
    }

    /// The fraction of a principal this rate gives over `days` days that all
    /// fall in a calendar year of length `year`, exact, in lowest terms:
    /// `units * days / (scale * days_in_year)`.
    #[cfg_attr(creusot, ensures(
        result.num_log() * (self.scale_log() * year_days(self.day_count_log(), year))
            == (self.units_log() * days@) * result.den_log()
            && !result.negative_log()
    ))]
    fn factor_in(self, days: u32, year: YearLength) -> Rational<Unsigned> {
        let (num, den) = interest_ratio(self, days, year);
        Rational::from_parts(false, num, den)
    }

    /// The fraction of a principal this rate gives over the `days` days from
    /// `first_day`, exact, in lowest terms. With `n1` of the days counted in
    /// the calendar year of `first_day` and `n2` in the year after, and `y1`
    /// and `y2` the divisors of those two years, it is
    /// `units / scale * (n1 / y1 + n2 / y2)`. Under a fixed day count every
    /// day is counted in the first year and the date changes nothing.
    ///
    /// `PeriodTooLong` exactly when the day count follows the calendar year
    /// and `days` is above 366. `Overflow` when the sum of the two years'
    /// fractions does not fit, which a period within one calendar year never
    /// does.
    #[cfg_attr(creusot, ensures(match result {
        Ok(f) => !f.negative_log()
            && !period_too_long_log(self.day_count_log(), days@)
            && f.num_log() * factor_den_log(self, first_day)
                == factor_num_log(self, first_day, days@) * f.den_log(),
        Err(InterestRejection::PeriodTooLong(_)) =>
            period_too_long_log(self.day_count_log(), days@),
        Err(InterestRejection::Overflow(_)) =>
            !period_too_long_log(self.day_count_log(), days@)
            && days@ > days_in_first_year_log(self.day_count_log(), first_day, days@),
    }))]
    #[allow(clippy::manual_unwrap_or_default)]
    pub fn factor(
        self,
        first_day: Day,
        days: u32,
    ) -> Result<Rational<Unsigned>, InterestRejection> {
        let year = first_day.year_length();
        #[cfg(creusot)]
        let y1 = snapshot!(divisor_log(self.day_count_log(), first_day.year_log()));
        #[cfg(creusot)]
        let y2 = snapshot!(divisor_log(self.day_count_log(), first_day.year_log() + 1));
        proof_assert!(year_days(self.day_count_log(), year) == *y1);
        let left = first_day.days_left();
        let calendar = self.day_count.follows_calendar();
        if calendar && days > LONGEST_CALENDAR_PERIOD {
            proof_assert!(period_too_long_log(self.day_count_log(), days@));
            return Err(InterestRejection::PeriodTooLong(PeriodTooLong));
        }
        proof_assert!(!period_too_long_log(self.day_count_log(), days@));
        if !calendar || days <= left {
            // Every day is counted in the first year.
            let f = self.factor_in(days, year);
            proof_assert!(!f.negative_log());
            proof_assert!(days_in_first_year_log(self.day_count_log(), first_day, days@) == days@);
            // `f == u * n / (s * y1)`, restated over `s * (y1 * y2)`.
            #[cfg(creusot)]
            let fnm = snapshot!(f.num_log());
            #[cfg(creusot)]
            let fd = snapshot!(f.den_log());
            #[cfg(creusot)]
            let s = snapshot!(self.scale_log());
            #[cfg(creusot)]
            let u = snapshot!(self.units_log());
            #[cfg(creusot)]
            let n = snapshot!(days@);
            proof_assert!(*fnm * (*s * *y1) == (*u * *n) * *fd);
            proof_assert!(*fnm * (*s * (*y1 * *y2)) == (*fnm * (*s * *y1)) * *y2);
            proof_assert!((*fnm * (*s * *y1)) * *y2 == ((*u * *n) * *fd) * *y2);
            proof_assert!(((*u * *n) * *fd) * *y2 == (*u * (*n * *y2)) * *fd);
            proof_assert!(*n * *y2 + (*n - *n) * *y1 == *n * *y2);
            proof_assert!(*fnm * (*s * (*y1 * *y2)) == (*u * (*n * *y2 + (*n - *n) * *y1)) * *fd);
            proof_assert!(factor_den_log(self, first_day) == self.scale_log() * (*y1 * *y2));
            proof_assert!(
                factor_num_log(self, first_day, days@)
                    == self.units_log() * (days@ * *y2 + (days@ - days@) * *y1)
            );
            proof_assert!(
                f.num_log() * factor_den_log(self, first_day)
                    == factor_num_log(self, first_day, days@) * f.den_log()
            );
            return Ok(f);
        }
        let rest = match days.checked_sub(left) {
            Some(rest) => rest,
            // Proved unreachable: `days > left`.
            None => {
                proof_assert!(false);
                0
            }
        };
        proof_assert!(days_in_first_year_log(self.day_count_log(), first_day, days@) == left@);
        let next = first_day.next_year_length();
        proof_assert!(year_days(self.day_count_log(), next) == *y2);
        let a = self.factor_in(left, year);
        let b = self.factor_in(rest, next);
        proof_assert!(
            days@ > days_in_first_year_log(self.day_count_log(), first_day, days@)
        );
        match a.add_core(b) {
            Ok(f) => {
                proof_assert!({
                    a.lemma_invariant();
                    b.lemma_invariant();
                    f.lemma_invariant();
                    a.den_log() >= 1 && b.den_log() >= 1 && !f.negative_log()
                });
                proof_assert!(
                    a.snum_log() == a.num_log()
                        && b.snum_log() == b.num_log()
                        && f.snum_log() == f.num_log()
                );
                // With `a == u * n1 / (s * y1)`, `b == u * n2 / (s * y2)` and
                // `f` their sum, `f == u * (n1 * y2 + n2 * y1) / (s * (y1 *
                // y2))`: both sides times `ad * bd`, then cancel.
                #[cfg(creusot)]
                let an = snapshot!(a.num_log());
                #[cfg(creusot)]
                let ad = snapshot!(a.den_log());
                #[cfg(creusot)]
                let bn = snapshot!(b.num_log());
                #[cfg(creusot)]
                let bd = snapshot!(b.den_log());
                #[cfg(creusot)]
                let fnm = snapshot!(f.num_log());
                #[cfg(creusot)]
                let fd = snapshot!(f.den_log());
                #[cfg(creusot)]
                let s = snapshot!(self.scale_log());
                #[cfg(creusot)]
                let u = snapshot!(self.units_log());
                #[cfg(creusot)]
                let n1 = snapshot!(left@);
                #[cfg(creusot)]
                let n2 = snapshot!(rest@);
                proof_assert!(*ad > 0 && *bd > 0);
                proof_assert!(*an * (*s * *y1) == (*u * *n1) * *ad);
                proof_assert!(*bn * (*s * *y2) == (*u * *n2) * *bd);
                proof_assert!(*fnm * (*ad * *bd) == (*an * *bd + *bn * *ad) * *fd);
                proof_assert!(
                    (*fnm * (*s * (*y1 * *y2))) * (*ad * *bd)
                        == (*fnm * (*ad * *bd)) * (*s * (*y1 * *y2))
                );
                proof_assert!(
                    (*fnm * (*ad * *bd)) * (*s * (*y1 * *y2))
                        == ((*an * *bd + *bn * *ad) * *fd) * (*s * (*y1 * *y2))
                );
                proof_assert!(
                    ((*an * *bd + *bn * *ad) * *fd) * (*s * (*y1 * *y2))
                        == ((*an * *bd) * (*s * (*y1 * *y2)) + (*bn * *ad) * (*s * (*y1 * *y2)))
                            * *fd
                );
                proof_assert!((*an * *bd) * (*s * (*y1 * *y2)) == (*an * (*s * *y1)) * (*bd * *y2));
                proof_assert!((*an * (*s * *y1)) * (*bd * *y2) == ((*u * *n1) * *ad) * (*bd * *y2));
                proof_assert!(((*u * *n1) * *ad) * (*bd * *y2) == (*u * (*n1 * *y2)) * (*ad * *bd));
                proof_assert!((*bn * *ad) * (*s * (*y1 * *y2)) == (*bn * (*s * *y2)) * (*ad * *y1));
                proof_assert!((*bn * (*s * *y2)) * (*ad * *y1) == ((*u * *n2) * *bd) * (*ad * *y1));
                proof_assert!(((*u * *n2) * *bd) * (*ad * *y1) == (*u * (*n2 * *y1)) * (*ad * *bd));
                proof_assert!(
                    (*u * (*n1 * *y2)) * (*ad * *bd) + (*u * (*n2 * *y1)) * (*ad * *bd)
                        == (*u * (*n1 * *y2 + *n2 * *y1)) * (*ad * *bd)
                );
                proof_assert!(
                    (*fnm * (*s * (*y1 * *y2))) * (*ad * *bd)
                        == ((*u * (*n1 * *y2 + *n2 * *y1)) * (*ad * *bd)) * *fd
                );
                proof_assert!(
                    ((*u * (*n1 * *y2 + *n2 * *y1)) * (*ad * *bd)) * *fd
                        == ((*u * (*n1 * *y2 + *n2 * *y1)) * *fd) * (*ad * *bd)
                );
                proof_assert!(*ad * *bd > 0);
                proof_assert!({
                    lemma_scale_cmp(
                        *fnm * (*s * (*y1 * *y2)),
                        (*u * (*n1 * *y2 + *n2 * *y1)) * *fd,
                        *ad * *bd,
                    );
                    *fnm * (*s * (*y1 * *y2)) == (*u * (*n1 * *y2 + *n2 * *y1)) * *fd
                });
                proof_assert!(factor_den_log(self, first_day) == self.scale_log() * (*y1 * *y2));
                proof_assert!(rest@ == days@ - left@);
                proof_assert!(
                    factor_num_log(self, first_day, days@)
                        == self.units_log() * (left@ * *y2 + rest@ * *y1)
                );
                proof_assert!(
                    f.num_log() * factor_den_log(self, first_day)
                        == factor_num_log(self, first_day, days@) * f.den_log()
                );
                Ok(f)
            }
            Err(e) => Err(InterestRejection::Overflow(e)),
        }
    }
}

/// The denominator of the interest factor of a period from `first`, in logic:
/// `scale * (y1 * y2)`, with `y1` and `y2` the divisors of the calendar year
/// of `first` and of the year after.
#[cfg(creusot)]
#[logic(open)]
pub fn factor_den_log(rate: AnnualRate, first: Day) -> Int {
    pearlite! {
        rate.scale_log()
            * (divisor_log(rate.day_count_log(), first.year_log())
                * divisor_log(rate.day_count_log(), first.year_log() + 1))
    }
}

/// The numerator of the interest factor of `days` days from `first`, in
/// logic: `units * (n1 * y2 + n2 * y1)`, with `n1` the days counted in the
/// calendar year of `first`, `n2` the rest, and `y1` and `y2` the divisors of
/// the two years. Over [`factor_den_log`] it is
/// `units / scale * (n1 / y1 + n2 / y2)`.
#[cfg(creusot)]
#[logic(open)]
pub fn factor_num_log(rate: AnnualRate, first: Day, days: Int) -> Int {
    pearlite! {
        rate.units_log()
            * (days_in_first_year_log(rate.day_count_log(), first, days)
                    * divisor_log(rate.day_count_log(), first.year_log() + 1)
                + (days - days_in_first_year_log(rate.day_count_log(), first, days))
                    * divisor_log(rate.day_count_log(), first.year_log()))
    }
}

/// The numerator of the interest factor, `units * days`, in logic.
#[cfg(creusot)]
#[logic(open)]
fn fnum(rate: AnnualRate, days: u32) -> Int {
    pearlite! { rate.units_log() * days@ }
}

/// The denominator of the interest factor, `scale * days_in_year`, in logic.
#[cfg(creusot)]
#[logic(open(crate))]
fn fden(rate: AnnualRate, days: u32, year: YearLength) -> Int {
    pearlite! { rate.scale_log() * year_days(rate.day_count_log(), year) }
}

/// The numerator and denominator of `rate * days / year`: `units * days` and
/// `scale * year`. Both always fit, and the denominator is not zero.
#[cfg_attr(creusot, ensures(
    result.0@ == rate.units_log() * days@
        && result.1@ == rate.scale_log() * year_days(rate.day_count_log(), year)
        && result.1@ >= 1
))]
#[allow(clippy::manual_unwrap_or_default)]
fn interest_ratio(rate: AnnualRate, days: u32, year: YearLength) -> (u128, u128) {
    let day_count = rate.day_count;
    proof_assert!({
        lemma_mul_mono(rate.units_log(), 18446744073709551615, days@);
        lemma_mul_mono(days@, 4294967295, 18446744073709551615);
        true
    });
    proof_assert!(rate.units_log() * days@ <= 18446744073709551615 * 4294967295);
    proof_assert!({
        lemma_mul_mono(year_days(day_count, year), 366, rate.scale_log());
        lemma_mul_grows(rate.scale_log(), year_days(day_count, year));
        true
    });
    proof_assert!(rate.scale_log() * year_days(day_count, year) <= rate.scale_log() * 366);
    let num = match rate.percent.stored_units().checked_mul(u128::from(days)) {
        Some(num) => num,
        // Proved unreachable: a 64-bit value times a 32-bit one fits.
        None => {
            proof_assert!(false);
            0
        }
    };
    let den = match rate
        .scale
        .checked_mul(u128::from(day_count.days_in_year(year)))
    {
        Some(den) => den,
        // Proved unreachable: `scale * 366` fits.
        None => {
            proof_assert!(false);
            1
        }
    };
    (num, den)
}

impl<U: Unit, Sc: Scale> Quantity<U, FixedPoint<Sc, Unsigned>> {
    /// Simple interest on this principal at `rate` for the `days` days from
    /// `first_day`, exact, in lowest terms, in the same unit: the principal
    /// times [`AnnualRate::factor`], cancelled first as
    /// [`Rational::checked_mul`].
    ///
    /// `PeriodTooLong` exactly when the day count follows the calendar year
    /// and `days` is above 366. `Overflow` when the factor or the product
    /// overflows; that side of the contract is one-directional.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && (r.number_log().snum_log() * pow10_spec(38)) * factor_den_log(rate, first_day)
                == (self.number_log().value38() * factor_num_log(rate, first_day, days@))
                    * r.number_log().den_log(),
        Err(InterestRejection::PeriodTooLong(_)) =>
            period_too_long_log(rate.day_count_log(), days@),
        Err(InterestRejection::Overflow(_)) =>
            !period_too_long_log(rate.day_count_log(), days@),
    }))]
    pub fn simple_interest(
        self,
        rate: AnnualRate,
        first_day: Day,
        days: u32,
    ) -> Result<Quantity<U, Rational<Unsigned>>, InterestRejection> {
        let factor = match rate.factor(first_day, days) {
            Ok(factor) => factor,
            Err(e) => {
                proof_assert!(match e {
                    InterestRejection::PeriodTooLong(_) =>
                        period_too_long_log(rate.day_count_log(), days@),
                    InterestRejection::Overflow(_) =>
                        !period_too_long_log(rate.day_count_log(), days@),
                });
                return Err(e);
            }
        };
        proof_assert!(!period_too_long_log(rate.day_count_log(), days@));
        // Read through a program value, whose invariant holds. Only the proof
        // reads it.
        #[allow(unused_variables)]
        let factor_number = factor;
        proof_assert!({
            factor_number.lemma_invariant();
            factor_number.den_log() >= 1 && factor_number.snum_log() == factor_number.num_log()
        });
        let principal = self.number();
        proof_assert!(principal == self.number_log());
        match principal.mul_exact_by(factor_number) {
            Ok(number) => {
                let r = Quantity::pair(number, self.unit());
                proof_assert!(r.number_log() == number && factor_number == factor);
                // With `factor == num / den` and `r == v * factor`,
                // `r == v * num / den`: both sides times `fd`, then cancel.
                #[cfg(creusot)]
                let x = snapshot!(r.number_log().snum_log() * pow10_spec(38));
                #[cfg(creusot)]
                let v = snapshot!(self.number_log().value38());
                #[cfg(creusot)]
                let rd = snapshot!(r.number_log().den_log());
                #[cfg(creusot)]
                let fnm = snapshot!(factor.num_log());
                #[cfg(creusot)]
                let fd = snapshot!(factor.den_log());
                #[cfg(creusot)]
                let num = snapshot!(factor_num_log(rate, first_day, days@));
                #[cfg(creusot)]
                let den = snapshot!(factor_den_log(rate, first_day));
                proof_assert!(*fd > 0);
                proof_assert!(*fnm * *den == *num * *fd);
                proof_assert!(*x * *fd == (*v * *fnm) * *rd);
                proof_assert!((*x * *den) * *fd == (*x * *fd) * *den);
                proof_assert!((*x * *fd) * *den == ((*v * *fnm) * *rd) * *den);
                proof_assert!(((*v * *fnm) * *rd) * *den == (*v * *rd) * (*fnm * *den));
                proof_assert!((*v * *rd) * (*fnm * *den) == (*v * *rd) * (*num * *fd));
                proof_assert!((*v * *rd) * (*num * *fd) == ((*v * *num) * *rd) * *fd);
                proof_assert!((*x * *den) * *fd == ((*v * *num) * *rd) * *fd);
                proof_assert!({
                    lemma_scale_cmp(*x * *den, (*v * *num) * *rd, *fd);
                    *x * *den == (*v * *num) * *rd
                });
                proof_assert!(
                    (r.number_log().snum_log() * pow10_spec(38)) * factor_den_log(rate, first_day)
                        == (self.number_log().value38() * factor_num_log(rate, first_day, days@))
                            * r.number_log().den_log()
                );
                proof_assert!(r.unit_log() == self.unit_log());
                Ok(r)
            }
            Err(e) => Err(InterestRejection::Overflow(e)),
        }
    }

    /// Simple interest on this principal at `rate` for `days` days that all
    /// fall in a calendar year of length `year`, exact, in lowest terms, in
    /// the same unit. `Overflow` when the product overflows; the contract is
    /// one-directional.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && (r.number_log().snum_log() * pow10_spec(38))
                    * (rate.scale_log() * year_days(rate.day_count_log(), year))
                == (self.number_log().value38() * (rate.units_log() * days@))
                    * r.number_log().den_log(),
        Err(_) => true,
    }))]
    fn simple_interest_in(
        self,
        rate: AnnualRate,
        days: u32,
        year: YearLength,
    ) -> Result<Quantity<U, Rational<Unsigned>>, Overflow> {
        let factor = rate.factor_in(days, year);
        // Read through a program value, whose invariant holds. Only the proof
        // reads it.
        #[allow(unused_variables)]
        let factor_number = factor;
        proof_assert!({
            factor_number.lemma_invariant();
            factor_number.den_log() >= 1
        });
        proof_assert!(factor.den_log() >= 1);
        let principal = self.number();
        proof_assert!(principal == self.number_log());
        match principal.mul_exact_by(factor_number) {
            Ok(number) => {
                let r = Quantity::pair(number, self.unit());
                proof_assert!(r.number_log() == number && factor_number == factor);
                proof_assert!(
                    factor.num_log() * fden(rate, days, year)
                        == fnum(rate, days) * factor.den_log()
                );
                proof_assert!(factor.snum_log() == factor.num_log());
                proof_assert!(
                    (r.number_log().snum_log() * pow10_spec(38)) * factor.den_log()
                        == (self.number_log().value38() * factor.num_log())
                            * r.number_log().den_log()
                );
                proof_assert!(
                    ((r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days, year))
                        * factor.den_log()
                        == ((r.number_log().snum_log() * pow10_spec(38)) * factor.den_log())
                            * fden(rate, days, year)
                );
                proof_assert!(
                    ((r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days, year))
                        * factor.den_log()
                        == ((self.number_log().value38() * factor.num_log())
                            * r.number_log().den_log())
                            * fden(rate, days, year)
                );
                proof_assert!(
                    ((self.number_log().value38() * factor.num_log()) * r.number_log().den_log())
                        * fden(rate, days, year)
                        == (self.number_log().value38() * r.number_log().den_log())
                            * (factor.num_log() * fden(rate, days, year))
                );
                proof_assert!(
                    (self.number_log().value38() * r.number_log().den_log())
                        * (fnum(rate, days) * factor.den_log())
                        == ((self.number_log().value38() * fnum(rate, days))
                            * r.number_log().den_log())
                            * factor.den_log()
                );
                proof_assert!(
                    (self.number_log().value38() * r.number_log().den_log())
                        * (factor.num_log() * fden(rate, days, year))
                        == (self.number_log().value38() * r.number_log().den_log())
                            * (fnum(rate, days) * factor.den_log())
                );
                proof_assert!(
                    ((r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days, year))
                        * factor.den_log()
                        == ((self.number_log().value38() * fnum(rate, days))
                            * r.number_log().den_log())
                            * factor.den_log()
                );
                proof_assert!(factor.den_log() > 0);
                proof_assert!({
                    lemma_scale_cmp(
                        (r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days, year),
                        (self.number_log().value38() * fnum(rate, days)) * r.number_log().den_log(),
                        factor.den_log(),
                    );
                    (r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days, year)
                        == (self.number_log().value38() * fnum(rate, days))
                            * r.number_log().den_log()
                });
                proof_assert!(
                    (r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days, year)
                        == (self.number_log().value38() * fnum(rate, days))
                            * r.number_log().den_log()
                );
                proof_assert!(
                    fden(rate, days, year)
                        == rate.scale_log() * year_days(rate.day_count_log(), year)
                );
                proof_assert!(fnum(rate, days) == rate.units_log() * days@);
                proof_assert!(r.unit_log() == self.unit_log());
                Ok(r)
            }
            Err(e) => Err(e),
        }
    }
}

// ------------------------------------------------------------------ accrual

/// Interest accrued day by day: each day's interest is rounded to the scale
/// `Sc` and added to the total. A run of `days` equal days adds `days` times
/// the rounded day; it is not the same as rounding `days` days of interest
/// once.
///
/// Pick the scale by who decides it:
///
/// - [`AtScale<N>`](AtScale): `N` decimal places for every currency. Fixed by
///   the type; a currency whose minor unit is finer than `N` places is
///   rejected by [`accrue`](InterestAccrual::accrue).
/// - [`SubUnitScale<X>`](SubUnitScale): the currency's minor scale plus `X`
///   places, so every currency keeps `X` digits of headroom below its minor
///   unit. `X` is at most 12.
/// - [`AnyScale`]: chosen at run time with
///   [`zero_in`](InterestAccrual::zero_in). The scale of a floating accrual
///   is the scale of its total; a sum of two takes the finer, and a value read
///   from text has as many places as the text, so the caller keeps the scale
///   consistent.
///
/// The days of one call are a first [`Day`] and a number of days. Under
/// [`DayCount::ActualActualIsda`] a call that runs past 31 December rounds a
/// day of each year on its own, and covers at most 366 days.
#[derive(Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash))]
pub struct InterestAccrual<C: Currency, Sc: AccrualScale> {
    total: Quantity<C, FixedPoint<Sc, Unsigned>>,
}

impl<C: Currency, Sc: AccrualScale> Clone for InterestAccrual<C, Sc> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency, Sc: AccrualScale> Copy for InterestAccrual<C, Sc> {}

#[cfg(creusot)]
impl<C: Currency, Sc: AccrualScale> InterestAccrual<C, Sc> {
    /// The total, in logic.
    #[logic]
    pub fn total_log(self) -> Quantity<C, FixedPoint<Sc, Unsigned>> {
        self.total
    }

    /// The currency, in logic.
    #[logic]
    pub fn unit_log(self) -> C {
        self.total.unit_log()
    }
}

impl<C: Currency, const N: i8> InterestAccrual<C, AtScale<N>> {
    /// Nothing accrued, in `currency`, at `N` decimal places.
    #[cfg_attr(creusot, ensures(result.unit_log() == currency
        && result.total_log().number_log().value38() == 0
        && result.total_log().number_log().scale_value_log().scale_log()
            == AtScale::<N>.scale_log()))]
    pub fn zero(currency: C) -> Self {
        let () = AtScale::<N>::VALID;
        Self {
            total: Quantity::zero_in(currency, <AtScale<N> as StaticScale>::marker()),
        }
    }
}

impl<C: Currency, const X: u8> InterestAccrual<C, SubUnitScale<X>> {
    /// Nothing accrued, in `currency`, at its minor scale plus `X` places.
    /// `X` is at most 12; a larger one does not build.
    ///
    /// ```compile_fail
    /// use cala_units::{currencies::Usd, InterestAccrual, SubUnitScale};
    /// let _ = InterestAccrual::<Usd, SubUnitScale<13>>::zero(Usd);
    /// ```
    #[cfg_attr(creusot, ensures(result.unit_log() == currency
        && result.total_log().number_log().value38() == 0
        && (X@ <= 12 ==> result.total_log().number_log().scale_value_log().scale_log()
            == currency.minor_scale_log() + X@)))]
    pub fn zero(currency: C) -> Self {
        let marker = SubUnitScale::<X>::of_minor_scale(currency.minor_marker().scale());
        Self {
            total: Quantity::zero_in(currency, marker),
        }
    }
}

impl<C: Currency> InterestAccrual<C, AnyScale> {
    /// Nothing accrued, in `currency`, at `scale`. The scale lives on the
    /// value: a sum takes the finer scale of its two sides, and a value read
    /// from text has as many places as the text, so a total read from `"9.86"`
    /// rounds its next day to two places.
    #[cfg_attr(creusot, ensures(result.unit_log() == currency
        && result.total_log().number_log().value38() == 0
        && result.total_log().number_log().scale_value_log().scale_log()
            == scale.scale_log()))]
    pub fn zero_in(currency: C, scale: AnyScale) -> Self {
        Self {
            total: Quantity::zero_in(currency, scale),
        }
    }
}

#[cfg(feature = "serde")]
impl<C: Currency, Sc: AccrualScale> InterestAccrual<C, Sc> {
    /// An accrual whose total is `total`, as read from storage.
    pub(crate) fn from_amount(total: Money<C, FixedPoint<Sc>>) -> Self {
        Self { total }
    }
}

impl<C: Currency, Sc: AccrualScale> InterestAccrual<C, Sc> {
    /// Accrues the `days` days from `first_day` at `balance` and `rate`: one
    /// day's interest, rounded with `rounding` to the accrual's scale, times
    /// `days`.
    ///
    /// Under [`DayCount::ActualActualIsda`] the day of each calendar year is
    /// rounded on its own: the days up to 31 December earn the day of the
    /// year of `first_day`, and the days after it the day of the next year.
    /// Under a fixed day count the date changes nothing.
    ///
    /// `UnitMismatch` exactly when `balance` is in another currency.
    /// `ScaleTooCoarse` exactly when the currencies agree and the accrual's
    /// scale is below the currency's minor scale.
    /// `PeriodTooLong` exactly when neither holds, the day count follows the
    /// calendar year and `days` is above 366.
    /// `Overflow` when a step does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.unit_log() == self.unit_log()
            && balance.unit_log().same_log(self.unit_log())
            && self.total_log().number_log().scale_value_log().scale_log()
                >= self.unit_log().minor_scale_log()
            && a.total_log().number_log().scale_value_log()
                == self.total_log().number_log().scale_value_log()
            && exists<d1: FixedPoint<Sc, Unsigned>, d2: FixedPoint<Sc, Unsigned>>
                rounded_day_log(balance, rate,
                    divisor_log(rate.day_count_log(), first_day.year_log()),
                    self.total_log().number_log().scale_value_log(), rounding, d1)
                && (days@ > days_in_first_year_log(rate.day_count_log(), first_day, days@)
                    ==> rounded_day_log(balance, rate,
                        divisor_log(rate.day_count_log(), first_day.year_log() + 1),
                        self.total_log().number_log().scale_value_log(), rounding, d2))
                && a.total_log().number_log().value38()
                    == self.total_log().number_log().value38()
                        + d1.value38()
                            * days_in_first_year_log(rate.day_count_log(), first_day, days@)
                        + d2.value38()
                            * (days@
                                - days_in_first_year_log(rate.day_count_log(), first_day, days@)),
        Err(AccrualRejection::UnitMismatch(_)) =>
            !balance.unit_log().same_log(self.unit_log()),
        Err(AccrualRejection::ScaleTooCoarse(_)) =>
            balance.unit_log().same_log(self.unit_log())
            && self.total_log().number_log().scale_value_log().scale_log()
                < self.unit_log().minor_scale_log(),
        Err(AccrualRejection::PeriodTooLong(_)) =>
            balance.unit_log().same_log(self.unit_log())
            && self.total_log().number_log().scale_value_log().scale_log()
                >= self.unit_log().minor_scale_log()
            && period_too_long_log(rate.day_count_log(), days@),
        Err(AccrualRejection::Overflow(_)) =>
            balance.unit_log().same_log(self.unit_log())
            && self.total_log().number_log().scale_value_log().scale_log()
                >= self.unit_log().minor_scale_log()
            && !period_too_long_log(rate.day_count_log(), days@),
    }))]
    #[allow(clippy::manual_unwrap_or_default)]
    pub fn accrue(
        self,
        balance: Money<C>,
        rate: AnnualRate,
        first_day: Day,
        days: u32,
        rounding: Rounding,
    ) -> Result<Self, AccrualRejection> {
        let currency = self.total.unit();
        if !balance.unit().same_unit(currency) {
            return Err(AccrualRejection::UnitMismatch(UnitMismatch));
        }
        if self.total.number().stored_scale().scale() < currency.minor_scale() {
            return Err(AccrualRejection::ScaleTooCoarse(ScaleTooCoarse));
        }
        let year = first_day.year_length();
        let left = first_day.days_left();
        let calendar = rate.day_count().follows_calendar();
        if calendar && days > LONGEST_CALENDAR_PERIOD {
            return Err(AccrualRejection::PeriodTooLong(PeriodTooLong));
        }
        proof_assert!(
            year_days(rate.day_count_log(), year)
                == divisor_log(rate.day_count_log(), first_day.year_log())
        );
        if !calendar || days <= left {
            // Every day is counted in the first year.
            proof_assert!(days_in_first_year_log(rate.day_count_log(), first_day, days@) == days@);
            return match self.add_run(balance, rate, days, year, rounding) {
                Ok(a) => Ok(a),
                Err(e) => Err(AccrualRejection::Overflow(e)),
            };
        }
        let rest = match days.checked_sub(left) {
            Some(rest) => rest,
            // Proved unreachable: `days > left`.
            None => {
                proof_assert!(false);
                0
            }
        };
        proof_assert!(days_in_first_year_log(rate.day_count_log(), first_day, days@) == left@);
        let next = first_day.next_year_length();
        proof_assert!(
            year_days(rate.day_count_log(), next)
                == divisor_log(rate.day_count_log(), first_day.year_log() + 1)
        );
        let first = match self.add_run(balance, rate, left, year, rounding) {
            Ok(first) => first,
            Err(e) => return Err(AccrualRejection::Overflow(e)),
        };
        match first.add_run(balance, rate, rest, next, rounding) {
            Ok(a) => Ok(a),
            Err(e) => Err(AccrualRejection::Overflow(e)),
        }
    }

    /// Adds a run of `days` days that all fall in a calendar year of length
    /// `year`: one day's interest, rounded with `rounding` to the accrual's
    /// scale, times `days`. `Overflow` when a step does not fit; the contract
    /// is one-directional.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.unit_log() == self.unit_log()
            && a.total_log().number_log().scale_value_log()
                == self.total_log().number_log().scale_value_log()
            && exists<d: FixedPoint<Sc, Unsigned>>
                rounded_day_log(balance, rate, year_days(rate.day_count_log(), year),
                    self.total_log().number_log().scale_value_log(), rounding, d)
                && a.total_log().number_log().value38()
                    == self.total_log().number_log().value38() + d.value38() * days@,
        Err(_) => true,
    }))]
    fn add_run(
        self,
        balance: Money<C>,
        rate: AnnualRate,
        days: u32,
        year: YearLength,
        rounding: Rounding,
    ) -> Result<Self, Overflow> {
        let currency = self.total.unit();
        let total = self.total.number();
        let marker = total.stored_scale();
        let exact = match balance.simple_interest_in(rate, 1, year) {
            Ok(exact) => exact,
            Err(e) => return Err(e),
        };
        #[allow(unused_variables)]
        let (day, rest) = match exact.round_parts(marker, rounding) {
            Ok(parts) => parts,
            Err(e) => return Err(e),
        };
        let period = match day.number().mul_int(u128::from(days)) {
            Ok(period) => period,
            Err(e) => return Err(e),
        };
        match total.checked_add(period) {
            Ok(sum) => {
                proof_assert!(total == self.total_log().number_log());
                proof_assert!(sum.value38() == total.value38() + period.value38());
                proof_assert!(period.value38() == day.number_log().value38() * days@);
                proof_assert!({
                    Sc::same_scale_same_marker(sum.scale_value_log(), marker);
                    sum.scale_value_log() == marker
                });
                proof_assert!(
                    (exact.number_log().snum_log() * pow10_spec(38))
                        * (rate.scale_log() * year_days(rate.day_count_log(), year))
                        == (balance.number_log().value38() * rate.units_log())
                            * exact.number_log().den_log()
                );
                proof_assert!(rounded_to(
                    exact.number_log().negative_log(),
                    exact.number_log().num_log(),
                    exact.number_log().den_log(),
                    marker,
                    rounding,
                    day.number_log(),
                    rest
                ));
                proof_assert!(rounded_day_log(
                    balance,
                    rate,
                    year_days(rate.day_count_log(), year),
                    marker,
                    rounding,
                    day.number_log()
                ));
                Ok(Self {
                    total: Quantity::pair(sum, currency),
                })
            }
            Err(e) => Err(e),
        }
    }

    /// The sum of two accruals of one currency.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.unit_log().same_log(other.unit_log())
            && r.unit_log() == self.unit_log()
            && other.total_log().number_log()
                .sum_log(self.total_log().number_log(), Ok(r.total_log().number_log())),
        Err(QuantityRejection::UnitMismatch(_)) =>
            !self.unit_log().same_log(other.unit_log()),
        Err(QuantityRejection::Overflow(e)) => self.unit_log().same_log(other.unit_log())
            && other.total_log().number_log()
                .sum_log(self.total_log().number_log(), Err(e)),
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, QuantityRejection> {
        match self.total.checked_add(other.total) {
            Ok(total) => Ok(Self { total }),
            Err(e) => Err(e),
        }
    }

    /// The total accrued, at the accrual's scale.
    #[cfg_attr(creusot, ensures(result == self.total_log()))]
    pub fn amount(self) -> Money<C, FixedPoint<Sc>> {
        self.total
    }

    /// Whether nothing has accrued.
    #[cfg_attr(creusot, ensures(result == (self.total_log().number_log().value38() == 0)))]
    pub fn is_zero(self) -> bool {
        self.total.is_zero()
    }

    /// The total rounded to minor units with `rounding`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => rounded_to_minor(self.total_log(), rounding, r),
        Err(_) => !<C::NaturalScale as ScaleFor<C>>::resolvable_log(self.unit_log())
            || exists<m: C::NaturalScale>
                <C::NaturalScale as ScaleFor<C>>::resolves_log(self.unit_log(), m)
                && rescale_overflows(self.total_log().number_log().units_log(),
                    self.total_log().number_log().exponent_log(),
                    self.total_log().number_log().scale_log(), m.scale_log(),
                    signed_rounding(rounding, self.total_log().number_log().negative_log())),
    }))]
    pub fn to_minor(self, rounding: Rounding) -> Result<Money<C>, Overflow> {
        match self.total.round::<C::NaturalScale>(rounding) {
            Ok(minor) => Ok(minor),
            Err(e) => Err(e),
        }
    }

    /// What must be posted to bring `total_posted` to this total rounded to
    /// minor units with `rounding`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(d) => exists<r: Money<C>> rounded_to_minor(self.total_log(), rounding, r)
            && self.unit_log().same_log(total_posted.unit_log())
            && match d {
                PostingDelta::None =>
                    r.number_log().value38() == total_posted.number_log().value38(),
                PostingDelta::Accrue(x) => x.unit_log() == self.unit_log()
                    && r.number_log().value38()
                        == total_posted.number_log().value38() + x.number_log().value38()
                    && x.number_log().value38() != 0,
                PostingDelta::Reverse(x) => x.unit_log() == self.unit_log()
                    && total_posted.number_log().value38()
                        == r.number_log().value38() + x.number_log().value38()
                    && x.number_log().value38() != 0,
            },
        Err(_) => true,
    }))]
    pub fn posting_delta(
        self,
        total_posted: Money<C>,
        rounding: Rounding,
    ) -> Result<PostingDelta<C>, QuantityRejection> {
        let rounded = match self.to_minor(rounding) {
            Ok(rounded) => rounded,
            Err(e) => return Err(QuantityRejection::Overflow(e)),
        };
        let signed = match rounded.signed_sub(total_posted) {
            Ok(signed) => signed,
            Err(e) => return Err(e),
        };
        let (polarity, change) = signed.sign_and_magnitude();
        proof_assert!(rounded_to_minor(self.total_log(), rounding, rounded));
        proof_assert!(
            signed.number_log().value38()
                == rounded.number_log().value38() - total_posted.number_log().value38()
        );
        proof_assert!(change.number_log().value38() == signed.number_log().mag38());
        proof_assert!(rounded.unit_log() == self.unit_log());
        proof_assert!(change.unit_log() == self.unit_log());
        if change.is_zero() {
            proof_assert!(signed.number_log().mag38() == 0);
            proof_assert!(signed.number_log().value38() == 0);
            Ok(PostingDelta::None)
        } else {
            match polarity {
                Polarity::Negative => {
                    proof_assert!(signed.number_log().negative_log());
                    proof_assert!(signed.number_log().value38() == -change.number_log().value38());
                    Ok(PostingDelta::Reverse(change))
                }
                Polarity::NonNegative => {
                    proof_assert!(!signed.number_log().negative_log());
                    proof_assert!(signed.number_log().value38() == change.number_log().value38());
                    Ok(PostingDelta::Accrue(change))
                }
            }
        }
    }
}

/// `day` is one day's interest on `balance` at `rate`, the annual rate over
/// `divisor`, rounded with `rounding` to `scale`: some exact value `r` is
/// `balance * units / (scale * divisor)` and `day` is `r` rounded.
#[cfg(creusot)]
#[logic(open)]
pub fn rounded_day_log<C: Currency, Sc: Scale>(
    balance: Money<C>,
    rate: AnnualRate,
    divisor: Int,
    scale: Sc,
    rounding: Rounding,
    day: FixedPoint<Sc, Unsigned>,
) -> bool {
    pearlite! {
        exists<r: Rational<Unsigned>, rest: Remainder<Sc>>
            (r.snum_log() * pow10_spec(38)) * (rate.scale_log() * divisor)
                == (balance.number_log().value38() * rate.units_log()) * r.den_log()
            && rounded_to(r.negative_log(), r.num_log(), r.den_log(), scale, rounding, day, rest)
    }
}

/// `minor` is `total` rounded to the currency's minor unit with `rounding`.
#[cfg(creusot)]
#[logic(open)]
fn rounded_to_minor<C: Currency, Sc: AccrualScale>(
    total: Quantity<C, FixedPoint<Sc, Unsigned>>,
    rounding: Rounding,
    minor: Money<C>,
) -> bool {
    pearlite! {
        minor.unit_log() == total.unit_log()
            && <C::NaturalScale as ScaleFor<C>>::resolves_log(total.unit_log(),
                minor.number_log().scale_value_log())
            && rescaled_magnitude(total.number_log().units_log(),
                total.number_log().exponent_log(), total.number_log().scale_log(),
                minor.number_log().scale_log(),
                signed_rounding(rounding, total.number_log().negative_log()))
                == Some(minor.number_log().units_log())
    }
}

/// The posting that brings what was posted to the rounded total.
#[derive(Clone, Copy)]
#[cfg_attr(not(creusot), derive(Debug, PartialEq, Eq))]
pub enum PostingDelta<C: Currency> {
    /// The rounded total equals what was posted.
    None,
    /// The rounded total is above what was posted, by this much.
    Accrue(Money<C>),
    /// The rounded total is below what was posted, by this much.
    Reverse(Money<C>),
}

// ------------------------------------------------------------------ equality

/// A rate is its percentage's value and its day count.
#[cfg(creusot)]
impl DeepModel for AnnualRate {
    type DeepModelTy = (Int, Int);

    #[logic(open)]
    fn deep_model(self) -> (Int, Int) {
        (
            self.percent_log().value38(),
            self.day_count_log().deep_model(),
        )
    }
}

/// By value: the same percentage (`5 == 5.00`) and the same day count.
impl PartialEq for AnnualRate {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.percent == other.percent && self.day_count == other.day_count
    }
}

impl Eq for AnnualRate {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AtScale, Decimal, DecimalAt, Money, currencies::Usd};

    type Cents = Money<Usd>;

    fn pct(units: u128, scale: i8) -> Quantity<Percent, Decimal> {
        Quantity::pair(Decimal::try_new(units, scale).unwrap(), Percent)
    }

    use crate::Rounding;

    const ROUNDINGS: [Rounding; 3] = [
        Rounding::TowardZero,
        Rounding::AwayFromZero,
        Rounding::HalfAwayFromZero,
    ];

    /// 1 January of a year that is not a leap year.
    fn new_year() -> Day {
        Day::new(2027, 1).unwrap()
    }

    /// Exact interest, then one explicit rounding to cents.
    fn round(principal: Cents, rate: AnnualRate, days: u32, rounding: Rounding) -> u128 {
        let cents: Cents = principal
            .simple_interest(rate, new_year(), days)
            .unwrap()
            .round(rounding)
            .unwrap();
        cents.number().unscaled()
    }

    #[test]
    fn a_rate_is_exact() {
        let day = DayCount::Actual365Fixed;
        assert!(AnnualRate::from_percent(pct(365, 2), day).is_ok());
        assert!(AnnualRate::from_percent(pct(0, 0), day).unwrap().is_zero());
        assert!(AnnualRate::zero(day).is_zero());
        assert!(AnnualRate::from_percent(pct(1, 33), day).is_ok());
        assert!(matches!(
            AnnualRate::from_percent(pct(1, 36), day),
            Err(AnnualRateRejection::ScaleOutOfRange(_))
        ));
        assert!(matches!(
            AnnualRate::from_percent(pct(u128::from(u64::MAX) + 1, 0), day),
            Err(AnnualRateRejection::Overflow(_))
        ));
        assert!(AnnualRate::from_percent(pct(u128::from(u64::MAX), 0), day).is_ok());
    }

    #[test]
    fn actual_365_fixed() {
        // 1,000.00 at 3.65 % a year is 0.10 a day and 36.50 a year.
        let principal = Cents::from_minor(100_000);
        let rate = AnnualRate::from_percent(pct(365, 2), DayCount::Actual365Fixed).unwrap();
        for rounding in ROUNDINGS {
            assert_eq!(round(principal, rate, 1, rounding), 10);
            assert_eq!(round(principal, rate, 365, rounding), 3_650);
        }
    }

    #[test]
    fn interest_is_rounded_once_and_returns_the_remainder() {
        // 1,000.00 at 5 % for 30 days is 4.1095...: 410 or 411 cents.
        let principal = Cents::from_minor(100_000);
        let rate = AnnualRate::from_percent(pct(5, 0), DayCount::Actual365Fixed).unwrap();
        assert_eq!(round(principal, rate, 30, Rounding::TowardZero), 410);
        assert_eq!(round(principal, rate, 30, Rounding::AwayFromZero), 411);
        assert_eq!(round(principal, rate, 30, Rounding::HalfAwayFromZero), 411);
        let (_, rest): (Cents, _) = principal
            .simple_interest(rate, new_year(), 30)
            .unwrap()
            .round_with_remainder(Rounding::TowardZero)
            .unwrap();
        // 410.95890... cents: the remainder is 0.9589... of a cent.
        let f = rest.fraction();
        assert!(!f.is_negative() && f.num() * 10 > f.den() * 9);
        let rate360 = AnnualRate::from_percent(pct(5, 0), DayCount::Actual360).unwrap();
        assert_eq!(
            round(principal, rate360, 30, Rounding::HalfAwayFromZero),
            417
        );
    }

    #[test]
    fn exact_interest_rounds_to_any_scale() {
        // 1,000.00 at 5 % for 30 days is 4.109589041...
        let principal = Cents::from_minor(100_000);
        let rate = AnnualRate::from_percent(pct(5, 0), DayCount::Actual365Fixed).unwrap();
        let exact = principal.simple_interest(rate, new_year(), 30).unwrap();
        let six: Quantity<Usd, DecimalAt<6>> = exact.round(Rounding::TowardZero).unwrap();
        assert_eq!(six.number().unscaled(), 4_109_589);
        let spec = crate::RoundingSpec::try_new(2, Rounding::HalfAwayFromZero).unwrap();
        let cents = exact.round_with(spec).unwrap();
        assert_eq!(cents.number().unscaled(), 411);
    }

    #[test]
    fn overflow_is_reported() {
        let rate =
            AnnualRate::from_percent(pct(u128::from(u64::MAX), 0), DayCount::Actual360).unwrap();
        let rounded = Cents::from_minor(u128::MAX)
            .simple_interest(rate, new_year(), u32::MAX)
            .map(|exact| exact.round::<AtScale<2>>(Rounding::TowardZero));
        assert!(!matches!(rounded, Ok(Ok(_))));
    }

    #[test]
    fn postings_add_up_to_the_rounded_interest() {
        // Each period rounds the whole interest again and posts the
        // difference, so rounding never builds up.
        let principal = Cents::from_minor(123_457);
        let rate = AnnualRate::from_percent(pct(1175, 2), DayCount::Actual365Fixed).unwrap();
        for rounding in ROUNDINGS {
            let mut posted = Cents::zero();
            for days in [1u32, 2, 3, 30, 31, 59, 90, 365, 366, 1000] {
                let total: Cents = principal
                    .simple_interest(rate, new_year(), days)
                    .unwrap()
                    .round(rounding)
                    .unwrap();
                let due = total.checked_sub(posted).unwrap();
                posted = posted.checked_add(due).unwrap();
                assert_eq!(
                    posted.number().unscaled(),
                    round(principal, rate, days, rounding)
                );
            }
        }
    }

    #[test]
    fn an_accrual_rounds_each_day() {
        // 1,000.00 at 5 % is 0.1369... a day: 0.14 each day, 4.20 in 30.
        let rate = AnnualRate::from_percent(pct(5, 0), DayCount::Actual365Fixed).unwrap();
        let principal = Cents::from_minor(100_000);
        let mut accrual = InterestAccrual::<Usd, AtScale<2>>::zero(Usd);
        for ordinal in 1..=30 {
            accrual = accrual
                .accrue(
                    principal,
                    rate,
                    Day::new(2027, ordinal).unwrap(),
                    1,
                    Rounding::HalfAwayFromZero,
                )
                .unwrap();
        }
        let total: DecimalAt<2> = accrual.amount().number();
        assert_eq!(total.unscaled(), 420);
    }
}
