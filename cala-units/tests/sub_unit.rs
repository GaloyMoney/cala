//! Amendment 2: money finer than minor units, arithmetic in `Rational`, one
//! explicit rounding to a declared type.

use cala_units::{
    AnyCurrency, CurrencyCode, FixedPoint, Money, Quantity, Rational, Rounding, Share, Signed,
    SubUnitScale, Unsigned,
    currencies::{Eur, Usd},
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// What an application declares: money at natural + 10 places.
type SubMinorUnits<C> = Money<C, FixedPoint<SubUnitScale<10>>>;
type AnySubMinorUnits = SubMinorUnits<AnyCurrency>;

/// An fx cost pool, for a runtime currency pair: a pool of 109.89 USD
/// over 100 EUR, a disposal of 50 EUR, proceeds of 56.00 USD.
#[test]
fn the_cost_pool_for_a_runtime_pair() -> TestResult {
    let total_cost: AnySubMinorUnits =
        Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 10_989).rescale()?;
    let total_quantity = Money::<AnyCurrency>::of_minor(CurrencyCode::Eur, 10_000);
    let quantity = Money::<AnyCurrency>::of_minor(CurrencyCode::Eur, 5_000);
    let proceeds = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 5_600);

    let proportional_cost: AnySubMinorUnits = total_cost
        .checked_mul(quantity.checked_div(total_quantity)?)?
        .round(Rounding::TowardZero)?;
    assert_eq!(proportional_cost.number().to_string(), "54.945000000000");

    // Minor units and sub-minor units of one runtime currency join at the
    // sub-unit scale: the snippet of the handoff, as written.
    let gain_or_loss = proceeds.signed_sub(proportional_cost)?;
    assert_eq!(gain_or_loss.number().to_string(), "1.055000000000");
    Ok(())
}

/// Each row of `Join`: the result is at the finer scale, the value exact.
#[test]
fn every_join_row_adds_at_the_finer_scale() -> TestResult {
    use cala_units::{AtScale, Decimal, DecimalAt};
    // Equal static scales, including a negative one.
    let a: DecimalAt<2> =
        DecimalAt::<2>::from_unscaled(150).checked_add(DecimalAt::<2>::from_unscaled(1))?;
    assert_eq!(a.unscaled(), 151);
    let d: DecimalAt<-3> = DecimalAt::<-3>::try_from_unscaled(2)?
        .checked_add(DecimalAt::<-3>::try_from_unscaled(5)?)?;
    assert_eq!(d.to_string(), "7000");
    // Different static scales: convert one side exactly, the target taken
    // from the type, then add.
    let cents = Money::<Usd>::from_minor(150);
    let fine: Money<Usd, DecimalAt<4>> = cents.rescale()?;
    let fine = fine.checked_add(Quantity::new(DecimalAt::<4>::from_unscaled(1), Usd))?;
    assert_eq!(fine.number().unscaled(), 15_001);
    let k: DecimalAt<1> = DecimalAt::<-3>::try_from_unscaled(2)?.rescale::<AtScale<1>>()?;
    assert_eq!(
        k.checked_add(DecimalAt::<1>::from_unscaled(5))?.to_string(),
        "2000.5"
    );
    // Minor units with minor units (a runtime currency).
    let usd = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 150);
    assert_eq!(usd.checked_add(usd)?.number().unscaled(), 300);
    // A static scale and minor units of a runtime currency: exact
    // conversion either way, with the run-time check in the same error.
    let six: Money<AnyCurrency, DecimalAt<6>> = usd.rescale()?;
    assert_eq!(six.number().unscaled(), 1_500_000);
    let back: Money<AnyCurrency> = six.rescale()?;
    assert_eq!(back, usd);
    let jpy = Quantity::new(DecimalAt::<2>::from_unscaled(150), CurrencyCode::Jpy);
    assert!(jpy.rescale::<cala_units::UnitScale>().is_err());
    // Sub-unit scales: same offset, different offsets via the exact
    // conversion, and with the natural scale (either order).
    let milli: Money<AnyCurrency, FixedPoint<SubUnitScale<1>>> = usd.rescale()?;
    let fine: AnySubMinorUnits = usd.rescale()?;
    assert_eq!(milli.checked_add(milli)?.number().to_string(), "3.000");
    let milli_fine: AnySubMinorUnits = milli.rescale()?;
    let sum: AnySubMinorUnits = milli_fine.checked_add(fine)?;
    assert_eq!(sum.number().to_string(), "3.000000000000");
    let sum: AnySubMinorUnits = usd.checked_add(fine)?;
    assert_eq!(sum.number().to_string(), "3.000000000000");
    let sum: AnySubMinorUnits = fine.checked_add(usd)?;
    assert_eq!(sum.number().to_string(), "3.000000000000");
    // A floating operand makes the result floating, at the finer scale.
    let floating: Money<AnyCurrency, Decimal> = Quantity::new("0.001".parse()?, CurrencyCode::USD);
    let sum: Money<AnyCurrency, Decimal> = usd.checked_add(floating)?;
    assert_eq!(
        (sum.number().to_string(), sum.scale()),
        ("1.501".to_string(), 3)
    );
    let sum: Money<AnyCurrency, Decimal> = floating.checked_add(fine)?;
    assert_eq!(sum.scale(), 12);
    // The run-time checks stay in the existing error: a currency mismatch...
    let eur = Money::<AnyCurrency>::of_minor(CurrencyCode::Eur, 1);
    assert!(floating.checked_add(eur).is_err());
    // ...and a sum that does not fit at the finer scale.
    let huge = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, u128::MAX);
    let tiny: Money<AnyCurrency, Decimal> = Quantity::new("0.000001".parse()?, CurrencyCode::USD);
    assert!(huge.checked_add(tiny).is_err());
    Ok(())
}

