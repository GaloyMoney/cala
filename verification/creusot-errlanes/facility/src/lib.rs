//! Level 2 of the errlanes spike: functions that propagate level 1's
//! `MoneyRejection` into their own rejection types.

#[cfg(creusot)]
use creusot_std::macros::ensures;
use errlanes::{Fail, ResultExt, lanes};
use errlanes_money::{Money, MoneyRejection, checked_add};

#[cfg(creusot)]
mod errlanes_spec;
#[cfg_attr(creusot, creusot_std::macros::trusted)]
mod rejection;
pub use rejection::*;

mod lanes;
pub use lanes::*;

#[cfg_attr(creusot, creusot_std::macros::trusted)]
pub mod service;

/// R1: `?` through the `From` that `derive(Lift)` generates. That impl has no
/// contract, so the contract here cannot say which rejection comes out, only
/// when one does.
#[cfg_attr(creusot, ensures(match result {
    Ok(t) => open
        && principal.currency == interest.currency
        && t.units@ == principal.units@ + interest.units@,
    Err(_) => !open
        || principal.currency != interest.currency
        || principal.units@ + interest.units@ > u128::MAX@,
}))]
pub fn total_due(
    open: bool,
    principal: Money,
    interest: Money,
) -> Result<Money, FacilityRejection> {
    if !open {
        return Err(FacilityRejection::Closed);
    }
    Ok(checked_add(principal, interest)?)
}

/// R2: `?` through the `From` that `compose` generates. Same limit as R1.
#[cfg_attr(creusot, ensures(match result {
    Ok(t) => !frozen && a.currency == b.currency && t.units@ == a.units@ + b.units@,
    Err(_) => frozen || a.currency != b.currency || a.units@ + b.units@ > u128::MAX@,
}))]
pub fn post(frozen: bool, a: Money, b: Money) -> Result<Money, LedgerRejection> {
    if frozen {
        return Err(LedgerRejection::Frozen);
    }
    Ok(checked_add(a, b)?)
}

/// What `derive(Lift)` generates for `FacilityRejection`, written by hand with a
/// contract. Outside the trusted module, so Creusot proves the contract.
impl From<MoneyRejection> for SettlementRejection {
    #[cfg_attr(creusot, ensures(match source {
        MoneyRejection::Overflow => result == SettlementRejection::TotalOverflow,
        MoneyRejection::CurrencyMismatch => result == SettlementRejection::WrongCurrency,
    }))]
    fn from(source: MoneyRejection) -> Self {
        let mapped: Result<Self, core::convert::Infallible> = match source {
            MoneyRejection::Overflow => Ok(Self::TotalOverflow),
            MoneyRejection::CurrencyMismatch => Ok(Self::WrongCurrency),
        };
        match mapped {
            Ok(mapped) => mapped,
            Err(never) => match never {},
        }
    }
}

/// R3: `?` through a `From` that has a contract: the contract names the variant
/// on both sides of the conversion.
#[cfg_attr(creusot, ensures(match result {
    Ok(t) => open && t.units@ == principal.units@ + interest.units@,
    Err(SettlementRejection::Closed) => !open,
    Err(SettlementRejection::WrongCurrency) => open && principal.currency != interest.currency,
    Err(SettlementRejection::TotalOverflow) => open
        && principal.currency == interest.currency
        && principal.units@ + interest.units@ > u128::MAX@,
}))]
pub fn settle(open: bool, principal: Money, interest: Money) -> Result<Money, SettlementRejection> {
    if !open {
        return Err(SettlementRejection::Closed);
    }
    Ok(checked_add(principal, interest)?)
}

