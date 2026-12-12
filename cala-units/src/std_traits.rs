//! What has no Creusot specification: `Hash`, `Display`, and the equality
//! and order of a quantity. This module is not part of a `cargo creusot`
//! build.
//!
//! - Equality and order of the numbers, a share, a remainder, a rate and a
//!   non-zero value are by value and are proved where the type is defined;
//!   so are `Neg`, `TryFrom` and `Default`.
//! - `Hash` agrees with `==`: each type hashes the parts a proved function
//!   returns (`hash_parts`), and equal values have equal parts: a fixed-point
//!   value its normal form, an exact value its reduced fraction.
//! - Two quantities are equal when their units are the same and their numbers
//!   equal. A quantity has no `Ord`: quantities of different runtime units
//!   have no order. Use `try_cmp`. These call proved functions (`same_unit`,
//!   the number's `==` and order) and are not proved themselves: a
//!   specification would need a model of an open `Unit` (`VERIFICATION.md`).
//! - `Display` of a quantity is its number. For text a person reads, use
//!   [`FormatMoney`](crate::FormatMoney).

use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};

use crate::{
    AnnualRate, FixedPoint, NonZero, Quantity, Rational, Scale, Share, Sign, StaticUnit, Unit,
};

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
        // Equal values have the same normal form (`lemma_hash_parts_unique`).
        let (negative, unscaled, scale) = self.hash_parts();
        negative.hash(state);
        unscaled.hash(state);
        scale.hash(state);
    }
}

// ------------------------------------------------------------------ exact

// Equality and order are proved in `rational.rs`. Equal values have equal
// parts (`Rational::lemma_equal_values_equal_parts`), which is what is hashed.
impl<S: Sign> Hash for Rational<S> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let (negative, num, den) = self.hash_parts();
        negative.hash(state);
        num.hash(state);
        den.hash(state);
    }
}

// There is no equality or order between a number and a primitive integer:
// such impls would make `decimal == "1.5".parse()?` ambiguous. Compare with
// `Rational::from(n)` or a decimal.

// Equality and order are proved in `share.rs`. A share hashes its exact
// value, as before.
impl Hash for Share {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let (negative, num, den) = self.hash_parts();
        negative.hash(state);
        num.hash(state);
        den.hash(state);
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

// Equality is proved in `non_zero.rs`: the value's. So is what is hashed.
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

// Equality is proved in `interest.rs`. The percentage hashes its normal form
// (`FixedPoint::hash_parts`), so equal rates hash alike.
impl Hash for AnnualRate {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.percent().hash(state);
        self.day_count().hash(state);
    }
}

// ------------------------------------------------------- static-unit order
//
// A quantity whose unit is fixed by its type (`Money<Usd>`, `Quantity<Percent>`)
// cannot meet another unit, so it has a total order: `min`, `max`, `clamp`
// and sorting. A unit known only at run time (`AnyCurrency`) keeps
// `try_cmp`, `try_min` and `try_max`.
impl<U: StaticUnit, N: Copy + Ord> Ord for Quantity<U, N> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.number().cmp(&other.number())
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
