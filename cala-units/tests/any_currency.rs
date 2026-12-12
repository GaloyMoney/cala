//! The public API as an application uses it: money whose currency is in the type
//! or carried at run time, through one set of functions; exact arithmetic on
//! fractions and rates; and interest accrued over periods and rounded once.

use std::cmp::Ordering;

use cala_units::{
    AccrualRejection, AnnualRate, AnyCurrency, AnyRate, AnyScale, AtScale, BasisPoints, Currency,
    CurrencyCode, DayCount, Decimal, DecimalAt, FixedPoint, FormatMoney, InterestAccrual, Leftover,
    Money, Per, Percent, Polarity, Quantity, QuantityRejection, QuantitySubRejection, Rate,
    Rational, RescaleRejection, Rounding, RoundingSpec, Share, Signed, SignedDecimal,
    StaticCurrency, Unit, UnitMismatch, UnitScale, Unsigned,
    currencies::{Btc, Usd},
    dec, sdec,
};

type Cents = Money<Usd>;
type Sats = Money<Btc>;
type SignedCents = Money<Usd, DecimalAt<2, Signed>>;
type AnyMoney = Money<AnyCurrency>;
type AnySigned = Money<AnyCurrency, FixedPoint<UnitScale, Signed>>;

const USD: CurrencyCode = CurrencyCode::USD;
const BTC: CurrencyCode = CurrencyCode::BTC;

fn any(code: CurrencyCode, minor: u128) -> AnyMoney {
    AnyMoney::of_minor(code, minor)
}

fn any_signed(code: CurrencyCode, negative: bool, minor: u128) -> AnySigned {
    let m = AnySigned::of_minor(code, minor);
    if negative { -m } else { m }
}

fn signed_cents(negative: bool, units: u128) -> SignedCents {
    let m = SignedCents::from_minor(units);
    if negative { -m } else { m }
}

fn exact(num: u128, den: u128) -> Rational {
    Rational::try_new(num, den).unwrap()
}

fn rate(percent: Decimal, day_count: DayCount) -> AnnualRate {
    AnnualRate::from_percent(Quantity::new(percent, Percent), day_count).unwrap()
}

// ------------------------------------------------------------------ money

/// Written once over `C: Currency`.
fn total<C: Currency>(a: Money<C>, b: Money<C>) -> Result<Money<C>, QuantityRejection> {
    a.checked_add(b)
}

#[test]
fn one_function_serves_static_and_runtime_currencies() {
    assert_eq!(
        total(Cents::from_minor(100), Cents::from_minor(50))
            .unwrap()
            .number()
            .unscaled(),
        150
    );
    let usd = any(USD, 100);
    assert_eq!(total(usd, any(USD, 50)).unwrap(), any(USD, 150));
    assert!(matches!(
        total(usd, any(BTC, 50)),
        Err(QuantityRejection::UnitMismatch(_))
    ));
    assert!(matches!(
        total(any(USD, u128::MAX), any(USD, 1)),
        Err(QuantityRejection::Overflow(_))
    ));
    assert_eq!(usd.checked_sub(any(USD, 40)).unwrap(), any(USD, 60));
    assert!(matches!(
        usd.checked_sub(any(BTC, 1)),
        Err(QuantitySubRejection::UnitMismatch(_))
    ));
    assert!(matches!(
        usd.checked_sub(any(USD, 101)),
        Err(QuantitySubRejection::Negative(_))
    ));
}

#[test]
fn static_and_runtime_money_convert() {
    // A static amount at its minor scale becomes runtime minor units, and
    // back into any currency type, static or runtime.
    let cents = Cents::from_minor(150);
    let runtime: AnyMoney = cents.to_any();
    assert_eq!(
        (runtime.number().unscaled(), runtime.currency()),
        (150, USD)
    );
    assert_eq!(runtime.scale(), 2);
    let back: Cents = runtime.try_into_currency::<Usd>().unwrap();
    assert_eq!(back, cents);
    let same: AnyMoney = runtime.try_into_currency::<AnyCurrency>().unwrap();
    assert_eq!(same, runtime);
    assert!(matches!(
        runtime.try_into_currency::<Btc>(),
        Err(UnitMismatch)
    ));
    let signed = -Money::<Usd, DecimalAt<2, Signed>>::from_minor(5);
    let any_signed: AnySigned = signed.to_any();
    assert!(any_signed.is_negative());
    assert_eq!(any_signed.try_into_currency::<Usd>().unwrap(), signed);
    // Any other number keeps its mode.
    let floating = Money::<Usd, Decimal>::new(dec!(1.505), Usd);
    let runtime_floating = floating.with_any_currency();
    assert_eq!(runtime_floating.number(), floating.number());
    assert_eq!(
        runtime_floating.try_into_currency::<Usd>().unwrap(),
        floating
    );
    assert!(Btc::from_code(runtime.currency()).is_err());
    assert_eq!(cents.currency(), USD);
    assert_eq!(cents.unit(), Usd);
    assert_eq!(runtime.unit(), USD);
}

