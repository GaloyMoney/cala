//! Calculations written as the formula they implement: each case is one from
//! an application, in its natural form, checked against the same number
//! computed step by step.

use cala_units::{
    CalcError, Currency, CurrencyCode, Decimal, DecimalAt, Money, Operand, Per, Percent, Quantity,
    Rate, Rational, Rounding, Share, Unsigned,
    aliases::{AnyMinorUnits, Satoshis, UsdCents},
    currencies::{Btc, Usd},
    dec, qty,
};

cala_units::define_unit! {
    /// A loan-to-value, in percent, recorded to 12 places.
    pub struct LtvPercent;
    name = "ltv_percent";
    per_one = 100;
    scale = 12;
}

cala_units::define_unit! {
    /// A one-time fee, in percent.
    pub struct OneTimeFeePercent;
    name = "one_time_fee_percent";
    per_one = 100;
    scale = 17;
}

cala_units::define_unit! {
    /// An effective annual rate, in percent.
    pub struct EffectiveAnnualRatePercent;
    name = "effective_annual_rate_percent";
    per_one = 100;
    scale = 16;
}

cala_units::define_unit! {
    /// A spread, as a ratio.
    pub struct SpreadRatio;
    name = "spread_ratio";
    per_one = 1;
    scale = 12;
}

fn r(num: u128, den: u128) -> Rational {
    Rational::try_new(num, den).unwrap()
}

/// So much USD per BTC.
fn price(usd: u128) -> Rate<Usd, Btc> {
    r(usd, 1).of(Per(Usd, Btc))
}

// ------------------------------------------------------- amount and rate

#[test]
fn an_amount_times_a_rate_is_in_the_rate_quote() {
    let sats = Satoshis::from_minor(150_000_000);
    let usd: UsdCents = Rounding::TowardZero.round(sats * price(50_000)).unwrap();
    assert_eq!(usd, UsdCents::from_minor(7_500_000));
}

#[test]
fn an_amount_over_a_rate_is_in_the_rate_base() {
    let usd = UsdCents::from_minor(1_000_000);
    let sats: Satoshis = Rounding::TowardZero.round(usd / price(30_000)).unwrap();
    // 10 000 / 30 000 BTC, floored to the satoshi.
    assert_eq!(sats, Satoshis::from_minor(33_333_333));
    let named = usd
        .calc()
        .convert(price(30_000).inverse().unwrap())
        .round(Rounding::TowardZero);
    assert_eq!(named.done().unwrap(), sats);
}

#[test]
fn a_zero_rate_is_division_by_zero() {
    let usd = UsdCents::from_minor(100);
    let zero = r(0, 1).of(Per(Usd, Btc));
    assert!(matches!(
        (usd / zero).done(),
        Err(CalcError::DivisionByZero(_))
    ));
}

#[test]
fn a_number_over_a_rate_is_the_reciprocal_rate() {
    let per_usd: Rate<Btc, Usd> = (1 / price(50_000)).done().unwrap();
    assert_eq!(per_usd, r(1, 50_000).of(Per(Btc, Usd)));
    let scaled: Rate<Btc, Usd> = (r(5, 1) / price(50_000)).done().unwrap();
    assert_eq!(scaled, r(1, 10_000).of(Per(Btc, Usd)));
}

#[test]
fn a_run_time_currency_is_checked_against_the_rate() {
    let fiat = AnyMinorUnits::of_minor(CurrencyCode::USD, 1_000_000);
    let usd_per_btc = Quantity::new(r(50_000, 1), Per(CurrencyCode::USD, Btc));
    let sats: Satoshis = Rounding::TowardZero.round(fiat / usd_per_btc).unwrap();
    assert_eq!(sats, Satoshis::from_minor(20_000_000));

    let eur_per_btc = Quantity::new(r(50_000, 1), Per(CurrencyCode::Eur, Btc));
    assert!(matches!(
        Rounding::TowardZero.round::<Satoshis>(fiat / eur_per_btc),
        Err(CalcError::UnitMismatch(_))
    ));
    let back = Satoshis::from_minor(20_000_000);
    assert!((back * eur_per_btc).done().is_ok());
    let wrong_base = Quantity::new(r(1, 1), Per(Btc, CurrencyCode::Eur));
    assert!(matches!(
        (fiat * wrong_base).done(),
        Err(CalcError::UnitMismatch(_))
    ));
}

