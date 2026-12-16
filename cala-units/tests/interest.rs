//! Interest: exact simple interest under a day count, and an accrual that
//! rounds each day at a scale the caller chooses (`AtScale`, `SubUnitScale` or
//! `AnyScale`), with its total rounded to minor units and compared with what
//! was posted. The days are a first calendar day and a number of days; the
//! length of a year follows from the day.

use cala_units::{
    AccrualRejection, AccrualScale, AnnualRate, AnyCurrency, AnyScale, AtScale, Currency,
    CurrencyCode, Day, DayCount, Decimal, InterestAccrual, InterestRejection, Money, Percent,
    PostingDelta, Quantity, QuantityRejection, Rounding, SubUnitScale,
    currencies::{Btc, Usd},
};

const HALF_UP: Rounding = Rounding::HalfAwayFromZero;

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Cents = Money<Usd>;
type AnyMoney = Money<AnyCurrency>;

fn rate(percent: &str, day_count: DayCount) -> AnnualRate {
    let percent: Decimal = percent.parse().unwrap();
    AnnualRate::from_percent(Quantity::new(percent, Percent), day_count).unwrap()
}

/// Day `ordinal` of `year`.
fn day(year: i32, ordinal: u16) -> Day {
    Day::new(year, ordinal).unwrap()
}

/// The calendar year a vector's days fall in, by its length.
#[derive(Clone, Copy)]
enum Year {
    /// 2027: 365 days.
    Common,
    /// 2028: 366 days.
    Leap,
}

impl Year {
    /// 1 January of the year.
    fn first_day(self) -> Day {
        match self {
            Year::Common => day(2027, 1),
            Year::Leap => day(2028, 1),
        }
    }
}

struct Vector {
    balance: u128,
    percent: &'static str,
    day_count: DayCount,
    year: Year,
    days: u32,
    rounding: Rounding,
    amount: &'static str,
    minor: u128,
}

#[allow(clippy::too_many_arguments)]
const fn v(
    balance: u128,
    percent: &'static str,
    day_count: DayCount,
    year: Year,
    days: u32,
    rounding: Rounding,
    amount: &'static str,
    minor: u128,
) -> Vector {
    Vector {
        balance,
        percent,
        day_count,
        year,
        days,
        rounding,
        amount,
        minor,
    }
}

use DayCount::{Actual360, Actual365Fixed, ActualActualIsda};
use Year::{Common, Leap};

const USD_VECTORS: [Vector; 10] = [
    v(
        100_000,
        "12",
        Actual365Fixed,
        Common,
        1,
        HALF_UP,
        "0.328767",
        33,
    ),
    v(
        100_000,
        "12",
        Actual365Fixed,
        Common,
        30,
        HALF_UP,
        "9.863010",
        986,
    ),
    v(
        100_000,
        "12",
        ActualActualIsda,
        Leap,
        1,
        HALF_UP,
        "0.327869",
        33,
    ),
    v(
        100_000,
        "12",
        ActualActualIsda,
        Common,
        1,
        HALF_UP,
        "0.328767",
        33,
    ),
    v(100_000, "12", Actual360, Leap, 1, HALF_UP, "0.333333", 33),
    v(
        100_000,
        "12",
        Actual365Fixed,
        Leap,
        1,
        HALF_UP,
        "0.328767",
        33,
    ),
    v(
        1_000,
        "3.65",
        Actual365Fixed,
        Common,
        31,
        HALF_UP,
        "0.031000",
        3,
    ),
    v(1, "3.65", Actual365Fixed, Common, 1, HALF_UP, "0.000001", 0),
    v(1, "1.8", Actual360, Common, 1, HALF_UP, "0.000001", 0),
    v(
        1,
        "1.8",
        Actual360,
        Common,
        1,
        Rounding::TowardZero,
        "0.000000",
        0,
    ),
];

fn run_usd_vectors<Sc: AccrualScale>(zero: InterestAccrual<Usd, Sc>) {
    for (i, vector) in USD_VECTORS.iter().enumerate() {
        let accrual = zero
            .accrue(
                Cents::from_minor(vector.balance),
                rate(vector.percent, vector.day_count),
                vector.year.first_day(),
                vector.days,
                vector.rounding,
            )
            .unwrap();
        assert_eq!(
            accrual.amount().number().to_string(),
            vector.amount,
            "vector {}",
            i + 1
        );
        let minor = accrual.to_minor(HALF_UP).unwrap();
        assert_eq!(minor.number().unscaled(), vector.minor, "vector {}", i + 1);
    }
}

