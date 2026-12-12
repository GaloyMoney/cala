//! Money: a quantity whose unit is a currency.
//!
//! `Money<C, N>` is `Quantity<C, N>`. The number defaults to an unsigned value
//! at the currency's minor scale, so `Money<Usd>` counts cents. A rate between
//! two currencies is a quantity with a compound unit: `Rate<Quote, Base>` is
//! `Quantity<Per<Quote, Base>, Rational>`. There is no factor between two
//! currencies and no automatic conversion: converting is an explicit
//! multiplication by a rate.

use crate::{
    AnyCurrency, AnyScale, AtScale, Currency, DivisionByZero, FixedPoint, Number, NumericUnit,
    OpenScale, Overflow, Per, Quantity, QuantityRejection, Rational, RescaleRejection, Scale, Sign,
    StaticCurrency, StaticScale, StaticUnit, Unit, UnitMismatch, UnitScale, Unsigned,
};

#[cfg(creusot)]
use crate::{Rounding, round_overflows, rounded_exactly, rounded_to, spec::*};
#[cfg(creusot)]
use creusot_std::{macros::*, model::DeepModel};

/// Money in the currency `C`, held as the number `N`: by default unsigned, at
/// the natural (minor) scale of `C` (`Money<Usd>` counts cents,
/// `Money<AnyCurrency>` minor units of the carried currency).
///
/// | Written | Meaning |
/// |---|---|
/// | `Money<Usd>` | unsigned cents |
/// | `Money<Usd, DecimalAt<0>>` | whole dollars |
/// | `Money<Usd, DecimalAt<6>>` | a finer static scale |
/// | `Money<Usd, DecimalAt<2, Signed>>` | a signed delta in cents |
/// | `Money<Usd, Decimal>` | scale known at run time |
/// | `Money<Usd, SignedDecimal>` | signed, scale known at run time |
/// | `Money<Usd, Rational>` | an unrounded intermediate |
/// | `Money<AnyCurrency>` | integer minor units of a currency known at run time |
/// | `Money<AnyCurrency, Decimal>` | currency and scale both at run time |
#[allow(type_alias_bounds)]
pub type Money<C: Currency, N = FixedPoint<<C as Unit>::NaturalScale>> = Quantity<C, N>;

/// A rate: so much `Quote` per `Base`, exact by default.
#[allow(type_alias_bounds)]
pub type Rate<Quote: Unit, Base: Unit, N = Rational> = Quantity<Per<Quote, Base>, N>;

/// A rate between two currencies known at run time. For arithmetic only, as
/// [`Rational`]: what is stored is a quantized rate.
pub type AnyRate = Rate<AnyCurrency, AnyCurrency>;

impl<C: Currency, S: Sign> Quantity<C, FixedPoint<<C as Unit>::NaturalScale, S>> {
    /// `count` minor units of `currency`, not negative. Total: the minor
    /// scale of every currency is between 0 and 26 (proved).
    #[cfg_attr(creusot, ensures(result.unit_log() == currency
        && result.number_log().scale_value_log() == currency.natural_scale_log()
        && result.number_log().unscaled_log() == count@ && !result.number_log().negative_log()))]
    pub fn of_minor(currency: C, count: u128) -> Self {
        Quantity::pair(
            FixedPoint::from_unscaled_in(count, currency.minor_marker()),
            currency,
        )
    }

    /// Zero of `currency` at its minor scale.
    #[cfg_attr(creusot, ensures(result.unit_log() == currency && result.number_log().value38() == 0
        && result.number_log().scale_value_log() == currency.natural_scale_log()))]
    pub fn zero_of(currency: C) -> Self {
        Quantity::pair(FixedPoint::zero_in(currency.minor_marker()), currency)
    }
}

impl<C: StaticCurrency, S: Sign> Quantity<C, FixedPoint<<C as Unit>::NaturalScale, S>> {
    /// `count` minor units of the static currency `C`: `Money::<Usd>::
    /// from_minor(150)` is $1.50.
    #[cfg_attr(creusot, ensures(result.number_log().unscaled_log() == count@))]
    pub fn from_minor(count: u128) -> Self {
        Self::of_minor(C::instance(), count)
    }

