//! Numeric units and the quantity algebra, from outside the crate: units
//! declared here with `define_unit!`, a currency declared here with
//! `define_currency!`, and the rule that a numeric quantity stands wherever a
//! pure number may (80 % is 0.8).

use cala_units::{
    AnnualRate, AnnualRateRejection, AnyScale, AtScale, BasisPoints, CurrencyCode, Day, DayCount,
    DecimalAt, DivRejection, FixedPoint, Money, NamedUnit, NotNumeric, NumericUnit, Per, Percent,
    Quantity, QuantityDivRejection, Rational, RescaleRejection, Rounding, Scale, Share, Sign,
    StaticCurrency, StaticUnit, SubUnitScale, Unit, Unsigned,
    currencies::{Btc, Usd},
    dec, define_currency, qty, sdec,
};

cala_units::define_unit! {
    /// A loan-to-value, in percent, recorded to 12 places.
    pub struct LtvPercent;
    name = "ltv_percent";
    per_one = 100;
    scale = 12;
}

cala_units::define_unit! {
    /// An effective rate, in percent, recorded to 4 places.
    #[allow(dead_code)]
    pub struct EffectivePercent;
    name = "effective_percent";
    per_one = 100;
    scale = 4;
}

cala_units::define_unit! {
    /// Pieces, at any scale: not a number.
    pub struct Pieces;
    name = "pieces";
    scale = any;
}

cala_units::define_unit! {
    /// A fee rate, in percent, at any scale.
    pub struct FeePercent;
    name = "fee_percent";
    per_one = 100;
    scale = any;
}

cala_units::define_unit! {
    /// Whole days: not a number.
    pub struct Days;
    name = "days";
    scale = 0;
}

define_currency!(Mxn, CurrencyCode::Mxn, 2);

fn ratio(num: u128, den: u128) -> Rational {
    Rational::try_new(num, den).unwrap()
}

// ------------------------------------------------------------- division

#[test]
fn money_divided_by_a_numeric_quantity_keeps_the_currency() {
    let amount = Money::<Usd>::from_minor(1_000); // $10.00
    let fee_rate = ratio(5, 2).of(FeePercent); // 2.5 %
    let back: Money<Usd, Rational> = amount.checked_div(fee_rate).unwrap();
    assert_eq!(back.number(), ratio(400, 1));
    assert_eq!(back.unit(), Usd);
}

#[test]
fn a_numeric_divisor_never_cancels() {
    // 50 % / 50 % is 100 %, not the pure number 1.
    let half = ratio(50, 1).of(Percent);
    let q: Quantity<Percent, Rational> = half.checked_div(half).unwrap();
    assert_eq!(q.number(), ratio(100, 1));
    // The pure ratio is one call away.
    assert_eq!(q.try_into_ratio().unwrap(), ratio(1, 1));
    // Across tags, the left unit is kept.
    let ltv = ratio(80, 1).of(LtvPercent);
    let limit = ratio(160, 1).of(LtvPercent);
    let util: Quantity<LtvPercent, Rational> = ltv.checked_div(limit).unwrap();
    assert_eq!(util.number(), ratio(50, 1));
    let by_bp: Quantity<LtvPercent, Rational> =
        ltv.checked_div(ratio(5_000, 1).of(BasisPoints)).unwrap();
    assert_eq!(by_bp.number(), ratio(160, 1));
}

#[test]
fn a_numeric_divisor_of_zero_is_division_by_zero() {
    let amount = Money::<Usd>::from_minor(1_000);
    let zero = ratio(0, 1).of(Percent);
    assert!(matches!(
        amount.checked_div(zero),
        Err(DivRejection::DivisionByZero(_))
    ));
}

#[test]
fn a_non_numeric_divisor_only_divides_its_own_unit_and_cancels() {
    let thirty: Quantity<Days> = Quantity::new(DecimalAt::from_unscaled(30), Days);
    let ten: Quantity<Days> = Quantity::new(DecimalAt::from_unscaled(10), Days);
    let n: Rational<Unsigned> = thirty.checked_div(ten).unwrap();
    assert_eq!(n, ratio(3, 1));
    // A compound unit and a currency declared outside the crate, too.
    let rate = ratio(65_000, 1).of(Per(Usd, Btc));
    let r: Rational = rate
        .checked_div(ratio(13_000, 1).of(Per(Usd, Btc)))
        .unwrap();
    assert_eq!(r, ratio(5, 1));
    let pesos = Money::<Mxn>::from_minor(300);
    let p: Rational = pesos.checked_div(Money::<Mxn>::from_minor(100)).unwrap();
    assert_eq!(p, ratio(3, 1));
    let pct: Money<Mxn, Rational> = pesos.checked_div(ratio(50, 1).of(Percent)).unwrap();
    assert_eq!(pct.number(), ratio(6, 1));
    // A runtime mismatch is still `UnitMismatch`.
    let usd = Money::<cala_units::AnyCurrency>::of_minor(CurrencyCode::Usd, 100);
    let eur = Money::<cala_units::AnyCurrency>::of_minor(CurrencyCode::Eur, 100);
    assert!(matches!(
        usd.checked_div(eur),
        Err(QuantityDivRejection::UnitMismatch(_))
    ));
}

