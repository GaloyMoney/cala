//! `Hash`, `Default`, `Display` and, for the calculation types, equality and
//! order: so the value types can be map keys, fields of a derived struct and
//! arguments of `{}`.
//!
//! - `Default` is zero, where the type has a zero without a currency argument.
//! - Equality and order are by value. Two ratios are equal when they are the
//!   same fraction (`1/2 == 2/4`), compared by cross products with no
//!   division, as decimals are (`1.0 == 1.00`).
//! - `Hash` agrees with `==`: a decimal hashes its normal form and a ratio its
//!   reduced fraction.
//! - `Display` of an [`Amount`] is its integer unit count, as in its serde
//!   form. For text a person reads, use [`FormatMoney`](crate::FormatMoney).
//! - An amount in a runtime currency has no `Ord`: amounts of different
//!   currencies have no order. Use `partial_cmp_same_currency`.
//!
//! The comparisons call the proved functions (`Ratio::cmp_ratio`,
//! `Rate::cmp_rate`). The trait implementations themselves have no contract:
//! this module is not part of a `cargo creusot` build.

use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};

use crate::{
    Amount, AnnualRate, AnyRate, Currency, Decimal, DecimalAmount, NonZeroAmount, Rate, Ratio,
    Share, SignedAmount, SignedDecimal, SignedDecimalAmount, StaticCurrency,
};

// ------------------------------------------------------------------ default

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

// ------------------------------------------------------------------ hash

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

impl<C: Currency, const SUB: u8> Hash for Amount<C, SUB> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.units().hash(state);
        self.currency().hash(state);
    }
}

impl<C: Currency, const SUB: u8> Hash for SignedAmount<C, SUB> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.is_negative().hash(state);
        self.units().hash(state);
        self.currency().hash(state);
    }
}

impl<C: Currency> Hash for DecimalAmount<C> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value().hash(state);
        self.currency().hash(state);
    }
}

impl<C: Currency> Hash for SignedDecimalAmount<C> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value().hash(state);
        self.currency().hash(state);
    }
}

// ------------------------------------------------------------------ display

impl<C: Currency, const SUB: u8> fmt::Display for Amount<C, SUB> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.units())
    }
}

impl<C: Currency, const SUB: u8> fmt::Display for SignedAmount<C, SUB> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_negative() {
            f.write_str("-")?;
        }
        write!(f, "{}", self.units())
    }
}

impl<C: Currency, const SUB: u8> fmt::Display for NonZeroAmount<C, SUB> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.get().fmt(f)
    }
}

// ------------------------------------------------------------------ ratios

/// The greatest common divisor, by Euclid. `b` is not zero where this is
/// used, so the result is at least one.
fn gcd(mut a: u128, mut b: u128) -> u128 {
    // `checked_rem` is `None` only for `b == 0`, which ends the loop.
    while let Some(rest) = a.checked_rem(b) {
        (a, b) = (b, rest);
    }
    a
}

/// Hashes the fraction `num / den` in lowest terms, so that equal fractions
/// hash alike. `den` is not zero.
fn hash_fraction<H: Hasher>(num: u128, den: u128, state: &mut H) {
    // The divisor is at least one, so neither division can fail.
    let divisor = gcd(num, den);
    num.checked_div(divisor).unwrap_or(num).hash(state);
    den.checked_div(divisor).unwrap_or(den).hash(state);
}

impl PartialEq for Ratio {
    fn eq(&self, other: &Self) -> bool {
        self.cmp_ratio(*other) == Ordering::Equal
    }
}

impl Eq for Ratio {}

impl PartialOrd for Ratio {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ratio {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_ratio(*other)
    }
}

impl Hash for Ratio {
    fn hash<H: Hasher>(&self, state: &mut H) {
        hash_fraction(self.num(), self.den(), state);
    }
}

impl PartialEq for Share {
    fn eq(&self, other: &Self) -> bool {
        self.ratio() == other.ratio()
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
        self.ratio().cmp(&other.ratio())
    }
}

impl Hash for Share {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.ratio().hash(state);
    }
}

// ------------------------------------------------------------------ rates

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> PartialEq
    for Rate<Base, Quote, BSUB, QSUB>
{
    fn eq(&self, other: &Self) -> bool {
        self.cmp_rate(*other) == Ordering::Equal
    }
}

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> Eq
    for Rate<Base, Quote, BSUB, QSUB>
{
}

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> PartialOrd
    for Rate<Base, Quote, BSUB, QSUB>
{
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> Ord
    for Rate<Base, Quote, BSUB, QSUB>
{
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_rate(*other)
    }
}

