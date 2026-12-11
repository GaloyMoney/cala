//! `Hash`, `Default`, `Display` and, where they are by value, equality and
//! order: so the value types can be map keys, fields of a derived struct and
//! arguments of `{}`.
//!
//! - `Default` is zero, where the type has a zero without a unit argument.
//! - Equality and order are by value. Two exact values are equal when they are
//!   the same fraction (`1/2 == 2/4`), compared by cross products with no
//!   division, as fixed-point values are (`1.0 == 1.00`).
//! - `Hash` agrees with `==`: a fixed-point value hashes its normal form and
//!   an exact value its reduced fraction.
//! - Two quantities are equal when their units are the same and their numbers
//!   equal. A quantity has no `Ord`: quantities of different runtime units
//!   have no order. Use `try_cmp`.
//! - `Display` of a quantity is its number. For text a person reads, use
//!   [`FormatMoney`](crate::FormatMoney).
//!
//! The comparisons call the proved functions (`FixedPoint::cmp_value`,
//! `Rational::cmp_exact`). The trait implementations themselves have no
//! contract: this module is not part of a `cargo creusot` build.

use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};

use crate::{
    AnnualRate, AnyScale, AtScale, FixedPoint, NonZero, Quantity, Rational, Remainder, Scale,
    Share, Sign, Unit,
};

// ------------------------------------------------- negation and conversions
//
// `-x` is the public negation: it delegates to the proved crate-private
// `neg` of each type. `TryFrom` stands beside the named `try_unsigned`, which
// it delegates to. (`Share: TryFrom<Rational>` is in `share.rs`.) Arithmetic
// that can fail stays `checked_*`: there are no other operators.

impl<Sc: Scale> core::ops::Neg for FixedPoint<Sc, crate::Signed> {
    type Output = Self;

    fn neg(self) -> Self {
        FixedPoint::neg(self)
    }
}

impl core::ops::Neg for Rational<crate::Signed> {
    type Output = Self;

    fn neg(self) -> Self {
        Rational::neg(self)
    }
}

impl<U: Unit, Sc: Scale> core::ops::Neg for Quantity<U, FixedPoint<Sc, crate::Signed>> {
    type Output = Self;

    fn neg(self) -> Self {
        Quantity::neg(self)
    }
}

impl<Sc: Scale> TryFrom<FixedPoint<Sc, crate::Signed>> for FixedPoint<Sc, crate::Unsigned> {
    type Error = crate::Negative;

    fn try_from(value: FixedPoint<Sc, crate::Signed>) -> Result<Self, Self::Error> {
        value.try_unsigned()
    }
}

impl TryFrom<Rational<crate::Signed>> for Rational<crate::Unsigned> {
    type Error = crate::Negative;

    fn try_from(value: Rational<crate::Signed>) -> Result<Self, Self::Error> {
        value.try_unsigned()
    }
}

impl<U: Unit, Sc: Scale> TryFrom<Quantity<U, FixedPoint<Sc, crate::Signed>>>
    for Quantity<U, FixedPoint<Sc, crate::Unsigned>>
{
    type Error = crate::Negative;

    fn try_from(value: Quantity<U, FixedPoint<Sc, crate::Signed>>) -> Result<Self, Self::Error> {
        value.try_unsigned()
    }
}

// ------------------------------------------------------------------ default

impl<const N: i8, S: Sign> Default for FixedPoint<AtScale<N>, S> {
    fn default() -> Self {
        Self::zero()
    }
}

/// Zero at scale 0.
impl<S: Sign> Default for FixedPoint<AnyScale, S> {
    fn default() -> Self {
        Self::ZERO
    }
}

/// `num/den`, with a leading `-` below zero: `-3/2`.
impl<S: Sign> fmt::Display for Rational<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_negative() {
            f.write_str("-")?;
        }
        write!(f, "{}/{}", self.num(), self.den())
    }
}

// ------------------------------------------------------------------ hash

impl<Sc: Scale, S: Sign> Hash for FixedPoint<Sc, S> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Equal values have the same normal form.
        let normal = self.normalize();
        normal.is_negative().hash(state);
        normal.unscaled().hash(state);
        normal.scale().hash(state);
    }
}

