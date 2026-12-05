use crate::primitives::*;
use cala_money::CurrencyMismatch;
use es_entity::errlanes;

/// An entry was applied to a balance in another currency. Balances are kept
/// per currency, so the caller chose the wrong balance.
#[derive(Debug, errlanes::Classify)]
#[classify(fatal(Invariant), from)]
#[error("an entry was applied to a balance in another currency")]
pub struct EntryInAnotherCurrency(#[source] CurrencyMismatch);

#[derive(Debug, errlanes::Rejection)]
#[rejection(code = "CALA_BALANCE_NOT_FOUND")]
#[error("No balance for journal {0}, account {1}, currency {2}")]
pub struct BalanceNotFound(pub JournalId, pub AccountId, pub Currency);

#[derive(Debug, errlanes::Rejection)]
#[rejection(code = "CALA_BALANCE_ACCOUNT_LOCKED")]
#[error("Cannot update balances: account {0} is locked")]
pub struct BalanceAccountLocked(pub AccountId);