#[test]
fn the_scale_of_money_follows_the_currency() {
    assert_eq!(Cents::from_minor(1).scale(), 2);
    assert_eq!(any(USD, 1).scale(), 2);
    assert_eq!(any(BTC, 1).scale(), 8);
    assert_eq!(any(USD, 150).number().to_string(), "1.50");
    assert_eq!(any(BTC, 1).number().to_string(), "0.00000001");
    assert_eq!(any(USD, 123_456).formatted(), "$1,234.56");
    assert_eq!(any(USD, 123_456).canonical(), "1234.56 USD");
    assert_eq!(any_signed(USD, true, 500).formatted(), "-$5.00");
    assert_eq!(Usd.minor_scale(), 2);
    assert_eq!(Currency::minor_scale(BTC), 8);
    assert_eq!(Usd::MINOR_SCALE, 2);
    assert!(<Usd as Currency>::STATIC.is_some());
    assert!(<AnyCurrency as Currency>::STATIC.is_none());
    let text: &str = USD.as_ref();
    assert_eq!(text, "USD");
}

#[test]
fn runtime_money_has_no_order_across_currencies() {
    let usd = any(USD, 5);
    assert_eq!(usd.try_cmp(&any(USD, 6)).ok(), Some(Ordering::Less));
    assert_eq!(usd.try_cmp(&any(BTC, 6)).ok(), None);
    let minus = any_signed(USD, true, 5);
    let plus = any_signed(USD, false, 1);
    assert_eq!(minus.try_cmp(&plus).ok(), Some(Ordering::Less));
    assert_eq!(
        minus.try_cmp(&any_signed(USD, true, 6)).ok(),
        Some(Ordering::Greater)
    );
    assert_eq!(minus.try_cmp(&any_signed(BTC, true, 5)).ok(), None);
    assert!(matches!(
        minus.checked_add(any_signed(BTC, false, 1)),
        Err(QuantityRejection::UnitMismatch(_))
    ));
    let sum = minus.checked_add(plus).unwrap();
    assert_eq!(
        (sum.is_negative(), sum.number().unscaled(), sum.currency()),
        (true, 4, USD)
    );
}

#[test]
fn sixty_four_bit_accessors_reject_what_does_not_fit() {
    let tz = Rounding::TowardZero;
    assert_eq!(
        u64::try_from(DecimalAt::<0>::from_unscaled(150)).unwrap(),
        150
    );
    // An integer conversion is exact: round first.
    assert!(i64::try_from(signed_cents(true, 150).number()).is_err());
    let whole = signed_cents(true, 150)
        .number()
        .round::<AtScale<0>>(tz)
        .unwrap();
    assert_eq!(i64::try_from(whole).unwrap(), -1);
    let big = DecimalAt::<0, Signed>::from_parts(true, i64::MAX as u128);
    assert_eq!(i64::try_from(big).unwrap(), -i64::MAX);
    assert!(i64::try_from(DecimalAt::<0, Signed>::from_parts(true, 1u128 << 63)).is_err());
    assert!(i64::try_from(DecimalAt::<0, Signed>::from_parts(false, 1u128 << 63)).is_err());
}

