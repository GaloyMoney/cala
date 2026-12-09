//! The public API as lana-bank uses it: amounts whose currency is in the type
//! or carried at run time, through one set of functions; exact ratio and rate
//! arithmetic; and interest accrued over periods and rounded once.

use std::cmp::Ordering;

use cala_money::{
    AccrualRejection, Amount, AmountRejection, AnnualRate, AnyCurrency, AnyRate, Currency,
    CurrencyCode, DayCount, Decimal, FormatMoney, InterestAccrual, Rate, Ratio, Rounding, Share,
    SignedAmount, UnitSubRejection,
    currencies::{Btc, Usd},
    dec, sdec,
};

type Cents = Amount<Usd>;
type Sats = Amount<Btc>;
type AnyUnits = Amount<AnyCurrency>;

const USD: CurrencyCode = CurrencyCode::USD;
const BTC: CurrencyCode = CurrencyCode::BTC;

fn ratio(num: u128, den: u128) -> Ratio {
    Ratio::try_new(num, den).unwrap()
}

fn rate(percent: Decimal) -> AnnualRate {
    AnnualRate::from_percent(percent).unwrap()
}

// ------------------------------------------------------------------ amounts

/// Written once over `C: Currency`.
fn total<C: Currency>(a: Amount<C>, b: Amount<C>) -> Result<Amount<C>, AmountRejection> {
    a.checked_add(b)
}

#[test]
fn one_function_serves_static_and_runtime_currencies() {
    assert_eq!(
        total(Cents::from_units(100), Cents::from_units(50))
            .unwrap()
            .units(),
        150
    );
    let usd = AnyUnits::of(USD, 100);
    assert_eq!(
        total(usd, AnyUnits::of(USD, 50)).unwrap(),
        AnyUnits::of(USD, 150)
    );
    assert!(matches!(
        total(usd, AnyUnits::of(BTC, 50)),
        Err(AmountRejection::CurrencyMismatch(_))
    ));
    assert!(matches!(
        total(AnyUnits::of(USD, u128::MAX), AnyUnits::of(USD, 1)),
        Err(AmountRejection::Overflow(_))
    ));
    assert_eq!(
        usd.checked_sub(AnyUnits::of(USD, 40)).unwrap(),
        AnyUnits::of(USD, 60)
    );
    assert!(matches!(
        usd.checked_sub(AnyUnits::of(BTC, 1)),
        Err(UnitSubRejection::CurrencyMismatch(_))
    ));
    assert!(matches!(
        usd.checked_sub(AnyUnits::of(USD, 101)),
        Err(UnitSubRejection::Negative(_))
    ));
}

#[test]
fn static_and_runtime_amounts_convert() {
    let cents = Cents::from_units(150);
    let any = cents.to_any();
    assert_eq!((any.units(), any.currency()), (150, USD));
    assert_eq!(Cents::try_from_any(any).unwrap(), cents);
    assert!(Sats::try_from_any(any).is_err());
    assert_eq!(AnyUnits::try_from_any(any).unwrap(), any);
    assert_eq!(cents.currency(), USD);
    assert_eq!(cents.currency_instance(), Usd);
    assert_eq!(any.currency_instance(), USD);

    let signed = SignedAmount::<Usd>::new(true, 150);
    let any_signed = signed.to_any();
    assert_eq!(
        (
            any_signed.is_negative(),
            any_signed.units(),
            any_signed.currency()
        ),
        (true, 150, USD)
    );
    assert_eq!(
        SignedAmount::<Usd>::try_from_any(any_signed).unwrap(),
        signed
    );
    assert!(SignedAmount::<Btc>::try_from_any(any_signed).is_err());
}

