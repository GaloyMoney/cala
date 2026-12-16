//! Interest: exact simple interest under a day count, and an accrual that
//! rounds each day at a scale the caller chooses (`AtScale`, `SubUnitScale` or
//! `AnyScale`), with its total rounded to minor units and compared with what
//! was posted.

use cala_units::{
    AccrualRejection, AccrualScale, AnnualRate, AnyCurrency, AnyScale, AtScale, Currency,
    CurrencyCode, DayCount, Decimal, InterestAccrual, Money, Percent, PostingDelta, Quantity,
    QuantityRejection, Rounding, SubUnitScale, YearLength,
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

struct Vector {
    balance: u128,
    percent: &'static str,
    day_count: DayCount,
    year: YearLength,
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
    year: YearLength,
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

use DayCount::{Actual360, Actual365Fixed, ActualActual};
use YearLength::{Common, Leap};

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
        ActualActual,
        Leap,
        1,
        HALF_UP,
        "0.327869",
        33,
    ),
    v(
        100_000,
        "12",
        ActualActual,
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
                vector.days,
                vector.year,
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
                days,
                Common,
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
            v.days,
            v.year,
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
    let december = zero
        .accrue(
            Cents::from_minor(100_000),
            rate("12", ActualActual),
            1,
            Common,
            HALF_UP,
        )
        .unwrap();
    assert_eq!(day_of(zero, &USD_VECTORS[3]), "0.328767");
    let january = december
        .accrue(
            Cents::from_minor(100_000),
            rate("12", ActualActual),
            1,
            Leap,
            HALF_UP,
        )
        .unwrap();
    assert_eq!(january.amount().number().to_string(), "0.656636");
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
                days,
                Common,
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
        let r = rate(percent, Actual365Fixed);
        let zero = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd);
        let run = zero.accrue(balance, r, 30, Common, HALF_UP).unwrap();
        let mut each = zero;
        for _ in 0..30 {
            each = each.accrue(balance, r, 1, Common, HALF_UP).unwrap();
        }
        assert_eq!(run, each);
    }
}

#[test]
fn a_run_is_not_rounded_once() {
    // One dollar at 10 percent for a year is ten cents, but a day is 0.027
    // cents and rounds to nothing at the cent.
    let dollar = Cents::from_minor(100);
    let ten = rate("10", Actual365Fixed);
    let accrual = InterestAccrual::<Usd, SubUnitScale<0>>::zero(Usd)
        .accrue(dollar, ten, 365, Common, HALF_UP)
        .unwrap();
    assert!(accrual.is_zero());
    assert_eq!(accrual.amount().number().to_string(), "0.00");
    let once: Cents = dollar
        .simple_interest(ten, 365, Common)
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
            vector.days,
            vector.year,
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
            1,
            Common,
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
            coarse.accrue(btc, five, days, Common, HALF_UP),
            Err(AccrualRejection::ScaleTooCoarse(_))
        ));
    }
    assert!(matches!(
        InterestAccrual::<Usd, AtScale<1>>::zero(Usd).accrue(
            Cents::from_minor(1),
            five,
            1,
            Common,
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
            v.days,
            v.year,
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
        1,
        Common,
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
            1,
            Common,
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
    for days in [0, 1] {
        assert!(matches!(
            usd_coarse.accrue(eur, five, days, Common, HALF_UP),
            Err(AccrualRejection::UnitMismatch(_))
        ));
        assert!(matches!(
            InterestAccrual::<AnyCurrency, SubUnitScale<4>>::zero(CurrencyCode::USD)
                .accrue(eur, five, days, Common, HALF_UP),
            Err(AccrualRejection::UnitMismatch(_))
        ));
        assert!(matches!(
            InterestAccrual::<AnyCurrency, AtScale<6>>::zero(CurrencyCode::USD)
                .accrue(eur, five, days, Common, HALF_UP),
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
            v.days,
            v.year,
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
        365,
        Common,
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
    assert!(zero.is_zero());
    for accrual in [
        zero.accrue(balance, twelve, 0, Common, HALF_UP).unwrap(),
        zero.accrue(Cents::zero(), twelve, 30, Common, HALF_UP)
            .unwrap(),
        zero.accrue(
            balance,
            AnnualRate::zero(Actual365Fixed),
            30,
            Common,
            HALF_UP,
        )
        .unwrap(),
        zero.accrue(
            big,
            AnnualRate::zero(Actual365Fixed),
            u32::MAX,
            Common,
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
    let day = |year, day_count| {
        zero.accrue(
            Cents::from_minor(100_000),
            rate("12", day_count),
            1,
            year,
            HALF_UP,
        )
        .unwrap()
    };
    let sum = day(Common, ActualActual)
        .checked_add(day(Leap, ActualActual))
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
            1,
            Common,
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
            0,
            Common,
            HALF_UP
        ),
        Err(AccrualRejection::Overflow(_))
    ));
}

#[test]
fn the_year_length_of_a_calendar_year() {
    for (year, expected) in [
        (1900, Common),
        (2000, Leap),
        (2024, Leap),
        (2026, Common),
        (2028, Leap),
        (2100, Common),
    ] {
        assert_eq!(YearLength::of_year(year), expected, "{year}");
    }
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
            v.days,
            v.year,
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
            1,
            Common,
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
                v1.days,
                v1.year,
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
        assert_eq!(serde_json::to_value(ActualActual)?, json!("actual_actual"));
        assert_eq!(
            serde_json::from_value::<DayCount>(json!("actual_actual"))?,
            ActualActual
        );
        let r = rate("5.25", ActualActual);
        let value = serde_json::to_value(r)?;
        assert_eq!(
            value,
            json!({"percent": "5.25", "day_count": "actual_actual"})
        );
        assert_eq!(serde_json::from_value::<AnnualRate>(value)?, r);
        assert!(serde_json::from_value::<DayCount>(json!("actual_366")).is_err());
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
