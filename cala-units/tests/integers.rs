//! Integers in arithmetic: one integer type per sign (`u64` on an unsigned
//! value, `i64` on a signed one), so an unsuffixed literal infers; and the
//! conversions between numbers and every std integer type.

use cala_units::{
    CalcError, Decimal, DecimalAt, DivRejection, FixedPoint, Money, Rational, RescaleRejection,
    Rounding, Signed, SignedDecimal, SubRejection, Unsigned, currencies::Usd, dec, sdec,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type SignedCents = Money<Usd, DecimalAt<2, Signed>>;

fn r(num: u128, den: u128) -> Rational {
    Rational::try_new(num, den).unwrap()
}

fn sr(negative: bool, num: u128, den: u128) -> Rational<Signed> {
    Rational::<Signed>::try_from_parts(negative, num, den).unwrap()
}

// ------------------------------------------------------- unsigned receivers

#[test]
fn unsigned_money_takes_a_bare_literal() -> TestResult {
    let amount = Money::<Usd>::from_minor(150);
    // No suffix, and no type named for the result.
    let tripled = amount.checked_mul(3)?;
    assert_eq!(tripled, Money::<Usd>::from_minor(450));
    let third = amount.checked_div(3)?;
    assert_eq!(third.number(), r(1, 2));
    assert_eq!(amount.checked_mul(3)?, Money::<Usd>::from_minor(450));
    assert!(matches!(
        amount.checked_div(0),
        Err(DivRejection::DivisionByZero(_))
    ));

    // The one integer type is `u64`; another width is converted.
    assert_eq!(amount.checked_mul(3u64)?, tripled);
    assert_eq!(amount.checked_mul(u64::from(3u8))?, tripled);
    assert_eq!(amount.checked_mul(Rational::from(3u128))?.number(), r(9, 2));
    Ok(())
}

#[test]
fn unsigned_numbers_take_a_bare_literal() -> TestResult {
    let x: DecimalAt<2> = DecimalAt::<2>::from_unscaled(150);
    let tripled = x.checked_mul(3)?;
    assert_eq!(tripled.unscaled(), 450);
    assert_eq!(x.checked_div(3)?, r(1, 2));
    assert_eq!(x.checked_add(1)?, r(5, 2));
    assert_eq!(x.checked_sub(1)?, r(1, 2));
    assert!(matches!(x.checked_sub(2), Err(SubRejection::Negative(_))));

    let d: Decimal = dec!(1.5);
    let doubled = d.checked_mul(2)?;
    assert_eq!(doubled, dec!(3.0));
    assert_eq!(d.checked_div(3)?, r(1, 2));
    assert_eq!(d.checked_add(1)?, r(5, 2));
    assert_eq!(d.checked_sub(1)?, r(1, 2));

    let third = r(1, 3);
    let one = third.checked_mul(3)?;
    assert_eq!(one, r(1, 1));
    assert_eq!(third.checked_div(2)?, r(1, 6));
    assert_eq!(third.checked_add(2)?, r(7, 3));
    assert_eq!(r(7, 3).checked_sub(2)?, third);
    assert!(matches!(
        third.checked_sub(1),
        Err(SubRejection::Negative(_))
    ));
    Ok(())
}

#[test]
fn unsigned_values_take_a_bare_literal_in_calc() -> TestResult {
    let amount: Money<Usd> = Money::<Usd>::from_minor(10_000);
    let rate = r(3, 200);
    let surcharge = Money::<Usd>::from_minor(25);
    let fee: Money<Usd> = (amount.calc() * rate / 3 + surcharge)
        .round(Rounding::TowardZero)
        .done()?;
    assert_eq!(fee.number().unscaled(), 75);

    let tripled = (amount.calc() * 3).done()?;
    assert_eq!(tripled, Money::<Usd>::from_minor(30_000));
    let third = (amount.calc() / 3).done()?;
    assert_eq!(third.number(), r(100, 3));
    let named = amount.calc().mul(3).div(3).done()?;
    assert_eq!(named.number(), r(100, 1));

    let q = (r(1, 3).calc() * 3 / 2 + 1 - 1).done()?;
    assert_eq!(q, r(1, 2));
    let d = (dec!(1.5).calc() / 3 + 1).done()?;
    assert_eq!(d, r(3, 2));
    let x = (DecimalAt::<2>::from_unscaled(150).calc() * 3).done()?;
    assert_eq!(x.unscaled(), 450);
    Ok(())
}

// --------------------------------------------------------- signed receivers

#[test]
fn signed_values_take_bare_and_negative_literals() -> TestResult {
    let x: SignedDecimal = sdec!(1.5);
    let y = x.checked_mul(-3)?;
    assert_eq!(y, sdec!(-4.5));
    let z = x.checked_mul(3)?;
    assert_eq!(z, sdec!(4.5));
    assert_eq!(x.checked_div(-3)?, sr(true, 1, 2));
    assert_eq!(x.checked_add(-2)?, sr(true, 1, 2));
    assert_eq!(x.checked_sub(2)?, sr(true, 1, 2));
    assert!(matches!(
        x.checked_div(0),
        Err(DivRejection::DivisionByZero(_))
    ));

    let at: DecimalAt<2, Signed> = DecimalAt::<2, Signed>::from_parts(false, 150);
    let minus = at.checked_mul(-3)?;
    assert_eq!(minus.unscaled(), 450);
    assert!(minus.is_negative());
    assert_eq!(at.checked_mul(3)?.unscaled(), 450);

    let half = sr(false, 1, 2);
    assert_eq!(half.checked_mul(-3)?, sr(true, 3, 2));
    assert_eq!(half.checked_mul(3)?, sr(false, 3, 2));
    assert_eq!(half.checked_div(-2)?, sr(true, 1, 4));
    assert_eq!(half.checked_add(-1)?, sr(true, 1, 2));
    assert_eq!(half.checked_sub(1)?, sr(true, 1, 2));
    // The one integer type is `i64`; another width is converted.
    assert_eq!(half.checked_mul(-3i64)?, sr(true, 3, 2));
    assert_eq!(half.checked_mul(i64::from(2u8))?, sr(false, 1, 1));
    assert_eq!(
        half.checked_mul(Rational::<Signed>::from(i128::from(-2i8)))?,
        sr(true, 1, 1)
    );
    Ok(())
}

#[test]
fn to_signed_switches_an_unsigned_amount() -> TestResult {
    let amount = Money::<Usd>::from_minor(100);
    let minus = amount.to_signed().checked_mul(-3)?;
    assert!(minus.number().is_negative());
    assert_eq!(minus.number().unscaled(), 300);
    let plus = amount.to_signed().checked_mul(3)?;
    assert!(!plus.number().is_negative());
    assert_eq!(plus.number().unscaled(), 300);
    let part = amount.to_signed().checked_div(-4)?;
    assert_eq!(part.number(), sr(true, 1, 4));
    Ok(())
}

#[test]
fn signed_values_take_literals_in_calc() -> TestResult {
    let cents: SignedCents = Money::<Usd>::from_minor(100).to_signed();
    let minus = (cents.calc() * -3).done()?;
    assert_eq!(minus.number().unscaled(), 300);
    assert!(minus.number().is_negative());
    let plus = (cents.calc() * 3).done()?;
    assert!(!plus.number().is_negative());
    let part = (cents.calc() / -4).done()?;
    assert_eq!(part.number(), sr(true, 1, 4));

    let q = (sdec!(1.5).calc() * 2 / -3 + 2 - 1).done()?;
    assert_eq!(q, sr(false, 0, 1));
    let r2 = (sr(false, 1, 2).calc() * -1 - 1).done()?;
    assert_eq!(r2, sr(true, 3, 2));
    let e: Result<Rational<Signed>, CalcError> = (sdec!(1).calc() / 0).done();
    assert!(matches!(e, Err(CalcError::DivisionByZero(_))));
    Ok(())
}

// ----------------------------------------------------- no integer equality

#[test]
fn a_parsed_decimal_infers_in_an_equality() -> TestResult {
    // A number has no `PartialEq` with a primitive integer, so the other
    // side of `==` is a number and `parse` infers it.
    let d: Decimal = dec!(105.25);
    assert_eq!(d, "105.25".parse().unwrap());
    let s: SignedDecimal = sdec!(-105.25);
    assert_eq!(s, "-105.25".parse().unwrap());
    let at: DecimalAt<2> = DecimalAt::<2>::from_unscaled(10_525);
    assert_eq!(at, "105.25".parse().unwrap());
    // `Rational` has no `FromStr`; its equality infers a conversion.
    let seven: Rational = r(7, 1);
    assert_eq!(seven, 7u64.into());
    assert!(seven == Rational::from(7u8));
    Ok(())
}

// ------------------------------------------------------------- conversions

#[test]
fn integers_into_numbers() -> TestResult {
    // A bare literal infers `Rational<Signed>` (the `i32` fallback).
    let seven = Rational::from(7);
    assert_eq!(seven, sr(false, 7, 1));
    assert_eq!(Rational::from(-7), sr(true, 7, 1));
    assert_eq!(Rational::<Unsigned>::from(7u8), r(7, 1));
    assert_eq!(Rational::<Unsigned>::from(7usize), r(7, 1));
    assert_eq!(Rational::<Signed>::from(7u16), sr(false, 7, 1));
    assert_eq!(
        Rational::<Signed>::from(i128::MIN).num(),
        i128::MIN.unsigned_abs()
    );
    assert_eq!(Rational::<Signed>::from(-7isize), sr(true, 7, 1));

    assert_eq!(
        FixedPoint::<cala_units::AnyScale, Unsigned>::from(7u8),
        dec!(7)
    );
    assert_eq!(SignedDecimal::from(-7i8), sdec!(-7));
    assert_eq!(SignedDecimal::from(7usize), sdec!(7));

    let cents: DecimalAt<2> = DecimalAt::<2>::try_from(7u32)?;
    assert_eq!(cents.unscaled(), 700);
    let signed: DecimalAt<2, Signed> = DecimalAt::<2, Signed>::try_from(-7i64)?;
    assert_eq!(signed.unscaled(), 700);
    assert!(signed.is_negative());
    assert!(matches!(
        DecimalAt::<38>::try_from(u128::MAX),
        Err(RescaleRejection::Overflow(_))
    ));
    let thousands: DecimalAt<-3> = DecimalAt::<-3>::try_from(7_000u64)?;
    assert_eq!(thousands.unscaled(), 7);
    assert!(matches!(
        DecimalAt::<-3>::try_from(7_001u64),
        Err(RescaleRejection::Inexact(_))
    ));
    Ok(())
}

#[test]
fn numbers_into_integers() {
    assert_eq!(u8::try_from(dec!(255)).unwrap(), 255);
    assert!(matches!(
        u8::try_from(dec!(256)),
        Err(RescaleRejection::Overflow(_))
    ));
    assert!(matches!(
        u32::try_from(dec!(2.5)),
        Err(RescaleRejection::Inexact(_))
    ));
    assert_eq!(
        usize::try_from(DecimalAt::<2>::from_unscaled(300)).unwrap(),
        3
    );
    assert_eq!(i8::try_from(sdec!(-127)).unwrap(), -127);
    assert!(i8::try_from(sdec!(-128)).is_err());
    assert!(matches!(
        u64::try_from(sdec!(-1)),
        Err(RescaleRejection::Overflow(_))
    ));
    assert_eq!(u64::try_from(sdec!(0)).unwrap(), 0);
    assert_eq!(i128::try_from(sdec!(-7)).unwrap(), -7);
    assert_eq!(i64::try_from(dec!(7)).unwrap(), 7);

    assert_eq!(u16::try_from(r(14, 2)).unwrap(), 7);
    assert!(matches!(
        u16::try_from(r(1, 2)),
        Err(RescaleRejection::Inexact(_))
    ));
    assert!(matches!(
        u8::try_from(r(256, 1)),
        Err(RescaleRejection::Overflow(_))
    ));
    assert_eq!(isize::try_from(sr(true, 7, 1)).unwrap(), -7);
    assert!(matches!(
        u32::try_from(sr(true, 7, 1)),
        Err(RescaleRejection::Overflow(_))
    ));
}