#[test]
fn the_usd_vectors_at_a_sub_unit_scale() {
    run_usd_vectors(InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd));
}

#[test]
fn the_usd_vectors_at_a_static_scale() {
    run_usd_vectors(InterestAccrual::<Usd, AtScale<6>>::zero(Usd));
}

#[test]
fn the_usd_vectors_at_a_floating_scale() {
    run_usd_vectors(InterestAccrual::<Usd, AnyScale>::zero_in(
        Usd,
        AnyScale::try_new(6).unwrap(),
    ));
}

#[test]
fn other_currencies_at_a_sub_unit_scale() {
    let cases: [(CurrencyCode, u128, &str, u32, &str, u128); 6] = [
        (
            CurrencyCode::BTC,
            100_000_000,
            "5",
            1,
            "0.000136986301",
            13_699,
        ),
        (
            CurrencyCode::BTC,
            1_000_000,
            "5",
            365,
            "0.000499999995",
            50_000,
        ),
        (
            CurrencyCode::BTC,
            300_000,
            "5",
            365,
            "0.000150000035",
            15_000,
        ),
        (CurrencyCode::Jpy, 100_000, "2", 30, "164.3850", 164),
        (CurrencyCode::Kwd, 1_000_000, "7", 30, "5.7534240", 5_753),
        (CurrencyCode::Usdc, 1_000_000, "5", 1, "0.0001369863", 137),
    ];
    for (i, (code, balance, percent, days, amount, minor)) in cases.into_iter().enumerate() {
        let accrual = InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(code)
            .accrue(
                AnyMoney::of_minor(code, balance),
                rate(percent, Actual365Fixed),
                Common.first_day(),
                days,
                HALF_UP,
            )
            .unwrap();
        assert_eq!(
            accrual.amount().number().to_string(),
            amount,
            "vector {}",
            i + 11
        );
        let rounded = accrual.to_minor(HALF_UP).unwrap();
        assert_eq!(rounded.number().unscaled(), minor, "vector {}", i + 11);
    }
}

fn day_of(accrual: InterestAccrual<Usd, SubUnitScale<4>>, v: &Vector) -> String {
    accrual
        .accrue(
            Cents::from_minor(v.balance),
            rate(v.percent, v.day_count),
            v.year.first_day(),
            v.days,
            v.rounding,
        )
        .unwrap()
        .amount()
        .number()
        .to_string()
}

#[test]
fn the_year_boundary() {
    let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
    let balance = Cents::from_minor(100_000);
    let twelve = rate("12", ActualActualIsda);
    let new_years_eve = Day::from_ymd(2027, 12, 31).unwrap();
    let new_years_day = Day::from_ymd(2028, 1, 1).unwrap();
    let december = zero
        .accrue(balance, twelve, new_years_eve, 1, HALF_UP)
        .unwrap();
    assert_eq!(december.amount().number().to_string(), "0.328767");
    assert_eq!(day_of(zero, &USD_VECTORS[3]), "0.328767");
    let january = december
        .accrue(balance, twelve, new_years_day, 1, HALF_UP)
        .unwrap();
    assert_eq!(january.amount().number().to_string(), "0.656636");
    // One call over the two days is the same: the days are split at
    // 1 January and each year's day is rounded on its own.
    let both = zero
        .accrue(balance, twelve, new_years_eve, 2, HALF_UP)
        .unwrap();
    assert_eq!(both, january);
}

#[test]
fn a_period_over_new_year_is_split_at_1_january() {
    let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
    let balance = Cents::from_minor(100_000);
    let twelve = rate("12", ActualActualIsda);
    // 22 December 2027 and the 29 days after it: ten days of 2027 at
    // 0.328767 and twenty of 2028, a leap year, at 0.327869.
    let first = Day::from_ymd(2027, 12, 22).unwrap();
    let run = zero.accrue(balance, twelve, first, 30, HALF_UP).unwrap();
    assert_eq!(run.amount().number().to_string(), "9.845050");
    let by_year = zero
        .accrue(balance, twelve, first, 10, HALF_UP)
        .unwrap()
        .accrue(balance, twelve, day(2028, 1), 20, HALF_UP)
        .unwrap();
    assert_eq!(run, by_year);

    // Out of a leap year: 31 December 2028 is its day 366.
    let leaving = zero
        .accrue(balance, twelve, day(2028, 366), 2, HALF_UP)
        .unwrap();
    assert_eq!(leaving.amount().number().to_string(), "0.656636");

    // Under a fixed day count the same thirty days are thirty equal days.
    let fixed = zero
        .accrue(balance, rate("12", Actual365Fixed), first, 30, HALF_UP)
        .unwrap();
    assert_eq!(fixed.amount().number().to_string(), "9.863010");
}