// ------------------------------------------------- the number-side algebra

#[test]
fn money_times_a_numeric_quantity_is_exact_money() {
    let amount = Money::<Usd>::from_minor(1_000); // $10.00
    let fee_rate = ratio(2, 1).of(FeePercent); // 2 %
    let fee: Money<Usd, Rational> = amount.checked_mul(fee_rate).unwrap();
    assert_eq!(fee.number(), ratio(1, 5)); // $0.20
    // And back.
    let back: Money<Usd, Rational> = fee.checked_div(fee_rate).unwrap();
    assert_eq!(back.number(), ratio(10, 1));
    // A numeric quantity times a numeric quantity keeps the left unit.
    let ltv = ratio(80, 1).of(LtvPercent);
    let scaled: Quantity<LtvPercent, Rational> = ltv.checked_mul(fee_rate).unwrap();
    assert_eq!(scaled.number(), ratio(8, 5)); // 1.6 %
}

#[test]
fn a_plain_number_takes_a_numeric_value() {
    let spread = ratio(1, 2).of(Percent); // 0.5 %
    let one_plus: Rational = Rational::from(1u64).checked_add(spread).unwrap();
    assert_eq!(one_plus, ratio(201, 200));
    let less: Rational = Rational::<Unsigned>::from(1u64)
        .checked_sub(spread)
        .unwrap();
    assert_eq!(less, ratio(199, 200));
    let times: Rational = Rational::from(10u64).checked_mul(spread).unwrap();
    assert_eq!(times, ratio(1, 20));
    let over: Rational = Rational::from(1u64).checked_div(spread).unwrap();
    assert_eq!(over, ratio(200, 1));
    // A decimal too.
    let d: Rational = DecimalAt::<2>::from_unscaled(100)
        .checked_add(spread)
        .unwrap();
    assert_eq!(d, ratio(201, 200));
}

#[test]
fn numeric_units_convert_to_and_from_a_ratio() {
    let ltv = ratio(80, 1).of(LtvPercent);
    assert_eq!(ltv.try_into_ratio().unwrap(), ratio(4, 5));
    let bp: Quantity<BasisPoints, Rational> = ltv.try_with_unit::<BasisPoints>().unwrap();
    assert_eq!(bp.number(), ratio(8_000, 1));
    let util = ratio(4, 5).try_with_unit::<LtvPercent>().unwrap();
    assert_eq!(util, ltv);
    // Rounded to the unit's natural scale, 12 places of the percent.
    let rounded: Quantity<LtvPercent> = ratio(2, 3)
        .try_with_unit::<LtvPercent>()
        .unwrap()
        .round(Rounding::TowardZero)
        .unwrap();
    assert_eq!(rounded.number().to_string(), "66.666666666666");
    // A finer scale relative to the natural one.
    let finer: Quantity<LtvPercent, FixedPoint<SubUnitScale<4>>> = ratio(2, 3)
        .try_with_unit::<LtvPercent>()
        .unwrap()
        .round(Rounding::TowardZero)
        .unwrap();
    assert_eq!(finer.number().to_string(), "66.6666666666666666");
}

#[test]
fn a_numeric_quantity_in_zero_to_one_is_a_share() {
    let fee_rate = ratio(2, 1).of(FeePercent);
    let share = Share::try_from(fee_rate).unwrap();
    assert_eq!((share.num(), share.den()), (1, 50));
    assert!(Share::try_from(ratio(150, 1).of(Percent)).is_err());
}