#[test]
fn the_exponent_of_a_unit_follows_the_currency() {
    assert_eq!(Cents::from_units(1).unit_exponent(), 2);
    assert_eq!(AnyUnits::of(USD, 1).unit_exponent(), 2);
    assert_eq!(AnyUnits::of(BTC, 1).unit_exponent(), 8);
    assert_eq!(Amount::<AnyCurrency, 3>::of(BTC, 1).unit_exponent(), 11);
    assert_eq!(AnyUnits::of(USD, 150).to_decimal().to_string(), "1.50");
    assert_eq!(AnyUnits::of(BTC, 1).to_decimal().to_string(), "0.00000001");
    assert_eq!(AnyUnits::of(USD, 123_456).formatted(), "$1,234.56");
    assert_eq!(AnyUnits::of(USD, 123_456).canonical(), "1234.56 USD");
    assert_eq!(
        SignedAmount::<AnyCurrency>::of(USD, true, 500).formatted(),
        "-$5.00"
    );
    assert_eq!(Usd.minor_exponent(), 2);
    assert_eq!(Currency::minor_exponent(BTC), 8);
    assert!(<Usd as Currency>::STATIC.is_some());
    assert!(<AnyCurrency as Currency>::STATIC.is_none());
    let text: &str = USD.as_ref();
    assert_eq!(text, "USD");
}

#[test]
fn a_runtime_amount_has_no_order_across_currencies() {
    let usd = AnyUnits::of(USD, 5);
    assert_eq!(
        usd.try_cmp(&AnyUnits::of(USD, 6)).ok(),
        Some(Ordering::Less)
    );
    assert_eq!(usd.try_cmp(&AnyUnits::of(BTC, 6)).ok(), None);
    let minus = SignedAmount::<AnyCurrency>::of(USD, true, 5);
    let plus = SignedAmount::<AnyCurrency>::of(USD, false, 1);
    assert_eq!(minus.try_cmp(&plus).ok(), Some(Ordering::Less));
    assert_eq!(
        minus.try_cmp(&SignedAmount::of(USD, true, 6)).ok(),
        Some(Ordering::Greater)
    );
    assert_eq!(minus.try_cmp(&SignedAmount::of(BTC, true, 5)).ok(), None);
    assert!(matches!(
        minus.checked_add(SignedAmount::of(BTC, false, 1)),
        Err(AmountRejection::CurrencyMismatch(_))
    ));
    let sum = minus.checked_add(plus).unwrap();
    assert_eq!(
        (sum.is_negative(), sum.units(), sum.currency()),
        (true, 4, USD)
    );
}

#[test]
fn sixty_four_bit_accessors_reject_what_does_not_fit() {
    assert_eq!(Cents::from_units(150).to_i64().unwrap(), 150);
    assert_eq!(
        Cents::from_units(i64::MAX as u128).to_i64().unwrap(),
        i64::MAX
    );
    assert!(Cents::from_units(i64::MAX as u128 + 1).to_i64().is_err());
    assert_eq!(SignedAmount::<Usd>::new(true, 150).to_i64().unwrap(), -150);
    assert_eq!(
        SignedAmount::<Usd>::new(true, i64::MAX as u128)
            .to_i64()
            .unwrap(),
        -i64::MAX
    );
    assert!(
        SignedAmount::<Usd>::new(true, 1u128 << 63)
            .to_i64()
            .is_err()
    );
    assert!(
        SignedAmount::<Usd>::new(false, 1u128 << 63)
            .to_i64()
            .is_err()
    );
}

#[test]
fn a_signed_difference_never_fails_and_adds_back() {
    let entitlement = Cents::from_units(120);
    let posted = Cents::from_units(100);
    let accrue = entitlement.signed_diff(posted).unwrap();
    assert_eq!((accrue.is_negative(), accrue.units()), (false, 20));
    let reverse = posted.signed_diff(entitlement).unwrap();
    assert_eq!((reverse.is_negative(), reverse.units()), (true, 20));
    let none = posted.signed_diff(posted).unwrap();
    assert!(none.is_zero() && !none.is_negative());
    // The extremes fit: a signed amount holds any difference of two amounts.
    let lowest = Cents::zero()
        .signed_diff(Cents::from_units(u128::MAX))
        .unwrap();
    assert_eq!((lowest.is_negative(), lowest.units()), (true, u128::MAX));
    // What was posted, plus the difference, is the entitlement.
    let back = SignedAmount::from(entitlement)
        .checked_add(reverse)
        .unwrap();
    assert_eq!(Cents::try_from(back).unwrap(), posted);
    assert!(
        AnyUnits::of(USD, 1)
            .signed_diff(AnyUnits::of(BTC, 1))
            .is_err()
    );
}