#[test]
fn the_length_of_a_year_follows_from_the_day() {
    let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
    let balance = Cents::from_minor(100_000);
    let one_day = |day_count, first| {
        zero.accrue(balance, rate("12", day_count), first, 1, HALF_UP)
            .unwrap()
            .amount()
            .number()
            .to_string()
    };
    // Every day of 2028 is a day of a leap year, and no day of 2027 is.
    for first in [day(2028, 1), day(2028, 60), day(2028, 366)] {
        assert_eq!(one_day(ActualActualIsda, first), "0.327869");
        assert_eq!(one_day(Actual365Fixed, first), "0.328767");
        assert_eq!(one_day(Actual360, first), "0.333333");
    }
    for first in [day(2027, 1), day(2027, 59), day(2027, 365)] {
        assert_eq!(one_day(ActualActualIsda, first), "0.328767");
        assert_eq!(one_day(Actual365Fixed, first), "0.328767");
        assert_eq!(one_day(Actual360, first), "0.333333");
    }
    // A full calendar year: 366 days of a leap year, or 365 days of a common
    // year and the first of the next.
    let year = |first| {
        zero.accrue(balance, rate("12", ActualActualIsda), first, 366, HALF_UP)
            .unwrap()
            .amount()
            .number()
            .to_string()
    };
    assert_eq!(year(day(2028, 1)), "120.000054");
    assert_eq!(year(day(2027, 1)), "120.327824");
}

#[test]
fn a_calendar_period_is_at_most_366_days() {
    let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
    let balance = Cents::from_minor(100_000);
    let calendar = rate("12", ActualActualIsda);
    let first = day(2027, 1);
    assert!(zero.accrue(balance, calendar, first, 366, HALF_UP).is_ok());
    for days in [367, 1000, u32::MAX] {
        assert!(matches!(
            zero.accrue(balance, calendar, first, days, HALF_UP),
            Err(AccrualRejection::PeriodTooLong(_))
        ));
        assert!(matches!(
            balance.simple_interest(calendar, first, days),
            Err(InterestRejection::PeriodTooLong(_))
        ));
        assert!(matches!(
            calendar.factor(first, days),
            Err(InterestRejection::PeriodTooLong(_))
        ));
    }
    // A fixed day count has no such limit.
    let fixed = zero
        .accrue(balance, rate("12", Actual365Fixed), first, 1000, HALF_UP)
        .unwrap();
    assert_eq!(fixed.amount().number().to_string(), "328.767000");
    assert!(
        balance
            .simple_interest(rate("12", Actual360), first, 1000)
            .is_ok()
    );

    // The currency and the scale are checked first.
    let eur = AnyMoney::of_minor(CurrencyCode::Eur, 1);
    assert!(matches!(
        InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(CurrencyCode::USD)
            .accrue(eur, calendar, first, 367, HALF_UP),
        Err(AccrualRejection::UnitMismatch(_))
    ));
    assert!(matches!(
        InterestAccrual::<Usd, AtScale<1>>::zero(Usd)
            .accrue(balance, calendar, first, 367, HALF_UP),
        Err(AccrualRejection::ScaleTooCoarse(_))
    ));
}

#[test]
fn exact_interest_over_new_year() -> TestResult {
    // 1,000.00 at 12 % for 31 December 2027 and 1 January 2028:
    // 1000 * 0.12 * (1/365 + 1/366) = 2924/4453.
    let balance = Cents::from_minor(100_000);
    let twelve = rate("12", ActualActualIsda);
    let new_years_eve = Day::from_ymd(2027, 12, 31)?;
    let exact = balance.simple_interest(twelve, new_years_eve, 2)?;
    assert_eq!(exact.number().num(), 2924);
    assert_eq!(exact.number().den(), 4453);
    let factor = twelve.factor(new_years_eve, 2)?;
    assert_eq!((factor.num(), factor.den()), (731, 1_113_250));

    // Within one year the factor is days over the year's length.
    let june = twelve.factor(Day::from_ymd(2027, 6, 1)?, 73)?;
    assert_eq!((june.num(), june.den()), (3, 125));
    let leap_june = twelve.factor(Day::from_ymd(2028, 6, 1)?, 61)?;
    assert_eq!((leap_june.num(), leap_june.den()), (1, 50));
    // A fixed day count gives the same factor on any day.
    let fixed = rate("12", Actual365Fixed);
    assert_eq!(
        fixed.factor(new_years_eve, 73)?,
        fixed.factor(day(2028, 100), 73)?
    );
    Ok(())
}