impl<Base: StaticCurrency, Quote: StaticCurrency, const BSUB: u8, const QSUB: u8> Hash
    for Rate<Base, Quote, BSUB, QSUB>
{
    fn hash<H: Hasher>(&self, state: &mut H) {
        hash_fraction(self.quote_units(), self.base_units(), state);
    }
}

/// Equal when the two currencies are equal and the ratios are the same
/// fraction. There is no `Ord`: rates of different pairs have no order. Use
/// [`AnyRate::partial_cmp_same_pair`].
impl PartialEq for AnyRate {
    fn eq(&self, other: &Self) -> bool {
        self.base() == other.base()
            && self.quote() == other.quote()
            && self.ratio() == other.ratio()
    }
}

impl Eq for AnyRate {}

impl Hash for AnyRate {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.base().hash(state);
        self.quote().hash(state);
        self.ratio().hash(state);
    }
}

impl PartialEq for AnnualRate {
    fn eq(&self, other: &Self) -> bool {
        self.percent() == other.percent()
    }
}

impl Eq for AnnualRate {}

impl PartialOrd for AnnualRate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for AnnualRate {
    fn cmp(&self, other: &Self) -> Ordering {
        self.percent().cmp(&other.percent())
    }
}

impl Hash for AnnualRate {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.percent().hash(state);
    }
}

// ------------------------------------------------------------------ non-zero

impl<C: Currency, const SUB: u8> PartialEq for NonZeroAmount<C, SUB> {
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}

impl<C: Currency, const SUB: u8> Eq for NonZeroAmount<C, SUB> {}

impl<C: StaticCurrency, const SUB: u8> PartialOrd for NonZeroAmount<C, SUB> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<C: StaticCurrency, const SUB: u8> Ord for NonZeroAmount<C, SUB> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.get().cmp(&other.get())
    }
}