#[test]
fn a_signed_difference_never_fails_and_adds_back() {
    let entitlement = Cents::from_minor(120);
    let posted = Cents::from_minor(100);
    let accrue = entitlement.signed_sub(posted).unwrap();
    assert_eq!(
        (accrue.is_negative(), accrue.number().unscaled()),
        (false, 20)
    );
    let reverse = posted.signed_sub(entitlement).unwrap();
    assert_eq!(
        (reverse.is_negative(), reverse.number().unscaled()),
        (true, 20)
    );
    let none = posted.signed_sub(posted).unwrap();
    assert!(none.is_zero() && !none.is_negative());
    // The extremes fit at one scale: a signed value holds any difference.
    let lowest = Cents::zero()
        .signed_sub(Cents::from_minor(u128::MAX))
        .unwrap();
    assert_eq!(
        (lowest.is_negative(), lowest.number().unscaled()),
        (true, u128::MAX)
    );
    // What was posted, plus the difference, is the entitlement.
    let back = entitlement.to_signed().checked_add(reverse).unwrap();
    assert_eq!(back.try_unsigned().unwrap(), posted);
    assert!(any(USD, 1).signed_sub(any(BTC, 1)).is_err());
    // A signed value reaches a posting as a direction and a magnitude.
    let (polarity, magnitude) = reverse.sign_and_magnitude();
    assert_eq!(
        (polarity, magnitude),
        (Polarity::Negative, Cents::from_minor(20))
    );
}

#[test]
fn splitting_and_allocating_keep_the_currency() {
    let third = Share::try_new(1, 3).unwrap();
    let (part, rest) = any(USD, 100).split_share(third, Rounding::TowardZero);
    assert_eq!((part, rest), (any(USD, 33), any(USD, 67)));

    // A signed split rounds the magnitude and keeps the sign on both parts.
    let loss = signed_cents(true, 100);
    let (part, rest) = loss.split_share(third, Rounding::TowardZero);
    assert_eq!((part.is_negative(), part.number().unscaled()), (true, 33));
    assert_eq!((rest.is_negative(), rest.number().unscaled()), (true, 67));
    assert_eq!(part.checked_add(rest).unwrap(), loss);
    let (part, rest) = loss.split_share(third, Rounding::AwayFromZero);
    assert_eq!(
        (part.number().unscaled(), rest.number().unscaled()),
        (34, 66)
    );
    let (part, rest) = signed_cents(true, 1).split_share(third, Rounding::TowardZero);
    assert!(part.is_zero() && !part.is_negative());
    assert_eq!((rest.is_negative(), rest.number().unscaled()), (true, 1));

    let parts = any(USD, 100)
        .allocate(&[1, 1, 1], Leftover::Spread)
        .unwrap();
    assert_eq!(parts, vec![any(USD, 33), any(USD, 33), any(USD, 34)]);
    let five = any(USD, 5).non_zero().unwrap();
    assert_eq!(five.get().currency(), USD);
}

// ------------------------------------------------------------------ numbers

#[test]
fn floating_to_integer_types() {
    // Integer accessors are exact; rounding is its own step.
    let whole = |v: Decimal, r| v.round::<AtScale<0>>(r).unwrap();
    assert!(u64::try_from(dec!(2.5)).is_err());
    assert_eq!(
        u64::try_from(whole(dec!(2.5), Rounding::TowardZero)).unwrap(),
        2
    );
    assert_eq!(
        u64::try_from(whole(dec!(2.5), Rounding::HalfAwayFromZero)).unwrap(),
        3
    );
    assert_eq!(u64::try_from(dec!(18446744073709551615)).unwrap(), u64::MAX);
    assert!(u64::try_from(whole(dec!(18446744073709551615.5), Rounding::AwayFromZero)).is_err());
    assert_eq!(
        u32::try_from(whole(dec!(4294967295.4), Rounding::TowardZero)).unwrap(),
        u32::MAX
    );
    assert!(u32::try_from(whole(dec!(4294967295.5), Rounding::HalfAwayFromZero)).is_err());
    let swhole = |v: SignedDecimal, r| v.round::<AtScale<0>>(r).unwrap();
    assert_eq!(
        i64::try_from(swhole(sdec!(-2.5), Rounding::TowardZero)).unwrap(),
        -2
    );
    assert_eq!(
        i64::try_from(swhole(sdec!(-2.5), Rounding::HalfAwayFromZero)).unwrap(),
        -3
    );
    assert_eq!(i64::try_from(sdec!(7)).unwrap(), 7);
    assert!(i64::try_from(sdec!(-9223372036854775808)).is_err());
    assert_eq!(Decimal::ONE, dec!(1));
    assert_eq!(SignedDecimal::ZERO, sdec!(0.00));
    assert_eq!(SignedDecimal::from(-7i64), sdec!(-7));
}