#[test]
fn splitting_and_allocating_keep_the_currency() {
    let third = Share::try_new(1, 3).unwrap();
    let (part, rest) = AnyUnits::of(USD, 100).split_share(third, Rounding::TowardZero);
    assert_eq!((part, rest), (AnyUnits::of(USD, 33), AnyUnits::of(USD, 67)));

    // A signed split rounds the magnitude and keeps the sign on both parts.
    let loss = SignedAmount::<Usd>::new(true, 100);
    let (part, rest) = loss.split_share(third, Rounding::TowardZero);
    assert_eq!((part.is_negative(), part.units()), (true, 33));
    assert_eq!((rest.is_negative(), rest.units()), (true, 67));
    assert_eq!(part.checked_add(rest).unwrap(), loss);
    let (part, rest) = loss.split_share(third, Rounding::AwayFromZero);
    assert_eq!((part.units(), rest.units()), (34, 66));
    let (part, rest) = SignedAmount::<Usd>::new(true, 1).split_share(third, Rounding::TowardZero);
    assert!(part.is_zero() && !part.is_negative());
    assert_eq!((rest.is_negative(), rest.units()), (true, 1));

    let parts = AnyUnits::of(USD, 100).allocate(&[1, 1, 1]).unwrap();
    assert_eq!(
        parts,
        vec![
            AnyUnits::of(USD, 33),
            AnyUnits::of(USD, 33),
            AnyUnits::of(USD, 34)
        ]
    );
    let five = AnyUnits::of(USD, 5).non_zero().unwrap();
    assert_eq!(five.get().currency(), USD);
}

// ------------------------------------------------------------------ decimals

#[test]
fn decimal_to_integer_types() {
    assert_eq!(dec!(2.5).to_u64(Rounding::TowardZero).unwrap(), 2);
    assert_eq!(dec!(2.5).to_u64(Rounding::HalfAwayFromZero).unwrap(), 3);
    assert_eq!(
        dec!(18446744073709551615)
            .to_u64(Rounding::TowardZero)
            .unwrap(),
        u64::MAX
    );
    assert!(
        dec!(18446744073709551615.5)
            .to_u64(Rounding::AwayFromZero)
            .is_err()
    );
    assert_eq!(
        dec!(4294967295.4).to_u32(Rounding::TowardZero).unwrap(),
        u32::MAX
    );
    assert!(
        dec!(4294967295.5)
            .to_u32(Rounding::HalfAwayFromZero)
            .is_err()
    );
    assert_eq!(sdec!(-2.5).to_i64(Rounding::TowardZero).unwrap(), -2);
    assert_eq!(sdec!(-2.5).to_i64(Rounding::HalfAwayFromZero).unwrap(), -3);
    assert_eq!(sdec!(7).to_i64(Rounding::TowardZero).unwrap(), 7);
    assert!(
        sdec!(-9223372036854775808)
            .to_i64(Rounding::TowardZero)
            .is_err()
    );
    assert_eq!(Decimal::ONE, dec!(1));
    assert_eq!(Decimal::TEN, dec!(10.0));
    assert_eq!(Decimal::ONE_HUNDRED, dec!(100));
}

// ------------------------------------------------------------------ ratios

#[test]
fn ratio_arithmetic_is_exact() {
    let product = ratio(1, 2).checked_mul(ratio(2, 3)).unwrap();
    assert_eq!((product.num(), product.den()), (2, 6));
    assert_eq!(product, ratio(1, 3));
    let sum = ratio(1, 2).checked_add(ratio(1, 3)).unwrap();
    assert_eq!((sum.num(), sum.den()), (5, 6));
    assert!(ratio(u128::MAX, 1).checked_mul(ratio(2, 1)).is_err());
    assert!(ratio(1, u128::MAX).checked_mul(ratio(1, 2)).is_err());
    assert!(ratio(1, u128::MAX).checked_add(ratio(1, 2)).is_err());
    let seven = Ratio::from_integer(7);
    assert_eq!((seven.num(), seven.den()), (7, 1));
    assert_eq!(ratio(1, 3).cmp_ratio(ratio(1, 2)), Ordering::Less);
    assert_eq!(ratio(2, 4).cmp_ratio(ratio(1, 2)), Ordering::Equal);
    assert_eq!(ratio(1, 2).cmp_ratio(ratio(0, 5)), Ordering::Greater);
}

