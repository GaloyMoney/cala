//! Amendment 1 of the v2 design, from outside the crate: exact values in
//! lowest terms, directed rounding, the natural scale of a unit, and a unit
//! declared here that gets the crossings, conversions and stored forms from
//! two impls.

use cala_units::{
    AnyCurrency, AtScale, CurrencyCode, Decimal, DecimalAt, Dimensionless, FixedPoint, Money,
    Quantity, Rational, RescaleRejection, Rounding, Signed, SignedDecimal, Unit, UnitScale,
    Unsigned,
    currencies::{Btc, Usd},
};

// ---------------------------------------------- fits a scale (the ceiling)

fn value(text: &str) -> SignedDecimal {
    text.parse().unwrap()
}

#[test]
fn the_default_ceiling_of_usd_is_cents() {
    assert!(value("1.50").fits_scale(2));
    assert!(value("-1.50").fits_scale(2));
    // Trailing zeros finer than the ceiling are not digits.
    assert!(value("1.500000").fits_scale(2));
    assert!(!value("1.505").fits_scale(2));
    assert!(!value("-0.001").fits_scale(2));
}

#[test]
fn a_coarser_entry_is_accepted_whatever_its_size() {
    assert!(value("12").fits_scale(2));
    let max = SignedDecimal::try_from_parts(false, u128::MAX, 0).unwrap();
    assert!(max.fits_scale(38));
}

#[test]
fn an_override_can_be_finer_or_coarser() {
    assert!(value("0.123456").fits_scale(6));
    assert!(!value("0.1234567").fits_scale(6));
    assert!(value("7000").fits_scale(-3));
    assert!(!value("7001").fits_scale(-3));
    assert!(value("0").fits_scale(-38));
}

// -------------------------------------------------------- lowest terms

#[test]
fn rational_values_are_in_lowest_terms() {
    let half = Rational::<Unsigned>::try_new(2, 4).unwrap();
    assert_eq!((half.num(), half.den()), (1, 2));
    let zero = Rational::<Unsigned>::try_new(0, 7).unwrap();
    assert_eq!((zero.num(), zero.den()), (0, 1));
    // A fixed-point value with trailing zeros arrives without them.
    let x: Decimal = "1.5000".parse().unwrap();
    let e = Rational::from(x);
    assert_eq!((e.num(), e.den()), (3, 2));
    assert_eq!(
        Rational::<Unsigned>::try_new(6, 4).unwrap(),
        Rational::<Unsigned>::try_new(3, 2).unwrap()
    );
}

#[test]
fn two_rates_at_28_places_multiply_and_add_without_overflow() {
    // Read from a `DECIMAL(38,28)` column: n / 10^28. Unreduced, a product or
    // a sum needs a denominator of 10^56.
    let a = Rational::from("0.0500000000000000000000000000".parse::<Decimal>().unwrap());
    let b = Rational::from("1.2500000000000000000000000000".parse::<Decimal>().unwrap());
    let product = a.checked_mul(b).unwrap();
    assert_eq!((product.num(), product.den()), (1, 16));
    let sum = a.checked_add(b).unwrap();
    assert_eq!((sum.num(), sum.den()), (13, 10));
    let quotient = b.checked_div(a).unwrap();
    assert_eq!((quotient.num(), quotient.den()), (25, 1));
    let difference = b.checked_sub(a).unwrap();
    assert_eq!((difference.num(), difference.den()), (6, 5));

    // Two values whose 28-digit denominators do not cancel fully still meet
    // over the least common multiple.
    let p = Rational::<Unsigned>::try_new(1, 10u128.pow(28)).unwrap();
    let q = Rational::<Unsigned>::try_new(3, 10u128.pow(27)).unwrap();
    let s = p.checked_add(q).unwrap();
    assert_eq!((s.num(), s.den()), (31, 10u128.pow(28)));
    let m = p
        .checked_mul(Rational::<Unsigned>::try_new(10u128.pow(28), 7).unwrap())
        .unwrap();
    assert_eq!((m.num(), m.den()), (1, 7));
}