#[test]
fn a_rate_in_any_numeric_unit_is_an_annual_rate() {
    let bp = Quantity::new("500".parse().unwrap(), BasisPoints);
    let from_bp = AnnualRate::from_rate(bp, DayCount::Actual360).unwrap();
    let pct = Quantity::new("5".parse().unwrap(), Percent);
    let from_pct = AnnualRate::from_percent(pct, DayCount::Actual360).unwrap();
    assert_eq!(from_bp, from_pct);
    let new_year = Day::new(2027, 1).unwrap();
    assert_eq!(from_bp.factor(new_year, 360).unwrap(), ratio(1, 20));
    // A value that is no decimal percent is refused, not rounded.
    let third = Quantity::new("1".parse().unwrap(), Thirds);
    assert!(matches!(
        AnnualRate::from_rate(third, DayCount::Actual360),
        Err(AnnualRateRejection::Inexact(_))
    ));
}

cala_units::define_unit! {
    /// Thirds: a numeric unit whose values are rarely decimal percents.
    pub struct Thirds;
    name = "thirds";
    per_one = 3;
    scale = any;
}

#[test]
fn a_calculation_chains_across_numeric_units() {
    let annual = ratio(5, 1).of(Percent);
    let fee_rate = ratio(2, 1).of(FeePercent);
    let factor = ratio(1, 2);
    let effective: Quantity<EffectivePercent> = (annual.calc().ratio() + fee_rate.calc() * factor)
        .with_unit::<EffectivePercent>()
        .round(Rounding::HalfAwayFromZero)
        .done()
        .unwrap();
    assert_eq!(effective.number().to_string(), "6.0000");
}

// ----------------------------------------------------------- declaration

fn same<T>(_: core::marker::PhantomData<T>, _: core::marker::PhantomData<T>) {}

#[test]
fn define_unit_sets_the_associated_types() {
    use core::marker::PhantomData as P;
    same(
        P::<<LtvPercent as Unit>::Numeric>,
        P::<cala_units::PerOne<100>>,
    );
    same(P::<<LtvPercent as Unit>::NaturalScale>, P::<AtScale<12>>);
    same(P::<<Days as Unit>::Numeric>, P::<NotNumeric>);
    same(P::<<Days as Unit>::NaturalScale>, P::<AtScale<0>>);
    // per_one × scale: LtvPercent present × 12, Days absent × 0, Percent
    // present × any, Pieces absent × any.
    same(
        P::<<Percent as Unit>::Numeric>,
        P::<cala_units::PerOne<100>>,
    );
    same(P::<<Percent as Unit>::NaturalScale>, P::<AnyScale>);
    same(P::<<Pieces as Unit>::Numeric>, P::<NotNumeric>);
    same(P::<<Pieces as Unit>::NaturalScale>, P::<AnyScale>);
    same(P::<<FeePercent as Unit>::NaturalScale>, P::<AnyScale>);
    assert_eq!(<LtvPercent as NumericUnit>::PER_ONE, 100);
    assert_eq!(<LtvPercent as NamedUnit>::NAME, "ltv_percent");
    assert_eq!(<Days as StaticUnit>::INSTANCE, Days);
}

fn code_of<C: StaticCurrency>() -> (CurrencyCode, i8) {
    (C::CODE, C::MINOR_SCALE)
}

#[test]
fn static_currency_code_is_unchanged() {
    assert_eq!(code_of::<Usd>(), (CurrencyCode::Usd, 2));
    assert_eq!(code_of::<Mxn>(), (CurrencyCode::Mxn, 2));
    assert_eq!(Usd::instance(), Usd);
}

// ----------------------------------------------------------------- serde

#[cfg(feature = "serde")]
#[test]
fn a_named_unit_is_stored_as_its_name() {
    use serde_json::json;
    let ltv: Quantity<LtvPercent> = ratio(2, 3)
        .try_with_unit::<LtvPercent>()
        .unwrap()
        .round(Rounding::TowardZero)
        .unwrap();
    let value = serde_json::to_value(ltv).unwrap();
    assert_eq!(
        value,
        json!({"number": "66.666666666666", "unit": "ltv_percent"})
    );
    assert_eq!(
        serde_json::from_value::<Quantity<LtvPercent>>(value).unwrap(),
        ltv
    );
    assert!(
        serde_json::from_value::<Quantity<LtvPercent>>(
            json!({"number": "66.6", "unit": "fee_percent"})
        )
        .is_err()
    );
    // A unit that is not numeric has the same form.
    let days: Quantity<Days> =
        serde_json::from_value(json!({"number": "30", "unit": "days"})).unwrap();
    assert_eq!(days.number(), DecimalAt::from_unscaled(30));
    assert_eq!(
        serde_json::to_value(days).unwrap(),
        json!({"number": "30", "unit": "days"})
    );
    assert!(
        serde_json::from_value::<Quantity<Days>>(json!({"number": "30.5", "unit": "days"}))
            .is_err()
    );
}