    /// Zero of the static currency `C`.
    #[cfg_attr(creusot, ensures(result.number_log().value38() == 0))]
    pub fn zero() -> Self {
        Self::zero_of(C::instance())
    }
}

impl<C: Currency, Sc: Scale, S: Sign> Quantity<C, FixedPoint<Sc, S>> {
    /// The code of the currency.
    #[cfg_attr(creusot, ensures(result.deep_model() == self.unit_log().code_log().deep_model()))]
    pub fn currency(self) -> crate::CurrencyCode {
        self.unit().code()
    }

    /// Whether the magnitude is more than the currency's supply cap
    /// ([`Currency::max_supply`]); `false` when no cap is known.
    #[cfg_attr(creusot, ensures(
        result == match self.unit_log().code_log().max_supply_log() {
            Some(max) => self.number_log().mag38()
                > max * pow10_spec(38 - self.unit_log().minor_scale_log()),
            None => false,
        }))]
    pub fn exceeds_max_supply(self) -> bool {
        let currency = self.unit();
        let max = match currency.max_supply() {
            Some(max) => max,
            None => return false,
        };
        let marker = currency.minor_marker();
        let cap: FixedPoint<C::NaturalScale, Unsigned> = FixedPoint::from_unscaled_in(max, marker);
        let magnitude = self.number().magnitude_floating();
        proof_assert!({
            cap.lemma_unscaled_value();
            cap.lemma_invariant();
            true
        });
        proof_assert!(cap.mag38() == max@ * pow10_spec(38 - marker.scale_log()));
        let cap = cap.to_decimal();
        proof_assert!(cap.value38() == max@ * pow10_spec(38 - marker.scale_log()));
        proof_assert!(magnitude.value38() == self.number_log().mag38());
        magnitude.cmp_value(cap) == core::cmp::Ordering::Greater
    }

    /// The value in the currency `D`, at `rate` (so much `D` per `C`), exact,
    /// in lowest terms. `UnitMismatch` exactly when the base of `rate` is not
    /// this currency; `Overflow` when the product overflows (one-directional).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => rate.unit_log().1.same_log(self.unit_log())
            && r.unit_log() == rate.unit_log().0
            && (r.number_log().snum_log() * pow10_spec(38)) * rate.number_log().den_log()
                == (self.number_log().value38() * rate.number_log().snum_log())
                    * r.number_log().den_log(),
        Err(QuantityRejection::UnitMismatch(_)) => !rate.unit_log().1.same_log(self.unit_log()),
        Err(QuantityRejection::Overflow(_)) => rate.unit_log().1.same_log(self.unit_log()),
    }))]
    pub fn convert<D: Unit>(
        self,
        rate: Quantity<Per<D, C>, Rational<S>>,
    ) -> Result<Quantity<D, Rational<S>>, QuantityRejection> {
        let unit = rate.unit();
        if !unit.1.same_unit(self.unit()) {
            return Err(QuantityRejection::UnitMismatch(UnitMismatch));
        }
        match self.number().mul_exact_by(rate.number()) {
            Ok(number) => Ok(Quantity::pair(number, unit.0)),
            Err(e) => Err(QuantityRejection::Overflow(e)),
        }
    }
}

// ------------------------------------------- static and runtime currencies

impl<C: Currency, S: Sign> Quantity<C, FixedPoint<<C as Unit>::NaturalScale, S>> {
    /// This amount as a `Money<AnyCurrency>`: the currency becomes its code,
    /// and the number becomes minor units of that code (a `UnitScale`
    /// number), whatever static scale it had. Infallible. The value is kept
    /// for an amount at the currency's natural scale, which every
    /// constructor of one makes.
    ///
    /// Compare [`Quantity::with_any_currency`], which changes only the
    /// currency and keeps the number, scale mode included.
    #[cfg_attr(creusot, ensures(result.unit_log() == self.unit_log().code_log()
        && result.number_log().scale_value_log() == result.unit_log().natural_scale_log()
        && result.number_log().unscaled_log() == self.number_log().unscaled_log()
        && (self.number_log().scale_value_log() == self.unit_log().natural_scale_log()
            ==> result.number_log().value38() == self.number_log().value38())))]
    pub fn to_any(self) -> Quantity<AnyCurrency, FixedPoint<UnitScale, S>> {
        let currency = self.unit();
        // Only the proof reads it.
        #[allow(unused_variables)]
        let natural = currency.minor_marker();
        let code = currency.code();
        proof_assert!(code == currency.code_log());
        let marker = code.minor_marker();
        proof_assert!(marker.scale_log() == natural.scale_log());
        Quantity::pair(self.number().rescale_unscaled_at(marker), code)
    }
}