#[test]
fn changing_balances_and_rates() {
    let accrual = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
    let steps = [
        (100_000, "12", 10, "3.287670"),
        (250_050, "12", 5, "7.398080"),
        (250_050, "9.5", 3, "9.350525"),
    ];
    let mut accrual = accrual;
    for (balance, percent, days, total) in steps {
        accrual = accrual
            .accrue(
                Cents::from_minor(balance),
                rate(percent, Actual365Fixed),
                Common.first_day(),
                days,
                HALF_UP,
            )
            .unwrap();
        assert_eq!(accrual.amount().number().to_string(), total);
    }
    assert_eq!(accrual.to_minor(HALF_UP).unwrap().number().unscaled(), 935);
}

#[test]
fn a_run_equals_its_days() {
    let pairs = [
        (100_000, "12"),
        (250_050, "9.5"),
        (1, "3.65"),
        (123_457, "11.75"),
        (99_999_999, "0.25"),
    ];
    for (balance, percent) in pairs {
        let balance = Cents::from_minor(balance);
        for day_count in [Actual365Fixed, ActualActualIsda] {
            let r = rate(percent, day_count);
            let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
            let run = zero
                .accrue(balance, r, Common.first_day(), 30, HALF_UP)
                .unwrap();
            let mut each = zero;
            for ordinal in 1..=30 {
                each = each
                    .accrue(balance, r, day(2027, ordinal), 1, HALF_UP)
                    .unwrap();
            }
            assert_eq!(run, each);
        }
    }
}

#[test]
fn a_run_is_not_rounded_once() {
    // One dollar at 10 percent for a year is ten cents, but a day is 0.027
    // cents and rounds to nothing at the cent.
    let dollar = Cents::from_minor(100);
    let ten = rate("10", Actual365Fixed);
    let accrual = InterestAccrual::<Usd, SubUnitScale<0>>::zero(Usd)
        .accrue(dollar, ten, Common.first_day(), 365, HALF_UP)
        .unwrap();
    assert!(accrual.is_zero());
    assert_eq!(accrual.amount().number().to_string(), "0.00");
    let once: Cents = dollar
        .simple_interest(ten, Common.first_day(), 365)
        .unwrap()
        .round(HALF_UP)
        .unwrap();
    assert_eq!(once.number().unscaled(), 10);
}

// ------------------------------------------------------------------ scales

#[test]
fn a_sub_unit_scale_follows_the_minor_scale() {
    let cases = [
        (CurrencyCode::USD, 6),
        (CurrencyCode::Jpy, 4),
        (CurrencyCode::Kwd, 7),
        (CurrencyCode::Usdc, 10),
        (CurrencyCode::BTC, 12),
        (CurrencyCode::Eth, 22),
    ];
    for (code, scale) in cases {
        let zero = InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(code);
        assert_eq!(zero.amount().scale(), scale, "{code}");
        assert!(zero.is_zero());
    }
}

#[test]
fn a_static_and_a_runtime_currency_agree() {
    let vector = &USD_VECTORS[1];
    let any = InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(CurrencyCode::USD)
        .accrue(
            AnyMoney::of_minor(CurrencyCode::USD, vector.balance),
            rate(vector.percent, vector.day_count),
            vector.year.first_day(),
            vector.days,
            vector.rounding,
        )
        .unwrap();
    assert_eq!(any.amount().number().to_string(), vector.amount);
    assert_eq!(
        day_of(InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd), vector),
        vector.amount
    );
}

#[test]
fn a_static_scale_equal_to_the_minor_scale() {
    let accrual = InterestAccrual::<Btc, AtScale<8>>::zero(Btc)
        .accrue(
            Money::<Btc>::from_minor(100_000_000),
            rate("5", Actual365Fixed),
            Common.first_day(),
            1,
            HALF_UP,
        )
        .unwrap();
    assert_eq!(accrual.amount().number().to_string(), "0.00013699");
}

