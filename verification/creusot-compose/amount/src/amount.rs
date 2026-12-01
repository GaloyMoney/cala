//! The typed shell, ported from `cala-money/src/amount.rs` with contracts.
//!
//! Executable code follows the reference. Differences: precision pairs are
//! generated for `SUB` in `0..=3` only, `mul_ratio` is new (C5), and
//! `narrow_pair` has a `requires` that makes its fallback arm unreachable (C4).

use core::marker::PhantomData;

use creusot_std::prelude::*;
// The prelude exports Creusot's own `Clone` and `PartialEq` derives (with
// specifications); name them explicitly to resolve the clash with std's.
use creusot_std::prelude::{Clone, PartialEq};
use money_creusot::raw;
use money_creusot::raw::Rounding;
// Logic functions are removed entirely on stable, so importing them needs a cfg.
#[cfg(creusot)]
use money_creusot::raw::{ceil_div, pow10_spec};

/// A currency known at compile time.
pub trait StaticCurrency: Copy + 'static {
    /// The currency code, e.g. `"BTC"`.
    const CODE: &'static str;
    /// The number of decimal digits of the minor unit: 2 for USD, 8 for BTC.
    const MINOR_EXPONENT: u8;
}

/// Defines a zero-sized currency marker type implementing [`StaticCurrency`].
#[macro_export]
macro_rules! define_currency {
    ($name:ident, $code:literal, minor: $minor:literal) => {
        // Unlike the reference, no `PartialOrd`, `Ord` or `Hash`: see the report.
        #[derive(
            ::creusot_std::prelude::Clone, Copy, Debug, ::creusot_std::prelude::PartialEq, Eq,
        )]
        pub struct $name;

        // Creusot: `PartialEq`/`PartialOrd` specs are stated over the deep model,
        // which for a unit marker is `()`.
        impl ::creusot_std::model::DeepModel for $name {
            type DeepModelTy = ();

            #[::creusot_std::prelude::logic(open)]
            fn deep_model(self) {}
        }

        impl $crate::StaticCurrency for $name {
            const CODE: &'static str = $code;
            const MINOR_EXPONENT: u8 = $minor;
        }
    };
}

define_currency!(Btc, "BTC", minor: 8);
define_currency!(Usd, "USD", minor: 2);

/// An arithmetic result did not fit in the integer representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, DeepModel)]
pub struct Overflow;

/// An amount of currency `C` counted in units of `10^-(C::MINOR_EXPONENT + SUB)`.
///
/// `PartialEq`, `PartialOrd` and `Ord` are written by hand: Creusot's specs for
/// them need a `DeepModel` for every field, and `creusot-std` has none for
/// `PhantomData`. No `Hash`: the derived impl does not verify (`creusot-std`
/// specifies no hashing, so the `&mut H` type invariant cannot be shown after
/// `u128::hash`); keeping it would need a `#[trusted]` impl.
#[derive(Clone, Copy, Debug)]
pub struct Amount<C: StaticCurrency, const SUB: u8 = 0> {
    units: u128,
    _currency: PhantomData<C>,
}

impl<C: StaticCurrency, const SUB: u8> DeepModel for Amount<C, SUB> {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.value()
    }
}

impl<C: StaticCurrency, const SUB: u8> core::cmp::PartialEq for Amount<C, SUB> {
    #[ensures(result == (self.deep_model() == other.deep_model()))]
    fn eq(&self, other: &Self) -> bool {
        self.units == other.units
    }
}

impl<C: StaticCurrency, const SUB: u8> Eq for Amount<C, SUB> {}

impl<C: StaticCurrency, const SUB: u8> core::cmp::PartialOrd for Amount<C, SUB> {
    #[ensures(result == Some(self.deep_model().cmp_log(other.deep_model())))]
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<C: StaticCurrency, const SUB: u8> core::cmp::Ord for Amount<C, SUB> {
    #[ensures(result == self.deep_model().cmp_log(other.deep_model()))]
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.units.cmp(&other.units)
    }
}

