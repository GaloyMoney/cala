//! The naming and ergonomics pass: sums across representations, operations
//! that take any pure number, exact rescaling, and the std traits.

use cala_units::{
    AnyCurrency, AnyScale, AtScale, CurrencyCode, Decimal, DecimalAt, FixedPoint, Money, Per,
    Percent, Quantity, Rational, RescaleRejection, ScaleRejection, Share, Signed, SignedDecimal,
    Unsigned,
    currencies::{Btc, Usd},
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn r(num: u128, den: u128) -> Rational {
    Rational::try_new(num, den).unwrap()
}

#[test]
fn a_decimal_and_a_rational_add_and_subtract_to_a_rational() -> TestResult {
    let half: DecimalAt<1> = DecimalAt::<1>::from_unscaled(5);
    let third = r(1, 3);
    let sum: Rational = half.checked_add(third)?;
    assert_eq!(sum, r(5, 6));
    let diff: Rational = half.checked_sub(third)?;
    assert_eq!(diff, r(1, 6));
    assert!(third.checked_sub(half).is_err());
    // A rational plus a decimal, a rational or an integer is a rational.
    assert_eq!(third.checked_add(half)?, r(5, 6));
    assert_eq!(third.checked_add(third)?, r(2, 3));
    assert_eq!(third.checked_add(2)?, r(7, 3));
    // An integer is a rational through `From`, for either sign.
    assert_eq!(Rational::<Unsigned>::from(7u64), r(7, 1));
    assert_eq!(Rational::<Unsigned>::from(7u32), Rational::from(7u128));
    assert_eq!(
        Rational::<Signed>::from(-7i64),
        Rational::<Signed>::try_from_parts(true, 7, 1)?
    );
    assert_eq!(Rational::<Signed>::from(-7i32), Rational::from(-7i64));
    assert!(!Rational::<Signed>::from(0i64).is_negative());
    assert_eq!(
        third.signed_sub(half)?,
        Rational::<Signed>::try_from_parts(true, 1, 6)?
    );
    assert_eq!(third.saturating_sub(half)?, r(0, 1));
    // Two decimals still give a decimal, at the finer scale.
    let floating: Decimal = "0.25".parse()?;
    let sum: Decimal = half.checked_add(floating)?;
    assert_eq!(sum.to_string(), "0.75");
    Ok(())
}

#[test]
fn quantities_add_across_representations() -> TestResult {
    let cents = Money::<Usd>::from_minor(150);
    let exact = Quantity::new(r(1, 3), Usd);
    let sum: Quantity<Usd, Rational> = cents.checked_add(exact)?;
    assert_eq!(sum.number(), r(11, 6));
    let sum: Quantity<Usd, Rational> = exact.checked_add(cents)?;
    assert_eq!(sum.number(), r(11, 6));
    let diff: Quantity<Usd, Rational> = cents.checked_sub(exact)?;
    assert_eq!(diff.number(), r(7, 6));
    assert!(exact.checked_sub(cents).is_err());
    assert!(exact.signed_sub(cents)?.number().is_negative());
    assert!(exact.saturating_sub(cents)?.is_zero());
    Ok(())
}

#[test]
fn multiply_and_divide_take_any_pure_number() -> TestResult {
    let third = r(1, 3);
    let two: DecimalAt<0> = DecimalAt::<0>::from_unscaled(2);
    assert_eq!(third.checked_mul(two)?, r(2, 3));
    assert_eq!(third.checked_mul(3)?, r(1, 1));
    assert_eq!(third.checked_mul(Share::try_new(1, 2)?)?, r(1, 6));
    assert_eq!(third.checked_div(two)?, r(1, 6));
    assert_eq!(two.checked_mul(third)?, r(2, 3));
    assert_eq!(two.checked_div(4)?, r(1, 2));
    assert_eq!(Rational::from(two.checked_mul(two)?), r(4, 1));
    assert!(two.checked_div(0).is_err());
    Ok(())
}

#[test]
fn a_decimal_times_an_integer_keeps_its_type() -> TestResult {
    let x: DecimalAt<2> = DecimalAt::<2>::from_unscaled(150);
    let tripled: DecimalAt<2> = x.checked_mul(3)?;
    assert_eq!(tripled.unscaled(), 450);
    let tripled: DecimalAt<2> = x.checked_mul(3u64)?;
    assert_eq!(tripled.to_string(), "4.50");
    // The sign is kept, and zero is not negative.
    let y: SignedDecimal = "-1.25".parse()?;
    let doubled: SignedDecimal = y.checked_mul(2)?;
    assert_eq!(doubled.to_string(), "-2.50");
    assert!(!y.checked_mul(0)?.is_negative());
    // A negative scale keeps its whole units.
    let thousands: DecimalAt<-3> = DecimalAt::<-3>::try_from_unscaled(7)?;
    let more: DecimalAt<-3> = thousands.checked_mul(3)?;
    assert_eq!((more.unscaled(), more.scale()), (21, -3));
    // Overflow exactly when the units times the integer do not fit.
    let big: DecimalAt<2> = DecimalAt::<2>::from_unscaled(u128::MAX / 2);
    assert_eq!(big.checked_mul(2)?.unscaled(), u128::MAX - 1);
    assert!(big.checked_mul(3).is_err());
    // A quantity keeps its unit and its number type.
    let money: Money<Usd> = Money::<Usd>::from_minor(150).checked_mul(3)?;
    assert_eq!(money.number().unscaled(), 450);
    assert!(Money::<Usd>::from_minor(u128::MAX).checked_mul(2).is_err());
    Ok(())
}

#[test]
fn a_decimal_times_a_decimal_is_floating_at_the_summed_scale() -> TestResult {
    let a: DecimalAt<2> = DecimalAt::<2>::from_unscaled(150); // 1.50
    let b: DecimalAt<3> = DecimalAt::<3>::from_unscaled(1_250); // 1.250
    let product: Decimal = a.checked_mul(b)?;
    assert_eq!((product.unscaled(), product.scale()), (187_500, 5));
    assert_eq!(product.to_string(), "1.87500");
    // Signs multiply.
    let x: SignedDecimal = "-1.5".parse()?;
    let y: SignedDecimal = "0.5".parse()?;
    assert_eq!(x.checked_mul(y)?.to_string(), "-0.75");
    assert_eq!(x.checked_mul(x)?.to_string(), "2.25");
    // Negative scales sum too: 7 thousands times 1.5 is 105 hundreds.
    let thousands: DecimalAt<-3> = DecimalAt::<-3>::try_from_unscaled(7)?;
    let c: DecimalAt<1> = DecimalAt::<1>::from_unscaled(15);
    let mixed: Decimal = thousands.checked_mul(c)?;
    assert_eq!((mixed.unscaled(), mixed.scale()), (105, -2));
    assert_eq!(Rational::from(mixed), r(10_500, 1));
    // The summed scale must lie in -38..=38.
    let fine: Decimal = Decimal::try_new(1, 20)?;
    assert!(matches!(
        fine.checked_mul(fine),
        Err(ScaleRejection::ScaleOutOfRange(_))
    ));
    let coarse: Decimal = Decimal::try_new(1, -20)?;
    assert!(matches!(
        coarse.checked_mul(coarse),
        Err(ScaleRejection::ScaleOutOfRange(_))
    ));
    assert_eq!(fine.checked_mul(coarse)?.to_string(), "1");
    // The product of the units must fit.
    let big: Decimal = Decimal::try_new(u128::MAX, 2)?;
    assert!(matches!(
        big.checked_mul(a),
        Err(ScaleRejection::Overflow(_))
    ));
    // At a negative summed scale the whole units must fit.
    let wide: Decimal = Decimal::try_new(10u128.pow(20), 0)?;
    assert!(matches!(
        wide.checked_mul(coarse),
        Err(ScaleRejection::Overflow(_))
    ));
    // On quantities the unit is kept.
    let money: Money<Usd, Decimal> = Money::<Usd>::from_minor(150).checked_mul(b)?;
    assert_eq!(money.number().to_string(), "1.87500");
    Ok(())
}

#[test]
fn anything_times_a_rational_or_a_share_is_a_rational() -> TestResult {
    let a: DecimalAt<2> = DecimalAt::<2>::from_unscaled(150);
    let by_rational: Rational = a.checked_mul(r(1, 3))?;
    assert_eq!(by_rational, r(1, 2));
    let by_share: Rational = a.checked_mul(Share::try_new(1, 3)?)?;
    assert_eq!(by_share, r(1, 2));
    let from_rational: Rational = r(1, 3).checked_mul(a)?;
    assert_eq!(from_rational, r(1, 2));
    let money: Money<Usd, Rational> = Money::<Usd>::from_minor(150).checked_mul(r(1, 3))?;
    assert_eq!(money.number(), r(1, 2));
    Ok(())
}

#[test]
fn a_quantity_is_written_number_of_unit() -> TestResult {
    let third = r(1, 3).of(Percent);
    assert_eq!(third, Quantity::new(r(1, 3), Percent));
    let rate: Decimal = "12.5".parse()?;
    let percent = rate.of(Percent);
    assert_eq!(percent.number(), rate);
    let fixed: Money<Usd, DecimalAt<2>> = DecimalAt::<2>::from_unscaled(150).of(Usd);
    assert_eq!(fixed, Money::<Usd>::from_minor(150));
    let spot = r(50_000, 1).of(Per(Usd, Btc));
    assert_eq!(spot.unit(), Per(Usd, Btc));
    Ok(())
}

#[test]
fn dividing_by_the_same_unit_gives_a_pure_rational() -> TestResult {
    let ratio: Rational =
        Money::<Usd>::from_minor(250).checked_div(Money::<Usd>::from_minor(1_000))?;
    assert_eq!(ratio, r(1, 4));
    let exact = Money::<Usd>::from_minor(1).checked_div(3)?;
    let ratio: Rational = exact.checked_div(Money::<Usd>::from_minor(1))?;
    assert_eq!(ratio, r(1, 3));
    let usd = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 1);
    let eur = Money::<AnyCurrency>::of_minor(CurrencyCode::Eur, 1);
    assert!(usd.checked_div(eur).is_err());
    assert_eq!(usd.checked_div(usd)?, r(1, 1));
    assert!(
        usd.checked_div(Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 0))
            .is_err()
    );
    // A signed ratio becomes a share only in `0..=1`.
    let negative = Rational::<Signed>::try_from_parts(true, 1, 4)?;
    assert!(Share::try_from(negative).is_err());
    let quarter = Share::try_from(Rational::<Signed>::try_from_parts(false, 1, 4)?)?;
    assert_eq!((quarter.num(), quarter.den()), (1, 4));
    Ok(())
}

