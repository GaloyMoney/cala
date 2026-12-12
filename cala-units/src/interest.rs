//! Simple interest, exact.
//!
//! An [`AnnualRate`] carries its day-count convention. Interest over a number
//! of days is `principal * rate * days / (100 * days_in_year)`. It is exact
//! ([`Quantity::simple_interest`], [`InterestAccrual::total`]); the amount to
//! post is rounded once, explicitly, with `round`. To post what is still due,
//! round the whole period's interest and subtract what was posted before, so
//! rounding never builds up.

use crate::{
    AccrualRejection, AnnualRateRejection, AnyScale, FixedPoint, Number, NumericUnit, Overflow,
    Percent, Quantity, Rational, RescaleRejection, Scale, ScaleOutOfRange, Unit, UnitMismatch,
    Unsigned, raw,
};

#[cfg(creusot)]
use crate::{rounded_to, spec::*};
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*, model::DeepModel};

/// The longest year a day count uses, in days.
const LONGEST_YEAR: u128 = 366;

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

/// Under `cargo creusot` the derives are off; a day count is modelled by its
/// days in a year, which tell the two apart.
#[cfg(creusot)]
impl DeepModel for DayCount {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        year_days(self)
    }
}

#[cfg(creusot)]
impl PartialEq for DayCount {
    #[ensures(result == (self.deep_model() == other.deep_model()))]
    fn eq(&self, other: &Self) -> bool {
        self.days_in_year() == other.days_in_year()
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

    /// The fraction of a principal this rate gives over `days` days, exact,
    /// in lowest terms: `units * days / (scale * days_in_year)`.
    #[cfg_attr(creusot, ensures(
        result.num_log() * (self.scale_log() * year_days(self.day_count_log()))
            == (self.units_log() * days@) * result.den_log()
            && !result.negative_log()
    ))]
    pub fn factor(self, days: u32) -> Rational<Unsigned> {
        let (num, den) = interest_ratio(self, days);
        Rational::from_parts(false, num, den)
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
#[logic(open)]
fn fden(rate: AnnualRate, days: u32) -> Int {
    pearlite! { rate.scale_log() * year_days(rate.day_count_log()) }
}

/// `count * (per_unit * power)`, the term one period adds to an accrual.
/// `None` exactly when it does not fit; with a non-zero count, that is also
/// when the inner product does not.
#[cfg_attr(creusot, requires(count@ >= 1))]
#[cfg_attr(creusot, ensures(match result {
    Some(t) => t@ == count@ * (per_unit@ * power@),
    None => count@ * (per_unit@ * power@) > u128::MAX@,
}))]
fn accrual_term(count: u128, per_unit: u128, power: u128) -> Option<u128> {
    let scaled = match per_unit.checked_mul(power) {
        Some(scaled) => scaled,
        None => {
            proof_assert!({
                lemma_mul_grows(per_unit@ * power@, count@);
                (per_unit@ * power@) * count@ >= per_unit@ * power@
            });
            proof_assert!(count@ * (per_unit@ * power@) == (per_unit@ * power@) * count@);
            return None;
        }
    };
    count.checked_mul(scaled)
}