#[cfg(feature = "serde")]
#[test]
fn money_is_a_number_and_a_unit() {
    use serde_json::json;
    let amount = Money::<Usd>::from_minor(150);
    let value = serde_json::to_value(amount).unwrap();
    assert_eq!(value, json!({"number": "1.50", "unit": "USD"}));
    assert_eq!(serde_json::from_value::<Money<Usd>>(value).unwrap(), amount);
}

// ------------------------------------------------- the value as a decimal

cala_units::define_unit! {
    /// Twelfths: a numeric unit whose `per_one` is not a power of ten.
    pub struct Twelfths;
    name = "twelfths";
    per_one = 12;
    scale = any;
}

/// The stored count and the scale of a decimal.
fn count_at<Sc: Scale, S: Sign>(value: FixedPoint<Sc, S>) -> (u128, i8) {
    (value.unscaled(), value.scale())
}

#[test]
fn the_value_of_a_numeric_quantity_is_one_call() {
    // `number()` is the count of the unit; `value_at` is the value.
    let rate = qty!(25, Percent);
    assert_eq!(rate.number(), dec!(25));
    assert_eq!(count_at(rate.value_at::<2>().unwrap()), (25, 2)); // 0.25
    // The scale may come from where the value goes.
    let stored: DecimalAt<4> = rate.value_at().unwrap();
    assert_eq!(stored, DecimalAt::from_unscaled(2_500)); // 0.2500
    // Exact or rejected: 0.25 has no form at one place.
    assert!(matches!(
        rate.value_at::<1>(),
        Err(RescaleRejection::Inexact(_))
    ));

    // Any numeric unit, any stored scale, either sign.
    let basis_points = qty!(125, BasisPoints);
    assert_eq!(count_at(basis_points.value_at::<4>().unwrap()), (125, 4)); // 0.0125
    let fine = qty!(12.5, Percent);
    assert_eq!(count_at(fine.value_at::<3>().unwrap()), (125, 3)); // 0.125
    let ltv: Quantity<LtvPercent> = qty!(66.666666666666, LtvPercent);
    assert_eq!(
        count_at(ltv.value_at::<14>().unwrap()),
        (66_666_666_666_666, 14)
    );
    assert!(ltv.value_at::<2>().is_err());
    let drop = Quantity::new(sdec!(-1.5), Percent).value_at::<3>().unwrap();
    assert!(drop.is_negative());
    assert_eq!(count_at(drop), (15, 3)); // -0.015

    // A quantity held as a ratio.
    let quarter = ratio(1, 4).try_with_unit::<Percent>().unwrap();
    assert_eq!(quarter.number(), ratio(25, 1));
    assert_eq!(count_at(quarter.value_at::<2>().unwrap()), (25, 2));
    assert!(matches!(
        ratio(1, 3).of(Percent).value_at::<6>(),
        Err(RescaleRejection::Inexact(_))
    ));
}

#[test]
fn the_value_divides_by_any_per_one() {
    // 3 twelfths is 0.25; 1 twelfth has no decimal form.
    assert_eq!(
        count_at(qty!(3, Twelfths).value_at::<2>().unwrap()),
        (25, 2)
    );
    assert!(matches!(
        qty!(1, Twelfths).value_at::<38>(),
        Err(RescaleRejection::Inexact(_))
    ));
}

#[test]
fn the_value_at_a_run_time_scale_and_in_a_calculation() {
    let rate = qty!(25, Percent);
    let two = AnyScale::try_new(2).unwrap();
    assert_eq!(count_at(rate.value_to(two).unwrap()), (25, 2));
    assert!(rate.value_to(AnyScale::try_new(1).unwrap()).is_err());

    let in_calc: DecimalAt<2> = rate.calc().value_at::<2>().done().unwrap();
    assert_eq!(count_at(in_calc), (25, 2));
    assert_eq!(count_at(rate.calc().value_to(two).done().unwrap()), (25, 2));
}

#[test]
fn a_value_that_does_not_fit_overflows() {
    // The largest count, in percent, has 37 whole digits: 38 places do not
    // fit.
    let huge = Quantity::new(DecimalAt::<0>::from_unscaled(u128::MAX), Percent);
    assert!(matches!(
        huge.value_at::<38>(),
        Err(RescaleRejection::Overflow(_))
    ));
}
