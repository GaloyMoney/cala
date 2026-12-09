//! `Amount<C, SUB>` and `SignedAmount<C, SUB>`: amounts whose currency and
//! precision are both in the type.
//!
//! An `Amount<C, SUB>` counts units of `10^-(C::MINOR_EXPONENT + SUB)` of the
//! major unit: `Amount<Btc>` is whole sats, `Amount<Btc, 3>` is milli-sats.
//! Amounts of different precision meet only through [`WidenInto`] (exact) and
//! [`NarrowInto`] (rounded, exact or split).

use core::cmp::Ordering;
use core::marker::PhantomData;

use crate::{
    AmountRejection, Currency, CurrencyCode, CurrencyMismatch, Decimal, DivisionByZero, Inexact,
    MAX_MINOR_EXPONENT, Negative, Overflow, RatioRejection, Rounding, SignedDecimal,
    StaticCurrency, UnitSubRejection, raw,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::{
    invariant::Invariant,
    logic::{
        Int,
        ord::{OrdLogic, PartialOrdLogic},
    },
    macros::*,
    model::DeepModel,
};

/// The largest `SUB`: the number of digits an amount may carry below the
/// currency's minor unit.
pub const MAX_SUB: u8 = 12;

/// The decimal exponent of one unit of an amount of currency `C` with `SUB`
/// extra digits. Both parts are capped (at 26 and 12), so the result is at
/// most 38 and every proof can rely on that. Every constructor also checks the
/// bounds at compile time (`valid_precision`), so the caps never change the
/// exponent of an amount that exists in a built program.
#[cfg_attr(creusot, ensures(result@ <= 38))]
#[cfg_attr(creusot, ensures(result@ == unit_exponent_log::<C, SUB>()))]
const fn unit_exponent<C: StaticCurrency, const SUB: u8>() -> u8 {
    let minor = if C::MINOR_EXPONENT > MAX_MINOR_EXPONENT {
        MAX_MINOR_EXPONENT
    } else {
        C::MINOR_EXPONENT
    };
    let sub = if SUB > MAX_SUB { MAX_SUB } else { SUB };
    // Both parts are capped (26 + 12), so the sum fits.
    match minor.checked_add(sub) {
        Some(exponent) => exponent,
        None => {
            proof_assert!(false);
            MAX_MINOR_EXPONENT
        }
    }
}

/// `unit_exponent` in logic.
#[cfg(creusot)]
#[logic(open)]
pub fn unit_exponent_log<C: StaticCurrency, const SUB: u8>() -> Int {
    pearlite! {
        (if C::MINOR_EXPONENT@ > 26 { 26 } else { C::MINOR_EXPONENT@ })
            + (if SUB@ > 12 { 12 } else { SUB@ })
    }
}

/// For precisions `A, B <= 12` of one currency, the unit exponents differ by
/// `B - A` and both lie in `0..=38`.
#[cfg(creusot)]
#[logic]
#[requires(A@ <= 12 && B@ <= 12)]
#[ensures(unit_exponent_log::<C, B>() - unit_exponent_log::<C, A>() == B@ - A@)]
#[ensures(0 <= unit_exponent_log::<C, A>() && unit_exponent_log::<C, A>() <= 38)]
#[ensures(0 <= unit_exponent_log::<C, B>() && unit_exponent_log::<C, B>() <= 38)]
pub(crate) fn lemma_unit_exponents<C: StaticCurrency, const A: u8, const B: u8>() {}

/// The decimal exponent of one unit of an amount of `currency` with `SUB`
/// extra digits: the minor exponent of the currency plus `SUB` (capped at 12,
/// as in [`unit_exponent`]). For a static currency this is `unit_exponent`.
#[cfg_attr(creusot, ensures(result@ == amount_exponent_log::<C, SUB>(currency) && result@ <= 38))]
pub(crate) fn amount_exponent<C: Currency, const SUB: u8>(currency: C) -> u8 {
    let sub = if SUB > MAX_SUB { MAX_SUB } else { SUB };
    // Both parts are capped (26 + 12), so the sum fits.
    match currency.minor_exponent().checked_add(sub) {
        Some(exponent) => exponent,
        None => {
            proof_assert!(false);
            MAX_MINOR_EXPONENT
        }
    }
}

/// `amount_exponent` in logic.
#[cfg(creusot)]
#[logic(open)]
pub fn amount_exponent_log<C: Currency, const SUB: u8>(currency: C) -> Int {
    pearlite! { currency.minor_exponent_log() + (if SUB@ > 12 { 12 } else { SUB@ }) }
}

/// Compile-time bounds check for an amount type: evaluated when a constructor
/// of `Amount<C, SUB>` or `SignedAmount<C, SUB>` is instantiated, so an
/// out-of-range currency or precision is a build error. A runtime currency
/// has no exponent to check here: every row of the table is at most 26.
struct Precision<C, const SUB: u8>(PhantomData<C>);

impl<C: Currency, const SUB: u8> Precision<C, SUB> {
    #[cfg_attr(creusot, trusted)]
    const VALID: () = assert!(
        SUB <= MAX_SUB
            && match C::STATIC_MINOR_EXPONENT {
                Some(exponent) => exponent <= MAX_MINOR_EXPONENT,
                None => true,
            },
        "an amount's minor exponent must be at most 26 and its SUB at most 12"
    );
}

/// An amount of currency `C`, counted in units of
/// `10^-(minor exponent + SUB)`. Never negative.
///
/// `C` is a static currency (`Amount<Usd>`: the currency is in the type and
/// two currencies cannot be mixed) or [`AnyCurrency`](crate::AnyCurrency)
/// (`Amount<AnyCurrency>`: the currency is a stored value and a mismatch is a
/// rejection). Code written over `C: Currency` serves both.
///
/// `PartialEq` and `Eq` hold for every `C`; `PartialOrd` and `Ord` only for a
/// static currency, because amounts of different currencies have no order.
/// Use [`Amount::try_cmp`] otherwise.
///
/// ```compile_fail
/// use cala_money::{Amount, currencies::Btc};
/// // SUB above 12 does not build.
/// let _ = Amount::<Btc, 13>::from_units(1);
/// ```
#[derive(Debug)]
pub struct Amount<C: Currency, const SUB: u8 = 0> {
    units: u128,
    currency: C,
}

impl<C: Currency, const SUB: u8> Clone for Amount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency, const SUB: u8> Copy for Amount<C, SUB> {}

#[cfg(creusot)]
impl<C: Currency, const SUB: u8> Amount<C, SUB> {
    /// The units, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn units_log(self) -> Int {
        pearlite! { self.units@ }
    }

    /// The currency.
    #[logic]
    pub fn currency_log(self) -> C {
        self.currency
    }

    /// The code of the currency.
    #[logic(open)]
    pub fn code_log(self) -> CurrencyCode {
        self.currency_log().code_log()
    }

    /// The decimal exponent of one unit, from the currency of this amount.
    #[logic(open)]
    pub fn unit_exponent_log(self) -> Int {
        amount_exponent_log::<C, SUB>(self.currency_log())
    }

    /// The value multiplied by `10^38`, from the currency of this amount. For
    /// a static currency this is [`Amount::value38`].
    #[logic(open)]
    pub fn scaled38(self) -> Int {
        pearlite! { self.units_log() * pow10_spec(38 - self.unit_exponent_log()) }
    }
}