/// G2: the value of a trait constant is visible in specifications.
#[logic]
#[ensures(Amount::<Usd, 3>::exponent() == 5)]
#[ensures(Amount::<Btc>::exponent() == 8)]
pub fn lemma_exponents() {}

/// `value * num / den` rounded as `rounding`, over math integers (`den > 0`).
#[logic(open)]
pub fn ratio_spec(value: Int, num: Int, den: Int, rounding: Rounding) -> Int {
    match rounding {
        Rounding::Down => (value * num) / den,
        Rounding::Up => ceil_div(value * num, den),
    }
}

impl<C: StaticCurrency, const SUB: u8> Amount<C, SUB> {
    /// Zero units.
    pub const ZERO: Self = Self::from_units(0);

    /// The number of decimal digits below the minor unit carried by this type.
    pub const SUB: u8 = SUB;

    /// The total decimal exponent of one unit: `C::MINOR_EXPONENT + SUB`.
    pub const EXPONENT: u8 = C::MINOR_EXPONENT + SUB;

    /// The number of units, as a mathematical integer. Opaque outside this
    /// module: other code sees only the bounds below and the contracts that
    /// mention it.
    #[logic]
    #[ensures(0 <= result && result <= u128::MAX@)]
    pub fn value(self) -> Int {
        pearlite! { self.units@ }
    }

    /// G2: a specification mentioning `SUB` and the trait constant.
    #[logic(open)]
    pub fn exponent() -> Int {
        pearlite! { C::MINOR_EXPONENT@ + SUB@ }
    }

    /// An amount of `units` integer units.
    #[ensures(result.value() == units@)]
    pub const fn from_units(units: u128) -> Self {
        Self {
            units,
            _currency: PhantomData,
        }
    }

    /// The number of integer units.
    #[ensures(result@ == self.value())]
    pub const fn units(self) -> u128 {
        self.units
    }

    /// C1: `self + other`, or `None` on overflow.
    #[ensures(match result {
        Some(s) => s.value() == self.value() + other.value(),
        None => self.value() + other.value() > u128::MAX@,
    })]
    pub fn checked_add(self, other: Self) -> Option<Self> {
        raw::checked_add(self.units, other.units).map(Self::from_units)
    }

    /// C1: `self - other`, or `None` when `other > self`.
    #[ensures(match result {
        Some(d) => d.value() == self.value() - other.value(),
        None => self.value() - other.value() < 0,
    })]
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        raw::checked_sub(self.units, other.units).map(Self::from_units)
    }

    /// C5: `value * num / den`, rounded as `rounding`. `None` when `den == 0`,
    /// when `self.units() > u64::MAX`, or when the result does not fit in a `u64`.
    /// (Delegates to `raw::mul_div_64`; with a proved 128-bit `mul_div` the second
    /// and third cases would become "does not fit in a `u128`".)
    #[ensures(match result {
        Some(q) => den@ != 0
            && self.value() <= u64::MAX@
            && q.value() == ratio_spec(self.value(), num@, den@, rounding),
        None => den@ == 0
            || self.value() > u64::MAX@
            || ratio_spec(self.value(), num@, den@, rounding) > u64::MAX@,
    })]
    pub fn mul_ratio(self, num: u64, den: u64, rounding: Rounding) -> Option<Self> {
        if self.units > u64::MAX as u128 {
            return None;
        }
        raw::mul_div_64(self.units as u64, num, den, rounding).map(|q| Self::from_units(q as u128))
    }
}

/// G4: gives every amount type a value and a precision in logic, so that the
/// `WidenInto` contract can be stated once, on the trait.
pub trait Precision {
    /// The number of units, as a mathematical integer.
    #[logic]
    fn value_of(self) -> Int;
    /// The `SUB` of the type.
    #[logic]
    fn sub_of() -> Int;
}

impl<C: StaticCurrency, const SUB: u8> Precision for Amount<C, SUB> {
    #[logic(open)]
    fn value_of(self) -> Int {
        self.value()
    }