// A stored rate is a decimal: it is read from a feed, persisted and shown.
// It is the right-hand side of `*` and `/` as it is, with the result of the
// rational form.

#[test]
fn a_decimal_rate_converts_like_the_rational_one() {
    let stored: Rate<Usd, Btc, DecimalAt<2>> =
        Quantity::new(dec!(50_000.25, scale = 2), Per(Usd, Btc));
    let exact = stored.with_rational_number();
    let sats = Satoshis::from_minor(150_000_000);
    let usd = UsdCents::from_minor(1_000_000);

    assert_eq!(
        (sats * stored).done().unwrap(),
        (sats * exact).done().unwrap()
    );
    assert_eq!(
        (usd / stored).done().unwrap(),
        (usd / exact).done().unwrap()
    );
    let cents: UsdCents = Rounding::TowardZero.round(sats * stored).unwrap();
    assert_eq!(cents, UsdCents::from_minor(7_500_037));
    let back: Satoshis = Rounding::TowardZero.round(usd / stored).unwrap();
    assert_eq!(back, Satoshis::from_minor(19_999_900));

    // A scale known at run time, and as a step of a calculation.
    let run_time: Rate<Usd, Btc, Decimal> = Quantity::new(dec!(50_000.25), Per(Usd, Btc));
    assert_eq!(
        (sats * run_time).done().unwrap(),
        (sats * exact).done().unwrap()
    );
    let step: UsdCents = sats
        .calc()
        .mul(run_time)
        .round(Rounding::TowardZero)
        .done()
        .unwrap();
    assert_eq!(step, cents);
    let step: Satoshis = usd
        .calc()
        .div(stored)
        .round(Rounding::TowardZero)
        .done()
        .unwrap();
    assert_eq!(step, back);
    // The plain form.
    assert_eq!(
        usd.checked_div(stored).unwrap(),
        (usd / exact).done().unwrap()
    );
}

#[test]
fn a_decimal_rate_is_checked_like_the_rational_one() {
    let fiat = AnyMinorUnits::of_minor(CurrencyCode::USD, 1_000_000);
    let usd_per_btc: Rate<CurrencyCode, Btc, Decimal> =
        Quantity::new(dec!(50_000), Per(CurrencyCode::USD, Btc));
    let sats: Satoshis = Rounding::TowardZero.round(fiat / usd_per_btc).unwrap();
    assert_eq!(sats, Satoshis::from_minor(20_000_000));

    let eur_per_btc: Rate<CurrencyCode, Btc, Decimal> =
        Quantity::new(dec!(50_000), Per(CurrencyCode::Eur, Btc));
    assert!(matches!(
        Rounding::TowardZero.round::<Satoshis>(fiat / eur_per_btc),
        Err(CalcError::UnitMismatch(_))
    ));
    let wrong_base: Rate<Btc, CurrencyCode, Decimal> =
        Quantity::new(dec!(1), Per(Btc, CurrencyCode::Eur));
    assert!(matches!(
        (fiat * wrong_base).done(),
        Err(CalcError::UnitMismatch(_))
    ));

    let zero: Rate<Usd, Btc, DecimalAt<2>> = Quantity::new(dec!(0, scale = 2), Per(Usd, Btc));
    let usd = UsdCents::from_minor(100);
    assert!(matches!(
        (usd / zero).done(),
        Err(CalcError::DivisionByZero(_))
    ));
    assert!(
        (Satoshis::from_minor(1) * zero)
            .done()
            .unwrap()
            .number()
            .is_zero()
    );
}

// ----------------------------------------------------- integers on the left

#[test]
fn an_integer_on_the_left_starts_a_calculation() {
    let target = r(4, 5);
    assert_eq!((1 - target).done().unwrap(), r(1, 5));
    assert_eq!((1 / target).done().unwrap(), r(5, 4));
    assert_eq!((1 + target).done().unwrap(), r(9, 5));
    assert_eq!((2 * target).done().unwrap(), r(8, 5));
    assert_eq!((1 / (1 - target)).done().unwrap(), r(5, 1));
    assert!(matches!((1 - r(6, 5)).done(), Err(CalcError::Negative(_))));
    assert_eq!(
        (-1 + Rational::<cala_units::Signed>::from(3i64))
            .done()
            .unwrap(),
        2i64.into()
    );
    let ltv: Quantity<LtvPercent> = qty!(80, LtvPercent);
    assert_eq!((1 - ltv).done().unwrap(), r(1, 5));
    assert_eq!((1 / ltv).done().unwrap(), r(5, 4));
    assert_eq!(
        (1 - Share::try_from(r(1, 4)).unwrap()).done().unwrap(),
        r(3, 4)
    );
}