// ------------------------------------------------------------------ exact

#[test]
fn exact_arithmetic_is_exact() {
    let product = exact(1, 2).checked_mul(exact(2, 3)).unwrap();
    // In lowest terms (amendment 1): 2/6 arrives as 1/3.
    assert_eq!((product.num(), product.den()), (1, 3));
    assert_eq!(product, exact(1, 3));
    let sum = exact(1, 2).checked_add(exact(1, 3)).unwrap();
    assert_eq!((sum.num(), sum.den()), (5, 6));
    assert!(exact(u128::MAX, 1).checked_mul(exact(2, 1)).is_err());
    assert!(exact(1, u128::MAX).checked_mul(exact(1, 2)).is_err());
    assert!(exact(1, u128::MAX).checked_add(exact(1, 2)).is_err());
    let seven = Rational::<Unsigned>::from(7u64);
    assert_eq!((seven.num(), seven.den()), (7, 1));
    assert_eq!(exact(1, 3).cmp(&exact(1, 2)), Ordering::Less);
    assert_eq!(exact(2, 4).cmp(&exact(1, 2)), Ordering::Equal);
    assert_eq!(exact(1, 2).cmp(&exact(0, 5)), Ordering::Greater);
    // Mixed signs: a signed difference of two unsigned fractions.
    let a = Rational::<Signed>::from(exact(1, 4));
    let b = Rational::<Signed>::from(exact(1, 2));
    let d = a.checked_sub(b).unwrap();
    assert!(d.is_negative());
    assert_eq!(d, Rational::<Signed>::try_from_parts(true, 1, 4).unwrap());
    assert!(matches!(
        exact(1, 4).checked_sub(exact(1, 2)),
        Err(cala_units::SubRejection::Negative(_))
    ));
}

/// A loan's recovery threshold, `10000 / (10000 / pct + buffer)`, with no
/// rounded step: for 80 percent and a buffer of 5 it is `1000 / 13`.
#[test]
fn a_chain_of_exact_steps_stays_exact() {
    let pct = exact(80, 1);
    let buffer = exact(5, 1);
    let ten_thousand = Rational::<Unsigned>::from(10_000u64);
    let cover = ten_thousand
        .checked_mul(pct.inverse().unwrap())
        .unwrap()
        .checked_add(buffer)
        .unwrap();
    let recovery = ten_thousand.checked_mul(cover.inverse().unwrap()).unwrap();
    assert_eq!(recovery, exact(1000, 13));
    assert!(recovery < exact(77, 1));
    assert!(recovery > exact(76, 1));
}

/// A known failure case: a value rounded to many digits, turned back into a
/// fraction and multiplied by a price. Unreduced it would not fit two 128-bit
/// integers; with common factors cancelled first the exact product fits, and
/// one rounding gives the small answer (the fused multiply-and-round form is
/// gone, amendment 2).
#[test]
fn a_rounded_value_times_a_price_rounds_on_a_wide_product() {
    // 1/3 at 36 digits, as a fraction over 10^36.
    let third: DecimalAt<36> = exact(1, 3).round(Rounding::TowardZero).unwrap();
    let third = Rational::from(third);
    // 3 * 10^20 / 7: the product is (10^36 - 1) * 10^20 / (7 * 10^36).
    let price = exact(300_000_000_000_000_000_000, 7);
    let product = third.checked_mul(price).unwrap();
    // 10^22 / 7 cents, less a tiny amount, rounded down.
    let (cents, rest) = product
        .round_with_remainder::<AtScale<2>>(Rounding::TowardZero)
        .unwrap();
    assert_eq!(cents.unscaled(), 1_428_571_428_571_428_571_428);
    assert!(!rest.is_zero());
}