// ------------------------------------------------------------------ exact

// An exact value is always in lowest terms (a proved type invariant), so
// equal values have equal parts: equality and hashing are structural.
impl<S: Sign> PartialEq for Rational<S> {
    fn eq(&self, other: &Self) -> bool {
        self.is_negative() == other.is_negative()
            && self.num() == other.num()
            && self.den() == other.den()
    }
}

impl<S: Sign> Eq for Rational<S> {}

impl<S: Sign> PartialOrd for Rational<S> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<S: Sign> Ord for Rational<S> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_exact(*other)
    }
}

impl<S: Sign> Hash for Rational<S> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.is_negative().hash(state);
        self.num().hash(state);
        self.den().hash(state);
    }
}

// There is no equality or order between a number and a primitive integer:
// such impls would make `decimal == "1.5".parse()?` ambiguous. Compare with
// `Rational::from(n)` or a decimal.

impl<T: Scale + PartialEq> PartialEq for Remainder<T> {
    fn eq(&self, other: &Self) -> bool {
        self.fraction() == other.fraction() && self.marker() == other.marker()
    }
}

impl<T: Scale + Eq> Eq for Remainder<T> {}

impl PartialEq for Share {
    fn eq(&self, other: &Self) -> bool {
        self.to_rational() == other.to_rational()
    }
}

impl Eq for Share {}

impl PartialOrd for Share {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Share {
    fn cmp(&self, other: &Self) -> Ordering {
        self.to_rational().cmp(&other.to_rational())
    }
}

impl Hash for Share {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.to_rational().hash(state);
    }
}

// ------------------------------------------------------------------ quantity

impl<U: Unit, N: Copy + PartialEq> PartialEq for Quantity<U, N> {
    fn eq(&self, other: &Self) -> bool {
        self.unit().same_unit(other.unit()) && self.number() == other.number()
    }
}

impl<U: Unit, N: Copy + Eq> Eq for Quantity<U, N> {}

impl<U: Unit, N: Copy + Hash> Hash for Quantity<U, N> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.unit().hash(state);
        self.number().hash(state);
    }
}

impl<U: Unit, N: Copy + fmt::Display> fmt::Display for Quantity<U, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.number().fmt(f)
    }
}

impl<U: Unit, N: Copy + PartialEq + PartialOrd> PartialOrd for Quantity<U, N> {
    /// `None` when the units differ.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if self.unit().same_unit(other.unit()) {
            self.number().partial_cmp(&other.number())
        } else {
            None
        }
    }
}

impl<Q: Copy + PartialEq> PartialEq for NonZero<Q> {
    fn eq(&self, other: &Self) -> bool {
        self.value_ref() == other.value_ref()
    }
}

impl<Q: Copy + Eq> Eq for NonZero<Q> {}

impl<Q: Copy + Hash> Hash for NonZero<Q> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value_ref().hash(state);
    }
}

impl<Q: Copy + fmt::Display> fmt::Display for NonZero<Q> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value_ref().fmt(f)
    }
}

// ------------------------------------------------------------------ rates

impl PartialEq for AnnualRate {
    fn eq(&self, other: &Self) -> bool {
        self.percent() == other.percent() && self.day_count() == other.day_count()
    }
}

impl Eq for AnnualRate {}

