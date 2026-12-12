//! `Calc`: a chain gives the same value and the same type as the plain
//! methods with `?` at each step, and the first error wins.

use cala_units::{
    AnyCurrency, Calc, CalcError, CurrencyCode, Decimal, DecimalAt, FixedPoint, Money, Per,
    Quantity, Rate, Rational, Rounding, RoundingSpec, Share, Signed, SubUnitScale, Unsigned,
    currencies::{Btc, Usd},
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn r(num: u128, den: u128) -> Rational {
    Rational::try_new(num, den).unwrap()
}

#[test]
fn a_chain_matches_the_steps_with_question_marks() -> TestResult {
    let amount = Money::<Usd>::from_minor(10_000);
    let surcharge = Money::<Usd>::from_minor(25);
    let rate = r(3, 200);

    // Step by step.
    let scaled: Money<Usd, Rational> = amount.checked_mul(rate)?;
    let third: Money<Usd, Rational> = scaled.checked_div(3)?;
    let with_surcharge: Money<Usd, Rational> = third.checked_add(surcharge)?;
    let plain: Money<Usd> = with_surcharge.round(Rounding::TowardZero)?;

    // One chain.
    let chained: Money<Usd> = (amount.calc() * rate / 3 + surcharge)
        .round(Rounding::TowardZero)
        .done()?;
    assert_eq!(chained, plain);
    assert_eq!(chained.number().unscaled(), 75);

    // The named methods are what the operators call.
    let named: Money<Usd> = amount
        .calc()
        .mul(rate)
        .div(3)
        .add(surcharge)
        .round(Rounding::TowardZero)
        .done()?;
    assert_eq!(named, plain);
    Ok(())
}

#[test]
fn the_types_follow_the_plain_methods() -> TestResult {
    let cents = Money::<Usd>::from_minor(150);
    let fee = Money::<Usd>::from_minor(5);

    // An integer chain stays in cents: no rounding step is needed.
    let total: Money<Usd> = (cents.calc() * 3 + fee).done()?;
    assert_eq!(total, cents.checked_mul(3)?.checked_add(fee)?);
    assert_eq!(total.number().unscaled(), 455);

    // A decimal times a decimal is floating, at the summed scale.
    let factor: DecimalAt<3> = DecimalAt::<3>::from_unscaled(1_250);
    let scaled: Money<Usd, Decimal> = (cents.calc() * factor).done()?;
    assert_eq!(scaled, cents.checked_mul(factor)?);
    assert_eq!(scaled.number().to_string(), "1.87500");

    // A share gives a rational.
    let half = Share::try_new(1, 2)?;
    let part: Money<Usd, Rational> = (cents.calc() * half).done()?;
    assert_eq!(part, cents.checked_mul(half)?);

    // Dividing by a quantity of the same unit gives a pure rational.
    let ratio: Rational = (fee.calc() / cents).done()?;
    assert_eq!(ratio, fee.checked_div(cents)?);
    assert_eq!(ratio, r(1, 30));

    // Minor units and sub-minor units of a runtime currency join at the
    // finer scale.
    let minor = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 150);
    let fine: Money<AnyCurrency, FixedPoint<SubUnitScale<10>>> = minor.rescale()?;
    let joined = (minor.calc() + fine).done()?;
    assert_eq!(joined, minor.checked_add(fine)?);
    let _: Money<AnyCurrency, FixedPoint<SubUnitScale<10>>> = joined;

    // Pure numbers chain too.
    let x: DecimalAt<2> = DecimalAt::<2>::from_unscaled(150);
    let tripled: DecimalAt<2> = (x.calc() * 3).done()?;
    assert_eq!(tripled.unscaled(), 450);
    let product: Decimal = (x.calc() * factor).done()?;
    assert_eq!(product, x.checked_mul(factor)?);
    let q: Rational = (r(1, 3).calc() * x / 2 + r(1, 4) - r(1, 8)).done()?;
    assert_eq!(
        q,
        r(1, 3)
            .checked_mul(x)?
            .checked_div(2)?
            .checked_add(r(1, 4))?
            .checked_sub(r(1, 8))?
    );
    Ok(())
}

#[test]
fn rounding_mid_chain_and_going_on() -> TestResult {
    let principal = Money::<Usd>::from_minor(100_000);
    let rate = r(1, 300);
    // Round the interest to cents, then add the principal: still cents.
    let owed: Money<Usd> = ((principal.calc() * rate)
        .round::<cala_units::AtScale<2>>(Rounding::TowardZero)
        + principal)
        .done()?;
    let interest: Money<Usd> = principal.checked_mul(rate)?.round(Rounding::TowardZero)?;
    assert_eq!(owed, interest.checked_add(principal)?);
    assert_eq!(owed.number().unscaled(), 100_333);
    Ok(())
}