impl<C: Currency, const SUB: u8> Hash for NonZeroAmount<C, SUB> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.get().hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AnyCurrency, CurrencyCode, DayCount, Rounding, RoundingSpec,
        currencies::{Btc, Usd},
    };
    use std::collections::{HashMap, HashSet};
    use std::hash::{BuildHasher, RandomState};

    fn d(units: u128, exponent: u8) -> Decimal {
        Decimal::try_new(units, exponent).unwrap()
    }

    fn ratio(num: u128, den: u128) -> Ratio {
        Ratio::try_new(num, den).unwrap()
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
    fn a_runtime_amount_is_equal_only_in_the_same_currency() {
        let usd = Amount::<AnyCurrency>::of(CurrencyCode::USD, 5);
        let btc = Amount::<AnyCurrency>::of(CurrencyCode::BTC, 5);
        assert_eq!(usd, Amount::<AnyCurrency>::of(CurrencyCode::USD, 5));
        assert_ne!(usd, btc);
        let set: HashSet<Amount<AnyCurrency>> = [usd, btc, usd].into();
        assert_eq!(set.len(), 2);
        assert_eq!(usd.partial_cmp_same_currency(&btc), None);
        assert_eq!(
            usd.partial_cmp_same_currency(&Amount::of(CurrencyCode::USD, 6)),
            Some(Ordering::Less)
        );
        let value = DecimalAmount::<AnyCurrency>::new(d(5, 0), CurrencyCode::USD);
        let same = DecimalAmount::<AnyCurrency>::new(d(500, 2), CurrencyCode::USD);
        let hasher = RandomState::new();
        assert_eq!(value, same);
        assert_eq!(hasher.hash_one(value), hasher.hash_one(same));
    }

    #[test]
    fn display_is_the_unit_count() {
        assert_eq!(Amount::<Usd>::from_units(123_456).to_string(), "123456");
        assert_eq!(SignedAmount::<Usd>::new(true, 500).to_string(), "-500");
        assert_eq!(SignedAmount::<Usd>::new(false, 0).to_string(), "0");
        let one = Amount::<Usd>::from_units(1).non_zero().unwrap();
        assert_eq!(one.to_string(), "1");
    }

    #[test]
    fn ratios_compare_by_value() {
        let hasher = RandomState::new();
        assert_eq!(ratio(1, 2), ratio(2, 4));
        assert_eq!(hasher.hash_one(ratio(1, 2)), hasher.hash_one(ratio(2, 4)));
        assert_eq!(ratio(0, 1), ratio(0, 7));
        assert_eq!(hasher.hash_one(ratio(0, 1)), hasher.hash_one(ratio(0, 7)));
        assert_ne!(ratio(1, 2), ratio(1, 3));
        assert!(ratio(1, 3) < ratio(1, 2));
        assert!(ratio(u128::MAX, 1) > ratio(u128::MAX - 1, 1));
        // The cross products are above 128 bits here and differ by one:
        // `M * (M - 2)` against `(M - 1) * (M - 1)`. The comparison is exact.
        assert!(ratio(u128::MAX, u128::MAX - 1) < ratio(u128::MAX - 1, u128::MAX - 2));
        let mut sorted = [ratio(3, 4), ratio(1, 4), ratio(2, 4)];
        sorted.sort();
        assert_eq!(sorted, [ratio(1, 4), ratio(1, 2), ratio(3, 4)]);

        let half = Share::try_new(1, 2).unwrap();
        assert_eq!(half, Share::try_new(50, 100).unwrap());
        assert!(Share::none() < half && half < Share::whole());
        let set: HashSet<Share> = [half, Share::try_new(5, 10).unwrap()].into();
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn rates_compare_by_value() {
        type Price = Rate<Btc, Usd>;
        let hasher = RandomState::new();
        let a = Price::from_price(d(50_000, 0)).unwrap();
        let b = Price::from_price(d(5_000_000, 2)).unwrap();
        let higher = Price::from_price(d(50_001, 0)).unwrap();
        assert_eq!(a, b);
        assert_eq!(hasher.hash_one(a), hasher.hash_one(b));
        assert!(a < higher);
        assert_eq!(a.max(higher), higher);

        let any = AnyRate::from_price(CurrencyCode::BTC, CurrencyCode::USD, d(50_000, 0));
        let same = AnyRate::from_price(CurrencyCode::BTC, CurrencyCode::USD, d(5_000_000, 2));
        let other = AnyRate::from_price(CurrencyCode::BTC, CurrencyCode::Eur, d(50_000, 0));
        assert_eq!(any, same);
        assert_eq!(hasher.hash_one(any), hasher.hash_one(same));
        assert_ne!(any, other);
    }

    #[test]
    fn the_small_types_compare() {
        let low = AnnualRate::from_percent(d(5, 0)).unwrap();
        let same = AnnualRate::from_percent(d(500, 2)).unwrap();
        let high = AnnualRate::from_percent(d(55, 1)).unwrap();
        assert_eq!(low, same);
        assert!(low < high);

        assert_eq!(Rounding::TowardZero, Rounding::TowardZero);
        assert_ne!(Rounding::TowardZero, Rounding::AwayFromZero);
        assert_eq!(DayCount::Actual360, DayCount::Actual360);
        assert_ne!(DayCount::Actual360, DayCount::Actual365Fixed);
        let spec = RoundingSpec::try_new(6, Rounding::TowardZero).unwrap();
        assert_eq!(
            spec,
            RoundingSpec::try_new(6, Rounding::TowardZero).unwrap()
        );
        assert_ne!(
            spec,
            RoundingSpec::try_new(7, Rounding::TowardZero).unwrap()
        );

        // The markers are comparable and hashable, so a type generic over the
        // currency can derive the traits.
        assert_eq!(Usd, Usd);
        let set: HashSet<Usd> = [Usd, Usd].into();
        assert_eq!(set.len(), 1);

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        struct Entitlement<C: Currency> {
            amount: Amount<C>,
            value: DecimalAmount<C>,
            signed: SignedAmount<C>,
        }
        let entitlement = Entitlement::<Usd> {
            amount: Amount::from_units(1),
            value: DecimalAmount::new(d(1, 2), Usd),
            signed: SignedAmount::new(true, 1),
        };
        assert_eq!(entitlement, entitlement);
        let runtime = Entitlement::<AnyCurrency> {
            amount: Amount::of(CurrencyCode::USD, 1),
            value: DecimalAmount::new(d(1, 2), CurrencyCode::USD),
            signed: SignedAmount::of(CurrencyCode::USD, true, 1),
        };
        assert_eq!(runtime, runtime);
    }
}