/// lana-bank's recovery threshold, `10000 / (10000 / pct + buffer)`, with no
/// rounded step: for 80 percent and a buffer of 5 it is `1000 / 13`.
#[test]
fn a_chain_of_ratio_steps_stays_exact() {
    let pct = ratio(80, 1);
    let buffer = ratio(5, 1);
    let ten_thousand = Ratio::from_integer(10_000);
    let cover = ten_thousand
        .checked_mul(pct.inverse().unwrap())
        .unwrap()
        .checked_add(buffer)
        .unwrap();
    let recovery = ten_thousand.checked_mul(cover.inverse().unwrap()).unwrap();
    assert_eq!(recovery, ratio(1000, 13));
    assert_eq!(recovery.cmp_ratio(ratio(77, 1)), Ordering::Less);
    assert_eq!(recovery.cmp_ratio(ratio(76, 1)), Ordering::Greater);
}

// ------------------------------------------------------------------ rates

type Price = Rate<Btc, Usd>;

#[test]
fn rates_compare_scale_and_change_form() {
    // One bitcoin is 50,000 dollars: 5,000,000 cents for 100,000,000 sats.
    let spot = Price::from_price(dec!(50000)).unwrap();
    assert_eq!(
        (spot.quote_units(), spot.base_units()),
        (5_000_000, 100_000_000)
    );
    let with_spread = spot.checked_mul_ratio(ratio(101, 100)).unwrap();
    assert_eq!(
        (with_spread.quote_units(), with_spread.base_units()),
        (505_000_000, 10_000_000_000)
    );
    assert_eq!(spot.cmp_rate(with_spread), Ordering::Less);
    assert_eq!(with_spread.cmp_rate(spot), Ordering::Greater);
    assert_eq!(
        spot.cmp_rate(Price::from_price(dec!(50000.00)).unwrap()),
        Ordering::Equal
    );
    assert_eq!(
        with_spread
            .convert(Sats::from_units(100_000_000), Rounding::TowardZero)
            .unwrap()
            .units(),
        5_050_000
    );
    assert!(Price::try_from_units(1, 0).is_err());
    assert_eq!(
        Price::try_from_units(5_000_000, 100_000_000)
            .unwrap()
            .cmp_rate(spot),
        Ordering::Equal
    );

    // The same rate between values, and back.
    let any = spot.to_any().unwrap();
    assert_eq!((any.base(), any.quote()), (BTC, USD));
    assert_eq!(any, AnyRate::from_price(BTC, USD, dec!(50000)));
    let back: Price = any.try_into_static().unwrap();
    assert_eq!(back.cmp_rate(spot), Ordering::Equal);
    let typed: Price = AnyRate::from_price(BTC, USD, dec!(50000))
        .try_into_static()
        .unwrap();
    assert_eq!(
        (typed.quote_units(), typed.base_units()),
        (5_000_000, 100_000_000)
    );
    assert!(matches!(
        any.try_into_static::<Usd, Btc, 0, 0>(),
        Err(AmountRejection::CurrencyMismatch(_))
    ));
    let higher = AnyRate::from_price(BTC, USD, dec!(50000.01));
    assert_eq!(any.partial_cmp_same_pair(&higher), Some(Ordering::Less));
    assert_eq!(
        any.partial_cmp_same_pair(&AnyRate::from_price(BTC, CurrencyCode::Eur, dec!(1))),
        None
    );
}