impl Hash for AnnualRate {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.percent().hash(state);
        self.day_count().hash(state);
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        AnyCurrency, CurrencyCode, DayCount, Decimal, Money, Percent, Quantity, Rational, Rounding,
        RoundingSpec, Share, Signed, currencies::Usd,
    };
    use core::cmp::Ordering;
    use std::collections::{HashMap, HashSet};
    use std::hash::{BuildHasher, RandomState};

    fn d(units: u128, scale: i8) -> Decimal {
        Decimal::try_new(units, scale).unwrap()
    }

    fn exact(num: u128, den: u128) -> Rational {
        Rational::try_new(num, den).unwrap()
    }

    #[test]
    fn default_is_zero() {
        assert!(crate::DecimalAt::<2>::default().is_zero());
        assert!(crate::DecimalAt::<-3, Signed>::default().is_zero());
    }

    #[test]
    fn equal_values_hash_alike() {
        let hasher = RandomState::new();
        for (a, b) in [
            (d(1, 0), d(100, 2)),
            (d(15, 1), d(1500, 3)),
            (d(0, 0), d(0, 38)),
        ] {
            assert_eq!(a, b);
            assert_eq!(hasher.hash_one(a), hasher.hash_one(b));
            let (sa, sb) = (crate::SignedDecimal::from(a), crate::SignedDecimal::from(b));
            assert_eq!(hasher.hash_one(-sa), hasher.hash_one(-sb));
        }
        let thousands = d(7, -3);
        assert_eq!(thousands, d(7000, 0));
        assert_eq!(hasher.hash_one(thousands), hasher.hash_one(d(7000, 0)));
        let set: HashSet<Decimal> = [d(1, 0), d(10, 1), d(100, 2), d(2, 0)].into();
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn money_values_are_map_keys() {
        let mut map = HashMap::new();
        map.insert(Money::<Usd>::from_minor(5), "five");
        assert_eq!(map.get(&Money::<Usd>::from_minor(5)), Some(&"five"));
    }

    #[test]
    fn a_runtime_amount_is_equal_only_in_the_same_currency() {
        let usd = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 5);
        let btc = Money::<AnyCurrency>::of_minor(CurrencyCode::BTC, 5);
        assert_eq!(usd, Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 5));
        assert_ne!(usd, btc);
        let set: HashSet<Money<AnyCurrency>> = [usd, btc, usd].into();
        assert_eq!(set.len(), 2);
        assert!(usd.try_cmp(&btc).is_err());
        assert_eq!(
            usd.try_cmp(&Money::of_minor(CurrencyCode::USD, 6)).ok(),
            Some(Ordering::Less)
        );
    }

    #[test]
    fn display_is_the_number() {
        assert_eq!(Money::<Usd>::from_minor(123_456).to_string(), "1234.56");
        let loss = -Money::<Usd, crate::DecimalAt<2, Signed>>::from_minor(500);
        assert_eq!(loss.to_string(), "-5.00");
    }

    #[test]
    fn rational_values_compare_by_value() {
        let hasher = RandomState::new();
        assert_eq!(exact(1, 2), exact(2, 4));
        assert_eq!(hasher.hash_one(exact(1, 2)), hasher.hash_one(exact(2, 4)));
        assert_eq!(exact(0, 1), exact(0, 7));
        assert_ne!(exact(1, 2), exact(1, 3));
        assert!(exact(1, 3) < exact(1, 2));
        assert!(exact(u128::MAX, u128::MAX - 1) < exact(u128::MAX - 1, u128::MAX - 2));
        let half = Share::try_new(1, 2).unwrap();
        assert_eq!(half, Share::try_new(50, 100).unwrap());
        assert!(Share::none() < half && half < Share::whole());
    }

    #[test]
    fn the_small_types_compare() {
        let pct = |u, s| Quantity::new(d(u, s), Percent);
        let low = crate::AnnualRate::from_percent(pct(5, 0), DayCount::Actual360).unwrap();
        let same = crate::AnnualRate::from_percent(pct(500, 2), DayCount::Actual360).unwrap();
        assert_eq!(low, same);
        assert_eq!(Rounding::TowardZero, Rounding::TowardZero);
        let spec = RoundingSpec::try_new(6, Rounding::TowardZero).unwrap();
        assert_ne!(
            spec,
            RoundingSpec::try_new(7, Rounding::TowardZero).unwrap()
        );

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        struct Entitlement {
            amount: Money<Usd>,
            signed: Money<Usd, crate::DecimalAt<2, Signed>>,
        }
        let entitlement = Entitlement {
            amount: Money::from_minor(1),
            signed: -Money::<Usd, crate::DecimalAt<2, Signed>>::from_minor(1),
        };
        assert_eq!(entitlement, entitlement);
    }
}