#[test]
fn both_sides_can_be_in_progress() -> TestResult {
    let a = Money::<Usd>::from_minor(100);
    let b = Money::<Usd>::from_minor(200);
    let x = r(1, 2);
    let y = r(1, 4);
    let blend: Money<Usd> = (a.calc() * x + b.calc() * y)
        .round(Rounding::TowardZero)
        .done()?;
    assert_eq!(blend.number().unscaled(), 100);
    assert_eq!(
        blend,
        a.checked_mul(x)?
            .checked_add(b.checked_mul(y)?)?
            .round(Rounding::TowardZero)?
    );
    Ok(())
}

#[test]
fn the_first_error_wins() {
    let usd = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 100);
    let eur = Money::<AnyCurrency>::of_minor(CurrencyCode::Eur, 100);
    let zero = Rational::<Unsigned>::from(0u64);

    // The division fails first; the later mismatch is never reached.
    let result = (usd.calc() / zero + eur).done();
    assert!(matches!(result, Err(CalcError::DivisionByZero(_))));

    // The mismatch fails first; the later division is never reached.
    let result = ((usd.calc() + eur) / zero).done();
    assert!(matches!(result, Err(CalcError::UnitMismatch(_))));

    // With two carriers the left error wins, then the right.
    let left = usd.calc() / zero;
    let right = usd.calc() + eur;
    assert!(matches!(
        (left + right).done(),
        Err(CalcError::DivisionByZero(_))
    ));
    let fine = usd.calc() * 2;
    let broken = usd.calc() + eur;
    assert!(matches!(
        (fine + broken).done(),
        Err(CalcError::UnitMismatch(_))
    ));

    // Every plain failure arrives as its leaf.
    let big: Decimal = Decimal::try_new(u128::MAX, 0).unwrap();
    assert!(matches!(
        (big.calc() * 2).done(),
        Err(CalcError::Overflow(_))
    ));
    let fine_scale: Decimal = Decimal::try_new(1, 20).unwrap();
    assert!(matches!(
        (fine_scale.calc() * fine_scale).done(),
        Err(CalcError::ScaleOutOfRange(_))
    ));
    assert!(matches!(
        (r(1, 4).calc() - r(1, 2)).done(),
        Err(CalcError::Negative(_))
    ));
    assert!(matches!(
        r(1, 3).calc().rescale::<cala_units::AtScale<2>>().done(),
        Err(CalcError::Inexact(_))
    ));
}

#[test]
fn an_operator_on_a_plain_value_starts_the_calculation() -> TestResult {
    let amount = Money::<Usd>::from_minor(10_000);
    let surcharge = Money::<Usd>::from_minor(25);
    let rate = r(3, 200);

    // The same carrier as `amount.calc() * rate`, at every step.
    let plain: Calc<Money<Usd, Rational>> = amount * rate;
    assert_eq!(plain.done()?, (amount.calc() * rate).done()?);
    let exact = (amount * rate / 3 + surcharge).done()?;
    assert_eq!(exact, (amount.calc() * rate / 3 + surcharge).done()?);

    // An integer multiple and a sum keep the type, with no rounding.
    let total: Money<Usd> = (amount * 3 + surcharge).done()?;
    assert_eq!(total.number().unscaled(), 30_025);
    let less: Money<Usd> = (amount - surcharge).done()?;
    assert_eq!(less.number().unscaled(), 9_975);

    // Neither side needs `calc()`.
    let a = Money::<Usd>::from_minor(100);
    let b = Money::<Usd>::from_minor(200);
    let blend = (a * r(1, 2) + b * r(1, 4)).done()?;
    assert_eq!(blend, (a.calc() * r(1, 2) + b.calc() * r(1, 4)).done()?);

    // Pure numbers.
    let x: DecimalAt<2> = DecimalAt::<2>::from_unscaled(150);
    let product: Decimal = (x * x).done()?;
    assert_eq!(product.to_string(), "2.2500");
    let q: Rational = (r(1, 3) * x / 2 + r(1, 4) - r(1, 8)).done()?;
    assert_eq!(q, (r(1, 3).calc() * x / 2 + r(1, 4) - r(1, 8)).done()?);
    let ratio: Rational = (surcharge / amount).done()?;
    assert_eq!(ratio, r(1, 400));

    // A signed value takes a negative literal, and `-x` stays a plain value.
    let refund = (-amount.to_signed() * 3).done()?;
    assert_eq!(refund, (amount.to_signed().calc() * -3).done()?);
    Ok(())
}

#[test]
fn an_operator_on_a_plain_value_keeps_the_first_error() {
    let usd = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 100);
    let eur = Money::<AnyCurrency>::of_minor(CurrencyCode::Eur, 100);
    let zero = Rational::<Unsigned>::from(0u64);

    assert!(matches!(
        (usd / zero + eur).done(),
        Err(CalcError::DivisionByZero(_))
    ));
    assert!(matches!(
        ((usd + eur) / zero).done(),
        Err(CalcError::UnitMismatch(_))
    ));
    // Two calculations: the left error wins, then the right.
    assert!(matches!(
        (usd / zero + (usd + eur)).done(),
        Err(CalcError::DivisionByZero(_))
    ));
    assert!(matches!(
        (usd * 2 + (usd + eur)).done(),
        Err(CalcError::UnitMismatch(_))
    ));
    assert!(matches!(
        (r(1, 4) - r(1, 2)).done(),
        Err(CalcError::Negative(_))
    ));
}

