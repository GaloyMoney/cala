use crate::error::CalaFault;
mod entity;
mod repo;
mod values;

use sqlx::PgPool;
use std::collections::HashMap;

use crate::{
    outbox::*,
    primitives::{AccountId, AccountSetId, JournalId, TransactionId},
};

pub use entity::*;
pub use repo::entry_cursor::EntryByCreatedAtCursor;
use repo::*;
pub use values::*;

#[derive(Clone)]
pub struct Entries {
    repo: EntryRepo,
}

impl Entries {
    pub(crate) fn new(pool: &PgPool) -> Self {
        Self {
            repo: EntryRepo::new(pool),
        }
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.entries.find_all",
        skip_all
    )]
    pub async fn find_all(
        &self,
        entry_ids: &[EntryId],
    ) -> Result<HashMap<EntryId, Entry>, CalaFault> {
        self.repo.find_all(entry_ids).await
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.entries.find_all_in_op",
        skip_all
    )]
    pub(crate) async fn find_all_in_op(
        &self,
        op: impl es_entity::IntoOneTimeExecutor<'_>,
        entry_ids: &[EntryId],
    ) -> Result<HashMap<EntryId, Entry>, CalaFault> {
        self.repo.find_all_in_op(op, entry_ids).await
    }

    /// Find the latest entry (ordered by `(created_at DESC, id DESC)`) matching
    /// `filter` for each account in `account_ids` within `journal_id`.
    ///
    /// Accounts with no matching entries are omitted from the returned map.
    /// Duplicate `AccountId`s in `account_ids` are deduplicated.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.entries.find_latest_for_accounts",
        skip(self, account_ids, filter),
        fields(journal_id = %journal_id, account_ids_count = account_ids.len())
    )]
    pub async fn find_latest_for_accounts(
        &self,
        journal_id: JournalId,
        account_ids: &[AccountId],
        filter: EntryTypeFilter<'_>,
    ) -> Result<HashMap<AccountId, Entry>, CalaFault> {
        self.repo
            .find_latest_for_accounts(journal_id, account_ids, filter)
            .await
    }

    /// Transactional variant of [`Self::find_latest_for_accounts`] executing on
    /// `op` so uncommitted entries written earlier in the same transaction are
    /// visible.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.entries.find_latest_for_accounts_in_op",
        skip(self, op, account_ids, filter),
        fields(journal_id = %journal_id, account_ids_count = account_ids.len())
    )]
    pub async fn find_latest_for_accounts_in_op(
        &self,
        op: impl es_entity::IntoOneTimeExecutor<'_>,
        journal_id: JournalId,
        account_ids: &[AccountId],
        filter: EntryTypeFilter<'_>,
    ) -> Result<HashMap<AccountId, Entry>, CalaFault> {
        self.repo
            .find_latest_for_accounts_in_op(op, journal_id, account_ids, filter)
            .await
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.entries.list_for_account_id",
        skip_all
    )]
    pub async fn list_for_account_id(
        &self,
        account_id: AccountId,
        query: es_entity::PaginatedQueryArgs<EntryByCreatedAtCursor>,
        direction: es_entity::ListDirection,
    ) -> Result<es_entity::PaginatedQueryRet<Entry, EntryByCreatedAtCursor>, CalaFault> {
        self.repo
            .list_for_account_id_by_created_at(account_id, query, direction)
            .await
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.entries.list_for_account_set_id",
        skip_all
    )]
    pub async fn list_for_account_set_id(
        &self,
        account_id: AccountSetId,
        query: es_entity::PaginatedQueryArgs<EntryByCreatedAtCursor>,
        direction: es_entity::ListDirection,
    ) -> Result<es_entity::PaginatedQueryRet<Entry, EntryByCreatedAtCursor>, CalaFault> {
        self.repo
            .list_for_account_set_id_by_created_at(account_id, query, direction)
            .await
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.entries.list_for_journal_id",
        skip_all
    )]
    pub async fn list_for_journal_id(
        &self,
        journal_id: JournalId,
        query: es_entity::PaginatedQueryArgs<EntryByCreatedAtCursor>,
        direction: es_entity::ListDirection,
    ) -> Result<es_entity::PaginatedQueryRet<Entry, EntryByCreatedAtCursor>, CalaFault> {
        self.repo
            .list_for_journal_id_by_created_at(journal_id, query, direction)
            .await
    }

    /// List a journal's entries with optional inclusive filters on the entry
    /// creation time and on the posting transaction's effective date, paginated
    /// on `(created_at, id)`. Unlike [`Self::list_for_journal_id`] this supports
    /// date ranges and the cross-entity effective-date filter, which the generated
    /// `list_for_*` methods cannot express.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.entries.list_for_journal_id_filtered",
        skip_all
    )]
    pub async fn list_for_journal_id_filtered(
        &self,
        journal_id: JournalId,
        filter: EntriesFilter,
        query: es_entity::PaginatedQueryArgs<EntryByCreatedAtCursor>,
        direction: es_entity::ListDirection,
    ) -> Result<es_entity::PaginatedQueryRet<Entry, EntryByCreatedAtCursor>, CalaFault> {
        self.repo
            .list_for_journal_id_filtered_by_created_at(journal_id, filter, query, direction)
            .await
    }

    /// List a transaction's entries in `(created_at, id)` order.
    ///
    /// Follow the returned continuation to read further pages. Callers that
    /// need transaction sequence order can sort the collected entries by
    /// `entry.values().sequence`.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.entries.list_for_transaction_id",
        skip_all
    )]
    pub async fn list_for_transaction_id(
        &self,
        transaction_id: TransactionId,
        query: es_entity::PaginatedQueryArgs<EntryByCreatedAtCursor>,
        direction: es_entity::ListDirection,
    ) -> Result<es_entity::PaginatedQueryRet<Entry, EntryByCreatedAtCursor>, CalaFault> {
        self.repo
            .list_for_transaction_id_by_created_at(transaction_id, query, direction)
            .await
    }
}

impl From<&EntryEvent> for OutboxEventPayload {
    fn from(event: &EntryEvent) -> Self {
        match event {
            EntryEvent::Initialized { values: entry } => OutboxEventPayload::EntryCreated {
                entry: entry.clone(),
            },
        }
    }
}