#[test]
fn every_crossing_returns_its_remainder() {
    // Exact to quantized: 2/3 at scale 2 is 0.66, remainder 2/3 of a cent.
    let (v, rest) = exact(2, 3)
        .round_with_remainder::<AtScale<2>>(Rounding::TowardZero)
        .unwrap();
    assert_eq!(v.unscaled(), 66);
    let f = rest.fraction();
    assert_eq!((f.is_negative(), f.num(), f.den()), (false, 2, 3));
    // Rounding up leaves a negative remainder.
    let (v, rest) = exact(2, 3)
        .round_with_remainder::<AtScale<2>>(Rounding::AwayFromZero)
        .unwrap();
    assert_eq!(v.unscaled(), 67);
    let f = rest.fraction();
    assert_eq!((f.is_negative(), f.num(), f.den()), (true, 1, 3));
    // Value == rounded + remainder, in whole units.
    let whole = rest.try_into_rational().unwrap();
    let back = Rational::<Signed>::from(Rational::from(v))
        .checked_add(whole)
        .unwrap();
    assert_eq!(back, Rational::<Signed>::from(exact(2, 3)));

    // Exact to a runtime scale, and through a spec.
    let six = AnyScale::try_new(6).unwrap();
    let v = exact(1, 7).round_to(six, Rounding::TowardZero).unwrap();
    assert_eq!(v.to_string(), "0.142857");
    let spec = RoundingSpec::try_new(3, Rounding::HalfAwayFromZero).unwrap();
    let v = exact(1, 7).round_with(spec).unwrap();
    assert_eq!(v.to_string(), "0.143");

    // `DecimalAt` to a coarser scale: the remainder is at the source scale.
    let cents = DecimalAt::<2>::from_unscaled(1_234);
    let (whole, rest) = cents
        .round_with_remainder::<AtScale<0>>(Rounding::HalfAwayFromZero)
        .unwrap();
    assert_eq!(
        (whole.unscaled(), rest.to_string()),
        (12, "0.34".to_string())
    );
    let (whole, rest) = cents
        .round_with_remainder::<AtScale<0>>(Rounding::AwayFromZero)
        .unwrap();
    assert_eq!(
        (whole.unscaled(), rest.to_string()),
        (13, "-0.66".to_string())
    );
    // To a finer scale: exact, nothing dropped.
    let (fine, rest) = cents
        .round_with_remainder::<AtScale<4>>(Rounding::TowardZero)
        .unwrap();
    assert_eq!((fine.unscaled(), rest.is_zero()), (123_400, true));
    // Widening then narrowing back returns the original.
    let back = fine.rescale::<AtScale<2>>().unwrap();
    assert_eq!(back, cents);
    // rescale: exactly or Inexact.
    assert!(matches!(
        cents.rescale::<AtScale<1>>(),
        Err(RescaleRejection::Inexact(_))
    ));
    assert!(matches!(
        exact(1, 3).rescale::<AtScale<10>>(),
        Err(RescaleRejection::Inexact(_))
    ));
    assert_eq!(exact(1, 4).rescale::<AtScale<2>>().unwrap().unscaled(), 25);
}

#[test]
fn negative_scales_count_thousands() {
    let k = DecimalAt::<-3>::try_from_unscaled(7).unwrap();
    assert_eq!((k.unscaled(), k.to_string()), (7, "7000".to_string()));
    let (r, rest) = DecimalAt::<0>::from_unscaled(7_499)
        .round_with_remainder::<AtScale<-3>>(Rounding::HalfAwayFromZero)
        .unwrap();
    assert_eq!((r.unscaled(), rest.to_string()), (7, "499".to_string()));
    assert!(DecimalAt::<-3>::try_from_unscaled(u128::MAX).is_err());
    let sum = k
        .checked_add(DecimalAt::<-3>::try_from_unscaled(5).unwrap())
        .unwrap();
    assert_eq!(sum.unscaled(), 12);
    let third: DecimalAt<-3> = exact(10_000, 3).round(Rounding::TowardZero).unwrap();
    assert_eq!(third.unscaled(), 3);
}

// ------------------------------------------------------------------ rates

type Price = Rate<Usd, Btc>;

#[test]
fn rates_are_exact_and_convert_with_one_rounding() {
    // One bitcoin is 50,000 dollars.
    let spot: Price = exact(50_000, 1).of(Per(Usd, Btc));
    let with_spread = spot.checked_mul(exact(101, 100)).unwrap();
    assert_eq!(with_spread.number(), exact(50_500, 1));
    assert_eq!(spot.try_cmp(&with_spread).unwrap(), Ordering::Less);
    let one_btc = Sats::from_minor(100_000_000);
    let (cents, rest): (Cents, _) = one_btc
        .convert(with_spread)
        .unwrap()
        .round_with_remainder(Rounding::TowardZero)
        .unwrap();
    assert_eq!(
        (cents.number().unscaled(), rest.is_zero()),
        (5_050_000, true)
    );
    // The rate from two amounts.
    let from_amounts: Price = Cents::from_minor(5_000_000)
        .rate_per(Sats::from_minor(100_000_000))
        .unwrap();
    assert_eq!(from_amounts.number(), exact(50_000, 1));

    // The same between runtime currencies, with a mismatch rejected.
    let runtime: AnyRate = Quantity::new(exact(50_000, 1), Per(USD, BTC));
    assert!(matches!(
        any(USD, 1).convert(runtime),
        Err(QuantityRejection::UnitMismatch(_))
    ));
    let usd = any(BTC, 100_000_000).convert(runtime).unwrap();
    assert_eq!(usd.unit(), USD);
    assert_eq!(usd.number(), exact(50_000, 1));
}