#[test]
fn a_scale_coarser_than_the_minor_unit_is_rejected() {
    let five = rate("5", Actual365Fixed);
    let btc = Money::<Btc>::from_minor(100_000_000);
    let coarse = InterestAccrual::<Btc, AtScale<6>>::zero(Btc);
    for days in [0, 1] {
        assert!(matches!(
            coarse.accrue(btc, five, Common.first_day(), days, HALF_UP),
            Err(AccrualRejection::ScaleTooCoarse(_))
        ));
    }
    assert!(matches!(
        InterestAccrual::<Usd, AtScale<1>>::zero(Usd).accrue(
            Cents::from_minor(1),
            five,
            Common.first_day(),
            1,
            HALF_UP
        ),
        Err(AccrualRejection::ScaleTooCoarse(_))
    ));
}

fn any_usd(minor: u128) -> AnyMoney {
    AnyMoney::of_minor(CurrencyCode::USD, minor)
}

#[test]
fn a_floating_scale_is_the_scale_of_the_total() -> TestResult {
    let v1 = &USD_VECTORS[0];
    let v2 = &USD_VECTORS[1];
    let accrue = |zero: InterestAccrual<AnyCurrency, AnyScale>, v: &Vector| {
        zero.accrue(
            any_usd(v.balance),
            rate(v.percent, v.day_count),
            v.year.first_day(),
            v.days,
            v.rounding,
        )
    };
    let at = |code, scale| InterestAccrual::zero_in(code, AnyScale::try_new(scale).unwrap());

    let btc = InterestAccrual::<AnyCurrency, AnyScale>::zero_in(
        CurrencyCode::BTC,
        AnyScale::try_new(12)?,
    )
    .accrue(
        AnyMoney::of_minor(CurrencyCode::BTC, 100_000_000),
        rate("5", Actual365Fixed),
        Common.first_day(),
        1,
        HALF_UP,
    )?;
    assert_eq!(btc.amount().number().to_string(), "0.000136986301");

    let cents = at(CurrencyCode::USD, 2);
    assert_eq!(accrue(cents, v1)?.amount().number().to_string(), "0.33");
    assert_eq!(accrue(cents, v2)?.amount().number().to_string(), "9.90");

    for scale in [1, -2] {
        assert!(matches!(
            accrue(at(CurrencyCode::USD, scale), v1),
            Err(AccrualRejection::ScaleTooCoarse(_))
        ));
    }
    assert!(matches!(
        at(CurrencyCode::BTC, 6).accrue(
            AnyMoney::of_minor(CurrencyCode::BTC, 1),
            rate("5", Actual365Fixed),
            Common.first_day(),
            1,
            HALF_UP
        ),
        Err(AccrualRejection::ScaleTooCoarse(_))
    ));

    // A sum takes the finer scale, and later days are rounded at it.
    let six = accrue(at(CurrencyCode::USD, 6), v1)?;
    let eight = accrue(at(CurrencyCode::USD, 8), v1)?;
    assert_eq!(six.amount().number().to_string(), "0.328767");
    assert_eq!(eight.amount().number().to_string(), "0.32876712");
    let sum = six.checked_add(eight)?;
    assert_eq!(sum.amount().number().to_string(), "0.65753412");
    assert_eq!(accrue(sum, v1)?.amount().number().to_string(), "0.98630124");
    Ok(())
}

#[test]
fn a_currency_mismatch_wins() {
    let five = rate("5", Actual365Fixed);
    let eur = AnyMoney::of_minor(CurrencyCode::Eur, 1);
    let usd_coarse = InterestAccrual::<AnyCurrency, AnyScale>::zero_in(
        CurrencyCode::USD,
        AnyScale::try_new(1).unwrap(),
    );
    let first = Common.first_day();
    for days in [0, 1] {
        assert!(matches!(
            usd_coarse.accrue(eur, five, first, days, HALF_UP),
            Err(AccrualRejection::UnitMismatch(_))
        ));
        assert!(matches!(
            InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(CurrencyCode::USD)
                .accrue(eur, five, first, days, HALF_UP),
            Err(AccrualRejection::UnitMismatch(_))
        ));
        assert!(matches!(
            InterestAccrual::<AnyCurrency, AtScale<6>>::zero(CurrencyCode::USD)
                .accrue(eur, five, first, days, HALF_UP),
            Err(AccrualRejection::UnitMismatch(_))
        ));
    }
}