#[test]
fn rescale_is_exact_with_the_target_from_the_type_or_at_run_time() -> TestResult {
    let cents: DecimalAt<2> = DecimalAt::<2>::from_unscaled(150);
    let fine: DecimalAt<6> = cents.rescale()?;
    assert_eq!(fine.unscaled(), 1_500_000);
    let back: DecimalAt<2> = fine.rescale()?;
    assert_eq!(back, cents);
    assert!(matches!(
        DecimalAt::<3>::from_unscaled(1505).rescale::<AtScale<2>>(),
        Err(RescaleRejection::Inexact(_))
    ));
    let runtime: Decimal = cents.rescale_to(AnyScale::try_new(4)?)?;
    assert_eq!(runtime.to_string(), "1.5000");
    assert!(cents.rescale_to(AnyScale::try_new(1)?).is_ok());
    assert!(cents.rescale_to(AnyScale::try_new(0)?).is_err());
    // A rational to a decimal, exactly or not at all.
    let quarter: DecimalAt<2> = r(1, 4).rescale()?;
    assert_eq!(quarter.unscaled(), 25);
    assert!(r(1, 3).rescale::<AtScale<10>>().is_err());
    assert_eq!(
        r(1, 4).rescale_to(AnyScale::try_new(3)?)?.to_string(),
        "0.250"
    );
    // On quantities.
    let money = Money::<Usd>::from_minor(150);
    let fine: Money<Usd, DecimalAt<6>> = money.rescale()?;
    assert_eq!(fine.number().unscaled(), 1_500_000);
    assert_eq!(
        money.rescale_to(AnyScale::try_new(3)?)?.number().unscaled(),
        1_500
    );
    assert_eq!(cents.to_rational(), r(3, 2));
    Ok(())
}