/// A bitcoin purchase: `fiat / (spot * (1 + spread))` in satoshis,
/// with the adjusted rate built exactly and one rounding.
#[test]
fn a_purchase_with_a_spread_rounds_once() {
    let spot: AnyRate = Quantity::new(exact(50_000, 1), Per(USD, BTC));
    let one_plus_spread = exact(1, 1).checked_add(exact(1, 100)).unwrap();
    let buy = spot
        .checked_mul(one_plus_spread)
        .unwrap()
        .inverse()
        .unwrap();
    assert_eq!(buy.unit(), Per(BTC, USD));

    // 1,000 dollars at 50,500 dollars a bitcoin: 1,980,198.0198 sats.
    let fiat = any(USD, 100_000);
    let exact_sats = fiat.convert(buy).unwrap();
    let sats: AnyMoney = exact_sats.round(Rounding::TowardZero).unwrap();
    assert_eq!(sats.number().unscaled(), 1_980_198);
    let sats: AnyMoney = exact_sats.round(Rounding::AwayFromZero).unwrap();
    assert_eq!(sats.number().unscaled(), 1_980_199);

    // One satoshi at the spot rate, in milli-cents: the scale is named.
    let fine: Quantity<AnyCurrency, DecimalAt<5>> = any(BTC, 1)
        .convert(spot)
        .unwrap()
        .round(Rounding::TowardZero)
        .unwrap();
    assert_eq!(fine.number().unscaled(), 50);
    assert!(matches!(
        any(BTC, 1).convert(buy),
        Err(QuantityRejection::UnitMismatch(_))
    ));
}

#[test]
fn percent_and_basis_points_convert_exactly() {
    let eighty = Quantity::new(exact(80, 1), Percent);
    // `number()` is the count of the unit; `try_into_ratio()` divides by it.
    assert_eq!(eighty.number(), exact(80, 1));
    let ratio: Rational = eighty.try_into_ratio().unwrap();
    assert_eq!(ratio, exact(4, 5));
    let percent = ratio.try_with_unit::<Percent>().unwrap();
    assert_eq!(percent.number(), exact(80, 1));
    let bp = ratio.try_with_unit::<BasisPoints>().unwrap();
    assert_eq!(bp.number(), exact(8000, 1));
    // Between two numeric units in one step, both ways.
    let direct: Quantity<BasisPoints, Rational> = eighty.try_with_unit::<BasisPoints>().unwrap();
    assert_eq!(direct, bp);
    assert_eq!(bp.try_with_unit::<Percent>().unwrap(), eighty);
    assert_eq!(
        exact(25, 1)
            .of(BasisPoints)
            .try_with_unit::<Percent>()
            .unwrap()
            .number(),
        exact(1, 4)
    );
    // A ratio in `0..=1` is a share.
    let share = Share::try_from(ratio).unwrap();
    assert_eq!((share.num(), share.den()), (4, 5));
    // Only an overflow fails.
    let huge = exact(u128::MAX, 1);
    assert!(huge.try_with_unit::<Percent>().is_err());
    assert!(huge.of(Percent).try_with_unit::<BasisPoints>().is_err());
    assert!(exact(1, u128::MAX).of(Percent).try_into_ratio().is_err());
}

// ------------------------------------------------------------------ interest