#[cfg(creusot)]
impl<C: StaticCurrency, const SUB: u8> Amount<C, SUB> {
    /// The decimal exponent of one unit.
    #[logic(open)]
    pub fn exponent_log() -> Int {
        unit_exponent_log::<C, SUB>()
    }

    /// The value multiplied by `10^38`, consistent with [`Decimal`].
    #[logic(open)]
    pub fn value38(self) -> Int {
        pearlite! { self.units_log() * pow10_spec(38 - Self::exponent_log()) }
    }
}

/// The model is the units and the currency: two amounts are equal when both
/// are. For a static currency the second part is the same for every amount.
#[cfg(creusot)]
impl<C: Currency, const SUB: u8> DeepModel for Amount<C, SUB> {
    type DeepModelTy = (Int, <CurrencyCode as DeepModel>::DeepModelTy);

    #[logic(open)]
    fn deep_model(self) -> Self::DeepModelTy {
        (self.units_log(), self.code_log().deep_model())
    }
}

impl<C: StaticCurrency, const SUB: u8> Amount<C, SUB> {
    /// Zero units. Opaque to proofs; proofs use [`Amount::zero`].
    #[cfg_attr(creusot, trusted)]
    pub const ZERO: Self = Self::from_units(0);

    /// The decimal exponent of one unit: `C::MINOR_EXPONENT + SUB`. Opaque to
    /// proofs; proofs use [`Amount::exponent`].
    #[cfg_attr(creusot, trusted)]
    pub const EXPONENT: u8 = unit_exponent::<C, SUB>();

    /// `units` units of `10^-EXPONENT`.
    #[cfg_attr(creusot, ensures(result.units_log() == units@))]
    pub const fn from_units(units: u128) -> Self {
        let () = Precision::<C, SUB>::VALID;
        Self {
            units,
            currency: C::INSTANCE,
        }
    }

    /// `units` units of `10^-EXPONENT`, from a `u64`.
    #[cfg_attr(creusot, ensures(result.units_log() == units@))]
    pub const fn from_u64(units: u64) -> Self {
        Self::from_units(units as u128)
    }

    /// `units` units of `10^-EXPONENT`, from a `u32`.
    #[cfg_attr(creusot, ensures(result.units_log() == units@))]
    pub const fn from_u32(units: u32) -> Self {
        Self::from_units(units as u128)
    }

    /// Zero units.
    #[cfg_attr(creusot, ensures(result.units_log() == 0))]
    pub const fn zero() -> Self {
        Self::from_units(0)
    }

    /// The decimal exponent of one unit: `C::MINOR_EXPONENT + SUB`.
    #[cfg_attr(creusot, ensures(result@ == Self::exponent_log() && result@ <= 38))]
    pub const fn exponent() -> u8 {
        let () = Precision::<C, SUB>::VALID;
        unit_exponent::<C, SUB>()
    }
}

impl<C: Currency, const SUB: u8> Amount<C, SUB> {
    /// `units` units of `currency`. For a static currency,
    /// [`Amount::from_units`] needs no currency argument.
    #[cfg_attr(creusot, ensures(result.units_log() == units@ && result.currency_log() == currency))]
    pub const fn of(currency: C, units: u128) -> Self {
        let () = Precision::<C, SUB>::VALID;
        Self { units, currency }
    }

    /// `units` units of `currency`, from a `u64`.
    #[cfg_attr(creusot, ensures(result.units_log() == units@ && result.currency_log() == currency))]
    pub const fn of_u64(currency: C, units: u64) -> Self {
        Self::of(currency, units as u128)
    }

    /// `units` units of `currency`, from a `u32`.
    #[cfg_attr(creusot, ensures(result.units_log() == units@ && result.currency_log() == currency))]
    pub const fn of_u32(currency: C, units: u32) -> Self {
        Self::of(currency, units as u128)
    }

    /// Zero units of `currency`.
    #[cfg_attr(creusot, ensures(result.units_log() == 0 && result.currency_log() == currency))]
    pub const fn zero_of(currency: C) -> Self {
        Self::of(currency, 0)
    }

    /// The number of units.
    #[cfg_attr(creusot, ensures(result@ == self.units_log()))]
    pub const fn units(self) -> u128 {
        self.units
    }

    /// The code of the currency.
    #[cfg_attr(creusot, ensures(result.deep_model() == self.code_log().deep_model()))]
    pub fn currency(self) -> CurrencyCode {
        self.currency.currency_code()
    }

    /// The currency as its own type: the marker of a static currency, or the
    /// code of a runtime one.
    #[cfg_attr(creusot, ensures(result == self.currency_log()))]
    pub const fn currency_instance(self) -> C {
        self.currency
    }