#[test]
fn negation_conversions_and_comparison_use_the_std_traits() -> TestResult {
    let x: SignedDecimal = "1.50".parse()?;
    assert_eq!((-x).to_string(), "-1.50");
    assert_eq!(-(-x), x);
    let q = Rational::<Signed>::try_from_parts(true, 1, 3)?;
    assert_eq!(-q, Rational::<Signed>::try_new(1, 3)?);
    let money = Money::<Usd, DecimalAt<2, Signed>>::from_minor(5);
    assert!((-money).is_negative());

    let unsigned: Decimal = Decimal::try_from(x)?;
    assert_eq!(unsigned.to_string(), "1.50");
    assert!(Decimal::try_from(-x).is_err());
    assert!(Rational::<Unsigned>::try_from(q).is_err());
    let share = Share::try_from(r(1, 4))?;
    assert_eq!((share.num(), share.den()), (1, 4));
    assert_eq!(share.to_rational(), r(1, 4));

    // Ord, min and max come from the std traits.
    let (a, b): (Decimal, Decimal) = ("1.5".parse()?, "1.25".parse()?);
    assert!(a > b);
    assert_eq!(a.max(b), a);
    assert_eq!(a.min(b), b);
    assert!(r(1, 3) < r(1, 2));
    assert_eq!(r(1, 3).max(r(1, 2)), r(1, 2));
    Ok(())
}

#[test]
fn try_new_works_for_either_sign() -> TestResult {
    let u: FixedPoint<AnyScale, Unsigned> = FixedPoint::<AnyScale, _>::try_new(150, 2)?;
    let s: FixedPoint<AnyScale, Signed> = FixedPoint::<AnyScale, _>::try_new(150, 2)?;
    assert_eq!(u.to_string(), s.to_string());
    assert!(!s.is_negative());
    let s: Rational<Signed> = Rational::try_new(2, 4)?;
    assert_eq!((s.num(), s.den(), s.is_negative()), (1, 2, false));
    assert!(Rational::<Signed>::try_from_parts(true, 2, 4)?.is_negative());
    assert!(SignedDecimal::try_from_parts(true, 150, 2)?.is_negative());
    Ok(())
}