// ------------------------------------------- issue 1: liquidation payment

#[test]
fn the_liquidation_payment_reads_as_the_formula() {
    let outstanding = UsdCents::from_minor(6_000_000);
    let collateral = Satoshis::from_minor(100_000_000);
    let target = r(4, 5);
    let price = price(70_000);

    let repay: Satoshis = ((outstanding / price / (1 - target))
        .round_natural(Rounding::TowardZero)
        .saturating_sub(
            (collateral * target / (1 - target)).round_natural(Rounding::AwayFromZero),
        ))
    .done()
    .unwrap();

    // Step by step, as written before.
    let per_unit = Share::try_from(target)
        .unwrap()
        .complement()
        .to_rational()
        .inverse()
        .unwrap();
    let scaled = (price.calc().inverse() * per_unit).done().unwrap();
    let in_collateral: Satoshis = outstanding
        .calc()
        .convert(scaled)
        .round(Rounding::TowardZero)
        .done()
        .unwrap();
    let supported: Satoshis = Rounding::AwayFromZero
        .round(collateral * target.checked_mul(per_unit).unwrap())
        .unwrap();
    let expected = in_collateral.saturating_sub(supported).unwrap();
    assert_eq!(repay, expected);

    let to_liquidate = repay.min(collateral);
    let to_receive: UsdCents = Rounding::TowardZero
        .round(to_liquidate * price)
        .unwrap()
        .min(outstanding);
    assert!(to_receive <= outstanding);
}

#[test]
fn a_calc_step_takes_a_calculation_in_progress() {
    let a = UsdCents::from_minor(1_000);
    let failed = || UsdCents::from_minor(1) - UsdCents::from_minor(2);
    assert!(matches!(
        a.calc().saturating_sub(failed()).done(),
        Err(CalcError::Negative(_))
    ));
    let left_first = (UsdCents::from_minor(1) / 0).round_natural(Rounding::TowardZero);
    assert!(matches!(
        left_first.saturating_sub(failed()).done(),
        Err(CalcError::DivisionByZero(_))
    ));
    let usd: UsdCents = Rounding::TowardZero
        .round(
            Satoshis::from_minor(100_000_000)
                .calc()
                .convert(price(10_000) * r(1, 2)),
        )
        .unwrap();
    assert_eq!(usd, UsdCents::from_minor(500_000));
}

// ------------------------------------------ issue 2: a table of rates

#[derive(Clone, Copy)]
enum Category {
    A2,
    B,
    E,
}

impl Category {
    const fn rate(self) -> Quantity<Percent> {
        match self {
            Self::A2 => qty!(1, Percent),
            Self::B => qty!(5, Percent),
            Self::E => qty!(100, Percent),
        }
    }

    fn apply(self, exposure: AnyMinorUnits) -> Result<AnyMinorUnits, CalcError> {
        Rounding::HalfAwayFromZero.round(exposure * self.rate())
    }
}

#[test]
fn a_const_table_of_percent_rates_applies_to_minor_units() {
    let exposure = AnyMinorUnits::of_minor(CurrencyCode::USD, 12_345);
    assert_eq!(
        Category::A2.apply(exposure).unwrap(),
        AnyMinorUnits::of_minor(CurrencyCode::USD, 123)
    );
    assert_eq!(
        Category::B.apply(exposure).unwrap(),
        AnyMinorUnits::of_minor(CurrencyCode::USD, 617)
    );
    assert_eq!(Category::E.apply(exposure).unwrap(), exposure);
}

// ----------------------------------------- issue 3: loan-to-value, trigger

#[test]
fn loan_to_value_and_trigger_price_read_as_the_formula() {
    let outstanding = UsdCents::from_minor(4_000_000);
    let collateral = Satoshis::from_minor(100_000_000);
    let ltv: Quantity<LtvPercent, Rational> = (outstanding / (collateral * price(50_000)))
        .with_unit()
        .done()
        .unwrap();
    assert_eq!(ltv, r(80, 1).of(LtvPercent));

    let limit: Quantity<LtvPercent> = qty!(80, LtvPercent);
    let trigger: Rate<Usd, Btc> = (outstanding.calc().rate_per(collateral) / limit)
        .done()
        .unwrap();
    assert_eq!(trigger, price(50_000));
}