    /// Whether this is zero.
    #[cfg_attr(creusot, ensures(result == (self.units_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.units == 0
    }

    /// The decimal exponent of one unit: the minor exponent of the currency
    /// plus `SUB`. For a static currency this is [`Amount::exponent`].
    #[cfg_attr(creusot, ensures(result@ == self.unit_exponent_log() && result@ <= 38))]
    pub fn unit_exponent(self) -> u8 {
        amount_exponent::<C, SUB>(self.currency)
    }

    /// `self + other`, in the same currency. `CurrencyMismatch` exactly when
    /// the currencies differ (never for a static currency), `Overflow` exactly
    /// when they are equal and the sum does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.units_log() == self.units_log() + other.units_log(),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && self.units_log() + other.units_log() > u128::MAX@,
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, AmountRejection> {
        if self.currency.currency_code() != other.currency.currency_code() {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        match raw::checked_add(self.units, other.units) {
            Some(units) => Ok(Self::of(self.currency, units)),
            None => Err(AmountRejection::Overflow(Overflow)),
        }
    }

    /// `self - other`, in the same currency. `CurrencyMismatch` exactly when
    /// the currencies differ (never for a static currency), `Negative` exactly
    /// when they are equal and `other > self`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.units_log() == self.units_log() - other.units_log(),
        Err(UnitSubRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(UnitSubRejection::Negative(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && other.units_log() > self.units_log(),
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, UnitSubRejection> {
        if self.currency.currency_code() != other.currency.currency_code() {
            return Err(UnitSubRejection::CurrencyMismatch(CurrencyMismatch));
        }
        match raw::checked_sub(self.units, other.units) {
            Some(units) => Ok(Self::of(self.currency, units)),
            None => Err(UnitSubRejection::Negative(Negative)),
        }
    }

    /// `self - other` as a signed amount, in the same currency. The difference
    /// of two unsigned amounts always fits, so the only rejection is
    /// `CurrencyMismatch`, exactly when the currencies differ (never for a
    /// static currency).
    ///
    /// With `self` what is owed in total and `other` what was posted before,
    /// the result is what to post now: positive to accrue, negative to
    /// reverse, and `other + result == self` in both cases.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.signed_units_log() == self.units_log() - other.units_log(),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn signed_diff(self, other: Self) -> Result<SignedAmount<C, SUB>, CurrencyMismatch> {
        if self.currency.currency_code() != other.currency.currency_code() {
            return Err(CurrencyMismatch);
        }
        // `abs_diff` is the difference of the two unit counts, in either order.
        Ok(SignedAmount::of(
            self.currency,
            self.units < other.units,
            self.units.abs_diff(other.units),
        ))
    }

    /// The order of the unit counts. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(o) => self.code_log().deep_model() == other.code_log().deep_model()
            && o == self.units_log().cmp_log(other.units_log()),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_cmp(&self, other: &Self) -> Result<Ordering, CurrencyMismatch> {
        if self.currency.currency_code() != other.currency.currency_code() {
            return Err(CurrencyMismatch);
        }
        Ok(cmp_units(self.units, other.units))
    }

    /// The lesser of the two amounts. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && (r.units_log() == self.units_log() || r.units_log() == other.units_log())
            && r.units_log() <= self.units_log()
            && r.units_log() <= other.units_log(),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_min(self, other: Self) -> Result<Self, CurrencyMismatch> {
        let units = match self.try_cmp(&other)? {
            Ordering::Greater => other.units,
            Ordering::Less | Ordering::Equal => self.units,
        };
        Ok(Self::of(self.currency, units))
    }

    /// The greater of the two amounts. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && (r.units_log() == self.units_log() || r.units_log() == other.units_log())
            && r.units_log() >= self.units_log()
            && r.units_log() >= other.units_log(),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_max(self, other: Self) -> Result<Self, CurrencyMismatch> {
        let units = match self.try_cmp(&other)? {
            Ordering::Less => other.units,
            Ordering::Greater | Ordering::Equal => self.units,
        };
        Ok(Self::of(self.currency, units))
    }

    /// `self - other`, or zero when `other` is larger: the floor is the
    /// defined result, never a failure. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.units_log() == if self.units_log() >= other.units_log() {
                self.units_log() - other.units_log()
            } else {
                0
            },
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn saturating_sub(self, other: Self) -> Result<Self, CurrencyMismatch> {
        let units = match self.try_cmp(&other)? {
            Ordering::Greater | Ordering::Equal => self.units.abs_diff(other.units),
            Ordering::Less => 0,
        };
        Ok(Self::of(self.currency, units))
    }

    /// `self * num / den`, rounded as `rounding`, in the same currency.
    /// `DivisionByZero` exactly when `den == 0`, `Overflow` exactly when the
    /// result does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => den@ != 0
            && r.currency_log() == self.currency_log()
            && r.units_log() == round_div(self.units_log() * num@, den@, rounding),
        Err(RatioRejection::DivisionByZero(_)) => den@ == 0,
        Err(RatioRejection::Overflow(_)) => den@ != 0
            && round_div(self.units_log() * num@, den@, rounding) > u128::MAX@,
    }))]
    pub fn mul_ratio(
        self,
        num: u128,
        den: u128,
        rounding: Rounding,
    ) -> Result<Self, RatioRejection> {
        if den == 0 {
            return Err(RatioRejection::DivisionByZero(DivisionByZero));
        }
        match raw::mul_div(self.units, num, den, rounding) {
            Some(units) => Ok(Self::of(self.currency, units)),
            None => Err(RatioRejection::Overflow(Overflow)),
        }
    }

    /// The same value as a [`Decimal`], at the exponent of one unit.
    #[cfg_attr(creusot, ensures(
        result.units_log() == self.units_log()
            && result.exponent_log() == self.unit_exponent_log()
            && result.value38() == self.scaled38()
    ))]
    pub fn to_decimal(self) -> Decimal {
        Decimal::from_raw(self.units, self.unit_exponent())
    }

    /// The same amount with its currency carried at run time.
    #[cfg_attr(creusot, ensures(
        result.units_log() == self.units_log()
            && result.currency_log().deep_model() == self.code_log().deep_model()
    ))]
    pub fn to_any(self) -> Amount<CurrencyCode, SUB> {
        Amount::of(self.currency.currency_code(), self.units)
    }

    /// `amount` as an amount of this currency type. `CurrencyMismatch` exactly
    /// when `C` is a static currency and `amount` is in another one; never for
    /// a runtime currency.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.units_log() == amount.units_log()
            && a.code_log().deep_model() == amount.code_log().deep_model(),
        Err(_) => true,
    }))]
    pub fn try_from_any(amount: Amount<CurrencyCode, SUB>) -> Result<Self, CurrencyMismatch> {
        match C::from_code(amount.currency) {
            Ok(currency) => Ok(Self::of(currency, amount.units)),
            Err(e) => Err(e),
        }
    }

    /// The units as an `i64`, for a 64-bit column or wire format. `Overflow`
    /// exactly when they are above `i64::MAX`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(n) => n@ == self.units_log(),
        Err(_) => self.units_log() > i64::MAX@,
    }))]
    pub fn to_i64(self) -> Result<i64, Overflow> {
        units_to_i64(self.units)
    }
}

impl<C: Currency> Amount<C> {
    /// Whether the amount is more than the most of its currency that can
    /// exist ([`CurrencyCode::max_supply`]). `false` when no cap is known.
    #[cfg_attr(creusot, ensures(
        result == match self.currency_log().code_log().max_supply_log() {
            Some(max) => self.units_log() > max,
            None => false,
        }
    ))]
    pub fn exceeds_max_supply(self) -> bool {
        self.currency.currency_code().exceeds_max_supply(self.units)
    }
}

/// `units` as an `i64`. `Overflow` exactly when it is above `i64::MAX`.
#[cfg_attr(creusot, ensures(match result {
    Ok(n) => n@ == units@,
    Err(_) => units@ > i64::MAX@,
}))]
// The range is checked on the line before the cast, and Creusot proves the
// cast keeps the value (the `ensures`).
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn units_to_i64(units: u128) -> Result<i64, Overflow> {
    if units > MAX_I64_UNITS {
        return Err(Overflow);
    }
    Ok(units as i64)
}

/// `i64::MAX`, as a `u128`.
const MAX_I64_UNITS: u128 = 9_223_372_036_854_775_807;

/// The order of two unit counts.
#[cfg_attr(creusot, ensures(result == a@.cmp_log(b@)))]
fn cmp_units(a: u128, b: u128) -> Ordering {
    if a < b {
        Ordering::Less
    } else if a == b {
        Ordering::Equal
    } else {
        Ordering::Greater
    }
}

/// Equal when the currencies are equal and the unit counts are equal.
impl<C: Currency, const SUB: u8> PartialEq for Amount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.currency.currency_code() == other.currency.currency_code() && self.units == other.units
    }
}

impl<C: Currency, const SUB: u8> Eq for Amount<C, SUB> {}

impl<C: StaticCurrency, const SUB: u8> PartialOrd for Amount<C, SUB> {
    #[cfg_attr(creusot, ensures(
        result == (*self).deep_model().partial_cmp_log((*other).deep_model())
    ))]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<C: StaticCurrency, const SUB: u8> Ord for Amount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().cmp_log((*other).deep_model())))]
    fn cmp(&self, other: &Self) -> Ordering {
        if self.units < other.units {
            Ordering::Less
        } else if self.units == other.units {
            Ordering::Equal
        } else {
            Ordering::Greater
        }
    }
}

// ------------------------------------------------------------------ precision

/// Exact conversion from a coarser (or equal) precision to a finer one.
///
/// Implemented for `Amount<C, FROM>` to `Amount<C, TO>` (and the signed
/// equivalents) whenever `FROM <= TO`, for both in `0..=12`. There is no
/// implementation in the other direction:
///
/// ```compile_fail
/// use cala_money::{Amount, WidenInto, currencies::Btc};
/// let m = Amount::<Btc, 3>::from_units(1);
/// let _: Amount<Btc> = m.widen_into().unwrap();
/// ```
pub trait WidenInto<T>: Sized {
    /// Multiplies the units by `10^(TO - FROM)`. `Overflow` when that does not
    /// fit.
    fn widen_into(self) -> Result<T, Overflow>;
}