/// The same for a static currency pair.
#[test]
fn the_cost_pool_for_a_static_pair() -> TestResult {
    let total_cost: SubMinorUnits<Usd> = Money::<Usd>::from_minor(10_989).rescale()?;
    let total_quantity = Money::<Eur>::from_minor(10_000);
    let quantity = Money::<Eur>::from_minor(5_000);
    let proceeds = Money::<Usd>::from_minor(5_600);

    let proportional_cost: SubMinorUnits<Usd> = total_cost
        .checked_mul(quantity.checked_div(total_quantity)?)?
        .round(Rounding::TowardZero)?;
    assert_eq!(proportional_cost.number().to_string(), "54.945000000000");
    let gain_or_loss = proceeds
        .rescale::<SubUnitScale<10>>()?
        .signed_sub(proportional_cost)?;
    assert_eq!(gain_or_loss.number().to_string(), "1.055000000000");
    Ok(())
}

#[test]
fn division_is_typed_by_its_divisor() -> TestResult {
    let amount = Money::<Usd>::from_minor(1_000);
    // By an integer: the unit is kept.
    let instalment: Money<Usd> = amount.checked_div(3)?.round(Rounding::TowardZero)?;
    assert_eq!(instalment.number().unscaled(), 333);
    // By the same unit: a pure ratio, and a share from it.
    let ratio: Rational = Money::<Usd>::from_minor(250).checked_div(amount)?;
    assert_eq!(ratio, Rational::try_new(1, 4)?);
    let share = Share::try_from(ratio)?;
    assert_eq!((share.num(), share.den()), (1, 4));
    // Runtime units that differ are rejected, never a rate.
    let usd = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 1);
    let eur = Money::<AnyCurrency>::of_minor(CurrencyCode::Eur, 1);
    assert!(usd.checked_div(eur).is_err());
    // A rate is explicit.
    let rate = usd.rate_per(eur)?;
    assert_eq!(rate.unit().0, CurrencyCode::USD);
    // A share above one is rejected.
    let above: Rational = amount.checked_div(instalment)?;
    assert!(Share::try_from(above).is_err());
    Ok(())
}

#[test]
fn a_share_is_a_factor() -> TestResult {
    let third = Share::try_new(1, 3)?;
    let part: Money<Usd> = Money::<Usd>::from_minor(900)
        .checked_mul(third)?
        .round(Rounding::TowardZero)?;
    assert_eq!(part.number().unscaled(), 300);
    Ok(())
}

#[test]
fn a_sub_unit_scale_out_of_range_is_rejected() {
    type Far = Money<Usd, FixedPoint<SubUnitScale<37>>>;
    let one = Money::<Usd>::from_minor(1);
    assert!(one.rescale::<SubUnitScale<37>>().is_err());
    let exact = one.checked_mul(Rational::<Unsigned>::from(1u64)).unwrap();
    assert!(
        exact
            .round::<SubUnitScale<37>>(Rounding::TowardZero)
            .is_err()
    );
    let _: Option<Far> = None;
}

#[cfg(feature = "serde")]
#[test]
fn a_sub_unit_amount_round_trips_at_full_scale() -> TestResult {
    let cost: AnySubMinorUnits =
        Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 5_494).rescale()?;
    let value = serde_json::to_value(cost)?;
    assert_eq!(
        value,
        serde_json::json!({
            "number": "54.940000000000",
            "unit": "USD",
            "currency": {"code": "USD", "minor_units_per_major": 100, "is_iso": true}
        })
    );
    let back: AnySubMinorUnits = serde_json::from_value(value)?;
    assert_eq!(back, cost);
    // A coarser string is widened; a finer one is rejected.
    let coarse: AnySubMinorUnits =
        serde_json::from_value(serde_json::json!({"number": "54.94", "unit": "USD"}))?;
    assert_eq!(coarse, cost);
    assert!(
        serde_json::from_value::<AnySubMinorUnits>(
            serde_json::json!({"number": "54.9400000000001", "unit": "USD"})
        )
        .is_err()
    );
    // A static currency has the same form.
    let typed: SubMinorUnits<Usd> = Money::<Usd>::from_minor(1).rescale()?;
    assert_eq!(
        serde_json::to_value(typed)?.get("number"),
        Some(&serde_json::json!("0.010000000000"))
    );
    let signed: Money<Usd, FixedPoint<SubUnitScale<10>, Signed>> =
        serde_json::from_value(serde_json::json!({"number": "-0.0100000001", "unit": "USD"}))?;
    assert!(signed.is_negative());
    Ok(())
}

#[test]
fn the_cost_pool_types_are_plain_quantities() {
    let _: Option<Quantity<AnyCurrency, FixedPoint<SubUnitScale<10>>>> = None::<AnySubMinorUnits>;
}