/// The numerator and denominator of `rate * days / year`: `units * days` and
/// `scale * year`. Both always fit, and the denominator is not zero.
#[cfg_attr(creusot, ensures(
    result.0@ == rate.units_log() * days@
        && result.1@ == rate.scale_log() * year_days(rate.day_count_log())
        && result.1@ >= 1
))]
#[allow(clippy::manual_unwrap_or_default)]
fn interest_ratio(rate: AnnualRate, days: u32) -> (u128, u128) {
    let day_count = rate.day_count;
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
    let num = match rate.percent.stored_units().checked_mul(u128::from(days)) {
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

impl<U: Unit, Sc: Scale> Quantity<U, FixedPoint<Sc, Unsigned>> {
    /// Simple interest on this principal at `rate` for `days` days, exact, in
    /// lowest terms, in the same unit: the principal times
    /// [`AnnualRate::factor`], cancelled first as [`Rational::checked_mul`].
    /// `Overflow` when that product overflows; the contract is
    /// one-directional.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && (r.number_log().snum_log() * pow10_spec(38))
                    * (rate.scale_log() * year_days(rate.day_count_log()))
                == (self.number_log().value38() * (rate.units_log() * days@))
                    * r.number_log().den_log(),
        Err(_) => true,
    }))]
    pub fn simple_interest(
        self,
        rate: AnnualRate,
        days: u32,
    ) -> Result<Quantity<U, Rational<Unsigned>>, Overflow> {
        let factor = rate.factor(days);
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
                    factor.num_log() * fden(rate, days) == fnum(rate, days) * factor.den_log()
                );
                proof_assert!(factor.snum_log() == factor.num_log());
                proof_assert!(
                    (r.number_log().snum_log() * pow10_spec(38)) * factor.den_log()
                        == (self.number_log().value38() * factor.num_log())
                            * r.number_log().den_log()
                );
                proof_assert!(
                    ((r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days))
                        * factor.den_log()
                        == ((r.number_log().snum_log() * pow10_spec(38)) * factor.den_log())
                            * fden(rate, days)
                );
                proof_assert!(
                    ((r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days))
                        * factor.den_log()
                        == ((self.number_log().value38() * factor.num_log())
                            * r.number_log().den_log())
                            * fden(rate, days)
                );
                proof_assert!(
                    ((self.number_log().value38() * factor.num_log()) * r.number_log().den_log())
                        * fden(rate, days)
                        == (self.number_log().value38() * r.number_log().den_log())
                            * (factor.num_log() * fden(rate, days))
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
                        * (factor.num_log() * fden(rate, days))
                        == (self.number_log().value38() * r.number_log().den_log())
                            * (fnum(rate, days) * factor.den_log())
                );
                proof_assert!(
                    ((r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days))
                        * factor.den_log()
                        == ((self.number_log().value38() * fnum(rate, days))
                            * r.number_log().den_log())
                            * factor.den_log()
                );
                proof_assert!(factor.den_log() > 0);
                proof_assert!({
                    lemma_scale_cmp(
                        (r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days),
                        (self.number_log().value38() * fnum(rate, days)) * r.number_log().den_log(),
                        factor.den_log(),
                    );
                    (r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days)
                        == (self.number_log().value38() * fnum(rate, days))
                            * r.number_log().den_log()
                });
                proof_assert!(
                    (r.number_log().snum_log() * pow10_spec(38)) * fden(rate, days)
                        == (self.number_log().value38() * fnum(rate, days))
                            * r.number_log().den_log()
                );
                proof_assert!(
                    fden(rate, days) == rate.scale_log() * year_days(rate.day_count_log())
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

/// Interest accruing over a series of periods, each with its own balance and
/// rate, kept exact and rounded once at the end.
///
/// The accrual holds the numerator of
/// `sum(balance_i * rate_i * days_i) / (100 * days_in_year)` as one integer,
/// in counts of the balance scale `Sc`, with every rate taken at `exponent`
/// decimal places of a percent. Accruing a period (`accrue`) is exact;
/// [`InterestAccrual::total`] is the only rounding. A daily accrual adds one
/// period of one day for each day.
#[derive(Debug)]
pub struct InterestAccrual<U: Unit, Sc: Scale> {
    numerator: u128,
    exponent: u8,
    scale: u128,
    unit: U,
    balance_scale: Sc,
    day_count: DayCount,
}

impl<U: Unit, Sc: Scale> Clone for InterestAccrual<U, Sc> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<U: Unit, Sc: Scale> Copy for InterestAccrual<U, Sc> {}

#[cfg(creusot)]
impl<U: Unit, Sc: Scale> Invariant for InterestAccrual<U, Sc> {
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
impl<U: Unit, Sc: Scale> InterestAccrual<U, Sc> {
    /// The numerator, in counts of the balance scale.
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

    /// The unit.
    #[logic]
    pub fn unit_log(self) -> U {
        self.unit
    }

    /// The scale of the balances and of the total.
    #[logic]
    pub fn balance_scale_log(self) -> Sc {
        self.balance_scale
    }

    /// The day count.
    #[logic]
    pub fn day_count_log(self) -> DayCount {
        self.day_count
    }
}

impl<U: Unit, Sc: Scale> InterestAccrual<U, Sc> {
    /// An empty accrual of `unit` at `balance_scale`, taking rates at
    /// `rate_exponent` decimal places of a percent under `day_count`. A rate
    /// with more stored decimal places is rejected when it is accrued.
    ///
    /// `ScaleOutOfRange` exactly when `10^(rate_exponent + 2) * 366` does not
    /// fit in 128 bits.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.numerator_log() == 0
            && a.exponent_log() == rate_exponent@
            && a.unit_log() == unit
            && a.balance_scale_log() == balance_scale
            && a.day_count_log() == day_count,
        Err(_) => rate_exponent@ + 2 > 38
            || pow10_spec(rate_exponent@ + 2) * 366 > u128::MAX@,
    }))]
    pub fn new(
        unit: U,
        balance_scale: Sc,
        rate_exponent: u8,
        day_count: DayCount,
    ) -> Result<Self, ScaleOutOfRange> {
        let exponent = match rate_exponent.checked_add(2) {
            Some(exponent) => exponent,
            None => return Err(ScaleOutOfRange),
        };
        proof_assert!({
            lemma_pow10_pos(exponent@);
            true
        });
        let scale = match raw::pow10(exponent) {
            Some(scale) => scale,
            None => return Err(ScaleOutOfRange),
        };
        if scale.checked_mul(LONGEST_YEAR).is_none() {
            return Err(ScaleOutOfRange);
        }
        Ok(Self {
            numerator: 0,
            exponent: rate_exponent,
            scale,
            unit,
            balance_scale,
            day_count,
        })
    }

    /// Accrues a period: `balance` outstanding at `rate` for `days` days. Exact:
    /// the numerator grows by
    /// `count * rate.units * days * 10^(exponent - rate.exponent)`.
    ///
    /// `UnitMismatch` exactly when `balance` is of another unit.
    /// `ScaleOutOfRange` exactly when the unit matches and `rate` has more
    /// stored decimal places than this accrual takes. `Overflow` exactly when
    /// both are fine and the numerator does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => balance.unit_log().same_log(self.unit_log())
            && rate.percent_log().exponent_log() <= self.exponent_log()
            && a.unit_log() == self.unit_log()
            && a.exponent_log() == self.exponent_log()
            && a.balance_scale_log() == self.balance_scale_log()
            && a.day_count_log() == self.day_count_log()
            && a.numerator_log() == self.numerator_log()
                + balance.number_log().unscaled_log() * ((rate.units_log() * days@)
                    * pow10_spec(self.exponent_log() - rate.percent_log().exponent_log())),
        Err(AccrualRejection::UnitMismatch(_)) => !balance.unit_log().same_log(self.unit_log()),
        Err(AccrualRejection::ScaleOutOfRange(_)) => balance.unit_log().same_log(self.unit_log())
            && rate.percent_log().exponent_log() > self.exponent_log(),
        Err(AccrualRejection::Overflow(_)) => balance.unit_log().same_log(self.unit_log())
            && rate.percent_log().exponent_log() <= self.exponent_log()
            && self.numerator_log()
                + balance.number_log().unscaled_log() * ((rate.units_log() * days@)
                    * pow10_spec(self.exponent_log() - rate.percent_log().exponent_log()))
                > u128::MAX@,
    }))]
    pub fn accrue(
        self,
        balance: Quantity<U, FixedPoint<Sc, Unsigned>>,
        rate: AnnualRate,
        days: u32,
    ) -> Result<Self, AccrualRejection> {
        if !balance.unit().same_unit(self.unit) {
            return Err(AccrualRejection::UnitMismatch(UnitMismatch));
        }
        let shift = match self.exponent.checked_sub(rate.percent.stored_exponent()) {
            Some(shift) => shift,
            None => return Err(AccrualRejection::ScaleOutOfRange(ScaleOutOfRange)),
        };
        proof_assert!({
            lemma_pow10_pos(shift@);
            pow10_spec(shift@) >= 1
        });
        let (per_unit, _) = interest_ratio(rate, days);
        let units = balance.number().unscaled();
        if units == 0 || per_unit == 0 {
            proof_assert!(units@ * (per_unit@ * pow10_spec(shift@)) == 0);
            return Ok(self);
        }
        let power = match raw::pow10(shift) {
            Some(power) => power,
            // Proved unreachable: `shift` is at most 36.
            None => {
                proof_assert!(false);
                return Err(AccrualRejection::Overflow(Overflow));
            }
        };
        // The term of the contract, `count * ((rate * days) * 10^shift)`.
        proof_assert!(units@ == balance.number_log().unscaled_log());
        proof_assert!(per_unit@ == rate.units_log() * days@);
        proof_assert!(shift@ == self.exponent_log() - rate.percent_log().exponent_log());
        proof_assert!(power@ == pow10_spec(shift@));
        let term = match accrual_term(units, per_unit, power) {
            Some(term) => term,
            None => {
                proof_assert!(self.numerator_log() + units@ * (per_unit@ * power@) > u128::MAX@);
                proof_assert!(
                    self.numerator_log()
                        + balance.number_log().unscaled_log()
                            * ((rate.units_log() * days@)
                                * pow10_spec(
                                    self.exponent_log() - rate.percent_log().exponent_log()
                                ))
                        > u128::MAX@
                );
                return Err(AccrualRejection::Overflow(Overflow));
            }
        };
        proof_assert!(term@ == units@ * (per_unit@ * power@));
        // The term in the words of the contract.
        proof_assert!(
            term@
                == balance.number_log().unscaled_log()
                    * ((rate.units_log() * days@)
                        * pow10_spec(self.exponent_log() - rate.percent_log().exponent_log()))
        );
        match raw::checked_add(self.numerator, term) {
            Some(numerator) => {
                proof_assert!(numerator@ == self.numerator_log() + term@);
                let next = Self {
                    numerator,
                    exponent: self.exponent,
                    scale: self.scale,
                    unit: self.unit,
                    balance_scale: self.balance_scale,
                    day_count: self.day_count,
                };
                proof_assert!(next.numerator_log() == self.numerator_log() + term@);
                proof_assert!(
                    next.unit_log() == self.unit_log()
                        && next.exponent_log() == self.exponent_log()
                        && next.balance_scale_log() == self.balance_scale_log()
                        && next.day_count_log() == self.day_count_log()
                );
                Ok(next)
            }
            None => {
                proof_assert!(self.numerator_log() + term@ > u128::MAX@);
                Err(AccrualRejection::Overflow(Overflow))
            }
        }
    }

    /// The interest accrued, exact: the numerator (counts of the balance
    /// scale) divided by `10^(exponent + 2) * days_in_year`, as a value. Round
    /// it once with `round` for the amount to post. `Overflow` exactly when
    /// the denominator (balance scale above zero) or the numerator (below
    /// zero) times the power of ten does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log()
            && (r.number_log().num_log() * (self.scale_log() * year_days(self.day_count_log())))
                * pow10_spec(max_int(0, self.balance_scale_log().scale_log()))
                == (self.numerator_log() * r.number_log().den_log())
                    * pow10_spec(max_int(0, -self.balance_scale_log().scale_log())),
        Err(_) => true,
    }))]
    #[allow(clippy::manual_unwrap_or_default)]
    pub fn total(self) -> Result<Quantity<U, Rational<Unsigned>>, Overflow> {
        let day_count = self.day_count;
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
        proof_assert!(den@ == self.scale_log() * year_days(self.day_count_log()) && den@ >= 1);
        let s = self.balance_scale.scale();
        let k = s.unsigned_abs();
        proof_assert!({
            lemma_pow10_pos(k@);
            pow10_spec(k@) >= 1 && pow10_spec(0) == 1
        });
        if s >= 0 {
            proof_assert!(max_int(0, s@) == k@ && max_int(0, -s@) == 0);
            let full = match raw::widen(den, k) {
                Some(full) => full,
                None => return Err(Overflow),
            };
            proof_assert!({
                lemma_mul_grows(den@, pow10_spec(k@));
                full@ == den@ * pow10_spec(k@) && full@ >= 1
            });
            let number = Rational::from_parts(false, self.numerator, full);
            proof_assert!(number.num_log() * full@ == self.numerator_log() * number.den_log());
            proof_assert!(
                (number.num_log() * den@) * pow10_spec(k@)
                    == (self.numerator_log() * number.den_log()) * 1
            );
            Ok(Quantity::pair(number, self.unit))
        } else {
            proof_assert!(max_int(0, s@) == 0 && max_int(0, -s@) == k@);
            let num = match raw::widen(self.numerator, k) {
                Some(num) => num,
                None => return Err(Overflow),
            };
            proof_assert!(num@ == self.numerator_log() * pow10_spec(k@));
            let number = Rational::from_parts(false, num, den);
            proof_assert!(number.num_log() * den@ == num@ * number.den_log());
            proof_assert!(
                (number.num_log() * den@) * 1
                    == (self.numerator_log() * number.den_log()) * pow10_spec(k@)
            );
            Ok(Quantity::pair(number, self.unit))
        }
    }

    /// Whether nothing has accrued.
    #[cfg_attr(creusot, ensures(result == (self.numerator_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.numerator == 0
    }

    /// The decimal places of a percent at which rates are taken.
    #[cfg_attr(creusot, ensures(result@ == self.exponent_log()))]
    pub fn rate_scale(self) -> u8 {
        self.exponent
    }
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

    /// Exact interest, then one explicit rounding to cents.
    fn round(principal: Cents, rate: AnnualRate, days: u32, rounding: Rounding) -> u128 {
        let cents: Cents = principal
            .simple_interest(rate, days)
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
            .simple_interest(rate, 30)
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
        let exact = principal.simple_interest(rate, 30).unwrap();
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
            .simple_interest(rate, u32::MAX)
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
                    .simple_interest(rate, days)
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
    fn an_accrual_rounds_once() {
        let rate = AnnualRate::from_percent(pct(5, 0), DayCount::Actual365Fixed).unwrap();
        let mut accrual =
            InterestAccrual::new(Usd, AtScale::<2>, 2, DayCount::Actual365Fixed).unwrap();
        let principal = Cents::from_minor(100_000);
        for _ in 0..30 {
            accrual = accrual.accrue(principal, rate, 1).unwrap();
        }
        let total: Cents = accrual
            .total()
            .unwrap()
            .round(Rounding::HalfAwayFromZero)
            .unwrap();
        assert_eq!(total.number().unscaled(), 411);
        let _: DecimalAt<2> = total.number();
    }
}
