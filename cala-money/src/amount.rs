//! `Amount<C, SUB>` and `SignedAmount<C, SUB>`: amounts whose currency and
//! precision are both in the type.
//!
//! An `Amount<C, SUB>` counts units of `10^-(C::MINOR_EXPONENT + SUB)` of the
//! major unit: `Amount<Btc>` is whole sats, `Amount<Btc, 3>` is milli-sats.
//! Amounts of different precision meet only through [`WidenInto`] (exact) and
//! [`NarrowInto`] (rounded, exact or split).

use core::cmp::Ordering;
use core::marker::PhantomData;

use crate::{Decimal, MoneyRejection, Rounding, SignedDecimal, StaticCurrency, raw};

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

/// The largest minor exponent a currency may have: an amount can carry 12
/// more digits, and a `u128` holds at most 38.
pub const MAX_MINOR_EXPONENT: u8 = 26;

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

/// Compile-time bounds check for an amount type: evaluated when a constructor
/// of `Amount<C, SUB>` or `SignedAmount<C, SUB>` is instantiated, so an
/// out-of-range currency or precision is a build error.
struct Precision<C, const SUB: u8>(PhantomData<C>);

impl<C: StaticCurrency, const SUB: u8> Precision<C, SUB> {
    #[cfg_attr(creusot, trusted)]
    const VALID: () = assert!(
        C::MINOR_EXPONENT <= MAX_MINOR_EXPONENT && SUB <= MAX_SUB,
        "an amount's minor exponent must be at most 26 and its SUB at most 12"
    );
}

/// An amount of currency `C`, counted in units of
/// `10^-(C::MINOR_EXPONENT + SUB)`. Never negative.
///
/// `PartialEq`, `Eq`, `PartialOrd` and `Ord` are written by hand: Creusot's
/// specifications for them need a deep model of every field, and it has none
/// for `PhantomData`.
///
/// ```compile_fail
/// use cala_money::{Amount, currencies::Btc};
/// // SUB above 12 does not build.
/// let _ = Amount::<Btc, 13>::from_units(1);
/// ```
#[derive(Debug)]
pub struct Amount<C: StaticCurrency, const SUB: u8 = 0> {
    units: u128,
    _currency: PhantomData<C>,
}

impl<C: StaticCurrency, const SUB: u8> Clone for Amount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: StaticCurrency, const SUB: u8> Copy for Amount<C, SUB> {}

#[cfg(creusot)]
impl<C: StaticCurrency, const SUB: u8> Amount<C, SUB> {
    /// The units, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn units_log(self) -> Int {
        pearlite! { self.units@ }
    }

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

#[cfg(creusot)]
impl<C: StaticCurrency, const SUB: u8> DeepModel for Amount<C, SUB> {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.units_log()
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
            _currency: PhantomData,
        }
    }

    /// The number of units.
    #[cfg_attr(creusot, ensures(result@ == self.units_log()))]
    pub const fn units(self) -> u128 {
        self.units
    }

    /// Zero units.
    #[cfg_attr(creusot, ensures(result.units_log() == 0))]
    pub const fn zero() -> Self {
        Self::from_units(0)
    }

    /// Whether this is zero.
    #[cfg_attr(creusot, ensures(result == (self.units_log() == 0)))]
    pub fn is_zero(self) -> bool {
        self.units == 0
    }

    /// The decimal exponent of one unit: `C::MINOR_EXPONENT + SUB`.
    #[cfg_attr(creusot, ensures(result@ == Self::exponent_log() && result@ <= 38))]
    pub const fn exponent() -> u8 {
        let () = Precision::<C, SUB>::VALID;
        unit_exponent::<C, SUB>()
    }

    /// `self + other`. `Overflow` exactly when the sum does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.units_log() == self.units_log() + other.units_log(),
        Err(MoneyRejection::Overflow) => self.units_log() + other.units_log() > u128::MAX@,
        Err(_) => false,
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyRejection> {
        match raw::checked_add(self.units, other.units) {
            Some(units) => Ok(Self::from_units(units)),
            None => Err(MoneyRejection::Overflow),
        }
    }

    /// `self - other`. `Negative` exactly when `other > self`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.units_log() == self.units_log() - other.units_log(),
        Err(MoneyRejection::Negative) => other.units_log() > self.units_log(),
        Err(_) => false,
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyRejection> {
        match raw::checked_sub(self.units, other.units) {
            Some(units) => Ok(Self::from_units(units)),
            None => Err(MoneyRejection::Negative),
        }
    }

    /// `self * num / den`, rounded as `rounding`. `DivisionByZero` exactly when
    /// `den == 0`, `Overflow` exactly when the result does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => den@ != 0
            && r.units_log() == round_div(self.units_log() * num@, den@, rounding),
        Err(MoneyRejection::DivisionByZero) => den@ == 0,
        Err(MoneyRejection::Overflow) => den@ != 0
            && round_div(self.units_log() * num@, den@, rounding) > u128::MAX@,
        Err(_) => false,
    }))]
    pub fn mul_ratio(
        self,
        num: u128,
        den: u128,
        rounding: Rounding,
    ) -> Result<Self, MoneyRejection> {
        if den == 0 {
            return Err(MoneyRejection::DivisionByZero);
        }
        match raw::mul_div(self.units, num, den, rounding) {
            Some(units) => Ok(Self::from_units(units)),
            None => Err(MoneyRejection::Overflow),
        }
    }
}