/// Explicit conversion from a finer precision to a coarser one.
///
/// Implemented for `Amount<C, FROM>` to `Amount<C, TO>` (and the signed
/// equivalents) whenever `FROM > TO`, for both in `0..=12`.
pub trait NarrowInto<T>: Sized {
    /// The coarser amount, rounded as `rounding`.
    fn narrow_into(self, rounding: Rounding) -> T;
    /// The coarser amount. `Inexact` when digits would be lost.
    fn narrow_exact(self) -> Result<T, Inexact>;
    /// The coarser amount, rounded toward zero, and the remainder in the finer
    /// precision: `coarse * 10^k + remainder == self`.
    fn split(self) -> (T, Self);
}

/// `raw::narrow` for a `k` in `1..=12`. The `requires` makes the `None` arm
/// unreachable, which Creusot proves; the arm still returns a value so the
/// erased code stays total.
#[cfg_attr(creusot, requires(1 <= k@ && k@ <= 12))]
#[cfg_attr(creusot, ensures(
    result.0@ * pow10_spec(k@) + result.1@ == units@
        && result.1@ < pow10_spec(k@)
        && result.0@ == units@ / pow10_spec(k@)
        && result.1@ == units@ % pow10_spec(k@)
))]
fn split_units(units: u128, k: u8) -> (u128, u128) {
    match raw::narrow(units, k) {
        Some(pair) => pair,
        None => {
            proof_assert!(false);
            (0, units)
        }
    }
}

/// `units / 10^k` rounded as `rounding`, for a `k` in `1..=12`. Cannot
/// overflow: the quotient is at most `u128::MAX / 10`.
#[cfg_attr(creusot, requires(1 <= k@ && k@ <= 12))]
#[cfg_attr(creusot, ensures(result@ == round_div(units@, pow10_spec(k@), rounding)))]
// The `match` on `p - r` is written out: its `None` arm carries the
// `proof_assert`, which a normal build erases.
#[allow(clippy::manual_unwrap_or_default)]
fn round_units(units: u128, k: u8, rounding: Rounding) -> u128 {
    let p = match raw::pow10(k) {
        Some(p) => p,
        None => {
            proof_assert!(false);
            1
        }
    };
    let (q, r) = split_units(units, k);
    proof_assert!(p@ >= 10);
    proof_assert!(q@ * 10 <= q@ * p@);
    proof_assert!(q@ * 10 <= u128::MAX@);
    match rounding {
        Rounding::TowardZero => q,
        Rounding::AwayFromZero => {
            if r == 0 {
                q
            } else {
                successor(q)
            }
        }
        Rounding::HalfAwayFromZero => {
            proof_assert!({
                lemma_round_half(units@, p@, q@, r@);
                true
            });
            // `r < p`, so `p - r` cannot underflow.
            let rest = match p.checked_sub(r) {
                Some(rest) => rest,
                None => {
                    proof_assert!(false);
                    0
                }
            };
            if r >= rest { successor(q) } else { q }
        }
    }
}

/// `q + 1` for a quotient below `u128::MAX` (`round_units` proves
/// `q * 10 <= u128::MAX`). The `None` arm is proved unreachable.
#[cfg_attr(creusot, requires(q@ < u128::MAX@))]
#[cfg_attr(creusot, ensures(result@ == q@ + 1))]
fn successor(q: u128) -> u128 {
    match q.checked_add(1) {
        Some(next) => next,
        None => {
            proof_assert!(false);
            q
        }
    }
}

macro_rules! impl_widen {
    ($from:literal => $to:literal) => {
        impl<C: StaticCurrency> WidenInto<Amount<C, $to>> for Amount<C, $from> {
            // Restated on each impl: an impl does not inherit a trait's
            // contract.
            #[cfg_attr(creusot, ensures(match result {
                Ok(t) => t.units_log() == self.units_log() * pow10_spec($to - $from)
                    && t.value38() == self.value38(),
                Err(_) =>
                    self.units_log() * pow10_spec($to - $from) > u128::MAX@,
            }))]
            fn widen_into(self) -> Result<Amount<C, $to>, Overflow> {
                proof_assert!({
                    lemma_unit_exponents::<C, $from, $to>();
                    true
                });
                match raw::widen(self.units, $to - $from) {
                    Some(units) => {
                        proof_assert!({
                            lemma_rescale_value(
                                units@,
                                Amount::<C, $to>::exponent_log(),
                                self.units_log(),
                                Self::exponent_log(),
                            );
                            true
                        });
                        proof_assert!(rescaled_value(
                            units@,
                            Amount::<C, $to>::exponent_log(),
                            self.units_log(),
                            Self::exponent_log(),
                        ));
                        let t = Amount::<C, $to>::from_units(units);
                        proof_assert!(t.units_log() == units@);
                        proof_assert!(t.value38() == self.value38());
                        Ok(t)
                    }
                    None => Err(Overflow),
                }
            }
        }

        impl<C: StaticCurrency> WidenInto<SignedAmount<C, $to>> for SignedAmount<C, $from> {
            #[cfg_attr(creusot, ensures(match result {
                Ok(t) => t.signed_units_log() == self.signed_units_log() * pow10_spec($to - $from)
                    && t.value38() == self.value38(),
                Err(_) =>
                    self.magnitude_log() * pow10_spec($to - $from) > u128::MAX@,
            }))]
            fn widen_into(self) -> Result<SignedAmount<C, $to>, Overflow> {
                proof_assert!({
                    lemma_unit_exponents::<C, $from, $to>();
                    true
                });
                match raw::widen(self.units, $to - $from) {
                    Some(units) => {
                        proof_assert!({
                            lemma_rescale_value(
                                units@,
                                SignedAmount::<C, $to>::exponent_log(),
                                self.magnitude_log(),
                                Self::exponent_log(),
                            );
                            lemma_pow10_pos($to - $from);
                            true
                        });
                        proof_assert!(rescaled_value(
                            units@,
                            SignedAmount::<C, $to>::exponent_log(),
                            self.magnitude_log(),
                            Self::exponent_log(),
                        ));
                        // A negative amount has a nonzero magnitude, so the
                        // widened units are nonzero and the sign is kept.
                        proof_assert!(self.negative_log() ==> units@ != 0);
                        let t = SignedAmount::<C, $to>::from_parts(self.negative, units);
                        proof_assert!(t.magnitude_log() == units@);
                        proof_assert!(t.negative_log() == self.negative_log());
                        proof_assert!(t.value38() == self.value38());
                        Ok(t)
                    }
                    None => Err(Overflow),
                }
            }
        }
    };
}