impl<C: Currency, S: Sign> Quantity<C, Rational<S>> {
    /// The same exact quantity in the runtime currency, the number unchanged.
    #[cfg_attr(creusot, ensures(result.unit_log() == self.unit_log().code_log()
        && result.number_log() == self.number_log()))]
    pub fn to_any(self) -> Quantity<AnyCurrency, Rational<S>> {
        let code = self.unit().code();
        proof_assert!(code == self.unit_log().code_log());
        Quantity::pair(self.number(), code)
    }
}

impl<C: Currency, Sc: OpenScale, S: Sign> Quantity<C, FixedPoint<Sc, S>> {
    /// The same quantity with its currency replaced by the runtime code: the
    /// number, and its scale mode (`AnyScale` or `AtScale<N>`), unchanged.
    /// Compare `to_any`, which gives a `Money<AnyCurrency>`: minor units of
    /// the code.
    ///
    /// It cannot share the name `to_any`. `to_any` is defined on a decimal at
    /// the currency's natural scale and turns it into minor units
    /// (`UnitScale`); a static currency's natural scale is an `AtScale<N>`,
    /// which is also an open scale, so the two would be two methods of one
    /// name on `Money<Usd, DecimalAt<2>>`. Telling them apart needs "`Sc` is not
    /// `C::NaturalScale`", which stable Rust cannot state: a trait keyed on
    /// the kind of scale sees `AtScale<2>` and `AtScale<6>` as one kind, and
    /// a second impl for the natural scale overlaps the first.
    #[cfg_attr(creusot, ensures(result.unit_log() == self.unit_log().code_log()
        && result.number_log() == self.number_log()))]
    pub fn with_any_currency(self) -> Quantity<AnyCurrency, FixedPoint<Sc, S>> {
        let code = self.unit().code();
        proof_assert!(code == self.unit_log().code_log());
        Quantity::pair(self.number(), code)
    }
}

impl<S: Sign> Quantity<AnyCurrency, FixedPoint<UnitScale, S>> {
    /// The same minor units in the currency `C` (static or runtime).
    /// `UnitMismatch` exactly when `C` cannot stand for this currency (for a
    /// static currency, when the code is not its own; never for
    /// [`AnyCurrency`]).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log().code_log().deep_model() == self.unit_log().deep_model()
            && r.number_log().scale_value_log() == r.unit_log().natural_scale_log()
            && r.number_log().unscaled_log() == self.number_log().unscaled_log(),
        Err(_) => true,
    }))]
    // `match` is written out (no `?`) so the proof can attach to each arm.
    #[allow(clippy::question_mark)]
    pub fn try_into_currency<C: Currency>(
        self,
    ) -> Result<Quantity<C, FixedPoint<<C as Unit>::NaturalScale, S>>, UnitMismatch> {
        let currency = match C::from_code(self.unit()) {
            Ok(currency) => currency,
            Err(e) => return Err(e),
        };
        let marker = currency.minor_marker();
        Ok(Quantity::pair(
            self.number().rescale_unscaled_at(marker),
            currency,
        ))
    }
}

impl<Sc: OpenScale, S: Sign> Quantity<AnyCurrency, FixedPoint<Sc, S>> {
    /// The same quantity in the currency `C`, the number unchanged: for a
    /// floating or explicitly quantized amount. `UnitMismatch` exactly when
    /// `C` cannot stand for this currency.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log().code_log().deep_model() == self.unit_log().deep_model()
            && r.number_log() == self.number_log(),
        Err(_) => true,
    }))]
    pub fn try_into_currency<C: Currency>(
        self,
    ) -> Result<Quantity<C, FixedPoint<Sc, S>>, UnitMismatch> {
        match C::from_code(self.unit()) {
            Ok(currency) => Ok(Quantity::pair(self.number(), currency)),
            Err(e) => Err(e),
        }
    }
}