impl<C: StaticCurrency, const SUB: u8> PartialEq for Amount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.units == other.units
    }
}

impl<C: StaticCurrency, const SUB: u8> Eq for Amount<C, SUB> {}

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
    fn widen_into(self) -> Result<T, MoneyRejection>;
}

/// Explicit conversion from a finer precision to a coarser one.
///
/// Implemented for `Amount<C, FROM>` to `Amount<C, TO>` (and the signed
/// equivalents) whenever `FROM > TO`, for both in `0..=12`.
pub trait NarrowInto<T>: Sized {
    /// The coarser amount, rounded as `rounding`.
    fn narrow_into(self, rounding: Rounding) -> T;
    /// The coarser amount. `Inexact` when digits would be lost.
    fn narrow_exact(self) -> Result<T, MoneyRejection>;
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
                Err(MoneyRejection::Overflow) =>
                    self.units_log() * pow10_spec($to - $from) > u128::MAX@,
                Err(_) => false,
            }))]
            fn widen_into(self) -> Result<Amount<C, $to>, MoneyRejection> {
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
                        let t = Amount::<C, $to>::from_units(units);
                        proof_assert!(t.units_log() == units@);
                        proof_assert!(t.value38() == self.value38());
                        Ok(t)
                    }
                    None => Err(MoneyRejection::Overflow),
                }
            }
        }

        impl<C: StaticCurrency> WidenInto<SignedAmount<C, $to>> for SignedAmount<C, $from> {
            #[cfg_attr(creusot, ensures(match result {
                Ok(t) => t.signed_units_log() == self.signed_units_log() * pow10_spec($to - $from)
                    && t.value38() == self.value38(),
                Err(MoneyRejection::Overflow) =>
                    self.magnitude_log() * pow10_spec($to - $from) > u128::MAX@,
                Err(_) => false,
            }))]
            fn widen_into(self) -> Result<SignedAmount<C, $to>, MoneyRejection> {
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
                        // A negative amount has a nonzero magnitude, so the
                        // widened units are nonzero and the sign is kept.
                        proof_assert!(self.negative_log() ==> units@ != 0);
                        let t = SignedAmount::<C, $to>::from_parts(self.negative, units);
                        proof_assert!(t.magnitude_log() == units@);
                        proof_assert!(t.negative_log() == self.negative_log());
                        proof_assert!(t.value38() == self.value38());
                        Ok(t)
                    }
                    None => Err(MoneyRejection::Overflow),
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
                Err(MoneyRejection::Inexact) =>
                    self.units_log() % pow10_spec($fine - $coarse) != 0,
                Err(_) => false,
            }))]
            fn narrow_exact(self) -> Result<Amount<C, $coarse>, MoneyRejection> {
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
                    let t = Amount::<C, $coarse>::from_units(q);
                    proof_assert!(t.units_log() == q@);
                    proof_assert!(t.value38() == self.value38());
                    Ok(t)
                } else {
                    Err(MoneyRejection::Inexact)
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
                Err(MoneyRejection::Inexact) =>
                    self.magnitude_log() % pow10_spec($fine - $coarse) != 0,
                Err(_) => false,
            }))]
            fn narrow_exact(self) -> Result<SignedAmount<C, $coarse>, MoneyRejection> {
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
                    let t = SignedAmount::<C, $coarse>::from_parts(self.negative, q);
                    proof_assert!(t.magnitude_log() == q@);
                    proof_assert!(t.signed_units_log() * pow10_spec(38 - SignedAmount::<C, $coarse>::exponent_log())
                        == self.signed_units_log() * pow10_spec(38 - Self::exponent_log()));
                    proof_assert!(t.value38() == self.value38());
                    Ok(t)
                } else {
                    Err(MoneyRejection::Inexact)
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
pub struct SignedAmount<C: StaticCurrency, const SUB: u8 = 0> {
    negative: bool,
    units: u128,
    _currency: PhantomData<C>,
}

impl<C: StaticCurrency, const SUB: u8> Clone for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == *self))]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: StaticCurrency, const SUB: u8> Copy for SignedAmount<C, SUB> {}