#[test]
fn exact_displays_as_a_fraction() {
    assert_eq!(
        Rational::<Unsigned>::try_new(6, 4).unwrap().to_string(),
        "3/2"
    );
    let negative = Rational::<Signed>::try_from_parts(true, 3, 2).unwrap();
    assert_eq!(negative.to_string(), "-3/2");
}

// ------------------------------------------------------- directed rounding

#[test]
fn ceiling_and_floor_on_both_signs() {
    let up = Rational::<Signed>::try_from_parts(false, 7, 3).unwrap(); // 2.333...
    let down = Rational::<Signed>::try_from_parts(true, 7, 3).unwrap(); // -2.333...
    let at = |e: Rational<Signed>, r| e.round::<AtScale<0>>(r).unwrap().to_string();
    assert_eq!(at(up, Rounding::Ceiling), "3");
    assert_eq!(at(up, Rounding::Floor), "2");
    assert_eq!(at(down, Rounding::Ceiling), "-2");
    assert_eq!(at(down, Rounding::Floor), "-3");
    // By magnitude, as before.
    assert_eq!(at(down, Rounding::AwayFromZero), "-3");
    assert_eq!(at(down, Rounding::TowardZero), "-2");
    // The remainder still makes up the difference.
    let (r, rest) = down
        .round_with_remainder::<AtScale<0>>(Rounding::Floor)
        .unwrap();
    assert_eq!(r.to_string(), "-3");
    assert_eq!(
        rest.fraction(),
        Rational::try_from_parts(false, 2, 3).unwrap()
    );

    // A fixed-point rescale follows the same directions.
    let v: SignedDecimal = "-1.25".parse().unwrap();
    let c = v.round::<AtScale<1>>(Rounding::Ceiling).unwrap();
    let f = v.round::<AtScale<1>>(Rounding::Floor).unwrap();
    assert_eq!(
        (c.to_string(), f.to_string()),
        ("-1.2".into(), "-1.3".into())
    );
    // On an unsigned value they are away from and toward zero.
    let u: Decimal = "1.25".parse().unwrap();
    let c = u.round::<AtScale<1>>(Rounding::Ceiling).unwrap();
    let f = u.round::<AtScale<1>>(Rounding::Floor).unwrap();
    assert_eq!((c.to_string(), f.to_string()), ("1.3".into(), "1.2".into()));
}

// ---------------------------------------------------------- natural scale

#[test]
fn money_with_no_number_named_counts_minor_units() {
    let cents: Money<Usd> = Money::from_minor(150);
    assert_eq!((cents.number().unscaled(), cents.scale()), (150, 2));
    let sats: Money<Btc> = Money::from_minor(1);
    assert_eq!(sats.scale(), 8);
    let runtime: Money<AnyCurrency> = Money::of_minor(CurrencyCode::Jpy, 7);
    assert_eq!((runtime.number().unscaled(), runtime.scale()), (7, 0));
    let signed = -cala_units::aliases::SignedAnyMinorUnits::of_minor(CurrencyCode::USD, 5);
    assert_eq!(signed.number().signed_unscaled().unwrap(), -5);
}

#[test]
fn rounding_to_the_natural_scale() {
    let third = Quantity::new(Rational::<Unsigned>::try_new(1, 3).unwrap(), Usd);
    // The target named as the unit's natural scale.
    let cents = third
        .round::<<Usd as Unit>::NaturalScale>(Rounding::TowardZero)
        .unwrap();
    assert_eq!((cents.number().unscaled(), cents.scale()), (33, 2));
    // The same, the target taken from the type.
    let typed: Money<Usd> = third.round(Rounding::TowardZero).unwrap();
    assert_eq!(typed, cents);
    let (_, rest): (Money<Usd>, _) = third.round_with_remainder(Rounding::TowardZero).unwrap();
    assert!(!rest.is_zero());

    // A runtime currency: the only way to a minor-unit number from an exact
    // value is through its natural scale.
    let any = Quantity::new(
        Rational::<Unsigned>::try_new(1, 4).unwrap(),
        CurrencyCode::USD,
    );
    let minor: Money<AnyCurrency> = any.rescale().unwrap();
    assert_eq!((minor.number().unscaled(), minor.scale()), (25, 2));
    let finer = Quantity::new(
        Rational::<Unsigned>::try_new(1, 8).unwrap(),
        CurrencyCode::USD,
    );
    assert!(matches!(
        finer.rescale::<UnitScale>(),
        Err(RescaleRejection::Inexact(_))
    ));
    let yen = Quantity::new(
        Rational::<Unsigned>::try_new(1, 2).unwrap(),
        CurrencyCode::Jpy,
    );
    assert!(matches!(
        yen.rescale::<UnitScale>(),
        Err(RescaleRejection::Inexact(_))
    ));

    // From a floating value.
    let floating: Money<AnyCurrency, Decimal> =
        Quantity::new("1.505".parse().unwrap(), CurrencyCode::USD);
    assert!(matches!(
        floating.rescale::<UnitScale>(),
        Err(RescaleRejection::Inexact(_))
    ));
    let minor = floating
        .round::<UnitScale>(Rounding::HalfAwayFromZero)
        .unwrap();
    assert_eq!(minor.number().unscaled(), 151);
    let (typed, rest): (Money<AnyCurrency>, _) = floating
        .round_with_remainder(Rounding::HalfAwayFromZero)
        .unwrap();
    assert_eq!(typed, minor);
    assert!(rest.is_negative());
}