// ------------------------------------------------------------- posting delta

fn vector_two() -> InterestAccrual<Usd, SubUnitScale<4>> {
    let v = &USD_VECTORS[1];
    InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd)
        .accrue(
            Cents::from_minor(v.balance),
            rate(v.percent, v.day_count),
            v.year.first_day(),
            v.days,
            v.rounding,
        )
        .unwrap()
}

#[test]
fn the_posting_delta_against_what_was_posted() -> TestResult {
    let accrual = vector_two();
    assert_eq!(accrual.amount().number().to_string(), "9.863010");
    let delta = |posted| accrual.posting_delta(Cents::from_minor(posted), HALF_UP);
    assert_eq!(delta(0)?, PostingDelta::Accrue(Cents::from_minor(986)));
    assert_eq!(delta(900)?, PostingDelta::Accrue(Cents::from_minor(86)));
    assert_eq!(delta(986)?, PostingDelta::None);
    assert_eq!(delta(1000)?, PostingDelta::Reverse(Cents::from_minor(14)));

    let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
    assert_eq!(
        zero.posting_delta(Cents::zero(), HALF_UP)?,
        PostingDelta::None
    );

    let any = InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(CurrencyCode::USD);
    assert!(matches!(
        any.posting_delta(AnyMoney::of_minor(CurrencyCode::Eur, 0), HALF_UP),
        Err(QuantityRejection::UnitMismatch(_))
    ));

    let btc = InterestAccrual::<Btc, SubUnitScale<4>>::zero(Btc).accrue(
        Money::<Btc>::from_minor(1_000_000),
        rate("5", Actual365Fixed),
        Common.first_day(),
        365,
        HALF_UP,
    )?;
    assert_eq!(
        btc.posting_delta(Money::<Btc>::zero(), HALF_UP)?,
        PostingDelta::Accrue(Money::<Btc>::from_minor(50_000))
    );
    Ok(())
}

// -------------------------------------------------------------------- other

#[test]
fn nothing_to_accrue_changes_nothing() {
    let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
    let balance = Cents::from_minor(100_000);
    let twelve = rate("12", Actual365Fixed);
    let big = Cents::from_minor(u128::MAX);
    let first = Common.first_day();
    assert!(zero.is_zero());
    for accrual in [
        zero.accrue(balance, twelve, first, 0, HALF_UP).unwrap(),
        zero.accrue(Cents::zero(), twelve, first, 30, HALF_UP)
            .unwrap(),
        zero.accrue(
            balance,
            AnnualRate::zero(Actual365Fixed),
            first,
            30,
            HALF_UP,
        )
        .unwrap(),
        zero.accrue(
            big,
            AnnualRate::zero(Actual365Fixed),
            first,
            u32::MAX,
            HALF_UP,
        )
        .unwrap(),
        zero.accrue(balance, rate("12", ActualActualIsda), first, 0, HALF_UP)
            .unwrap(),
        zero.accrue(
            balance,
            rate("12", ActualActualIsda),
            day(2027, 365),
            0,
            HALF_UP,
        )
        .unwrap(),
    ] {
        assert_eq!(accrual, zero);
        assert!(accrual.is_zero());
    }
}

#[test]
fn accruals_add() {
    let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
    let one_day = |year: Year, day_count| {
        zero.accrue(
            Cents::from_minor(100_000),
            rate("12", day_count),
            year.first_day(),
            1,
            HALF_UP,
        )
        .unwrap()
    };
    let sum = one_day(Common, ActualActualIsda)
        .checked_add(one_day(Leap, ActualActualIsda))
        .unwrap();
    assert_eq!(sum.amount().number().to_string(), "0.656636");

    let usd = InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(CurrencyCode::USD);
    let eur = InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(CurrencyCode::Eur);
    assert!(matches!(
        usd.checked_add(eur),
        Err(QuantityRejection::UnitMismatch(_))
    ));
}

#[test]
fn an_overflow_is_a_rejection() {
    let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
    assert!(matches!(
        zero.accrue(
            Cents::from_minor(u128::MAX),
            rate("100", Actual365Fixed),
            Common.first_day(),
            1,
            HALF_UP
        ),
        Err(AccrualRejection::Overflow(_))
    ));
    // The day is computed before it is multiplied by the days, so a balance
    // whose day does not fit is rejected even for no days.
    assert!(matches!(
        zero.accrue(
            Cents::from_minor(u128::MAX),
            rate("12", Actual365Fixed),
            Common.first_day(),
            0,
            HALF_UP
        ),
        Err(AccrualRejection::Overflow(_))
    ));
}