macro_rules! impl_widen_and_narrow {
    ($coarse:literal => $fine:literal) => {
        impl_widen!($coarse => $fine);

        impl<C: StaticCurrency> NarrowInto<Amount<C, $coarse>> for Amount<C, $fine> {
            #[cfg_attr(creusot, ensures(
                result.units_log()
                    == round_div(self.units_log(), pow10_spec($fine - $coarse), rounding)
            ))]
            fn narrow_into(self, rounding: Rounding) -> Amount<C, $coarse> {
                Amount::from_units(round_units(self.units, $fine - $coarse, rounding))
            }

            #[cfg_attr(creusot, ensures(match result {
                Ok(t) => t.units_log() * pow10_spec($fine - $coarse) == self.units_log()
                    && t.value38() == self.value38(),
                Err(_) =>
                    self.units_log() % pow10_spec($fine - $coarse) != 0,
            }))]
            fn narrow_exact(self) -> Result<Amount<C, $coarse>, Inexact> {
                let (q, r) = split_units(self.units, $fine - $coarse);
                proof_assert!({
                    lemma_unit_exponents::<C, $coarse, $fine>();
                    true
                });
                if r == 0 {
                    proof_assert!({
                        lemma_rescale_value(
                            self.units_log(),
                            Self::exponent_log(),
                            q@,
                            Amount::<C, $coarse>::exponent_log(),
                        );
                        true
                    });
                    proof_assert!(rescaled_value(
                        self.units_log(),
                        Self::exponent_log(),
                        q@,
                        Amount::<C, $coarse>::exponent_log(),
                    ));
                    let t = Amount::<C, $coarse>::from_units(q);
                    proof_assert!(t.units_log() == q@);
                    proof_assert!(t.value38() == self.value38());
                    Ok(t)
                } else {
                    Err(Inexact)
                }
            }

            #[cfg_attr(creusot, ensures(
                result.0.units_log() * pow10_spec($fine - $coarse) + result.1.units_log()
                    == self.units_log()
                    && result.1.units_log() < pow10_spec($fine - $coarse)
            ))]
            fn split(self) -> (Amount<C, $coarse>, Self) {
                let (q, r) = split_units(self.units, $fine - $coarse);
                (Amount::from_units(q), Self::from_units(r))
            }
        }

        impl<C: StaticCurrency> NarrowInto<SignedAmount<C, $coarse>> for SignedAmount<C, $fine> {
            #[cfg_attr(creusot, ensures(
                result.magnitude_log()
                    == round_div(self.magnitude_log(), pow10_spec($fine - $coarse), rounding)
                    && result.negative_log()
                        == (self.negative_log() && result.magnitude_log() != 0)
            ))]
            fn narrow_into(self, rounding: Rounding) -> SignedAmount<C, $coarse> {
                SignedAmount::from_parts(
                    self.negative,
                    round_units(self.units, $fine - $coarse, rounding),
                )
            }

            #[cfg_attr(creusot, ensures(match result {
                Ok(t) => t.signed_units_log() * pow10_spec($fine - $coarse)
                        == self.signed_units_log()
                    && t.value38() == self.value38(),
                Err(_) =>
                    self.magnitude_log() % pow10_spec($fine - $coarse) != 0,
            }))]
            fn narrow_exact(self) -> Result<SignedAmount<C, $coarse>, Inexact> {
                let (q, r) = split_units(self.units, $fine - $coarse);
                proof_assert!({
                    lemma_unit_exponents::<C, $coarse, $fine>();
                    true
                });
                if r == 0 {
                    proof_assert!({
                        lemma_rescale_value(
                            self.magnitude_log(),
                            Self::exponent_log(),
                            q@,
                            SignedAmount::<C, $coarse>::exponent_log(),
                        );
                        true
                    });
                    proof_assert!(rescaled_value(
                        self.magnitude_log(),
                        Self::exponent_log(),
                        q@,
                        SignedAmount::<C, $coarse>::exponent_log(),
                    ));
                    let t = SignedAmount::<C, $coarse>::from_parts(self.negative, q);
                    proof_assert!(t.magnitude_log() == q@);
                    proof_assert!(t.signed_units_log() * pow10_spec(38 - SignedAmount::<C, $coarse>::exponent_log())
                        == self.signed_units_log() * pow10_spec(38 - Self::exponent_log()));
                    proof_assert!(t.value38() == self.value38());
                    Ok(t)
                } else {
                    Err(Inexact)
                }
            }

            #[cfg_attr(creusot, ensures(
                result.0.signed_units_log() * pow10_spec($fine - $coarse)
                    + result.1.signed_units_log()
                    == self.signed_units_log()
                    && result.1.magnitude_log() < pow10_spec($fine - $coarse)
            ))]
            fn split(self) -> (SignedAmount<C, $coarse>, Self) {
                let (q, r) = split_units(self.units, $fine - $coarse);
                (
                    SignedAmount::from_parts(self.negative, q),
                    Self::from_parts(self.negative, r),
                )
            }
        }
    };
}

/// For precisions in increasing order: the identity widening for the head, a
/// widening and a narrowing between the head and every later element, then the
/// same for the tail.
macro_rules! impl_precision_pairs {
    () => {};
    ($head:literal $(, $rest:literal)*) => {
        impl_widen!($head => $head);
        $( impl_widen_and_narrow!($head => $rest); )*
        impl_precision_pairs!($($rest),*);
    };
}

impl_precision_pairs!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12);

// ------------------------------------------------------------------ signed

/// A signed amount of currency `C`, in sign-and-magnitude form. Zero is never
/// negative.
#[derive(Debug)]
pub struct SignedAmount<C: Currency, const SUB: u8 = 0> {
    negative: bool,
    units: u128,
    currency: C,
}

impl<C: Currency, const SUB: u8> Clone for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency, const SUB: u8> Copy for SignedAmount<C, SUB> {}

#[cfg(creusot)]
impl<C: Currency, const SUB: u8> Invariant for SignedAmount<C, SUB> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { !(self.negative_log() && self.magnitude_log() == 0) }
    }
}

#[cfg(creusot)]
impl<C: Currency, const SUB: u8> SignedAmount<C, SUB> {
    /// Whether the amount is below zero.
    #[logic]
    pub fn negative_log(self) -> bool {
        self.negative
    }

    /// The units of the magnitude, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn magnitude_log(self) -> Int {
        pearlite! { self.units@ }
    }

    /// The signed number of units.
    #[logic(open)]
    pub fn signed_units_log(self) -> Int {
        pearlite! {
            if self.negative_log() { -self.magnitude_log() } else { self.magnitude_log() }
        }
    }

    /// The currency.
    #[logic]
    pub fn currency_log(self) -> C {
        self.currency
    }

    /// The code of the currency.
    #[logic(open)]
    pub fn code_log(self) -> CurrencyCode {
        self.currency_log().code_log()
    }

    /// The decimal exponent of one unit, from the currency of this amount.
    #[logic(open)]
    pub fn unit_exponent_log(self) -> Int {
        amount_exponent_log::<C, SUB>(self.currency_log())
    }

    /// The value multiplied by `10^38`, from the currency of this amount. For
    /// a static currency this is [`SignedAmount::value38`].
    #[logic(open)]
    pub fn scaled38(self) -> Int {
        pearlite! { self.signed_units_log() * pow10_spec(38 - self.unit_exponent_log()) }
    }
}

#[cfg(creusot)]
impl<C: StaticCurrency, const SUB: u8> SignedAmount<C, SUB> {
    /// The decimal exponent of one unit.
    #[logic(open)]
    pub fn exponent_log() -> Int {
        unit_exponent_log::<C, SUB>()
    }

    /// The value multiplied by `10^38`, consistent with [`SignedDecimal`].
    #[logic(open)]
    pub fn value38(self) -> Int {
        pearlite! { self.signed_units_log() * pow10_spec(38 - Self::exponent_log()) }
    }
}

/// The model is the signed units and the currency.
#[cfg(creusot)]
impl<C: Currency, const SUB: u8> DeepModel for SignedAmount<C, SUB> {
    type DeepModelTy = (Int, <CurrencyCode as DeepModel>::DeepModelTy);

    #[logic(open)]
    fn deep_model(self) -> Self::DeepModelTy {
        (self.signed_units_log(), self.code_log().deep_model())
    }
}

impl<C: StaticCurrency, const SUB: u8> SignedAmount<C, SUB> {
    /// Zero units. Opaque to proofs; proofs use [`SignedAmount::zero`].
    #[cfg_attr(creusot, trusted)]
    pub const ZERO: Self = Self::from_parts(false, 0);