/// `to_any` followed by its reverse into the same currency returns the
/// original (A6).
#[cfg(creusot)]
#[ensures(match result {
    Ok(back) => back.number_log().unscaled_log() == value.number_log().unscaled_log()
        && back.unit_log().code_log().deep_model() == value.unit_log().code_log().deep_model(),
    Err(_) => true,
})]
pub fn any_round_trip<C: Currency, S: Sign>(
    value: Quantity<C, FixedPoint<<C as Unit>::NaturalScale, S>>,
) -> Result<Quantity<C, FixedPoint<<C as Unit>::NaturalScale, S>>, UnitMismatch> {
    value.to_any().try_into_currency::<C>()
}

impl<Q: Unit, B: Unit, S: Sign> Quantity<Per<Q, B>, Rational<S>> {
    /// The inverse rate: so much `B` per `Q`. Exact. `DivisionByZero` exactly
    /// when the rate is zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == self.unit_log().inverse_log()
            && r.number_log().num_log() == self.number_log().den_log()
            && r.number_log().den_log() == self.number_log().num_log(),
        Err(_) => self.number_log().num_log() == 0,
    }))]
    pub fn inverse(self) -> Result<Quantity<Per<B, Q>, Rational<S>>, DivisionByZero> {
        match self.number().inverse() {
            Ok(number) => Ok(Quantity::pair(number, self.unit().inverse())),
            Err(e) => Err(e),
        }
    }
}

#[cfg(creusot)]
impl<N: Unit, D: Unit> Per<N, D> {
    /// The inverse unit, in logic.
    #[logic(open)]
    pub fn inverse_log(self) -> Per<D, N> {
        Per(self.1, self.0)
    }
}

// ------------------------------------------------------------ numeric units
//
// Two pairs of conversions, and only the second applies the factor:
//
// | | number into quantity | quantity into number |
// |---|---|---|
// | by count | `80.of(Percent)` | `q.number()` |
// | by value | `ratio.try_with_unit::<Percent>()` | `q.try_into_ratio()`, `q.value_at::<2>()` |