#[test]
fn the_year_length_of_a_calendar_year() {
    // A year has a day 366 exactly when it is a leap year.
    for (year, leap) in [
        (1900, false),
        (2000, true),
        (2024, true),
        (2026, false),
        (2028, true),
        (2100, false),
    ] {
        assert!(Day::new(year, 365).is_ok(), "{year}");
        assert_eq!(Day::new(year, 366).is_ok(), leap, "{year}");
        assert_eq!(Day::from_ymd(year, 2, 29).is_ok(), leap, "{year}");
        assert!(Day::new(year, 367).is_err(), "{year}");
    }
}

#[test]
fn a_day_is_a_day_that_exists() -> TestResult {
    assert!(Day::new(2027, 0).is_err());
    let first = Day::new(2027, 1)?;
    assert_eq!((first.year(), first.ordinal()), (2027, 1));
    assert_eq!(first, Day::from_ymd(2027, 1, 1)?);

    // The day of the year of a month and a day, in a common and a leap year.
    for (month, day_of_month, common, leap) in [
        (1, 31, 31, 31),
        (2, 1, 32, 32),
        (2, 28, 59, 59),
        (3, 1, 60, 61),
        (4, 30, 120, 121),
        (5, 31, 151, 152),
        (6, 30, 181, 182),
        (7, 31, 212, 213),
        (8, 31, 243, 244),
        (9, 30, 273, 274),
        (10, 31, 304, 305),
        (11, 30, 334, 335),
        (12, 31, 365, 366),
    ] {
        assert_eq!(
            Day::from_ymd(2027, month, day_of_month)?.ordinal(),
            common,
            "{month}"
        );
        assert_eq!(
            Day::from_ymd(2028, month, day_of_month)?.ordinal(),
            leap,
            "{month}"
        );
    }
    assert_eq!(Day::from_ymd(2028, 2, 29)?.ordinal(), 60);

    for (year, month, day_of_month) in [
        (2027, 2, 29),
        (2028, 2, 30),
        (2027, 0, 1),
        (2027, 13, 1),
        (2027, 1, 0),
        (2027, 1, 32),
        (2027, 4, 31),
        (2027, 6, 31),
        (2027, 9, 31),
        (2027, 11, 31),
    ] {
        assert!(
            Day::from_ymd(year, month, day_of_month).is_err(),
            "{year}-{month}-{day_of_month}"
        );
    }

    // Days are in calendar order.
    assert!(Day::from_ymd(2027, 12, 31)? < Day::from_ymd(2028, 1, 1)?);
    assert!(Day::from_ymd(2028, 2, 29)? < Day::from_ymd(2028, 3, 1)?);
    Ok(())
}

#[test]
fn the_currency_of_an_accrual_is_the_currency_of_its_total() {
    let accrual = vector_two();
    assert_eq!(accrual.amount().unit().minor_scale(), 2);
}

#[cfg(feature = "serde")]
mod wire {
    use super::*;
    use serde_json::json;

    fn vector_two_in<Sc: AccrualScale>(
        zero: InterestAccrual<AnyCurrency, Sc>,
    ) -> InterestAccrual<AnyCurrency, Sc> {
        let v = &USD_VECTORS[1];
        zero.accrue(
            any_usd(v.balance),
            rate(v.percent, v.day_count),
            v.year.first_day(),
            v.days,
            v.rounding,
        )
        .unwrap()
    }