    #[logic(open)]
    fn sub_of() -> Int {
        pearlite! { SUB@ }
    }
}

/// Exact conversion from a coarser (or equal) precision to a finer one.
///
/// Implemented for `Amount<C, A>` to `Amount<C, B>` whenever `A <= B`
/// (for `A`, `B` in `0..=3`). There is no implementation in the other direction.
///
/// Unlike the reference, the trait has `Precision` bounds: they let the contract
/// (C2) be stated once here instead of on every generated impl.
pub trait WidenInto<T: Precision>: Precision + Sized {
    /// Multiplies the units by `10^(B - A)`. Fails only on overflow.
    #[ensures(match result {
        Ok(t) => t.value_of() == self.value_of() * pow10_spec(T::sub_of() - Self::sub_of()),
        Err(_) => self.value_of() * pow10_spec(T::sub_of() - Self::sub_of()) > u128::MAX@,
    })]
    fn widen_into(self) -> Result<T, Overflow>;
}

/// Explicit conversion from a finer precision to a coarser one.
///
/// Implemented for `Amount<C, A>` to `Amount<C, B>` whenever `A > B`
/// (for `A`, `B` in `0..=3`).
pub trait NarrowInto<T>: Sized {
    /// The coarser amount, rounded down, and the remainder in the finer precision.
    fn narrow_into(self) -> (T, Self);
    /// The coarser amount, only when no remainder is lost.
    fn narrow_exact(self) -> Option<T>;
}

/// `raw::narrow` for a `k` that is at most 12.
///
/// C4: the `requires` makes the `None` arm unreachable, which Creusot proves.
/// The arm still returns "nothing moved" so the erased code stays total.
#[requires(k@ <= 12)]
#[ensures(result.0@ * pow10_spec(k@) + result.1@ == units@)]
#[ensures(result.1@ < pow10_spec(k@))]
fn narrow_pair(units: u128, k: u8) -> (u128, u128) {
    match raw::narrow(units, k) {
        Some(pair) => pair,
        None => {
            proof_assert!(false);
            (0, units)
        }
    }
}

macro_rules! impl_widen {
    ($from:literal => $to:literal) => {
        impl<C: StaticCurrency> WidenInto<Amount<C, $to>> for Amount<C, $from> {
            // C2. Restated on each impl: an impl without a contract does not
            // inherit the trait's, it gets `ensures(true)` and fails refinement.
            #[ensures(match result {
                                Ok(t) => t.value() == self.value() * pow10_spec($to - $from),
                                Err(_) => self.value() * pow10_spec($to - $from) > u128::MAX@,
                            })]
            fn widen_into(self) -> Result<Amount<C, $to>, Overflow> {
                match raw::widen(self.units, $to - $from) {
                    Some(units) => Ok(Amount::from_units(units)),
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
            // C3
            #[ensures(result.0.value() * pow10_spec($fine - $coarse) + result.1.value()
                == self.value())]
            #[ensures(result.1.value() < pow10_spec($fine - $coarse))]
            fn narrow_into(self) -> (Amount<C, $coarse>, Self) {
                let (q, r) = narrow_pair(self.units, $fine - $coarse);
                (Amount::from_units(q), Self::from_units(r))
            }

            #[ensures(match result {
                Some(q) => q.value() * pow10_spec($fine - $coarse) == self.value(),
                None => self.value() % pow10_spec($fine - $coarse) != 0,
            })]
            fn narrow_exact(self) -> Option<Amount<C, $coarse>> {
                raw::narrow_exact(self.units, $fine - $coarse).map(Amount::from_units)
            }
        }
    };
}

/// For a list of precisions in increasing order, generates the identity widening for
/// the head, a widening and a narrowing between the head and every later element,
/// then recurses on the tail.
macro_rules! impl_precision_pairs {
    () => {};
    ($head:literal $(, $rest:literal)*) => {
        impl_widen!($head => $head);
        $( impl_widen_and_narrow!($head => $rest); )*
        impl_precision_pairs!($($rest),*);
    };
}