impl<U: NumericUnit, N: Copy> Quantity<U, N> {
    /// The same value as a pure ratio: `80 %` is `4/5` (where `number()`
    /// is `80`, the count of the unit). Exact, in lowest
    /// terms: the value divided by [`NumericUnit::per_one`]. `Overflow` exactly
    /// when that product overflows (`mul_overflows` with `1 / per_one`). For
    /// any number type: the count's exact value is divided.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => exists<a: Rational<S>> self.number_log().is_value_log(a)
            && r.snum_log() * (a.den_log() * U::per_one_log()) == a.snum_log() * r.den_log(),
        Err(_) => exists<a: Rational<S>> self.number_log().is_value_log(a)
            && crate::mul_overflows(a.num_log(), a.den_log(), 1, U::per_one_log()),
    }))]
    pub fn try_into_ratio<S: Sign>(self) -> Result<Rational<S>, Overflow>
    where
        N: Number<S>,
    {
        let k = U::per_one();
        proof_assert!({
            lemma_gcd_sym(1, k@);
            lemma_gcd_one(k@);
            gcd_log(1, k@) == 1
        });
        let inverse = Rational::<S>::from_parts(false, 1, k);
        proof_assert!(inverse.num_log() == 1 && inverse.den_log() == k@);
        self.number().to_rational().mul_core(inverse)
    }

    /// The same value in the numeric unit `V`, for any number type: the core
    /// of the public `try_with_unit`, which fixes the sign.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == V::instance_log()
            && exists<a: Rational<S>> self.number_log().is_value_log(a)
            && r.number_log().snum_log() * (a.den_log() * U::per_one_log())
                == (a.snum_log() * V::per_one_log()) * r.number_log().den_log(),
        Err(_) => exists<a: Rational<S>> self.number_log().is_value_log(a)
            && crate::mul_overflows(a.num_log(), a.den_log(),
                V::per_one_log() / gcd_log(V::per_one_log(), U::per_one_log()),
                U::per_one_log() / gcd_log(V::per_one_log(), U::per_one_log())),
    }))]
    fn try_with_unit_in<S: Sign, V: NumericUnit + StaticUnit>(
        self,
    ) -> Result<Quantity<V, Rational<S>>, Overflow>
    where
        N: Number<S>,
    {
        let u = U::per_one();
        let v = V::per_one();
        let ratio = Rational::<S>::from_parts(false, v, u);
        proof_assert!({
            ratio.lemma_invariant();
            ratio.den_log() >= 1
        });
        proof_assert!(ratio.snum_log() * u@ == v@ * ratio.den_log());
        let a = self.number().to_rational();
        match a.mul_core(ratio) {
            Ok(number) => {
                proof_assert!(
                    number.snum_log() * (a.den_log() * ratio.den_log())
                        == (a.snum_log() * ratio.snum_log()) * number.den_log()
                );
                // Multiply by `u` and substitute `ratio.snum * u == v * ratio.den`.
                proof_assert!(
                    (number.snum_log() * (a.den_log() * u@)) * ratio.den_log()
                        == (number.snum_log() * (a.den_log() * ratio.den_log())) * u@
                );
                proof_assert!(
                    ((a.snum_log() * ratio.snum_log()) * number.den_log()) * u@
                        == (a.snum_log() * number.den_log()) * (ratio.snum_log() * u@)
                );
                proof_assert!(
                    (a.snum_log() * number.den_log()) * (v@ * ratio.den_log())
                        == ((a.snum_log() * v@) * number.den_log()) * ratio.den_log()
                );
                proof_assert!(
                    (number.snum_log() * (a.den_log() * u@)) * ratio.den_log()
                        == ((a.snum_log() * v@) * number.den_log()) * ratio.den_log()
                );
                proof_assert!({
                    lemma_scale_cmp(
                        number.snum_log() * (a.den_log() * u@),
                        (a.snum_log() * v@) * number.den_log(),
                        ratio.den_log(),
                    );
                    number.snum_log() * (a.den_log() * u@)
                        == (a.snum_log() * v@) * number.den_log()
                });
                Ok(Quantity::pair(number, V::instance()))
            }
            Err(e) => Err(e),
        }
    }
}

impl<U: NumericUnit, S: Sign> Quantity<U, Rational<S>> {
    /// The same value in the numeric unit `V`: `80 %` is `8000 bp`. Exact, in
    /// one step: the value multiplied by the ratio `V::per_one / U::per_one`
    /// in lowest terms. `Overflow` exactly when that product overflows
    /// (`mul_overflows` with that ratio).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == V::instance_log()
            && r.number_log().snum_log() * (self.number_log().den_log() * U::per_one_log())
                == (self.number_log().snum_log() * V::per_one_log()) * r.number_log().den_log(),
        Err(_) => crate::mul_overflows(self.number_log().num_log(), self.number_log().den_log(),
            V::per_one_log() / gcd_log(V::per_one_log(), U::per_one_log()),
            U::per_one_log() / gcd_log(V::per_one_log(), U::per_one_log())),
    }))]
    pub fn try_with_unit<V: NumericUnit + StaticUnit>(
        self,
    ) -> Result<Quantity<V, Rational<S>>, Overflow> {
        self.try_with_unit_in::<S, V>()
    }
}

impl<U: NumericUnit, Sc: Scale, S: Sign> Quantity<U, FixedPoint<Sc, S>> {
    /// The same value in the numeric unit `V`: `80 %` is `8000 bp`. Exact:
    /// the value multiplied by `V::per_one / U::per_one`. `Overflow` exactly
    /// when that product overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == V::instance_log()
            && exists<a: Rational<S>> self.number_log().is_value_log(a)
            && r.number_log().snum_log() * (a.den_log() * U::per_one_log())
                == (a.snum_log() * V::per_one_log()) * r.number_log().den_log(),
        Err(_) => exists<a: Rational<S>> self.number_log().is_value_log(a)
            && crate::mul_overflows(a.num_log(), a.den_log(),
                V::per_one_log() / gcd_log(V::per_one_log(), U::per_one_log()),
                U::per_one_log() / gcd_log(V::per_one_log(), U::per_one_log())),
    }))]
    pub fn try_with_unit<V: NumericUnit + StaticUnit>(
        self,
    ) -> Result<Quantity<V, Rational<S>>, Overflow> {
        self.try_with_unit_in::<S, V>()
    }
}

