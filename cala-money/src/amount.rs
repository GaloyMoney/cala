//! The typed shell over [`crate::raw`].
//!
//! `Amount<C, SUB>` is a count of integer units of currency `C`, where `SUB` is the
//! number of decimal digits below the currency's minor unit. `Amount<Btc>` counts
//! sats; `Amount<Btc, 3>` counts milli-sats. The runtime representation is a plain
//! `u128` and every operation delegates to the raw core.
//!
//! Widening (coarser to finer) is available through [`WidenInto`] for every pair
//! `SUB = A` to `SUB = B` with `A <= B`. Narrowing (finer to coarser) is only
//! available through [`NarrowInto`], which makes the remainder explicit. Both are
//! generated for `SUB` in `0..=12`, because stable Rust cannot express `A <= B` as
//! a bound on const generics.

use core::marker::PhantomData;

use crate::raw;

/// A currency known at compile time.
pub trait StaticCurrency: Copy + 'static {
    /// The currency code, e.g. `"BTC"`.
    const CODE: &'static str;
    /// The number of decimal digits of the minor unit: 2 for USD, 8 for BTC.
    const MINOR_EXPONENT: u8;
}

/// Defines a zero-sized currency marker type implementing [`StaticCurrency`].
///
/// ```
/// cala_money::define_currency!(Eur, "EUR", minor: 2);
/// use cala_money::StaticCurrency;
/// assert_eq!(Eur::CODE, "EUR");
/// assert_eq!(Eur::MINOR_EXPONENT, 2);
/// ```
#[macro_export]
macro_rules! define_currency {
    ($name:ident, $code:literal, minor: $minor:literal) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name;

        impl $crate::StaticCurrency for $name {
            const CODE: &'static str = $code;
            const MINOR_EXPONENT: u8 = $minor;
        }
    };
}

define_currency!(Btc, "BTC", minor: 8);
define_currency!(Usd, "USD", minor: 2);

/// An arithmetic result did not fit in the integer representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overflow;

/// An amount of currency `C` counted in units of `10^-(C::MINOR_EXPONENT + SUB)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Amount<C: StaticCurrency, const SUB: u8 = 0> {
    units: u128,
    _currency: PhantomData<C>,
}

impl<C: StaticCurrency, const SUB: u8> Amount<C, SUB> {
    /// Zero units.
    pub const ZERO: Self = Self::from_units(0);

    /// The number of decimal digits below the minor unit carried by this type.
    pub const SUB: u8 = SUB;

    /// The total decimal exponent of one unit: `C::MINOR_EXPONENT + SUB`.
    pub const EXPONENT: u8 = C::MINOR_EXPONENT + SUB;

    /// An amount of `units` integer units.
    pub const fn from_units(units: u128) -> Self {
        Self {
            units,
            _currency: PhantomData,
        }
    }

    /// The number of integer units.
    pub const fn units(self) -> u128 {
        self.units
    }

    /// `self + other`, or `None` on overflow.
    pub fn checked_add(self, other: Self) -> Option<Self> {
        raw::checked_add(self.units, other.units).map(Self::from_units)
    }

    /// `self - other`, or `None` when `other > self`.
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        raw::checked_sub(self.units, other.units).map(Self::from_units)
    }
}

/// Exact conversion from a coarser (or equal) precision to a finer one.
///
/// Implemented for `Amount<C, A>` to `Amount<C, B>` whenever `A <= B`
/// (for `A`, `B` in `0..=12`). There is no implementation in the other direction.
pub trait WidenInto<T> {
    /// Multiplies the units by `10^(B - A)`. Fails only on overflow.
    fn widen_into(self) -> Result<T, Overflow>;
}

/// Explicit conversion from a finer precision to a coarser one.
///
/// Implemented for `Amount<C, A>` to `Amount<C, B>` whenever `A > B`
/// (for `A`, `B` in `0..=12`).
pub trait NarrowInto<T>: Sized {
    /// The coarser amount, rounded down, and the remainder in the finer precision.
    fn narrow_into(self) -> (T, Self);
    /// The coarser amount, only when no remainder is lost.
    fn narrow_exact(self) -> Option<T>;
}

/// `raw::narrow` for a `k` that is known to be at most `raw::MAX_DIGITS`.
///
/// The generated impls only use `k <= 12`, so the `None` arm is unreachable; it
/// returns "nothing moved" rather than panicking to keep the shell total.
fn narrow_pair(units: u128, k: u8) -> (u128, u128) {
    match raw::narrow(units, k) {
        Some(pair) => pair,
        None => (0, units),
    }
}

macro_rules! impl_widen {
    ($from:literal => $to:literal) => {
        impl<C: StaticCurrency> WidenInto<Amount<C, $to>> for Amount<C, $from> {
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
            fn narrow_into(self) -> (Amount<C, $coarse>, Self) {
                let (q, r) = narrow_pair(self.units, $fine - $coarse);
                (Amount::from_units(q), Self::from_units(r))
            }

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

impl_precision_pairs!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12);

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
        // E1: a coarser amount is accepted where a finer one is wanted.
        assert_eq!(takes_millisats(Satoshis::from_units(2)).units(), 2000);
        assert_eq!(takes_millisats(MilliSats::from_units(2)).units(), 2);
        let wide: Result<Amount<Btc, 12>, _> = Satoshis::from_units(u128::MAX).widen_into();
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
        let (q, r): (Amount<Usd, 0>, Amount<Usd, 12>) =
            Amount::<Usd, 12>::from_units(u128::MAX).narrow_into();
        assert_eq!(q.units(), u128::MAX / 10u128.pow(12));
        assert_eq!(r.units(), u128::MAX % 10u128.pow(12));
    }

    #[test]
    fn exponents() {
        assert_eq!(Satoshis::EXPONENT, 8);
        assert_eq!(MilliSats::EXPONENT, 11);
        assert_eq!(MilliSats::SUB, 3);
        assert_eq!(Amount::<Usd>::EXPONENT, 2);
    }
}