    /// A signed amount from its sign and magnitude; zero is never negative.
    #[cfg_attr(creusot, ensures(
        result.magnitude_log() == units@
            && result.negative_log() == (negative && units@ != 0)
    ))]
    const fn from_parts(negative: bool, units: u128) -> Self {
        Self::of(C::INSTANCE, negative, units)
    }

    /// `-units` if `negative`, else `units`.
    #[cfg_attr(creusot, ensures(
        result.magnitude_log() == units@
            && result.negative_log() == (negative && units@ != 0)
    ))]
    pub const fn new(negative: bool, units: u128) -> Self {
        Self::from_parts(negative, units)
    }

    /// Zero units.
    #[cfg_attr(creusot, ensures(result.signed_units_log() == 0))]
    pub const fn zero() -> Self {
        Self::from_parts(false, 0)
    }

    /// The decimal exponent of one unit: `C::MINOR_EXPONENT + SUB`.
    #[cfg_attr(creusot, ensures(result@ == Self::exponent_log() && result@ <= 38))]
    pub const fn exponent() -> u8 {
        let () = Precision::<C, SUB>::VALID;
        unit_exponent::<C, SUB>()
    }
}

impl<C: Currency, const SUB: u8> SignedAmount<C, SUB> {
    /// A signed amount of `currency` from its sign and magnitude; zero is
    /// never negative. For a static currency, [`SignedAmount::new`] needs no
    /// currency argument.
    #[cfg_attr(creusot, ensures(
        result.magnitude_log() == units@
            && result.negative_log() == (negative && units@ != 0)
            && result.currency_log() == currency
    ))]
    pub const fn of(currency: C, negative: bool, units: u128) -> Self {
        let () = Precision::<C, SUB>::VALID;
        Self {
            negative: negative && units != 0,
            units,
            currency,
        }
    }

    /// Zero units of `currency`.
    #[cfg_attr(creusot, ensures(
        result.signed_units_log() == 0 && result.currency_log() == currency
    ))]
    pub const fn zero_of(currency: C) -> Self {
        Self::of(currency, false, 0)
    }

    /// Whether this is zero.
    #[cfg_attr(creusot, ensures(result == (self.signed_units_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.units == 0
    }

    /// Whether this is below zero.
    #[cfg_attr(creusot, ensures(result == (self.signed_units_log() < 0)))]
    pub fn is_negative(self) -> bool {
        self.negative
    }

    /// The number of units of the magnitude.
    #[cfg_attr(creusot, ensures(result@ == self.magnitude_log()))]
    pub fn units(self) -> u128 {
        self.units
    }

    /// The code of the currency.
    #[cfg_attr(creusot, ensures(result.deep_model() == self.code_log().deep_model()))]
    pub fn currency(self) -> CurrencyCode {
        self.currency.currency_code()
    }

    /// The currency as its own type: the marker of a static currency, or the
    /// code of a runtime one.
    #[cfg_attr(creusot, ensures(result == self.currency_log()))]
    pub const fn currency_instance(self) -> C {
        self.currency
    }

    /// The magnitude, as an unsigned amount.
    #[cfg_attr(creusot, ensures(
        result.units_log() == self.magnitude_log() && result.currency_log() == self.currency_log()
    ))]
    pub fn magnitude(self) -> Amount<C, SUB> {
        Amount::of(self.currency, self.units)
    }

    /// The absolute value.
    #[cfg_attr(creusot, ensures(
        result.signed_units_log() == self.magnitude_log()
            && result.currency_log() == self.currency_log()
    ))]
    pub fn abs(self) -> Self {
        Self::of(self.currency, false, self.units)
    }

    /// The decimal exponent of one unit: the minor exponent of the currency
    /// plus `SUB`. For a static currency this is [`SignedAmount::exponent`].
    #[cfg_attr(creusot, ensures(result@ == self.unit_exponent_log() && result@ <= 38))]
    pub fn unit_exponent(self) -> u8 {
        amount_exponent::<C, SUB>(self.currency)
    }

    /// `-self`.
    // Money types implement no operator traits: arithmetic is by named method.
    #[allow(clippy::should_implement_trait)]
    #[cfg_attr(creusot, ensures(
        result.signed_units_log() == -self.signed_units_log()
            && result.currency_log() == self.currency_log()
    ))]
    pub fn neg(self) -> Self {
        Self::of(self.currency, !self.negative, self.units)
    }

    /// `self + other`, in the same currency. `CurrencyMismatch` exactly when
    /// the currencies differ (never for a static currency), `Overflow` exactly
    /// when they are equal and the magnitude of the sum does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.signed_units_log() == self.signed_units_log() + other.signed_units_log(),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && (self.signed_units_log() + other.signed_units_log() > u128::MAX@
                || self.signed_units_log() + other.signed_units_log() < -u128::MAX@),
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, AmountRejection> {
        if self.currency.currency_code() != other.currency.currency_code() {
            return Err(AmountRejection::CurrencyMismatch(CurrencyMismatch));
        }
        if self.negative == other.negative {
            match raw::checked_add(self.units, other.units) {
                Some(units) => Ok(Self::of(self.currency, self.negative, units)),
                None => Err(AmountRejection::Overflow(Overflow)),
            }
        } else if self.units >= other.units {
            // `abs_diff` is the difference of the magnitudes, in either order.
            Ok(Self::of(
                self.currency,
                self.negative,
                self.units.abs_diff(other.units),
            ))
        } else {
            Ok(Self::of(
                self.currency,
                other.negative,
                other.units.abs_diff(self.units),
            ))
        }
    }

    /// `self - other`, in the same currency. `CurrencyMismatch` exactly when
    /// the currencies differ (never for a static currency), `Overflow` exactly
    /// when they are equal and the magnitude of the difference does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && r.signed_units_log() == self.signed_units_log() - other.signed_units_log(),
        Err(AmountRejection::CurrencyMismatch(_)) =>
            self.code_log().deep_model() != other.code_log().deep_model(),
        Err(AmountRejection::Overflow(_)) =>
            self.code_log().deep_model() == other.code_log().deep_model()
            && (self.signed_units_log() - other.signed_units_log() > u128::MAX@
                || self.signed_units_log() - other.signed_units_log() < -u128::MAX@),
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, AmountRejection> {
        self.checked_add(other.neg())
    }

    /// The order of the signed unit counts. `CurrencyMismatch` exactly when
    /// the currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(o) => self.code_log().deep_model() == other.code_log().deep_model()
            && o == self.signed_units_log().cmp_log(other.signed_units_log()),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_cmp(&self, other: &Self) -> Result<Ordering, CurrencyMismatch> {
        if self.currency.currency_code() != other.currency.currency_code() {
            return Err(CurrencyMismatch);
        }
        Ok(cmp_signed_units(
            self.negative,
            self.units,
            other.negative,
            other.units,
        ))
    }

    /// The lesser of the two amounts. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && (r.signed_units_log() == self.signed_units_log()
                || r.signed_units_log() == other.signed_units_log())
            && r.signed_units_log() <= self.signed_units_log()
            && r.signed_units_log() <= other.signed_units_log(),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_min(self, other: Self) -> Result<Self, CurrencyMismatch> {
        let (negative, units) = match self.try_cmp(&other)? {
            Ordering::Greater => (other.negative, other.units),
            Ordering::Less | Ordering::Equal => (self.negative, self.units),
        };
        Ok(Self::of(self.currency, negative, units))
    }

    /// The greater of the two amounts. `CurrencyMismatch` exactly when the
    /// currencies differ (never for a static currency).
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => self.code_log().deep_model() == other.code_log().deep_model()
            && r.currency_log() == self.currency_log()
            && (r.signed_units_log() == self.signed_units_log()
                || r.signed_units_log() == other.signed_units_log())
            && r.signed_units_log() >= self.signed_units_log()
            && r.signed_units_log() >= other.signed_units_log(),
        Err(_) => self.code_log().deep_model() != other.code_log().deep_model(),
    }))]
    pub fn try_max(self, other: Self) -> Result<Self, CurrencyMismatch> {
        let (negative, units) = match self.try_cmp(&other)? {
            Ordering::Less => (other.negative, other.units),
            Ordering::Greater | Ordering::Equal => (self.negative, self.units),
        };
        Ok(Self::of(self.currency, negative, units))
    }

    /// The same value as a [`SignedDecimal`], at the exponent of one unit.
    #[cfg_attr(creusot, ensures(
        result.exponent_log() == self.unit_exponent_log() && result.value38() == self.scaled38()
    ))]
    pub fn to_decimal(self) -> SignedDecimal {
        SignedDecimal::from_raw(self.negative, self.units, self.unit_exponent())
    }

    /// The same amount with its currency carried at run time.
    #[cfg_attr(creusot, ensures(
        result.signed_units_log() == self.signed_units_log()
            && result.currency_log().deep_model() == self.code_log().deep_model()
    ))]
    pub fn to_any(self) -> SignedAmount<CurrencyCode, SUB> {
        SignedAmount::of(self.currency.currency_code(), self.negative, self.units)
    }

    /// `amount` as an amount of this currency type. `CurrencyMismatch` exactly
    /// when `C` is a static currency and `amount` is in another one; never for
    /// a runtime currency.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.signed_units_log() == amount.signed_units_log()
            && a.code_log().deep_model() == amount.code_log().deep_model(),
        Err(_) => true,
    }))]
    pub fn try_from_any(amount: SignedAmount<CurrencyCode, SUB>) -> Result<Self, CurrencyMismatch> {
        match C::from_code(amount.currency) {
            Ok(currency) => Ok(Self::of(currency, amount.negative, amount.units)),
            Err(e) => Err(e),
        }
    }

    /// The signed units as an `i64`, for a 64-bit column or wire format.
    /// `Overflow` exactly when the magnitude is above `i64::MAX`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(n) => n@ == self.signed_units_log(),
        Err(_) => self.magnitude_log() > i64::MAX@,
    }))]
    // The `match` is written out, as in `raw`.
    #[allow(clippy::question_mark)]
    pub fn to_i64(self) -> Result<i64, Overflow> {
        let magnitude = match units_to_i64(self.units) {
            Ok(magnitude) => magnitude,
            Err(e) => return Err(e),
        };
        if self.negative {
            negate_i64(magnitude)
        } else {
            Ok(magnitude)
        }
    }
}