// The value of a numeric quantity as a decimal. `number()` is the count of
// the unit (`25` for 25 %); the value is that count over `PER_ONE` (`0.25`).

/// What [`Quantity::value_at`] and [`Quantity::value_to`] give for the numeric
/// quantity `q` and the scale `target`. `q` has a value `r`, its count over
/// `PER_ONE`, unless that division overflows.
///
/// - `Ok(d)`: `d` is `r` at `target`, exactly.
/// - `Overflow`: the division overflows, or `r` at `target` does.
/// - `Inexact`: `r` does not overflow at `target` and is not exact there.
#[cfg(creusot)]
#[logic(open)]
pub fn value_at_log<U: NumericUnit, N: Number<S>, S: Sign, T: Scale>(
    q: Quantity<U, N>,
    target: T,
    outcome: Result<FixedPoint<T, S>, RescaleRejection>,
) -> bool {
    pearlite! {
        match outcome {
            Ok(d) => exists<a: Rational<S>, r: Rational<S>> q.number_log().is_value_log(a)
                && r.snum_log() * (a.den_log() * U::per_one_log()) == a.snum_log() * r.den_log()
                && rounded_exactly(r.negative_log(), r.num_log(), r.den_log(), target, d),
            Err(RescaleRejection::Overflow(_)) =>
                exists<a: Rational<S>> q.number_log().is_value_log(a)
                && (crate::mul_overflows(a.num_log(), a.den_log(), 1, U::per_one_log())
                    || exists<r: Rational<S>>
                        r.snum_log() * (a.den_log() * U::per_one_log())
                            == a.snum_log() * r.den_log()
                        && round_overflows(r.num_log(), r.den_log(), target.scale_log(),
                            Rounding::TowardZero)),
            Err(RescaleRejection::Inexact(_)) =>
                exists<a: Rational<S>, r: Rational<S>> q.number_log().is_value_log(a)
                && r.snum_log() * (a.den_log() * U::per_one_log()) == a.snum_log() * r.den_log()
                && !round_overflows(r.num_log(), r.den_log(), target.scale_log(),
                    Rounding::TowardZero),
        }
    }
}

impl<U: NumericUnit, N: Copy> Quantity<U, N> {
    /// The value at `target`, exactly: the core of `value_at` and `value_to`,
    /// for any number type.
    #[cfg_attr(creusot, ensures(value_at_log(self, target, result)))]
    pub(crate) fn value_in<T: Scale, S: Sign>(
        self,
        target: T,
    ) -> Result<FixedPoint<T, S>, RescaleRejection>
    where
        N: Number<S>,
    {
        match self.try_into_ratio() {
            Ok(ratio) => ratio.rescale_in(target),
            Err(e) => Err(RescaleRejection::Overflow(e)),
        }
    }
}