// ------------------------------------- issue 4: reciprocal plus a buffer

#[test]
fn the_recovery_loan_to_value_reads_as_the_formula() {
    let ltv = r(80, 1).of(LtvPercent);
    let buffer: Quantity<Percent> = qty!(5, Percent);
    let recovery: Quantity<LtvPercent, Rational> =
        (1 / (1 / ltv + buffer)).with_unit().done().unwrap();
    assert_eq!(recovery, r(1_000, 13).of(LtvPercent));
}

// ---------------------------------------- issue 5: an effective rate

#[test]
fn a_ratio_rounds_straight_into_a_numeric_unit() {
    let annual: Quantity<Percent> = qty!(12, Percent);
    let fee: Quantity<OneTimeFeePercent> = qty!(1, OneTimeFeePercent);
    let months = 6;
    let effective: Quantity<EffectiveAnnualRatePercent> = Rounding::TowardZero
        .round(annual.calc().ratio() + fee * 12 / months)
        .unwrap();
    assert_eq!(effective, qty!(14, EffectiveAnnualRatePercent));
}

// --------------------------------------- issue 6: a marked-up purchase

#[test]
fn a_purchase_at_a_marked_up_rate_reads_as_the_formula() {
    let fiat = AnyMinorUnits::of_minor(CurrencyCode::USD, 1_010_000);
    let market = Quantity::new(r(50_000, 1), Per(CurrencyCode::USD, Btc));
    let spread: Quantity<SpreadRatio> = qty!(0.01, SpreadRatio);

    let bitcoin: Satoshis = Rounding::TowardZero
        .round(fiat / (market * (1 + spread)))
        .unwrap();
    assert_eq!(bitcoin, Satoshis::from_minor(20_000_000));
    let value: AnyMinorUnits = Rounding::TowardZero.round(bitcoin * market).unwrap();
    assert_eq!(value, AnyMinorUnits::of_minor(CurrencyCode::USD, 1_000_000));
}

// ----------------------------------------- issue 7: a proportional share

#[test]
fn a_proportional_share_of_a_value() {
    let carrying = AnyMinorUnits::of_minor(CurrencyCode::USD, 1_000_000);
    let released: AnyMinorUnits = Rounding::TowardZero
        .round(carrying * (Satoshis::from_minor(1) / Satoshis::from_minor(3)))
        .unwrap();
    assert_eq!(
        released,
        AnyMinorUnits::of_minor(CurrencyCode::USD, 333_333)
    );
}

#[test]
fn fallible_comparisons_say_what_they_mean() {
    let a = AnyMinorUnits::of_minor(CurrencyCode::USD, 1);
    let b = AnyMinorUnits::of_minor(CurrencyCode::USD, 2);
    assert!(a.try_lt(b).unwrap() && a.try_le(b).unwrap());
    assert!(!a.try_gt(b).unwrap() && !a.try_ge(b).unwrap());
    assert!(a.try_ge(a).unwrap());
    assert!(
        a.try_lt(AnyMinorUnits::of_minor(CurrencyCode::Eur, 2))
            .is_err()
    );
}

// ------------------------------------------ issue 8: a static-unit order

#[test]
fn amounts_of_a_static_unit_are_ordered() {
    let a = UsdCents::from_minor(1);
    let b = UsdCents::from_minor(2);
    assert_eq!(a.min(b), a);
    assert_eq!(a.max(b), b);
    assert_eq!(UsdCents::from_minor(5).clamp(a, b), b);
    let mut sorted = vec![b, a];
    sorted.sort();
    assert_eq!(sorted, vec![a, b]);
}

// ---------------------------------------- a rate wrapper as an operand

/// An application's rate type, usable where a rate is.
#[derive(Clone, Copy)]
struct ExchangeRate(Rate<Usd, Btc>);

impl<E> Operand<E, Unsigned> for ExchangeRate {
    type Value = Rate<Usd, Btc>;

    fn into_value(self) -> Result<Rate<Usd, Btc>, E> {
        Ok(self.0)
    }
}