/// lana-bank's bitcoin purchase: `fiat / (spot * (1 + spread))` in satoshis,
/// with the adjusted rate built exactly and one rounding.
#[test]
fn a_purchase_with_a_spread_rounds_once() {
    let spot = AnyRate::from_price(BTC, USD, dec!(50000));
    let one_plus_spread = Ratio::from_integer(1)
        .checked_add(Ratio::from_percent(dec!(1)).unwrap())
        .unwrap();
    let buy = spot
        .checked_mul_ratio(one_plus_spread)
        .unwrap()
        .inverse()
        .unwrap();
    assert_eq!((buy.base(), buy.quote()), (USD, BTC));

    // 1,000 dollars at 50,500 dollars a bitcoin: 1,980,198.0198 sats.
    let fiat = AnyUnits::of(USD, 100_000);
    let sats: AnyUnits = buy.convert_units(fiat, Rounding::TowardZero).unwrap();
    assert_eq!(sats, AnyUnits::of(BTC, 1_980_198));
    let sats: AnyUnits = buy.convert_units(fiat, Rounding::AwayFromZero).unwrap();
    assert_eq!(sats.units(), 1_980_199);
    assert_eq!(Sats::try_from_any(sats).unwrap().units(), 1_980_199);

    // One bitcoin at the spot rate, in cents.
    let cents: AnyUnits = spot
        .convert_units(AnyUnits::of(BTC, 100_000_000), Rounding::TowardZero)
        .unwrap();
    assert_eq!(cents, AnyUnits::of(USD, 5_000_000));
    // The same in milli-cents: the precision of the result is in its type.
    let fine: Amount<AnyCurrency, 3> = spot
        .convert_units(AnyUnits::of(BTC, 1), Rounding::TowardZero)
        .unwrap();
    assert_eq!(fine.units(), 50);
    assert!(matches!(
        buy.convert_units::<0, 0>(AnyUnits::of(BTC, 1), Rounding::TowardZero),
        Err(AmountRejection::CurrencyMismatch(_))
    ));
}

// ------------------------------------------------------------------ interest

#[test]
fn a_daily_accrual_equals_the_period_and_rounds_once() {
    let balance = Cents::from_units(100_000);
    let twelve = rate(dec!(12));
    let simple = balance
        .simple_interest(twelve, 30, DayCount::Actual360, Rounding::HalfAwayFromZero)
        .unwrap();
    assert_eq!(simple.units(), 1000);

    let mut accrual = InterestAccrual::<Usd>::new(Usd, 2).unwrap();
    assert!(accrual.is_zero());
    for _ in 0..30 {
        accrual = accrual.add(balance, twelve, 1).unwrap();
    }
    assert_eq!(
        accrual.total(DayCount::Actual360, Rounding::HalfAwayFromZero),
        simple
    );
    assert_eq!(accrual.rate_exponent(), 2);

    // One dollar at 10 percent for a year is ten cents. A day's interest is
    // 0.027 cents, so rounding each day and adding gives nothing.
    let dollar = Cents::from_units(100);
    let ten = rate(dec!(10));
    let mut exact = InterestAccrual::<Usd>::new(Usd, 0).unwrap();
    let mut rounded_daily = Cents::zero();
    for _ in 0..365 {
        exact = exact.add(dollar, ten, 1).unwrap();
        let day = dollar
            .simple_interest(ten, 1, DayCount::Actual365Fixed, Rounding::HalfAwayFromZero)
            .unwrap();
        rounded_daily = rounded_daily.checked_add(day).unwrap();
    }
    assert_eq!(
        exact
            .total(DayCount::Actual365Fixed, Rounding::HalfAwayFromZero)
            .units(),
        10
    );
    assert_eq!(rounded_daily.units(), 0);
}