// One block for each number type, so that the scale is the only type argument
// (`rate.value_at::<2>()`).
macro_rules! value_methods {
    (impl[$($generics:tt)*] $number:ty) => {
impl<U: NumericUnit, S: Sign, $($generics)*> Quantity<U, $number> {
    /// The value as a decimal with `P` decimal places, exactly: `25 %` is
    /// `0.25` at two places, where [`number`](Quantity::number) is `25`, the
    /// count of the unit.
    ///
    /// ```
    /// use cala_units::{DecimalAt, Percent, dec, qty};
    ///
    /// let rate = qty!(25, Percent);
    /// assert_eq!(rate.number(), dec!(25));
    /// let value = rate.value_at::<2>().unwrap();
    /// assert_eq!(value.to_string(), "0.25");
    /// // The scale may come from where the value goes.
    /// let stored: DecimalAt<4> = rate.value_at().unwrap();
    /// assert_eq!(stored.to_string(), "0.2500");
    /// // 0.25 has no exact form at one place.
    /// assert!(rate.value_at::<1>().is_err());
    /// ```
    ///
    /// The value is the count over [`NumericUnit::PER_ONE`]. `Inexact` when it
    /// has no exact form at `P` places, `Overflow` when it does not fit; see
    /// `value_at_log` for the exact conditions. To round it, round the ratio:
    /// `rounding.round(rate.calc().ratio())`. For a scale known at run time
    /// see [`Quantity::value_to`].
    #[cfg_attr(creusot, ensures(value_at_log(self, AtScale::<P>::marker_log(), result)))]
    pub fn value_at<const P: i8>(self) -> Result<FixedPoint<AtScale<P>, S>, RescaleRejection> {
        self.value_in(AtScale::<P>::marker())
    }

    /// The value as a decimal at a scale known only at run time, exactly:
    /// [`Quantity::value_at`] with the scale as a value.
    #[cfg_attr(creusot, ensures(value_at_log(self, scale, result)))]
    pub fn value_to(self, scale: AnyScale) -> Result<FixedPoint<AnyScale, S>, RescaleRejection> {
        self.value_in(scale)
    }
}
    };
}

value_methods! { impl[Sc: Scale] FixedPoint<Sc, S> }
value_methods! { impl[] Rational<S> }

impl<S: Sign> Rational<S> {
    /// This pure ratio as a quantity of the numeric unit `V`, the value kept:
    /// `4/5` is `80 %` (where `Quantity::new(4/5, Percent)` is `0.8 %`: `new`
    /// takes the count of the unit). Exact, in lowest terms: the ratio
    /// multiplied by [`NumericUnit::per_one`]. `Overflow` exactly when that
    /// product overflows (`mul_overflows` with `per_one / 1`).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == V::instance_log()
            && r.number_log().snum_log() * self.den_log()
                == (self.snum_log() * V::per_one_log()) * r.number_log().den_log(),
        Err(_) => crate::mul_overflows(self.num_log(), self.den_log(), V::per_one_log(), 1),
    }))]
    pub fn try_with_unit<V: NumericUnit + StaticUnit>(
        self,
    ) -> Result<Quantity<V, Rational<S>>, Overflow> {
        let factor = Rational::<S>::from(V::per_one());
        match self.mul_core(factor) {
            Ok(number) => Ok(Quantity::pair(number, V::instance())),
            Err(e) => Err(e),
        }
    }
}

impl<Sc: Scale, S: Sign> FixedPoint<Sc, S> {
    /// This decimal as a quantity of the numeric unit `V`, the value kept:
    /// `0.8` is `80 %`. Exact; `Overflow` exactly when the product with
    /// `per_one` overflows.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.unit_log() == V::instance_log()
            && exists<a: Rational<S>> self.is_value_log(a)
            && r.number_log().snum_log() * a.den_log()
                == (a.snum_log() * V::per_one_log()) * r.number_log().den_log(),
        Err(_) => exists<a: Rational<S>> self.is_value_log(a)
            && crate::mul_overflows(a.num_log(), a.den_log(), V::per_one_log(), 1),
    }))]
    pub fn try_with_unit<V: NumericUnit + StaticUnit>(
        self,
    ) -> Result<Quantity<V, Rational<S>>, Overflow> {
        Number::<S>::to_rational(self).try_with_unit::<V>()
    }
}