#[test]
fn a_daily_accrual_equals_the_period_and_rounds_once() {
    let balance = Cents::from_minor(100_000);
    let twelve = rate(dec!(12), DayCount::Actual360);
    let simple: Cents = balance
        .simple_interest(twelve, 30)
        .unwrap()
        .round(Rounding::HalfAwayFromZero)
        .unwrap();
    assert_eq!(simple.number().unscaled(), 1000);

    let mut accrual = InterestAccrual::new(Usd, AtScale::<2>, 2, DayCount::Actual360).unwrap();
    assert!(accrual.is_zero());
    for _ in 0..30 {
        accrual = accrual.accrue(balance, twelve, 1).unwrap();
    }
    let total: Cents = accrual
        .total()
        .unwrap()
        .round(Rounding::HalfAwayFromZero)
        .unwrap();
    assert_eq!(total, simple);
    assert_eq!(accrual.rate_scale(), 2);

    // One dollar at 10 percent for a year is ten cents. A day's interest is
    // 0.027 cents, so rounding each day and adding gives nothing.
    let dollar = Cents::from_minor(100);
    let ten = rate(dec!(10), DayCount::Actual365Fixed);
    let mut exact_accrual =
        InterestAccrual::new(Usd, AtScale::<2>, 0, DayCount::Actual365Fixed).unwrap();
    let mut rounded_daily = Cents::zero();
    for _ in 0..365 {
        exact_accrual = exact_accrual.accrue(dollar, ten, 1).unwrap();
        let day: Cents = dollar
            .simple_interest(ten, 1)
            .unwrap()
            .round(Rounding::HalfAwayFromZero)
            .unwrap();
        rounded_daily = rounded_daily.checked_add(day).unwrap();
    }
    let year: Cents = exact_accrual
        .total()
        .unwrap()
        .round(Rounding::HalfAwayFromZero)
        .unwrap();
    assert_eq!(year.number().unscaled(), 10);
    assert_eq!(rounded_daily.number().unscaled(), 0);
}

#[test]
fn an_accrual_takes_changing_balances_and_rates() {
    // Ten days at 12 percent, then twenty at 12.5: 1,027.77 cents.
    let balance = Cents::from_minor(100_000);
    let accrual = InterestAccrual::new(Usd, AtScale::<2>, 1, DayCount::Actual360)
        .unwrap()
        .accrue(balance, rate(dec!(12), DayCount::Actual360), 10)
        .unwrap()
        .accrue(balance, rate(dec!(12.5), DayCount::Actual360), 20)
        .unwrap();
    let total = accrual.total().unwrap();
    let at = |r| -> Cents { total.round(r).unwrap() };
    assert_eq!(at(Rounding::TowardZero).number().unscaled(), 1027);
    assert_eq!(at(Rounding::AwayFromZero).number().unscaled(), 1028);
    assert_eq!(at(Rounding::HalfAwayFromZero).number().unscaled(), 1028);

    // What to post against what was posted: an accrual, then a reversal.
    let due = at(Rounding::HalfAwayFromZero);
    let first = due.signed_sub(Cents::from_minor(1000)).unwrap();
    assert_eq!(
        (first.is_negative(), first.number().unscaled()),
        (false, 28)
    );
    let second = due.signed_sub(Cents::from_minor(1100)).unwrap();
    assert_eq!(
        (second.is_negative(), second.number().unscaled()),
        (true, 72)
    );
}

#[test]
fn an_accrual_rejects_exactly_what_it_cannot_hold() {
    let balance = Cents::from_minor(100_000);
    let day = DayCount::Actual360;
    let coarse = InterestAccrual::new(Usd, AtScale::<2>, 0, day).unwrap();
    assert!(matches!(
        coarse.accrue(balance, rate(dec!(12.5), day), 1),
        Err(AccrualRejection::ScaleOutOfRange(_))
    ));
    assert!(coarse.accrue(balance, rate(dec!(12), day), 1).is_ok());
    assert!(InterestAccrual::new(Usd, AtScale::<2>, 33, day).is_ok());
    assert!(InterestAccrual::new(Usd, AtScale::<2>, 34, day).is_err());

    // No days, no balance or no rate add nothing, whatever the other factors.
    let big = Cents::from_minor(u128::MAX);
    assert!(
        coarse
            .accrue(big, rate(dec!(12), day), 0)
            .unwrap()
            .is_zero()
    );
    assert!(
        coarse
            .accrue(big, AnnualRate::zero(day), 30)
            .unwrap()
            .is_zero()
    );
    assert!(
        coarse
            .accrue(Cents::zero(), rate(dec!(12), day), u32::MAX)
            .unwrap()
            .is_zero()
    );
    assert!(matches!(
        coarse.accrue(big, rate(dec!(12), day), 1),
        Err(AccrualRejection::Overflow(_))
    ));

    let runtime = InterestAccrual::new(USD, USD.natural_scale(), 2, day).unwrap();
    assert!(matches!(
        runtime.accrue(any(BTC, 1), rate(dec!(12), day), 1),
        Err(AccrualRejection::UnitMismatch(_))
    ));
    let accrued: AnyMoney = runtime
        .accrue(any(USD, 100_000), rate(dec!(12), day), 30)
        .unwrap()
        .total()
        .unwrap()
        .round(Rounding::TowardZero)
        .unwrap();
    assert_eq!(accrued, any(USD, 1000));
}