#[test]
fn an_accrual_takes_changing_balances_and_rates() {
    // Ten days at 12 percent, then twenty at 12.5: 1,027.77 cents.
    let balance = Cents::from_units(100_000);
    let accrual = InterestAccrual::<Usd>::new(Usd, 1)
        .unwrap()
        .add(balance, rate(dec!(12)), 10)
        .unwrap()
        .add(balance, rate(dec!(12.5)), 20)
        .unwrap();
    assert_eq!(
        accrual
            .total(DayCount::Actual360, Rounding::TowardZero)
            .units(),
        1027
    );
    assert_eq!(
        accrual
            .total(DayCount::Actual360, Rounding::AwayFromZero)
            .units(),
        1028
    );
    assert_eq!(
        accrual
            .total(DayCount::Actual360, Rounding::HalfAwayFromZero)
            .units(),
        1028
    );

    // What to post against what was posted: an accrual, then a reversal.
    let due = accrual.total(DayCount::Actual360, Rounding::HalfAwayFromZero);
    let first = due.signed_diff(Cents::from_units(1000)).unwrap();
    assert_eq!((first.is_negative(), first.units()), (false, 28));
    let second = due.signed_diff(Cents::from_units(1100)).unwrap();
    assert_eq!((second.is_negative(), second.units()), (true, 72));
}

#[test]
fn an_accrual_rejects_exactly_what_it_cannot_hold() {
    let balance = Cents::from_units(100_000);
    let coarse = InterestAccrual::<Usd>::new(Usd, 0).unwrap();
    assert!(matches!(
        coarse.add(balance, rate(dec!(12.5)), 1),
        Err(AccrualRejection::PrecisionTooFine(_))
    ));
    assert!(coarse.add(balance, rate(dec!(12)), 1).is_ok());
    assert!(InterestAccrual::<Usd>::new(Usd, 33).is_ok());
    assert!(InterestAccrual::<Usd>::new(Usd, 34).is_err());

    // No days, no balance or no rate add nothing, whatever the other factors.
    let big = Cents::from_units(u128::MAX);
    assert!(coarse.add(big, rate(dec!(12)), 0).unwrap().is_zero());
    assert!(coarse.add(big, AnnualRate::zero(), 30).unwrap().is_zero());
    assert!(
        coarse
            .add(Cents::zero(), rate(dec!(12)), u32::MAX)
            .unwrap()
            .is_zero()
    );
    assert!(matches!(
        coarse.add(big, rate(dec!(12)), 1),
        Err(AccrualRejection::Overflow(_))
    ));

    let runtime = InterestAccrual::<AnyCurrency>::new(USD, 2).unwrap();
    assert!(matches!(
        runtime.add(AnyUnits::of(BTC, 1), rate(dec!(12)), 1),
        Err(AccrualRejection::CurrencyMismatch(_))
    ));
    let accrued = runtime
        .add(AnyUnits::of(USD, 100_000), rate(dec!(12)), 30)
        .unwrap()
        .total(DayCount::Actual360, Rounding::TowardZero);
    assert_eq!(accrued, AnyUnits::of(USD, 1000));
}

// ------------------------------------------------------- minor-unit conversions

#[test]
fn to_minor_converts_a_decimal_to_whole_minor_units() {
    let cents: AnyUnits = dec!(10.50).in_currency(USD).to_minor().unwrap();
    assert_eq!(cents, AnyUnits::of(USD, 1050));
    let typed: Cents = dec!(7).in_currency(Usd).to_minor().unwrap();
    assert_eq!(typed, Cents::from_units(700));
    let sats: Sats = dec!(0.00000001).in_currency(Btc).to_minor().unwrap();
    assert_eq!(sats, Sats::from_u64(1));
    assert!(matches!(
        dec!(10.501).in_currency(USD).to_minor(),
        Err(cala_money::ExactRejection::Inexact(_))
    ));
}

#[test]
fn signed_to_minor_keeps_the_sign() {
    let debit = sdec!(-10.50).in_currency(USD).to_minor().unwrap();
    assert_eq!(debit, SignedAmount::of(USD, true, 1050));
    let zero = sdec!(-0.00).in_currency(USD).to_minor().unwrap();
    assert!(!zero.is_negative());
    assert!(sdec!(-10.501).in_currency(USD).to_minor().is_err());
}