#[cfg(creusot)]
impl<C: StaticCurrency, const SUB: u8> Invariant for SignedAmount<C, SUB> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { !(self.negative_log() && self.magnitude_log() == 0) }
    }
}

#[cfg(creusot)]
impl<C: StaticCurrency, const SUB: u8> SignedAmount<C, SUB> {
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

#[cfg(creusot)]
impl<C: StaticCurrency, const SUB: u8> DeepModel for SignedAmount<C, SUB> {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.signed_units_log()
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
        let () = Precision::<C, SUB>::VALID;
        Self {
            negative: negative && units != 0,
            units,
            _currency: PhantomData,
        }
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

    /// The magnitude, as an unsigned amount.
    #[cfg_attr(creusot, ensures(result.units_log() == self.magnitude_log()))]
    pub fn magnitude(self) -> Amount<C, SUB> {
        Amount::from_units(self.units)
    }

    /// The absolute value.
    #[cfg_attr(creusot, ensures(result.signed_units_log() == self.magnitude_log()))]
    pub fn abs(self) -> Self {
        Self::from_parts(false, self.units)
    }

    /// The decimal exponent of one unit: `C::MINOR_EXPONENT + SUB`.
    #[cfg_attr(creusot, ensures(result@ == Self::exponent_log() && result@ <= 38))]
    pub const fn exponent() -> u8 {
        let () = Precision::<C, SUB>::VALID;
        unit_exponent::<C, SUB>()
    }

    /// `-self`.
    // Money types implement no operator traits: arithmetic is by named method.
    #[allow(clippy::should_implement_trait)]
    #[cfg_attr(creusot, ensures(result.signed_units_log() == -self.signed_units_log()))]
    pub fn neg(self) -> Self {
        Self::from_parts(!self.negative, self.units)
    }

    /// `self + other`. `Overflow` exactly when the magnitude of the sum does
    /// not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.signed_units_log() == self.signed_units_log() + other.signed_units_log(),
        Err(MoneyRejection::Overflow) =>
            self.signed_units_log() + other.signed_units_log() > u128::MAX@
            || self.signed_units_log() + other.signed_units_log() < -u128::MAX@,
        Err(_) => false,
    }))]
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyRejection> {
        if self.negative == other.negative {
            match raw::checked_add(self.units, other.units) {
                Some(units) => Ok(Self::from_parts(self.negative, units)),
                None => Err(MoneyRejection::Overflow),
            }
        } else if self.units >= other.units {
            // `abs_diff` is the difference of the magnitudes, in either order.
            Ok(Self::from_parts(
                self.negative,
                self.units.abs_diff(other.units),
            ))
        } else {
            Ok(Self::from_parts(
                other.negative,
                other.units.abs_diff(self.units),
            ))
        }
    }

    /// `self - other`. `Overflow` exactly when the magnitude of the difference
    /// does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.signed_units_log() == self.signed_units_log() - other.signed_units_log(),
        Err(MoneyRejection::Overflow) =>
            self.signed_units_log() - other.signed_units_log() > u128::MAX@
            || self.signed_units_log() - other.signed_units_log() < -u128::MAX@,
        Err(_) => false,
    }))]
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyRejection> {
        self.checked_add(other.neg())
    }
}

