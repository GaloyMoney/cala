//! The rejection types of level 2. As in level 1, the module is `#[trusted]`
//! for Creusot (on the `mod` item in `lib.rs`).

use errlanes_money::{MoneyRejection, MoneyRejectionSchema};

/// An explicit mapping: `derive(Lift)` generates `From<MoneyRejection>`.
#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[lift(MoneyRejection)]
pub enum FacilityRejection {
    #[lift(MoneyRejection::Overflow)]
    TotalOverflow,
    #[lift(MoneyRejection::CurrencyMismatch)]
    WrongCurrency,
    #[rejection(code = "FACILITY_CLOSED")]
    Closed,
}

/// A composed family: every `MoneyRejection` case is imported as `Money*`.
#[errlanes::compose(MoneyRejection as Money)]
#[derive(Debug)]
pub enum LedgerRejection {
    #[rejection(code = "LEDGER_FROZEN")]
    Frozen,
}

/// The same shape as `FacilityRejection`, but without `derive(Lift)`: its
/// `From<MoneyRejection>` is written by hand in `lib.rs`, with a contract.
#[derive(Debug, errlanes::Rejection)]
pub enum SettlementRejection {
    #[rejection(code = "SETTLEMENT_OVERFLOW")]
    TotalOverflow,
    #[rejection(code = "SETTLEMENT_WRONG_CURRENCY")]
    WrongCurrency,
    #[rejection(code = "SETTLEMENT_CLOSED")]
    Closed,
}

/// A partial mapping from `MoneyRejection`: only `Overflow` has a case here.
/// Its `Lift<MoneyRejection>` is written by hand in `lanes.rs`, with a contract.
#[derive(Debug, errlanes::Rejection)]
pub enum LimitRejection {
    #[rejection(code = "LIMIT_OVERFLOW")]
    Overflow,
}

// See level 1: needed for the derived `PartialEq` on the code enums to type
// check under Creusot.
#[cfg(creusot)]
mod models {
    use super::*;
    use creusot_std::{logic::Int, macros::logic, model::DeepModel};
    use errlanes_money::MoneyRejectionCode;

    impl DeepModel for FacilityRejectionCode {
        type DeepModelTy = (Int, <MoneyRejectionCode as DeepModel>::DeepModelTy);

        #[logic]
        fn deep_model(self) -> Self::DeepModelTy {
            match self {
                FacilityRejectionCode::TotalOverflow(c) => (0, c.deep_model()),
                FacilityRejectionCode::WrongCurrency(c) => (1, c.deep_model()),
                FacilityRejectionCode::Closed => (2, 0),
            }
        }
    }

    impl DeepModel for LedgerRejectionCode {
        type DeepModelTy = (Int, <MoneyRejectionCode as DeepModel>::DeepModelTy);

        #[logic]
        fn deep_model(self) -> Self::DeepModelTy {
            match self {
                LedgerRejectionCode::Frozen => (0, 0),
                LedgerRejectionCode::MoneyOverflow(c) => (1, c.deep_model()),
                LedgerRejectionCode::MoneyCurrencyMismatch(c) => (2, c.deep_model()),
            }
        }
    }

    impl DeepModel for SettlementRejectionCode {
        type DeepModelTy = Int;

        #[logic]
        fn deep_model(self) -> Int {
            match self {
                SettlementRejectionCode::TotalOverflow => 0,
                SettlementRejectionCode::WrongCurrency => 1,
                SettlementRejectionCode::Closed => 2,
            }
        }
    }

    impl DeepModel for LimitRejectionCode {
        type DeepModelTy = Int;

        #[logic]
        fn deep_model(self) -> Int {
            match self {
                LimitRejectionCode::Overflow => 0,
            }
        }
    }
}