#[test]
fn rounding_written_first_is_round_then_done() -> TestResult {
    let principal = Money::<Usd>::from_minor(100_000);
    let rate = r(1, 300);

    // The scale comes from the type the result is bound to.
    let interest: Money<Usd> = Rounding::TowardZero.round(principal * rate)?;
    assert_eq!(
        interest,
        (principal.calc() * rate)
            .round(Rounding::TowardZero)
            .done()?
    );
    assert_eq!(interest.number().unscaled(), 333);

    // A calculation in progress and a plain value both round.
    let exact: Money<Usd, Rational> = principal.checked_mul(rate)?;
    let same: Money<Usd> = Rounding::TowardZero.round(exact)?;
    assert_eq!(same, interest);
    let up: Money<Usd> = Rounding::AwayFromZero.round(exact.calc())?;
    assert_eq!(up.number().unscaled(), 334);

    // Mid-expression the type is named, and the calculation goes on.
    let owed = (Rounding::TowardZero.round::<Money<Usd>>(principal * rate)? + principal).done()?;
    assert_eq!(owed.number().unscaled(), 100_333);

    // Pure numbers.
    let third: DecimalAt<2> = Rounding::HalfAwayFromZero.round(r(1, 3))?;
    assert_eq!(third.to_string(), "0.33");
    let x: DecimalAt<4> = DecimalAt::<4>::from_unscaled(12_345);
    let cents: DecimalAt<2> = Rounding::HalfAwayFromZero.round(x * 2)?;
    assert_eq!(cents.to_string(), "2.47");

    // An error in the calculation is the result.
    let zero = Rational::<Unsigned>::from(0u64);
    let failed: Result<Money<Usd>, CalcError> = Rounding::TowardZero.round(principal / zero);
    assert!(matches!(failed, Err(CalcError::DivisionByZero(_))));
    Ok(())
}

#[test]
fn a_rounding_spec_written_first_is_round_to_then_done() -> TestResult {
    let principal = Money::<Usd>::from_minor(100_000);
    let rate = r(1, 300);
    let spec = RoundingSpec::try_new(4, Rounding::HalfAwayFromZero)?;

    let interest = spec.round(principal * rate)?;
    assert_eq!(
        interest,
        (principal.calc() * rate)
            .round_to(spec.scale_marker(), spec.rounding())
            .done()?
    );
    assert_eq!(interest.number().to_string(), "3.3333");

    // A plain value, a quantity or a pure number.
    let exact: Money<Usd, Rational> = principal.checked_mul(rate)?;
    assert_eq!(spec.round(exact)?, interest);
    assert_eq!(spec.round(r(2, 3))?.to_string(), "0.6667");
    let x: DecimalAt<6> = DecimalAt::<6>::from_unscaled(1_234_565);
    assert_eq!(spec.round(x)?.to_string(), "1.2346");

    let zero = Rational::<Unsigned>::from(0u64);
    assert!(matches!(
        spec.round(principal / zero),
        Err(CalcError::DivisionByZero(_))
    ));
    Ok(())
}

#[test]
fn conversions_and_signed_steps_stay_in_the_chain() -> TestResult {
    let spot: Rate<Usd, Btc> = r(50_000, 1).of(Per(Usd, Btc));
    let one_btc = Money::<Btc>::from_minor(100_000_000);

    let cents: Money<Usd> = one_btc
        .calc()
        .convert(spot)
        .round(Rounding::TowardZero)
        .done()?;
    assert_eq!(cents, one_btc.convert(spot)?.round(Rounding::TowardZero)?);

    let sats: Money<Btc> = Money::<Usd>::from_minor(100_000)
        .calc()
        .convert(spot.calc().inverse().done()?)
        .round(Rounding::TowardZero)
        .done()?;
    assert_eq!(sats.number().unscaled(), 2_000_000);

    let a = Money::<Usd>::from_minor(100);
    let b = Money::<Usd>::from_minor(250);
    let delta: Money<Usd, DecimalAt<2, Signed>> = a.calc().signed_sub(b).done()?;
    assert!(delta.is_negative());
    assert_eq!(delta, a.signed_sub(b)?);
    let negated = (-a.calc().signed_sub(b)).done()?;
    assert_eq!(negated, -delta);
    assert!(a.calc().saturating_sub(b).done()?.is_zero());

    // What the carrier has no method for goes through `and_then`.
    let ratio: Rational = (a.calc() / b).done()?;
    let share: Share = Calc::and_then(ratio.calc(), Share::try_from).done()?;
    assert_eq!((share.num(), share.den()), (2, 5));
    let quantity: Quantity<Usd, Rational> = a.calc().and_then(|v| v.checked_mul(ratio)).done()?;
    assert_eq!(quantity, a.checked_mul(ratio)?);
    Ok(())
}