#[test]
fn an_application_rate_type_is_an_operand() {
    let price = ExchangeRate(price(50_000));
    let usd: UsdCents = Rounding::TowardZero
        .round(Satoshis::from_minor(100_000_000) * price)
        .unwrap();
    assert_eq!(usd, UsdCents::from_minor(5_000_000));
    let back: Satoshis = Rounding::TowardZero.round(usd / price).unwrap();
    assert_eq!(back, Satoshis::from_minor(100_000_000));
}

#[test]
fn literals_take_an_explicit_scale() {
    let d: cala_units::DecimalAt<6> = cala_units::dec!(0.05, scale = 6);
    assert_eq!((d.unscaled(), d.scale()), (50_000, 6));
    let s: cala_units::DecimalAt<6, cala_units::Signed> = cala_units::sdec!(-0.05, scale = 6);
    assert_eq!((s.unscaled(), s.is_negative()), (50_000, true));
    assert!(!cala_units::sdec!(-0, scale = 2).is_negative());
    const ONE: cala_units::DecimalAt<18> = cala_units::dec!(1, scale = 18);
    assert_eq!(ONE.unscaled(), 1_000_000_000_000_000_000);
    assert_eq!(
        cala_units::dec!(1.00, scale = 2),
        cala_units::DecimalAt::<2>::from_unscaled(100)
    );
    // Without a scale the result is a `Decimal` at the places written.
    let padded: cala_units::Decimal = cala_units::dec!(0.050000);
    assert_eq!((padded.unscaled(), padded.scale()), (50_000, 6));
    let q: Quantity<Percent, cala_units::DecimalAt<4>> = qty!(5, Percent, scale = 4);
    assert_eq!(q.number().unscaled(), 50_000);
    let _: Money<Usd> = qty!(12.34, Usd);
}

// ------------------- generic over the currencies, as an application writes it
//
// `/` between two amounts is the same-unit ratio; a rate between two
// currencies is `rate_per`. Both read as the formula in code that is generic
// over the currency, and both take a currency chosen at run time.

/// The loan-to-value of `outstanding` against `collateral` valued at `rate`.
fn loan_to_value_at_rate<Col: Currency, Fac: Currency>(
    collateral: Money<Col>,
    rate: Rate<Fac, Col>,
    outstanding: Money<Fac>,
) -> Result<Quantity<LtvPercent, Rational>, CalcError> {
    (outstanding / (collateral * rate)).with_unit().done()
}

/// The price of the collateral at which the loan-to-value is `limit`.
fn trigger_rate<Base: Currency, Quote: Currency>(
    limit: Quantity<LtvPercent, Rational>,
    outstanding: Money<Quote>,
    collateral: Money<Base>,
) -> Result<Rate<Quote, Base>, CalcError> {
    (outstanding.calc().rate_per(collateral) / limit).done()
}

#[test]
fn generic_formulas_keep_their_units_for_static_currencies() {
    let outstanding = UsdCents::from_minor(4_000_000);
    let collateral = Satoshis::from_minor(100_000_000);
    let limit = r(80, 1).of(LtvPercent);
    assert_eq!(
        loan_to_value_at_rate(collateral, price(50_000), outstanding).unwrap(),
        limit
    );
    assert_eq!(
        trigger_rate(limit, outstanding, collateral).unwrap(),
        price(50_000)
    );
}

#[test]
fn generic_formulas_keep_their_units_for_runtime_currencies() {
    let outstanding = AnyMinorUnits::of_minor(CurrencyCode::USD, 4_000_000);
    let collateral = AnyMinorUnits::of_minor(CurrencyCode::Btc, 100_000_000);
    let limit = r(80, 1).of(LtvPercent);
    let usd_per_btc = r(50_000, 1).of(Per(CurrencyCode::USD, CurrencyCode::Btc));
    assert_eq!(
        loan_to_value_at_rate(collateral, usd_per_btc, outstanding).unwrap(),
        limit
    );
    assert_eq!(
        trigger_rate(limit, outstanding, collateral).unwrap(),
        usd_per_btc
    );

    // A rate quoted in another currency is a mismatch at run time.
    let eur_per_btc = r(50_000, 1).of(Per(CurrencyCode::Eur, CurrencyCode::Btc));
    assert!(loan_to_value_at_rate(collateral, eur_per_btc, outstanding).is_err());
}