impl<C: StaticCurrency, const SUB: u8> From<Amount<C, SUB>> for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, ensures(result.signed_units_log() == value.units_log()))]
    fn from(value: Amount<C, SUB>) -> Self {
        Self::from_parts(false, value.units)
    }
}

impl<C: StaticCurrency, const SUB: u8> TryFrom<SignedAmount<C, SUB>> for Amount<C, SUB> {
    type Error = MoneyRejection;

    /// `Negative` exactly when the amount is below zero.
    #[cfg_attr(creusot, ensures(match result {
        Ok(a) => a.units_log() == value.signed_units_log(),
        Err(MoneyRejection::Negative) => value.signed_units_log() < 0,
        Err(_) => false,
    }))]
    fn try_from(value: SignedAmount<C, SUB>) -> Result<Self, Self::Error> {
        if value.negative {
            Err(MoneyRejection::Negative)
        } else {
            Ok(Self::from_units(value.units))
        }
    }
}

impl<C: StaticCurrency, const SUB: u8> PartialEq for SignedAmount<C, SUB> {
    #[cfg_attr(creusot, ensures(result == ((*self).deep_model() == (*other).deep_model())))]
    fn eq(&self, other: &Self) -> bool {
        self.negative == other.negative && self.units == other.units
    }
}

impl<C: StaticCurrency, const SUB: u8> Eq for SignedAmount<C, SUB> {}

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

// ------------------------------------------------------------------ to decimal

impl<C: StaticCurrency, const SUB: u8> Amount<C, SUB> {
    /// The same value as a [`Decimal`], at exponent `EXPONENT`.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.value38()
            && result.units_log() == self.units_log()
            && result.exponent_log() == Self::exponent_log()
    ))]
    pub fn to_decimal(self) -> Decimal {
        Decimal::from_raw(self.units, Self::exponent())
    }
}

impl<C: StaticCurrency, const SUB: u8> SignedAmount<C, SUB> {
    /// The same value as a [`SignedDecimal`], at exponent `EXPONENT`.
    #[cfg_attr(creusot, ensures(
        result.value38() == self.value38() && result.exponent_log() == Self::exponent_log()
    ))]
    pub fn to_decimal(self) -> SignedDecimal {
        SignedDecimal::from_raw(self.negative, self.units, Self::exponent())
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
        assert!(matches!(a.checked_sub(b), Err(MoneyRejection::Negative)));
        assert!(matches!(
            Sats::from_units(u128::MAX).checked_add(Sats::from_units(1)),
            Err(MoneyRejection::Overflow)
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
        assert!(matches!(wide, Err(MoneyRejection::Overflow)));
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
        assert!(matches!(exact, Err(MoneyRejection::Inexact)));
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
        assert!(matches!(exact, Err(MoneyRejection::Inexact)));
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
            Err(MoneyRejection::DivisionByZero)
        ));
        let big = Amount::<Usd>::from_units(u128::MAX);
        assert_eq!(big.mul_ratio(3, 3, Rounding::TowardZero).unwrap(), big);
        assert!(matches!(
            big.mul_ratio(2, 1, Rounding::TowardZero),
            Err(MoneyRejection::Overflow)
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
            Err(MoneyRejection::Overflow)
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
        assert!(matches!(Amount::try_from(b), Err(MoneyRejection::Negative)));
    }

    #[test]
    fn to_decimal_keeps_the_value() {
        let s = MilliSats::from_units(2500).to_decimal();
        assert_eq!((s.units(), s.exponent()), (2500, 11));
        let s = SignedAmount::<Usd>::new(true, 150).to_decimal();
        assert_eq!((s.is_negative(), s.units(), s.exponent()), (true, 150, 2));
    }
}
