pub(crate) use super::repo::{AccountConstraintViolation, AccountEnsureRejection};
use crate::primitives::*;
use es_entity::errlanes;

#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[rejection(code = "CALA_ACCOUNT_CODE_ALREADY_EXISTS")]
#[error("CodeAlreadyExists: {0:?}")]
#[lift(es_entity::ConstraintConflict<String>, field = attempted)]
pub struct AccountCodeAlreadyExists(pub Option<String>);

#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[rejection(code = "CALA_ACCOUNT_EXTERNAL_ID_ALREADY_EXISTS")]
#[error("ExternalIdAlreadyExists: {0:?}")]
#[lift(es_entity::ConstraintConflict<Option<String>>, field = attempted)]
pub struct AccountExternalIdAlreadyExists(pub Option<Option<String>>);

#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[lift(AccountConstraintViolation, unhandled = fatal)]
pub enum PersistAccountRejection {
    #[rejection(delegate, from)]
    #[error("{0}")]
    #[lift(AccountConstraintViolation::CodeKey, into)]
    CodeAlreadyExists(AccountCodeAlreadyExists),
    #[rejection(delegate, from)]
    #[error("{0}")]
    #[lift(AccountConstraintViolation::ExternalIdKey, into)]
    ExternalIdAlreadyExists(AccountExternalIdAlreadyExists),
    #[rejection(code = "CALA_ACCOUNT_CANNOT_UPDATE_ACCOUNT_SET_ACCOUNTS")]
    #[error("Cannot update accounts backing an account set")]
    CannotUpdateAccountSetAccounts,
}

#[derive(Debug, errlanes::Rejection)]
#[rejection(code = "CALA_ACCOUNT_COULD_NOT_FIND_BY_ID")]
#[error("Account not found: {0}")]
pub struct AccountNotFound(pub AccountId);

#[derive(Debug, errlanes::Rejection)]
#[rejection(code = "CALA_ACCOUNT_COULD_NOT_FIND_BY_CODE")]
#[error("Account code not found: {0}")]
pub struct AccountCodeNotFound(pub String);

#[derive(Debug, errlanes::Rejection)]
#[rejection(code = "CALA_ACCOUNT_COULD_NOT_FIND_BY_EXTERNAL_ID")]
#[error("Account external id not found: {0}")]
pub struct AccountExternalIdNotFound(pub String);

#[derive(Debug, errlanes::Rejection)]
#[rejection(code = "CALA_ACCOUNT_INITIAL_ACCOUNT_SET_NOT_FOUND")]
#[error("Initial account set not found: {0}")]
pub struct InitialAccountSetNotFound(pub AccountSetId);

#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[lift(AccountConstraintViolation, unhandled = fatal)]
pub enum CreateAccountRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    InitialAccountSetNotFound(InitialAccountSetNotFound),
    #[rejection(code = "CALA_ACCOUNT_DUPLICATE_ID")]
    #[error("DuplicateId: {0:?}")]
    #[lift(AccountConstraintViolation::Pkey, field = attempted)]
    DuplicateId(AccountId),
    #[rejection(delegate, from)]
    #[error("{0}")]
    #[lift(AccountConstraintViolation::CodeKey, into)]
    CodeAlreadyExists(AccountCodeAlreadyExists),
    #[rejection(delegate, from)]
    #[error("{0}")]
    #[lift(AccountConstraintViolation::ExternalIdKey, into)]
    ExternalIdAlreadyExists(AccountExternalIdAlreadyExists),
}

#[derive(Debug, errlanes::Rejection)]
#[rejection(code = "CALA_ACCOUNT_SCALE_CEILING_OUT_OF_RANGE")]
#[error("Scale ceiling {} for {} is outside -38..=38", scale, currency)]
pub struct ScaleCeilingOutOfRange {
    pub currency: Currency,
    pub scale: i8,
}

#[errlanes::compose(PersistAccountRejection)]
#[derive(Debug)]
pub enum SetAccountStatusRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    AccountNotFound(AccountNotFound),
}

/// What [`Accounts::ensure_in_op`](super::Accounts::ensure_in_op) can reject.
#[derive(Debug, errlanes::Rejection, errlanes::Lift)]
#[lift(AccountEnsureRejection)]
pub enum EnsureAccountRejection {
    #[error("{0}")]
    #[rejection(delegate, from)]
    InitialAccountSetNotFound(InitialAccountSetNotFound),
    /// The new account's keys match more than one stored account.
    #[rejection(code = "CALA_ACCOUNT_KEYS_SPAN_ENTITIES")]
    #[error("Account keys {:?} match more than one account: {:?}", keys, ids)]
    #[lift(AccountEnsureRejection::KeysSpanEntities, with = keys_span_accounts)]
    KeysSpanEntities {
        ids: Vec<AccountId>,
        keys: Vec<&'static str>,
    },
}

fn keys_span_accounts(rejection: AccountEnsureRejection) -> EnsureAccountRejection {
    let AccountEnsureRejection::KeysSpanEntities { ids, keys } = rejection;
    EnsureAccountRejection::KeysSpanEntities { ids, keys }
}