/// `-magnitude` for a magnitude in `0..=i64::MAX`. Cannot fail: the negation
/// is at least `-i64::MAX`.
#[cfg_attr(creusot, requires(0 <= magnitude@))]
#[cfg_attr(creusot, ensures(match result {
    Ok(n) => n@ == -magnitude@,
    Err(_) => false,
}))]
pub(crate) fn negate_i64(magnitude: i64) -> Result<i64, Overflow> {
    match 0i64.checked_sub(magnitude) {
        Some(value) => Ok(value),
        // Proved unreachable: `0 - magnitude` is at least `-i64::MAX`.
        None => {
            proof_assert!(false);
            Err(Overflow)
        }
    }
}

/// The order of two signed unit counts, each a sign and a magnitude with no
/// negative zero.
#[cfg_attr(creusot, requires(!(an && au@ == 0) && !(bn && bu@ == 0)))]
#[cfg_attr(creusot, ensures(
    result == (if an { -au@ } else { au@ }).cmp_log(if bn { -bu@ } else { bu@ })
))]
fn cmp_signed_units(an: bool, au: u128, bn: bool, bu: u128) -> Ordering {
    match (an, bn) {
        (false, true) => Ordering::Greater,
        (true, false) => Ordering::Less,
        (false, false) => cmp_units(au, bu),
        (true, true) => cmp_units(bu, au),
    }
}

impl<C: Currency, const SUB: u8> From<Amount<C, SUB>> for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, ensures(
        result.signed_units_log() == value.units_log()
            && result.currency_log() == value.currency_log()
    ))]
    fn from(value: Amount<C, SUB>) -> Self {
        Self::of(value.currency, false, value.units)
    }
}

impl<C: Currency, const SUB: u8> TryFrom<SignedAmount<C, SUB>> for Amount<C, SUB> {
    type Error = Negative;

    /// `Negative` exactly when the amount is below zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.units_log() == value.signed_units_log()
            && a.currency_log() == value.currency_log(),
        Err(_) => value.signed_units_log() < 0,
    }))]
    fn try_from(value: SignedAmount<C, SUB>) -> Result<Self, Self::Error> {
        if value.negative {
            Err(Negative)
        } else {
            Ok(Self::of(value.currency, value.units))
        }
    }
}

/// Equal when the currencies are equal and the signed unit counts are equal.
impl<C: Currency, const SUB: u8> PartialEq for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.currency.currency_code() == other.currency.currency_code()
            && self.negative == other.negative
            && self.units == other.units
    }
}

impl<C: Currency, const SUB: u8> Eq for SignedAmount<C, SUB> {}

impl<C: StaticCurrency, const SUB: u8> PartialOrd for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, ensures(
        result == (*self).deep_model().partial_cmp_log((*other).deep_model())
    ))]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<C: StaticCurrency, const SUB: u8> Ord for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == (*self).deep_model().cmp_log((*other).deep_model())))]
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => {
                if self.units < other.units {
                    Ordering::Less
                } else if self.units == other.units {
                    Ordering::Equal
                } else {
                    Ordering::Greater
                }
            }
            (true, true) => {
                if self.units > other.units {
                    Ordering::Less
                } else if self.units == other.units {
                    Ordering::Equal
                } else {
                    Ordering::Greater
                }
            }
        }
    }
}

// ------------------------------------------------------------------ laws

