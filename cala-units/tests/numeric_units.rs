//! Numeric units and the quantity algebra, from outside the crate: units
//! declared here with `define_unit!`, a currency declared here with
//! `define_currency!`, and the rule that a numeric quantity stands wherever a
//! pure number may (80 % is 0.8).

use cala_units::{
    BasisPoints, CurrencyCode, DecimalAt, DivRejection, Money, Per, Percent, Quantity,
    QuantityDivRejection, Rational, Unsigned,
    currencies::{Btc, Usd},
    define_currency,
};

cala_units::define_unit! {
    /// A loan-to-value, in percent.
    pub struct LtvPercent;
    name = "ltv_percent";
    per_one = 100;
}

cala_units::define_unit! {
    /// A fee rate, in percent.
    pub struct FeePercent;
    name = "fee_percent";
    per_one = 100;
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