// ------------------------------------------------ a unit declared here

/// A loan-to-value in percent, stored at twelve places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct LtvPercent;

impl Unit for LtvPercent {
    type NaturalScale = AtScale<12>;

    fn natural_scale(self) -> AtScale<12> {
        AtScale
    }

    fn same_unit(self, _: Self) -> bool {
        true
    }
}

impl Dimensionless for LtvPercent {
    const NAME: &'static str = "ltv_percent";

    fn per_one() -> u128 {
        100
    }

    fn unit() -> Self {
        LtvPercent
    }
}

#[test]
fn a_declared_unit_gets_the_natural_crossings_and_conversions() {
    let ratio = Rational::<Unsigned>::try_new(2, 3).unwrap();
    let ltv = Quantity::<LtvPercent, _>::try_from_ratio(ratio).unwrap();
    assert_eq!(ltv.number(), Rational::<Unsigned>::try_new(200, 3).unwrap());
    let stored: Quantity<LtvPercent> = ltv.round(Rounding::TowardZero).unwrap();
    assert_eq!(stored.number().to_string(), "66.666666666666");
    // Into a pure ratio and back returns the original.
    assert_eq!(ltv.try_into_ratio().unwrap(), ratio);
    let back = Quantity::<LtvPercent, _>::try_from_ratio(ltv.try_into_ratio().unwrap()).unwrap();
    assert_eq!(back, ltv);
    // Into another dimensionless unit, in one step, and back.
    let bp = ltv.try_into_unit::<cala_units::BasisPoints>().unwrap();
    assert_eq!(
        bp.number(),
        Rational::<Unsigned>::try_new(20_000, 3).unwrap()
    );
    assert_eq!(bp.try_into_unit::<LtvPercent>().unwrap(), ltv);
    let fixed: DecimalAt<12> = stored.number();
    let _: FixedPoint<AtScale<12>> = fixed;
}

#[cfg(feature = "serde")]
#[test]
fn a_declared_unit_gets_the_stored_form() {
    let stored: Quantity<LtvPercent> =
        Quantity::new(DecimalAt::from_unscaled(66_666_666_666_666), LtvPercent);
    let value = serde_json::to_value(stored).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"number": "66.666666666666", "unit": "ltv_percent"})
    );
    assert!(
        serde_json::from_value::<Quantity<LtvPercent>>(
            serde_json::json!({"number": "66.666666666666", "unit": "percent"})
        )
        .is_err()
    );
    let back: Quantity<LtvPercent> = serde_json::from_value(value).unwrap();
    assert_eq!(back, stored);
}

#[cfg(all(feature = "serde", feature = "json-schema"))]
#[test]
fn a_declared_unit_gets_the_schema() {
    let schema = schemars::schema_for!(Quantity<LtvPercent>);
    let props = schema.get("properties").unwrap();
    assert!(props.get("number").is_some());
    assert_eq!(
        props.get("unit").and_then(|u| u.get("const")),
        Some(&serde_json::json!("ltv_percent"))
    );
}