/// Into a pure ratio and back returns the value it started from: when both
/// conversions succeed, the value is unchanged.
#[cfg(creusot)]
#[ensures(match result {
    Some(back) => back.number_log().snum_log() * value.number_log().den_log()
        == value.number_log().snum_log() * back.number_log().den_log(),
    None => true,
})]
pub fn per_one_round_trip<U: NumericUnit + StaticUnit, S: Sign>(
    value: Quantity<U, Rational<S>>,
) -> Option<Quantity<U, Rational<S>>> {
    let one = match value.try_into_ratio::<S>() {
        Ok(one) => one,
        Err(_) => return None,
    };
    proof_assert!({
        one.lemma_invariant();
        one.den_log() >= 1
    });
    match one.try_with_unit::<U>() {
        Ok(back) => {
            let k = U::per_one();
            proof_assert!(k@ >= 1 && k@ == U::per_one_log());
            proof_assert!(
                one.snum_log() * (value.number_log().den_log() * k@)
                    == value.number_log().snum_log() * one.den_log()
            );
            proof_assert!(
                back.number_log().snum_log() * one.den_log()
                    == (one.snum_log() * k@) * back.number_log().den_log()
            );
            proof_assert!(
                (back.number_log().snum_log() * value.number_log().den_log()) * one.den_log()
                    == ((one.snum_log() * k@) * value.number_log().den_log())
                        * back.number_log().den_log()
            );
            proof_assert!(
                ((one.snum_log() * k@) * value.number_log().den_log())
                    * back.number_log().den_log()
                    == (value.number_log().snum_log() * one.den_log())
                        * back.number_log().den_log()
            );
            proof_assert!({
                lemma_scale_cmp(
                    back.number_log().snum_log() * value.number_log().den_log(),
                    value.number_log().snum_log() * back.number_log().den_log(),
                    one.den_log(),
                );
                back.number_log().snum_log() * value.number_log().den_log()
                    == value.number_log().snum_log() * back.number_log().den_log()
            });
            Some(back)
        }
        Err(_) => None,
    }
}

/// Into another dimensionless unit and back returns the value it started
/// from: when both conversions succeed, the value is unchanged.
#[cfg(creusot)]
#[ensures(match result {
    Some(back) => back.number_log().snum_log() * value.number_log().den_log()
        == value.number_log().snum_log() * back.number_log().den_log(),
    None => true,
})]
pub fn unit_round_trip<U: NumericUnit + StaticUnit, V: NumericUnit + StaticUnit, S: Sign>(
    value: Quantity<U, Rational<S>>,
) -> Option<Quantity<U, Rational<S>>> {
    let mid = match value.try_with_unit::<V>() {
        Ok(mid) => mid,
        Err(_) => return None,
    };
    let m = mid.number();
    proof_assert!({
        m.lemma_invariant();
        m.den_log() >= 1
    });
    match mid.try_with_unit::<U>() {
        Ok(back) => {
            let u = U::per_one();
            let v = V::per_one();
            let a = value.number();
            let b = back.number();
            proof_assert!(u@ >= 1 && v@ >= 1 && m == mid.number_log());
            proof_assert!(m.snum_log() * (a.den_log() * u@) == (a.snum_log() * v@) * m.den_log());
            proof_assert!(b.snum_log() * (m.den_log() * v@) == (m.snum_log() * u@) * b.den_log());
            proof_assert!({
                lemma_mul_grows(m.den_log(), v@);
                m.den_log() * v@ >= 1
            });
            proof_assert!({
                lemma_mul_grows(m.den_log() * v@, u@);
                (m.den_log() * v@) * u@ >= 1
            });
            proof_assert!(
                (b.snum_log() * a.den_log()) * ((m.den_log() * v@) * u@)
                    == ((b.snum_log() * (m.den_log() * v@)) * a.den_log()) * u@
            );
            proof_assert!(
                (((m.snum_log() * u@) * b.den_log()) * a.den_log()) * u@
                    == ((m.snum_log() * (a.den_log() * u@)) * b.den_log()) * u@
            );
            proof_assert!(
                (((a.snum_log() * v@) * m.den_log()) * b.den_log()) * u@
                    == (a.snum_log() * b.den_log()) * ((m.den_log() * v@) * u@)
            );
            proof_assert!(
                (b.snum_log() * a.den_log()) * ((m.den_log() * v@) * u@)
                    == (a.snum_log() * b.den_log()) * ((m.den_log() * v@) * u@)
            );
            proof_assert!({
                lemma_scale_cmp(
                    b.snum_log() * a.den_log(),
                    a.snum_log() * b.den_log(),
                    (m.den_log() * v@) * u@,
                );
                b.snum_log() * a.den_log() == a.snum_log() * b.den_log()
            });
            Some(back)
        }
        Err(_) => None,
    }
}