/// R4: `?` from a bare rejection into a `Fail`, through errlanes' blanket
/// conversion. The rejection stays in the `Rejected` lane, lifted.
#[cfg_attr(creusot, ensures(match result {
    Ok(t) => open && t.units@ == principal.units@ + interest.units@,
    Err(Fail::Rejected(SettlementRejection::Closed)) => !open,
    Err(Fail::Rejected(SettlementRejection::WrongCurrency)) => open
        && principal.currency != interest.currency,
    Err(Fail::Rejected(SettlementRejection::TotalOverflow)) => open
        && principal.currency == interest.currency
        && principal.units@ + interest.units@ > u128::MAX@,
    Err(_) => false,
}))]
pub fn settle_fail(
    open: bool,
    principal: Money,
    interest: Money,
) -> Result<Money, Fail<SettlementRejection, lanes!(Fatal)>> {
    if !open {
        return Err(Fail::Rejected(SettlementRejection::Closed));
    }
    Ok(checked_add(principal, interest)?)
}

/// R5: the same through `.lift()`. The lift is total here, so the `Fatal` lane
/// that `.lift()` enables is proved unreachable.
#[cfg_attr(creusot, ensures(match result {
    Ok(t) => open && t.units@ == principal.units@ + interest.units@,
    Err(Fail::Rejected(SettlementRejection::Closed)) => !open,
    Err(Fail::Rejected(SettlementRejection::WrongCurrency)) => open
        && principal.currency != interest.currency,
    Err(Fail::Rejected(SettlementRejection::TotalOverflow)) => open
        && principal.currency == interest.currency
        && principal.units@ + interest.units@ > u128::MAX@,
    Err(_) => false,
}))]
pub fn settle_lift(
    open: bool,
    principal: Money,
    interest: Money,
) -> Result<Money, Fail<SettlementRejection, lanes!(Fatal)>> {
    if !open {
        return Err(Fail::Rejected(SettlementRejection::Closed));
    }
    checked_add(principal, interest).lift()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd(units: u128) -> Money {
        Money { units, currency: 1 }
    }

    fn eur(units: u128) -> Money {
        Money { units, currency: 2 }
    }

    #[test]
    fn derived_lift_and_compose() {
        assert_eq!(total_due(true, usd(1), usd(2)).unwrap().units, 3);
        assert!(matches!(
            total_due(false, usd(1), usd(2)),
            Err(FacilityRejection::Closed)
        ));
        let overflow = total_due(true, usd(u128::MAX), usd(1)).unwrap_err();
        assert!(matches!(overflow, FacilityRejection::TotalOverflow));
        // A plain lift arm forwards the source's code.
        assert_eq!(overflow.to_string(), "MONEY_OVERFLOW");
        assert!(matches!(
            total_due(true, usd(1), eur(1)),
            Err(FacilityRejection::WrongCurrency)
        ));

        assert!(matches!(
            post(true, usd(1), usd(2)),
            Err(LedgerRejection::Frozen)
        ));
        assert!(matches!(
            post(false, usd(u128::MAX), usd(1)),
            Err(LedgerRejection::MoneyOverflow)
        ));
        assert!(matches!(
            post(false, usd(1), eur(1)),
            Err(LedgerRejection::MoneyCurrencyMismatch)
        ));
    }

    #[test]
    fn contract_carrying_lift() {
        assert_eq!(settle(true, usd(1), usd(2)).unwrap().units, 3);
        assert!(matches!(
            settle(true, usd(u128::MAX), usd(1)),
            Err(SettlementRejection::TotalOverflow)
        ));
        for f in [settle_fail, settle_lift] {
            assert_eq!(f(true, usd(1), usd(2)).unwrap().units, 3);
            assert!(matches!(
                f(false, usd(1), usd(2)),
                Err(Fail::Rejected(SettlementRejection::Closed))
            ));
            assert!(matches!(
                f(true, usd(u128::MAX), usd(1)),
                Err(Fail::Rejected(SettlementRejection::TotalOverflow))
            ));
            assert!(matches!(
                f(true, usd(1), eur(1)),
                Err(Fail::Rejected(SettlementRejection::WrongCurrency))
            ));
        }
    }
}