impl_precision_pairs!(0, 1, 2, 3);

/// C7: an amount that is never zero, enforced by a Creusot type invariant.
#[derive(Clone, Copy, Debug)]
pub struct PositiveAmount<C: StaticCurrency, const SUB: u8 = 0> {
    amount: Amount<C, SUB>,
}

impl<C: StaticCurrency, const SUB: u8> Invariant for PositiveAmount<C, SUB> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { self.value() > 0 }
    }
}

impl<C: StaticCurrency, const SUB: u8> PositiveAmount<C, SUB> {
    /// The number of units, as a mathematical integer.
    #[logic]
    pub fn value(self) -> Int {
        pearlite! { self.amount.value() }
    }

    /// `Some` exactly when `amount` is not zero.
    #[ensures(match result {
        Some(p) => p.value() == amount.value(),
        None => amount.value() == 0,
    })]
    pub fn new(amount: Amount<C, SUB>) -> Option<Self> {
        if amount.units() == 0 {
            None
        } else {
            Some(Self { amount })
        }
    }

    /// The underlying amount.
    #[ensures(result.value() == self.value())]
    pub fn amount(self) -> Amount<C, SUB> {
        self.amount
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Satoshis = Amount<Btc>;
    type MilliSats = Amount<Btc, 3>;

    fn takes_millisats(a: impl WidenInto<MilliSats>) -> MilliSats {
        a.widen_into().unwrap()
    }

    #[test]
    fn arithmetic_delegates_to_raw() {
        let a = Satoshis::from_units(5);
        let b = Satoshis::from_units(7);
        assert_eq!(a.checked_add(b), Some(Satoshis::from_units(12)));
        assert_eq!(b.checked_sub(a), Some(Satoshis::from_units(2)));
        assert_eq!(a.checked_sub(b), None);
        assert_eq!(
            Satoshis::from_units(u128::MAX).checked_add(Satoshis::from_units(1)),
            None
        );
        assert_eq!(Satoshis::ZERO.units(), 0);
        assert!(a < b);
    }

    #[test]
    fn widen_is_exact() {
        assert_eq!(takes_millisats(Satoshis::from_units(2)).units(), 2000);
        assert_eq!(takes_millisats(MilliSats::from_units(2)).units(), 2);
        let wide: Result<Amount<Btc, 3>, _> = Satoshis::from_units(u128::MAX).widen_into();
        assert_eq!(wide, Err(Overflow));
    }

    #[test]
    fn narrow_is_explicit() {
        let m = MilliSats::from_units(2500);
        let (sats, rest): (Satoshis, MilliSats) = m.narrow_into();
        assert_eq!(sats.units(), 2);
        assert_eq!(rest.units(), 500);
        let exact: Option<Satoshis> = m.narrow_exact();
        assert_eq!(exact, None);
        let exact: Option<Satoshis> = MilliSats::from_units(3000).narrow_exact();
        assert_eq!(exact, Some(Satoshis::from_units(3)));
    }

    #[test]
    fn mul_ratio_cases() {
        let a = Amount::<Usd>::from_units(10);
        assert_eq!(a.mul_ratio(1, 3, Rounding::Up), Some(Amount::from_units(4)));
        assert_eq!(
            a.mul_ratio(1, 3, Rounding::Down),
            Some(Amount::from_units(3))
        );
        assert_eq!(a.mul_ratio(1, 0, Rounding::Down), None);
        let big = Amount::<Usd>::from_units(u64::MAX as u128 + 1);
        assert_eq!(big.mul_ratio(1, 1, Rounding::Down), None);
    }

    #[test]
    fn exponents() {
        assert_eq!(Satoshis::EXPONENT, 8);
        assert_eq!(MilliSats::EXPONENT, 11);
        assert_eq!(MilliSats::SUB, 3);
        assert_eq!(Amount::<Usd>::EXPONENT, 2);
    }
}