    #[test]
    fn a_fixed_accrual_is_its_money() -> TestResult {
        let usd = CurrencyCode::USD;
        let expected = json!({"number": "9.863010", "unit": "USD"});
        let sub = vector_two_in(InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(usd));
        let at = vector_two_in(InterestAccrual::<AnyCurrency, AtScale<6>>::zero(usd));
        assert_eq!(serde_json::to_value(sub)?, expected);
        assert_eq!(serde_json::to_value(at)?, expected);
        assert_eq!(
            serde_json::from_value::<InterestAccrual<AnyCurrency, SubUnitScale<4>>>(
                expected.clone()
            )?,
            sub
        );
        assert_eq!(
            serde_json::from_value::<InterestAccrual<AnyCurrency, AtScale<6>>>(expected.clone())?,
            at
        );

        let static_usd = vector_two();
        assert_eq!(serde_json::to_value(static_usd)?, expected);

        let widened = json!({"number": "9.86", "unit": "USD"});
        let read: InterestAccrual<AnyCurrency, SubUnitScale<4>> =
            serde_json::from_value(widened.clone())?;
        assert_eq!(read.amount().number().to_string(), "9.860000");
        let read: InterestAccrual<AnyCurrency, AtScale<6>> = serde_json::from_value(widened)?;
        assert_eq!(read.amount().number().to_string(), "9.860000");

        let too_fine = json!({"number": "9.8630101", "unit": "USD"});
        assert!(
            serde_json::from_value::<InterestAccrual<AnyCurrency, SubUnitScale<4>>>(
                too_fine.clone()
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<InterestAccrual<AnyCurrency, AtScale<6>>>(too_fine).is_err()
        );

        let btc = InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(CurrencyCode::BTC).accrue(
            AnyMoney::of_minor(CurrencyCode::BTC, 100_000_000),
            rate("5", Actual365Fixed),
            Common.first_day(),
            1,
            HALF_UP,
        )?;
        assert_eq!(
            serde_json::to_value(btc)?,
            json!({"number": "0.000136986301", "unit": "BTC"})
        );
        Ok(())
    }

    #[test]
    fn a_floating_accrual_keeps_the_scale_of_its_text() -> TestResult {
        let zero = InterestAccrual::<AnyCurrency, AnyScale>::zero_in(
            CurrencyCode::USD,
            AnyScale::try_new(6)?,
        );
        let total = vector_two_in(zero);
        let value = serde_json::to_value(total)?;
        assert_eq!(value, json!({"number": "9.863010", "unit": "USD"}));
        let read: InterestAccrual<AnyCurrency, AnyScale> = serde_json::from_value(value)?;
        assert_eq!(read, total);
        let v1 = &USD_VECTORS[0];
        let day = |a: InterestAccrual<AnyCurrency, AnyScale>| {
            a.accrue(
                any_usd(v1.balance),
                rate(v1.percent, v1.day_count),
                v1.year.first_day(),
                v1.days,
                v1.rounding,
            )
            .unwrap()
            .amount()
            .number()
            .to_string()
        };
        assert_eq!(day(read), "10.191777");

        let short: InterestAccrual<AnyCurrency, AnyScale> =
            serde_json::from_value(json!({"number": "9.86", "unit": "USD"}))?;
        assert_eq!(day(short), "10.19");
        Ok(())
    }

    #[test]
    fn the_day_count_wire_forms() -> TestResult {
        assert_eq!(
            serde_json::to_value(ActualActualIsda)?,
            json!("actual_actual_isda")
        );
        assert_eq!(
            serde_json::from_value::<DayCount>(json!("actual_actual_isda"))?,
            ActualActualIsda
        );
        let r = rate("5.25", ActualActualIsda);
        let value = serde_json::to_value(r)?;
        assert_eq!(
            value,
            json!({"percent": "5.25", "day_count": "actual_actual_isda"})
        );
        assert_eq!(serde_json::from_value::<AnnualRate>(value)?, r);
        assert!(serde_json::from_value::<DayCount>(json!("actual_366")).is_err());
        assert!(serde_json::from_value::<DayCount>(json!("actual_actual")).is_err());
        Ok(())
    }
}

#[cfg(feature = "json-schema")]
mod schema {
    use super::*;
    use cala_units::FixedPoint;
    use schemars::schema_for;

    #[test]
    fn the_schema_of_an_accrual_is_the_schema_of_its_money() {
        assert_eq!(
            schema_for!(InterestAccrual<AnyCurrency, AtScale<6>>),
            schema_for!(Money<AnyCurrency, FixedPoint<AtScale<6>>>)
        );
        assert_eq!(
            schema_for!(InterestAccrual<AnyCurrency, SubUnitScale<4>>),
            schema_for!(Money<AnyCurrency, FixedPoint<SubUnitScale<4>>>)
        );
        assert_eq!(
            schema_for!(InterestAccrual<AnyCurrency, AnyScale>),
            schema_for!(Money<AnyCurrency, FixedPoint<AnyScale>>)
        );
        let day = schema_for!(DayCount);
        assert_eq!(
            day.get("enum").and_then(|e| e.as_array()).map(Vec::len),
            Some(3)
        );
    }
}
