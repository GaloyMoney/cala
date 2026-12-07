//! `Hash`, `Default` and `Display` for the value types, so they can be map
//! keys, fields of a `#[derive(Default)]` struct and arguments of `{}`.
//!
//! - `Default` is zero.
//! - `Hash` agrees with `==`: decimals compare by value, so `1.0` and `1.00`
//!   hash alike.
//! - `Display` of an [`Amount`] is its integer unit count, as in its serde
//!   form. For text a person reads, use [`FormatMoney`](crate::FormatMoney).
//!
//! No arithmetic and no contracts: this module is not part of a `cargo
//! creusot` build.

use core::fmt;
use core::hash::{Hash, Hasher};

use crate::{Amount, Decimal, SignedAmount, SignedDecimal, StaticCurrency};

impl Default for Decimal {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Default for SignedDecimal {
    fn default() -> Self {
        Self::ZERO
    }
}

impl<C: StaticCurrency, const SUB: u8> Default for Amount<C, SUB> {
    fn default() -> Self {
        Self::ZERO
    }
}

impl<C: StaticCurrency, const SUB: u8> Default for SignedAmount<C, SUB> {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Hash for Decimal {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Equal values have the same normal form.
        let normal = self.normalize();
        normal.units().hash(state);
        normal.exponent().hash(state);
    }
}

impl Hash for SignedDecimal {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.is_negative().hash(state);
        self.magnitude().hash(state);
    }
}

impl<C: StaticCurrency, const SUB: u8> Hash for Amount<C, SUB> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.units().hash(state);
    }
}

impl<C: StaticCurrency, const SUB: u8> Hash for SignedAmount<C, SUB> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.is_negative().hash(state);
        self.units().hash(state);
    }
}

impl<C: StaticCurrency, const SUB: u8> fmt::Display for Amount<C, SUB> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.units())
    }
}

impl<C: StaticCurrency, const SUB: u8> fmt::Display for SignedAmount<C, SUB> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_negative() {
            f.write_str("-")?;
        }
        write!(f, "{}", self.units())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rounding, currencies::Usd};
    use std::collections::{HashMap, HashSet};
    use std::hash::{BuildHasher, RandomState};

    fn d(units: u128, exponent: u8) -> Decimal {
        Decimal::try_new(units, exponent).unwrap()
    }

    #[test]
    fn default_is_zero() {
        assert!(Decimal::default().is_zero());
        assert!(SignedDecimal::default().is_zero());
        assert!(Amount::<Usd>::default().is_zero());
        assert!(SignedAmount::<Usd, 3>::default().is_zero());
    }

    #[test]
    fn equal_decimals_hash_alike() {
        let hasher = RandomState::new();
        for (a, b) in [
            (d(1, 0), d(100, 2)),
            (d(15, 1), d(1500, 3)),
            (d(0, 0), d(0, 38)),
        ] {
            assert_eq!(a, b);
            assert_eq!(hasher.hash_one(a), hasher.hash_one(b));
            let (sa, sb) = (SignedDecimal::from(a), SignedDecimal::from(b));
            assert_eq!(hasher.hash_one(sa.neg()), hasher.hash_one(sb.neg()));
        }
        let set: HashSet<Decimal> = [d(1, 0), d(10, 1), d(100, 2), d(2, 0)].into();
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn amounts_are_map_keys() {
        let mut map = HashMap::new();
        map.insert(Amount::<Usd>::from_units(5), "five");
        assert_eq!(map.get(&Amount::<Usd>::from_units(5)), Some(&"five"));
        let set: HashSet<SignedAmount<Usd>> = [
            SignedAmount::new(true, 5),
            SignedAmount::new(false, 5),
            SignedAmount::new(true, 5),
        ]
        .into();
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn display_is_the_unit_count() {
        assert_eq!(Amount::<Usd>::from_units(123_456).to_string(), "123456");
        assert_eq!(SignedAmount::<Usd>::new(true, 500).to_string(), "-500");
        assert_eq!(SignedAmount::<Usd>::new(false, 0).to_string(), "0");
    }

    #[test]
    fn rounding_compares() {
        assert_eq!(Rounding::TowardZero, Rounding::TowardZero);
        assert_ne!(Rounding::TowardZero, Rounding::AwayFromZero);
    }
}
