//! Level 1 of the errlanes spike: a money function that returns an errlanes
//! rejection, with a contract that names the variant.

// Not `creusot_std::prelude::*`: the prelude exports its own `Clone` and
// `PartialEq` derives, which makes the unqualified derives that
// `errlanes::Rejection` emits ambiguous.
#[cfg(creusot)]
use creusot_std::macros::ensures;

#[cfg_attr(creusot, creusot_std::macros::trusted)]
mod rejection;
// A glob, so that the hidden `MoneyRejectionSchema` macro that
// `errlanes::compose` looks up next to the type is re-exported too.
pub use rejection::*;

#[derive(Debug, Clone, Copy)]
pub struct Money {
    pub units: u128,
    pub currency: u8,
}

#[cfg_attr(creusot, ensures(match result {
    Ok(s) => a.currency == b.currency
        && s.currency == a.currency
        && s.units@ == a.units@ + b.units@,
    Err(MoneyRejection::CurrencyMismatch) => a.currency != b.currency,
    Err(MoneyRejection::Overflow) => a.currency == b.currency
        && a.units@ + b.units@ > u128::MAX@,
}))]
pub fn checked_add(a: Money, b: Money) -> Result<Money, MoneyRejection> {
    if a.currency != b.currency {
        return Err(MoneyRejection::CurrencyMismatch);
    }
    match a.units.checked_add(b.units) {
        Some(units) => Ok(Money {
            units,
            currency: a.currency,
        }),
        None => Err(MoneyRejection::Overflow),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use errlanes::Rejection;

    #[test]
    fn checked_add_rejections() {
        let usd = |units| Money { units, currency: 1 };
        assert_eq!(checked_add(usd(1), usd(2)).unwrap().units, 3);
        let overflow = checked_add(usd(u128::MAX), usd(1)).unwrap_err();
        assert_eq!(overflow.code(), MoneyRejectionCode::Overflow);
        assert_eq!(overflow.to_string(), "MONEY_OVERFLOW");
        let other = Money {
            units: 1,
            currency: 2,
        };
        assert!(matches!(
            checked_add(usd(1), other),
            Err(MoneyRejection::CurrencyMismatch)
        ));
    }
}