#[test]
fn to_minor_rounded_rounds_digits_below_the_minor_unit() {
    let down: AnyUnits = dec!(10.509)
        .in_currency(USD)
        .to_minor_rounded(Rounding::TowardZero)
        .unwrap();
    assert_eq!(down, AnyUnits::of(USD, 1050));
    let up: AnyUnits = dec!(10.501)
        .in_currency(USD)
        .to_minor_rounded(Rounding::AwayFromZero)
        .unwrap();
    assert_eq!(up, AnyUnits::of(USD, 1051));
    let negative = sdec!(-10.509)
        .in_currency(USD)
        .to_minor_rounded(Rounding::TowardZero)
        .unwrap();
    assert_eq!(negative, SignedAmount::of(USD, true, 1050));
}

#[test]
fn integer_constructors_name_their_width() {
    const FROM_U64: Sats = Sats::from_u64(u64::MAX);
    const FROM_U32: Cents = Cents::from_u32(u32::MAX);
    assert_eq!(FROM_U64.units(), u128::from(u64::MAX));
    assert_eq!(FROM_U32.units(), u128::from(u32::MAX));
    assert_eq!(AnyUnits::of_u64(BTC, 5), AnyUnits::of(BTC, 5));
    assert_eq!(AnyUnits::of_u32(USD, 5), AnyUnits::of(USD, 5));
}

#[test]
fn min_max_and_floored_subtraction() {
    let five = AnyUnits::of(USD, 5);
    let seven = AnyUnits::of(USD, 7);
    assert_eq!(five.try_min(seven).unwrap(), five);
    assert_eq!(seven.try_min(five).unwrap(), five);
    assert_eq!(five.try_max(seven).unwrap(), seven);
    assert_eq!(seven.saturating_sub(five).unwrap(), AnyUnits::of(USD, 2));
    assert_eq!(five.saturating_sub(seven).unwrap(), AnyUnits::of(USD, 0));
    assert_eq!(five.saturating_sub(five).unwrap(), AnyUnits::of(USD, 0));
    let btc = AnyUnits::of(BTC, 5);
    assert!(five.try_min(btc).is_err());
    assert!(five.try_max(btc).is_err());
    assert!(five.saturating_sub(btc).is_err());
    assert!(five.try_cmp(&btc).is_err());

    let minus = SignedAmount::<AnyCurrency>::of(USD, true, 5);
    let plus = SignedAmount::<AnyCurrency>::of(USD, false, 1);
    assert_eq!(minus.try_min(plus).unwrap(), minus);
    assert_eq!(minus.try_max(plus).unwrap(), plus);
    assert!(minus.try_min(SignedAmount::of(BTC, false, 1)).is_err());

    let a = cala_money::DecimalAmount::new(dec!(1.5), USD);
    let b = cala_money::DecimalAmount::new(dec!(2), USD);
    assert_eq!(a.try_min(b).unwrap(), a);
    assert_eq!(a.try_max(b).unwrap(), b);
    assert_eq!(
        b.saturating_sub(a).unwrap(),
        cala_money::DecimalAmount::new(dec!(0.5), USD)
    );
    assert_eq!(
        a.saturating_sub(b).unwrap(),
        cala_money::DecimalAmount::new(dec!(0), USD)
    );
    assert!(matches!(
        a.saturating_sub(cala_money::DecimalAmount::new(dec!(1), BTC)),
        Err(AmountRejection::CurrencyMismatch(_))
    ));

    let sa = cala_money::SignedDecimalAmount::new(sdec!(-1), USD);
    let sb = cala_money::SignedDecimalAmount::new(sdec!(1), USD);
    assert_eq!(sa.try_min(sb).unwrap(), sa);
    assert_eq!(sa.try_max(sb).unwrap(), sb);
}

#[test]
fn share_from_ratio() {
    let share = Share::try_from(ratio(1, 4)).unwrap();
    assert_eq!(share.ratio(), ratio(1, 4));
    assert!(Share::try_from(ratio(5, 4)).is_err());
}

#[test]
fn signed_decimal_constants() {
    assert_eq!(cala_money::SignedDecimal::ONE, sdec!(1));
    assert_eq!(cala_money::SignedDecimal::ONE_HUNDRED, sdec!(100));
}