/// Split conservation for `mul_ratio`: for `num <= den`, the `TowardZero`
/// share of `num / den` and the `AwayFromZero` share of `(den - num) / den`
/// both succeed and add back to the original.
#[cfg(any(creusot, test))]
#[cfg_attr(creusot, ensures(result))]
pub fn law_mul_ratio_split<C: StaticCurrency, const SUB: u8>(
    a: Amount<C, SUB>,
    num: u128,
    den: u128,
) -> bool {
    if den == 0 || num > den {
        return true;
    }
    proof_assert!({
        lemma_split_conserves(a.units_log(), den@ - num@, den@);
        true
    });
    match (
        a.mul_ratio(num, den, Rounding::TowardZero),
        a.mul_ratio(den - num, den, Rounding::AwayFromZero),
    ) {
        (Ok(x), Ok(y)) => match raw::checked_add(x.units, y.units) {
            Some(total) => total == a.units,
            None => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currencies::{Btc, Usd};

    type Sats = Amount<Btc>;
    type MilliSats = Amount<Btc, 3>;
    type PicoSats = Amount<Btc, 12>;

    fn takes_millisats(a: impl WidenInto<MilliSats>) -> MilliSats {
        a.widen_into().unwrap()
    }

    #[test]
    fn exponents() {
        assert_eq!(Sats::EXPONENT, 8);
        assert_eq!(MilliSats::EXPONENT, 11);
        assert_eq!(PicoSats::EXPONENT, 20);
        assert_eq!(Amount::<Usd>::EXPONENT, 2);
        assert_eq!(MilliSats::exponent(), 11);
        assert_eq!(SignedAmount::<Usd, 3>::exponent(), 5);
    }

    #[test]
    fn add_sub() {
        let a = Sats::from_units(5);
        let b = Sats::from_units(7);
        assert_eq!(a.checked_add(b).unwrap(), Sats::from_units(12));
        assert_eq!(b.checked_sub(a).unwrap(), Sats::from_units(2));
        assert!(matches!(
            a.checked_sub(b),
            Err(UnitSubRejection::Negative(Negative))
        ));
        assert!(matches!(
            Sats::from_units(u128::MAX).checked_add(Sats::from_units(1)),
            Err(AmountRejection::Overflow(Overflow))
        ));
        assert_eq!(Sats::ZERO.units(), 0);
        assert!(Sats::zero().is_zero());
        assert!(a < b);
    }

    #[test]
    fn widen_is_exact() {
        assert_eq!(takes_millisats(Sats::from_units(2)).units(), 2000);
        assert_eq!(takes_millisats(MilliSats::from_units(2)).units(), 2);
        let pico: PicoSats = Sats::from_units(3).widen_into().unwrap();
        assert_eq!(pico.units(), 3_000_000_000_000);
        let wide: Result<MilliSats, _> = Sats::from_units(u128::MAX).widen_into();
        assert!(matches!(wide, Err(Overflow)));
        let signed: SignedAmount<Btc, 3> = SignedAmount::<Btc>::new(true, 2).widen_into().unwrap();
        assert!(signed.is_negative());
        assert_eq!(signed.units(), 2000);
    }

    #[test]
    fn narrow_is_explicit() {
        let m = MilliSats::from_units(2500);
        let (sats, rest): (Sats, MilliSats) = m.split();
        assert_eq!(sats.units(), 2);
        assert_eq!(rest.units(), 500);
        let exact: Result<Sats, _> = m.narrow_exact();
        assert!(matches!(exact, Err(Inexact)));
        let exact: Sats = MilliSats::from_units(3000).narrow_exact().unwrap();
        assert_eq!(exact, Sats::from_units(3));
        let down: Sats = m.narrow_into(Rounding::TowardZero);
        let up: Sats = m.narrow_into(Rounding::AwayFromZero);
        let half: Sats = m.narrow_into(Rounding::HalfAwayFromZero);
        assert_eq!((down.units(), up.units(), half.units()), (2, 3, 3));
        let half: Sats = MilliSats::from_units(2499).narrow_into(Rounding::HalfAwayFromZero);
        assert_eq!(half.units(), 2);
        // Rounding up the largest value does not overflow.
        let top: Sats = MilliSats::from_units(u128::MAX).narrow_into(Rounding::AwayFromZero);
        assert_eq!(top.units(), u128::MAX / 1000 + 1);
    }

    #[test]
    fn signed_narrow() {
        let m = SignedAmount::<Btc, 3>::new(true, 2500);
        let up: SignedAmount<Btc> = m.narrow_into(Rounding::AwayFromZero);
        assert!(up.is_negative());
        assert_eq!(up.units(), 3);
        let (coarse, rest): (SignedAmount<Btc>, _) = m.split();
        assert_eq!((coarse.is_negative(), coarse.units()), (true, 2));
        assert_eq!((rest.is_negative(), rest.units()), (true, 500));
        let small: SignedAmount<Btc> =
            SignedAmount::<Btc, 3>::new(true, 4).narrow_into(Rounding::TowardZero);
        // Rounds to zero, which is never negative.
        assert!(!small.is_negative());
        assert!(small.is_zero());
        let exact: Result<SignedAmount<Btc>, _> = m.narrow_exact();
        assert!(matches!(exact, Err(Inexact)));
    }

    #[test]
    fn mul_ratio_cases() {
        let a = Amount::<Usd>::from_units(10);
        assert_eq!(
            a.mul_ratio(1, 3, Rounding::AwayFromZero).unwrap(),
            Amount::from_units(4)
        );
        assert_eq!(
            a.mul_ratio(1, 3, Rounding::TowardZero).unwrap(),
            Amount::from_units(3)
        );
        assert_eq!(
            a.mul_ratio(1, 4, Rounding::HalfAwayFromZero).unwrap(),
            Amount::from_units(3)
        );
        assert!(matches!(
            a.mul_ratio(1, 0, Rounding::TowardZero),
            Err(RatioRejection::DivisionByZero(_))
        ));
        let big = Amount::<Usd>::from_units(u128::MAX);
        assert_eq!(big.mul_ratio(3, 3, Rounding::TowardZero).unwrap(), big);
        assert!(matches!(
            big.mul_ratio(2, 1, Rounding::TowardZero),
            Err(RatioRejection::Overflow(_))
        ));
    }

    #[test]
    fn mul_ratio_split_conserves() {
        for (units, num, den) in [
            (100u128, 1u128, 3u128),
            (u128::MAX, 1, 3),
            (u128::MAX, u128::MAX / 7, u128::MAX),
            (12345, 0, 1),
            (12345, 9, 9),
        ] {
            assert!(law_mul_ratio_split(
                Amount::<Usd>::from_units(units),
                num,
                den
            ));
        }
        assert!(law_mul_ratio_split(Amount::<Usd>::from_units(1), 4, 3));
    }

    #[test]
    fn signed_ops() {
        let a = SignedAmount::<Usd>::new(false, 5);
        let b = SignedAmount::<Usd>::new(true, 7);
        let sum = a.checked_add(b).unwrap();
        assert_eq!((sum.is_negative(), sum.units()), (true, 2));
        let diff = a.checked_sub(b).unwrap();
        assert_eq!((diff.is_negative(), diff.units()), (false, 12));
        assert!(a.checked_add(a.neg()).unwrap().is_zero());
        assert!(!a.checked_add(a.neg()).unwrap().is_negative());
        assert!(matches!(
            SignedAmount::<Usd>::new(true, u128::MAX).checked_sub(a),
            Err(AmountRejection::Overflow(Overflow))
        ));
        assert_eq!(
            SignedAmount::<Usd>::new(true, u128::MAX)
                .checked_add(SignedAmount::new(false, u128::MAX))
                .unwrap(),
            SignedAmount::zero()
        );
        assert!(b < a);
        assert!(SignedAmount::<Usd>::new(true, 8) < b);
        assert_eq!(b.abs(), SignedAmount::new(false, 7));
        assert_eq!(b.magnitude(), Amount::from_units(7));
        assert!(!SignedAmount::<Usd>::new(true, 0).is_negative());
        assert_eq!(SignedAmount::from(Amount::<Usd>::from_units(3)).units(), 3);
        assert_eq!(Amount::try_from(a).unwrap(), Amount::from_units(5));
        assert!(matches!(Amount::try_from(b), Err(Negative)));
    }

    #[test]
    fn to_decimal_keeps_the_value() {
        let s = MilliSats::from_units(2500).to_decimal();
        assert_eq!((s.units(), s.exponent()), (2500, 11));
        let s = SignedAmount::<Usd>::new(true, 150).to_decimal();
        assert_eq!((s.is_negative(), s.units(), s.exponent()), (true, 150, 2));
    }
}
