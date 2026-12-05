use crate::error::CalaFault;
use es_entity::errlanes::{lanes, Fail, ResultExt};
mod entity;
pub mod error;
mod repo;
mod values;

use es_entity::{clock::ClockHandle, Ensured};
use sqlx::PgPool;

use std::collections::HashMap;

use crate::outbox::*;

pub use entity::*;
use error::*;
use repo::*;
pub use values::*;

/// Service for working with `Journal` entities.
#[derive(Clone)]
pub struct Journals {
    repo: JournalRepo,
    clock: ClockHandle,
}

impl Journals {
    pub(crate) fn new(pool: &PgPool, publisher: &OutboxPublisher, clock: &ClockHandle) -> Self {
        Self {
            repo: JournalRepo::new(pool, publisher),
            clock: clock.clone(),
        }
    }

    #[es_entity::errlanes::instrument(name = "cala_ledger.journals.create", skip(self))]
    pub async fn create(
        &self,
        new_journal: NewJournal,
    ) -> Result<Journal, Fail<CreateJournalRejection, lanes!(Transient, Fatal)>> {
        let mut op = self.repo.begin_op_with_clock(&self.clock).await?;
        let journal = self.create_in_op(&mut op, new_journal).await?;
        op.commit().await?;
        Ok(journal)
    }

    pub async fn create_in_op(
        &self,
        db: &mut impl es_entity::AtomicOperation,
        new_journal: NewJournal,
    ) -> Result<Journal, Fail<CreateJournalRejection, lanes!(Transient, Fatal)>> {
        let journal = self.repo.create_in_op(db, new_journal).await.lift()?;
        Ok(journal)
    }

    /// Creates the journal, or returns the stored journal its id or `code`
    /// matches, unchanged and possibly with a different id. Rejected when the
    /// id and `code` match different journals.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.journals.ensure_in_op",
        skip(self, db)
    )]
    pub async fn ensure_in_op(
        &self,
        db: &mut impl es_entity::AtomicOperation,
        new_journal: NewJournal,
    ) -> Result<Ensured<Journal>, Fail<EnsureJournalRejection, lanes!(Transient, Fatal)>> {
        let ensured = self
            .repo
            .create_or_find_in_op(db, new_journal)
            .await
            .lift()?;
        Ok(ensured)
    }

    #[es_entity::errlanes::instrument(level = "debug", name = "cala_ledger.journals.find_all", skip(self, journal_ids), fields(journal_ids_count = journal_ids.len()))]
    pub async fn find_all<T: From<Journal>>(
        &self,
        journal_ids: &[JournalId],
    ) -> Result<HashMap<JournalId, T>, CalaFault> {
        self.repo.find_all(journal_ids).await
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.journals.find_by_id",
        skip(self)
    )]
    pub async fn find(
        &self,
        journal_id: JournalId,
    ) -> Result<Journal, Fail<JournalNotFound, lanes!(Transient, Fatal)>> {
        Ok(self
            .repo
            .maybe_find_by_id(journal_id)
            .await?
            .ok_or(JournalNotFound(journal_id))?)
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.journals.find_in_op",
        skip(self, op)
    )]
    pub async fn find_in_op(
        &self,
        op: impl es_entity::IntoOneTimeExecutor<'_>,
        journal_id: JournalId,
    ) -> Result<Journal, Fail<JournalNotFound, lanes!(Transient, Fatal)>> {
        Ok(self
            .repo
            .maybe_find_by_id_in_op(op, journal_id)
            .await?
            .ok_or(JournalNotFound(journal_id))?)
    }

    #[es_entity::errlanes::instrument(name = "cala_ledger.journals.persist", skip(self, journal))]
    pub async fn persist(
        &self,
        journal: &mut Journal,
    ) -> Result<(), Fail<PersistJournalRejection, lanes!(Transient, Fatal)>> {
        let mut op = self.repo.begin_op_with_clock(&self.clock).await?;
        self.persist_in_op(&mut op, journal).await?;
        op.commit().await?;
        Ok(())
    }

    #[es_entity::errlanes::instrument(name = "cala_ledger.journals.persist_in_op", skip_all)]
    pub async fn persist_in_op(
        &self,
        db: &mut impl es_entity::AtomicOperation,
        journal: &mut Journal,
    ) -> Result<(), Fail<PersistJournalRejection, lanes!(Transient, Fatal)>> {
        self.repo.update_in_op(db, journal).await.lift()?;
        Ok(())
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.journal.find_by_code",
        skip(self)
    )]
    pub async fn find_by_code(
        &self,
        code: String,
    ) -> Result<Journal, Fail<JournalCodeNotFound, lanes!(Transient, Fatal)>> {
        Ok(self
            .repo
            .maybe_find_by_code(Some(code.clone()))
            .await?
            .ok_or(JournalCodeNotFound(code))?)
    }
}

impl From<&JournalEvent> for OutboxEventPayload {
    fn from(event: &JournalEvent) -> Self {
        match event {
            JournalEvent::Initialized { values } => OutboxEventPayload::JournalCreated {
                journal: values.clone(),
            },
            JournalEvent::Updated { values, fields } => OutboxEventPayload::JournalUpdated {
                journal: values.clone(),
                fields: fields.clone(),
            },
        }
    }
}