// ------------------------------------------------------- minor-unit conversions

#[test]
fn a_floating_value_converts_to_whole_minor_units() {
    let cents = Quantity::new(dec!(10.50), USD)
        .rescale::<cala_units::UnitScale>()
        .unwrap();
    assert_eq!(cents, any(USD, 1050));
    let typed: Cents = Quantity::new(dec!(7), Usd).rescale::<AtScale<2>>().unwrap();
    assert_eq!(typed, Cents::from_minor(700));
    let sats: Sats = Quantity::new(dec!(0.00000001), Btc)
        .rescale::<AtScale<8>>()
        .unwrap();
    assert_eq!(sats, Sats::from_minor(1));
    assert!(matches!(
        Quantity::new(dec!(10.501), USD).rescale::<cala_units::UnitScale>(),
        Err(RescaleRejection::Inexact(_))
    ));
    // Signed, and rounded.
    let debit = Quantity::new(sdec!(-10.50), USD)
        .rescale::<AtScale<2>>()
        .unwrap();
    assert_eq!(
        (debit.is_negative(), debit.number().unscaled()),
        (true, 1050)
    );
    let down: AnyMoney = Quantity::new(dec!(10.509), USD)
        .round(Rounding::TowardZero)
        .unwrap();
    assert_eq!(down, any(USD, 1050));
    let up: AnyMoney = Quantity::new(dec!(10.501), USD)
        .round(Rounding::AwayFromZero)
        .unwrap();
    assert_eq!(up, any(USD, 1051));
}

#[test]
fn min_max_and_floored_subtraction() {
    let five = any(USD, 5);
    let seven = any(USD, 7);
    assert_eq!(five.try_min(seven).unwrap(), five);
    assert_eq!(seven.try_min(five).unwrap(), five);
    assert_eq!(five.try_max(seven).unwrap(), seven);
    assert_eq!(seven.saturating_sub(five).unwrap(), any(USD, 2));
    assert_eq!(five.saturating_sub(seven).unwrap(), any(USD, 0));
    let btc = any(BTC, 5);
    assert!(five.try_min(btc).is_err());
    assert!(five.try_max(btc).is_err());
    assert!(five.saturating_sub(btc).is_err());
    assert!(five.try_cmp(&btc).is_err());

    let minus = any_signed(USD, true, 5);
    let plus = any_signed(USD, false, 1);
    assert_eq!(minus.try_min(plus).unwrap(), minus);
    assert_eq!(minus.try_max(plus).unwrap(), plus);

    // Mixed scales of one runtime currency compare and subtract by value.
    let a = Quantity::new(dec!(1.5), USD);
    let b = Quantity::new(dec!(2), USD);
    assert_eq!(a.try_min(b).unwrap(), a);
    assert_eq!(b.saturating_sub(a).unwrap(), Quantity::new(dec!(0.5), USD));
    assert_eq!(a.saturating_sub(b).unwrap(), Quantity::new(dec!(0), USD));
}

#[test]
fn share_from_exact() {
    let share = Share::try_from(exact(1, 4)).unwrap();
    assert_eq!(share.to_rational(), exact(1, 4));
    assert!(Share::try_from(exact(5, 4)).is_err());
}

#[test]
fn supply_caps_compare_by_value() {
    const CAP: u128 = 21_000_000 * 100_000_000;
    assert!(!Sats::from_minor(CAP).exceeds_max_supply());
    assert!(any(BTC, CAP + 1).exceeds_max_supply());
    let _: FixedPoint<AtScale<8>, Unsigned> = Sats::from_minor(CAP).number();
}
