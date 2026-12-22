use crate::error::CalaFault;
use es_entity::errlanes::{lanes, Fail, ResultExt, Transient, TransientKind};
mod entity;
pub mod error;
#[cfg(feature = "fuzz")]
#[doc(hidden)]
pub mod graph_bench;
mod graph_cache;
#[cfg(test)]
mod graph_differential_tests;
#[cfg(any(test, feature = "fuzz"))]
mod graph_oracle;
mod graph_validation;
mod repo;
mod values;

use es_entity::{clock::ClockHandle, Ensured};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};

use crate::{
    account::*, account_set_member::AccountSetMembers, balance::*, outbox::*, primitives::JournalId,
};

pub use crate::account_set_member::members_cursor::*;
pub use entity::*;
use error::*;
use graph_cache::SetGraphCache;
/// Re-exported for the posting flow, which reads the direct-membership probe
/// seeds as part of its single read statement and hands them back to the
/// set-graph cache.
pub(crate) use graph_validation::AccountMembership;
use graph_validation::SetMembership;
pub use repo::account_set_cursor::*;
use repo::*;
pub use values::*;

#[derive(Clone)]
pub struct AccountSets {
    repo: AccountSetRepo,
    accounts: Accounts,
    balances: Balances,
    account_set_members: AccountSetMembers,
    /// Internal detail of this module: the epoch-validated in-process
    /// cache backing the posting hot path's ancestor resolution
    /// (`fetch_mappings_in_op`). Holds its own handle on the repo — all
    /// SQL stays in `repo.rs`; the cache orchestrates. Shared across
    /// clones.
    set_graph_cache: SetGraphCache,
    clock: ClockHandle,
}

impl AccountSets {
    pub(crate) fn new(
        pool: &PgPool,
        publisher: &OutboxPublisher,
        accounts: &Accounts,
        balances: &Balances,
        account_set_members: &AccountSetMembers,
        clock: &ClockHandle,
    ) -> Self {
        let repo = AccountSetRepo::new(pool, publisher);
        Self {
            set_graph_cache: SetGraphCache::new(repo.clone()),
            repo,
            accounts: accounts.clone(),
            balances: balances.clone(),
            account_set_members: account_set_members.clone(),
            clock: clock.clone(),
        }
    }
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.create",
        skip(self)
    )]
    pub async fn create(
        &self,
        new_account_set: NewAccountSet,
    ) -> Result<AccountSet, Fail<CreateAccountSetRejection, lanes!(Transient, Fatal)>> {
        let mut op = self.repo.begin_op_with_clock(&self.clock).await?;
        let account_set = self.create_in_op(&mut op, new_account_set).await?;
        op.commit().await?;
        Ok(account_set)
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.create_in_op",
        skip(self, db)
    )]
    pub async fn create_in_op(
        &self,
        db: &mut impl es_entity::AtomicOperation,
        new_account_set: NewAccountSet,
    ) -> Result<AccountSet, Fail<CreateAccountSetRejection, lanes!(Transient, Fatal)>> {
        self.accounts
            .create_backing_in_op(db, backing_account(&new_account_set))
            .await
            .lift()?;
        self.repo.create_in_op(db, new_account_set).await.lift()
    }

    /// Creates the account set, or returns the stored set its id or
    /// `external_id` matches, unchanged and possibly with a different id.
    /// Rejected when the keys match more than one set.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.ensure_in_op",
        skip(self, db)
    )]
    pub async fn ensure_in_op(
        &self,
        db: &mut impl es_entity::AtomicOperation,
        new_account_set: NewAccountSet,
    ) -> Result<Ensured<AccountSet>, Fail<EnsureAccountSetRejection, lanes!(Transient, Fatal)>>
    {
        let id = new_account_set.id;
        let external_id = new_account_set.external_id.clone();
        self.repo
            .lock_ensure_keys_in_op(db, id, external_id.as_deref())
            .await?;
        // One snapshot: a set and its backing account commit together, so a
        // taken backing key with no matching set is a genuine conflict.
        let repo::EnsureLookup {
            mut holders,
            backing_id_taken,
            backing_code_taken,
        } = self
            .repo
            .ensure_lookup_in_op(db, id, external_id.as_deref())
            .await?;
        match holders.len() {
            0 => (),
            1 => {
                let (stored_id, _) = holders.remove(0);
                let stored = self.repo.find_by_id_in_op(&mut *db, stored_id).await?;
                return Ok(Ensured::Found(stored));
            }
            _ => {
                let (ids, keys): (Vec<_>, Vec<_>) = holders.into_iter().unzip();
                let mut keys: Vec<_> = keys.into_iter().flatten().collect();
                keys.sort_unstable();
                keys.dedup();
                return Err(EnsureAccountSetRejection::KeysSpanEntities { ids, keys }.into());
            }
        }
        if backing_id_taken {
            return Err(EnsureAccountSetRejection::BackingDuplicateId(id.into()).into());
        }
        if backing_code_taken {
            return Err(
                EnsureAccountSetRejection::BackingCodeAlreadyExists(Some(id.to_string())).into(),
            );
        }
        // Backing keys were free above, so a conflict now is a concurrent creator.
        let backing: Result<(), Fail<EnsureAccountSetRejection, lanes!(Transient, Fatal)>> = self
            .accounts
            .create_backing_in_op(db, backing_account(&new_account_set))
            .await
            .lift();
        match backing {
            Err(Fail::Rejected(_)) => return Err(concurrent_set_creator()),
            other => other?,
        }
        let ensured = self
            .repo
            .create_or_find_in_op(db, new_account_set)
            .await
            .lift()?;
        if !ensured.is_created() {
            return Err(concurrent_set_creator());
        }
        Ok(ensured)
    }

    #[es_entity::errlanes::instrument(level = "debug", name = "cala_ledger.account_sets.create_all", skip(self, new_account_sets), fields(count = new_account_sets.len()))]
    pub async fn create_all(
        &self,
        new_account_sets: Vec<NewAccountSet>,
    ) -> Result<Vec<AccountSet>, Fail<CreateAccountSetRejection, lanes!(Transient, Fatal)>> {
        let mut op = self.repo.begin_op_with_clock(&self.clock).await?;
        let account_sets = self.create_all_in_op(&mut op, new_account_sets).await?;
        op.commit().await?;
        Ok(account_sets)
    }

    #[es_entity::errlanes::instrument(level = "debug", name = "cala_ledger.account_sets.create_all_in_op", skip(self, db, new_account_sets), fields(count = new_account_sets.len()))]
    pub async fn create_all_in_op(
        &self,
        db: &mut impl es_entity::AtomicOperation,
        new_account_sets: Vec<NewAccountSet>,
    ) -> Result<Vec<AccountSet>, Fail<CreateAccountSetRejection, lanes!(Transient, Fatal)>> {
        let backing = new_account_sets.iter().map(backing_account).collect();
        self.accounts
            .create_all_backing_in_op(db, backing)
            .await
            .lift()?;
        self.repo
            .create_all_in_op(db, new_account_sets)
            .await
            .lift()
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.persist",
        skip(self, account_set)
    )]
    pub async fn persist(
        &self,
        account_set: &mut AccountSet,
    ) -> Result<(), Fail<PersistAccountSetRejection, lanes!(Transient, Fatal)>> {
        let mut op = self.repo.begin_op_with_clock(&self.clock).await?;
        self.persist_in_op(&mut op, account_set).await?;
        op.commit().await?;
        Ok(())
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.persist_in_op",
        skip(self, db, account_set)
    )]
    pub async fn persist_in_op(
        &self,
        db: &mut impl es_entity::AtomicOperation,
        account_set: &mut AccountSet,
    ) -> Result<(), Fail<PersistAccountSetRejection, lanes!(Transient, Fatal)>> {
        self.repo.update_in_op(db, account_set).await.lift()?;

        self.accounts
            .sync_backing_account_in_op(db, account_set.values())
            .await?;

        Ok(())
    }

    #[es_entity::errlanes::instrument(level = "debug", name = "cala_ledger.account_sets.add_member", skip(self, member), fields(account_set_id = %account_set_id))]
    pub async fn add_member(
        &self,
        account_set_id: AccountSetId,
        member: impl Into<AccountSetMemberId>,
    ) -> Result<AccountSet, Fail<AddMemberRejection, lanes!(Transient, Fatal)>> {
        let mut op = self.repo.begin_op_with_clock(&self.clock).await?;
        let account_set = self
            .add_member_in_op(&mut op, account_set_id, member)
            .await?;
        op.commit().await?;
        Ok(account_set)
    }

    /// Add `member` to `account_set_id` within `op`.
    ///
    /// **Set members stall postings.** For a set member this takes the
    /// set-membership fence (`AccountSetRepo::lock_for_set_membership_op`):
    /// it first waits for every open posting to commit, then holds back
    /// *every* new posting, not only those under the member set, until `op`
    /// commits. If it cannot get the fence within 2 s it fails in the
    /// `Transient` lane and `op` must be retried. Put set-to-set membership
    /// changes in their own short operation, or last in one. Posting and then
    /// changing set structure in the same operation works, but two such
    /// operations at once can deadlock, and one is aborted (retryable).
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.add_member_in_op",
        skip(self, op, member),
        fields(
            account_set_id = %account_set_id,
            is_account = tracing::field::Empty,
            is_account_set = tracing::field::Empty,
            member_id = tracing::field::Empty,
        )
    )]
    pub async fn add_member_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        account_set_id: AccountSetId,
        member: impl Into<AccountSetMemberId>,
    ) -> Result<AccountSet, Fail<AddMemberRejection, lanes!(Transient, Fatal)>> {
        let member = member.into();

        // Resolve the target set (and, for set-member, verify the journal
        // matches) without writing the membership row, so we can run the
        // no-history check first.
        let (account_set, member_id) = match member {
            AccountSetMemberId::Account(id) => {
                tracing::Span::current().record("is_account", true);
                tracing::Span::current().record("is_account_set", false);
                tracing::Span::current().record("member_id", tracing::field::display(&id));
                let set = self
                    .repo
                    .maybe_find_by_id_in_op(&mut *op, account_set_id)
                    .await?
                    .ok_or(AccountSetNotFound(account_set_id))?;
                (set, id)
            }
            AccountSetMemberId::AccountSet(id) => {
                tracing::Span::current().record("is_account", false);
                tracing::Span::current().record("is_account_set", true);
                tracing::Span::current().record("member_id", tracing::field::display(&id));
                let mut sets = self
                    .repo
                    .find_all_in_op::<AccountSet>(&mut *op, &[account_set_id, id])
                    .await?;
                let target = sets
                    .remove(&account_set_id)
                    .ok_or(AccountSetNotFound(account_set_id))?;
                let member_set = sets.remove(&id).ok_or(AccountSetNotFound(id))?;

                if target.values().journal_id != member_set.values().journal_id {
                    return Err(
                        AddMemberRejection::JournalIdMismatch(AccountSetJournalIdMismatch).into(),
                    );
                }

                (target, AccountId::from(id))
            }
        };

        let journal_id = account_set.values().journal_id;
        match member {
            AccountSetMemberId::Account(id) => {
                self.assert_member_history_empty_in_op(op, account_set_id, journal_id, member_id)
                    .await
                    .lift()?;
                self.repo.lock_graph_shared_in_op(&mut *op).await?;
                self.account_set_members
                    .lock_members_in_op(&mut *op, &[id])
                    .await?;
                self.set_graph_cache
                    .assert_no_double_membership_in_op(
                        op,
                        &[AccountMembership {
                            account_set_id,
                            account_id: id,
                        }],
                    )
                    .await
                    .lift()?;
                self.account_set_members
                    .add_in_op(&mut *op, &[(account_set_id, id)])
                    .await
                    .classify::<error::MembershipWrite>()?;
            }
            AccountSetMemberId::AccountSet(id) => {
                let edge = SetMembership {
                    account_set_id,
                    member_account_set_id: id,
                };
                self.lock_and_check_member_sets_in_op(op, &[(journal_id, edge)])
                    .await
                    .lift()?;
                self.set_graph_cache
                    .assert_valid_set_memberships_in_op(op, &[edge])
                    .await
                    .lift()?;
                self.repo.insert_member_sets(op, &[edge]).await?;
            }
        }

        Ok(account_set)
    }

    #[es_entity::errlanes::instrument(level = "debug", name = "cala_ledger.account_sets.add_members", skip(self, members), fields(count = members.len()))]
    pub async fn add_members(
        &self,
        members: &[(AccountSetId, AccountId)],
    ) -> Result<(), Fail<AddAccountMembersRejection, lanes!(Transient, Fatal)>> {
        let mut op = self.repo.begin_op_with_clock(&self.clock).await?;
        self.add_members_in_op(&mut op, members).await?;
        op.commit().await?;
        Ok(())
    }

    /// Batch variant of [`add_member_in_op`](Self::add_member_in_op) for
    /// account members: resolves all target sets, runs the
    /// no-balance-history check for every pair, and inserts all direct
    /// memberships in a single statement, instead of one insert per
    /// account. Callers attaching many accounts at once should prefer
    /// this over looping `add_member_in_op`.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.add_members_in_op",
        skip(self, op, members),
        fields(count = members.len())
    )]
    pub async fn add_members_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        members: &[(AccountSetId, AccountId)],
    ) -> Result<(), Fail<AddAccountMembersRejection, lanes!(Transient, Fatal)>> {
        if members.is_empty() {
            return Ok(());
        }

        // The public API takes plain pairs; convert once here so every layer
        // below the service names the two ends.
        let members: Vec<AccountMembership> = members
            .iter()
            .copied()
            .map(AccountMembership::from)
            .collect();

        let account_set_ids: Vec<AccountSetId> = members.iter().map(|m| m.account_set_id).collect();
        let sets = self
            .repo
            .find_all_in_op::<AccountSet>(&mut *op, &account_set_ids)
            .await?;

        let mut check_pairs = Vec::with_capacity(members.len());
        for membership in &members {
            let set = sets
                .get(&membership.account_set_id)
                .ok_or(AccountSetNotFound(membership.account_set_id))?;
            check_pairs.push((set.values().journal_id, membership.account_id));
        }
        let with_history = self
            .balances
            .members_with_balance_history_in_op(op, &check_pairs)
            .await?;
        if let Some(member_id) = with_history.into_iter().next() {
            // The history query returns only ids it was given.
            let Some(membership) = members.iter().find(|m| m.account_id == member_id) else {
                return Err(es_entity::errlanes::Fatal::new(
                    es_entity::errlanes::FatalKind::Invariant,
                )
                .with_context("member with balance history is not in the input")
                .into());
            };
            return Err(MemberHasBalanceHistory {
                account_set_id: membership.account_set_id,
                member_id,
            }
            .into());
        }

        let account_ids: Vec<AccountId> = members.iter().map(|m| m.account_id).collect();
        self.repo.lock_graph_shared_in_op(op).await?;
        self.account_set_members
            .lock_members_in_op(op, &account_ids)
            .await?;
        self.set_graph_cache
            .assert_no_double_membership_in_op(op, &members)
            .await
            .lift()?;
        let pairs: Vec<(AccountSetId, AccountId)> = members
            .iter()
            .map(|m| (m.account_set_id, m.account_id))
            .collect();
        self.account_set_members
            .add_in_op(op, &pairs)
            .await
            .classify::<error::MembershipWrite>()?;

        Ok(())
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.add_member_sets",
        skip(self, members),
        fields(count = members.len())
    )]
    pub async fn add_member_sets(
        &self,
        members: &[(AccountSetId, AccountSetId)],
    ) -> Result<(), Fail<AddSetMembersRejection, lanes!(Transient, Fatal)>> {
        let mut op = self.repo.begin_op_with_clock(&self.clock).await?;
        self.add_member_sets_in_op(&mut op, members).await?;
        op.commit().await?;
        Ok(())
    }

    /// Batch variant of [`add_member_in_op`](Self::add_member_in_op) for
    /// account-set hierarchy edges. The complete proposed graph is validated
    /// before any edge is inserted, then all direct edges, the epoch bump,
    /// and outbox events are persisted atomically.
    ///
    /// **Cost model.** The first consumer is a one-shot chart import that
    /// builds a fresh hierarchy, so existing edges and account memberships
    /// are near-empty and validation is dominated by the proposed batch
    /// itself. Against a mature chart the account read is scoped to the
    /// descendant closure of the proposed member endpoints, and existing
    /// edges are served from the epoch-validated in-process cache, so a
    /// small batch does not re-read or re-validate the whole graph. A
    /// single proposed edge (from here or from `add_member_in_op`) runs
    /// through the same combined-graph machinery: with a warm cache it
    /// validates in memory, and its SQL fallback is one flat edge read —
    /// bounded by the edge table. The exclusive membership-graph lock is
    /// held for the whole op, so very large batches will block other
    /// structure and account-member writers for the duration of
    /// validation and insert.
    ///
    /// **Set members stall postings**: this takes the set-membership fence,
    /// with the costs described on [`add_member_in_op`](Self::add_member_in_op).
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.add_member_sets_in_op",
        skip(self, op, members),
        fields(count = members.len())
    )]
    pub async fn add_member_sets_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        members: &[(AccountSetId, AccountSetId)],
    ) -> Result<(), Fail<AddSetMembersRejection, lanes!(Transient, Fatal)>> {
        if members.is_empty() {
            return Ok(());
        }

        // The public API takes plain pairs; convert once here so every layer
        // below the service names container and member explicitly.
        let members: Vec<SetMembership> =
            members.iter().copied().map(SetMembership::from).collect();

        let edges = self
            .resolve_new_member_sets_in_op(&mut *op, &members)
            .await?;
        self.lock_and_check_member_sets_in_op(op, &edges)
            .await
            .lift()?;
        self.set_graph_cache
            .assert_valid_set_memberships_in_op(op, &members)
            .await
            .lift()?;
        self.repo.insert_member_sets(op, &members).await?;

        Ok(())
    }

    /// Idempotent [`add_member_sets_in_op`](Self::add_member_sets_in_op):
    /// existing memberships are skipped, and the result is `Found` when none
    /// were added.
    ///
    /// **Set members stall postings**: this takes the set-membership fence,
    /// with the costs described on [`add_member_in_op`](Self::add_member_in_op).
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.ensure_member_sets_in_op",
        skip(self, op, members),
        fields(count = members.len())
    )]
    pub async fn ensure_member_sets_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        members: &[(AccountSetId, AccountSetId)],
    ) -> Result<Ensured<()>, Fail<AddSetMembersRejection, lanes!(Transient, Fatal)>> {
        let proposed: Vec<SetMembership> = {
            let mut seen = HashSet::new();
            members
                .iter()
                .copied()
                .map(SetMembership::from)
                .filter(|edge| seen.insert(*edge))
                .collect()
        };

        let new_edges = self.without_existing_set_memberships(op, proposed).await?;
        if new_edges.is_empty() {
            return Ok(Ensured::Found(()));
        }
        let edges = self
            .resolve_new_member_sets_in_op(&mut *op, &new_edges)
            .await?;
        // Unlocked fast rejection, so a doomed call does not stall postings.
        self.reject_member_sets_with_leaf_entries_in_op(op, &edges)
            .await
            .lift()?;

        self.repo.lock_for_set_membership_op(op).await?;
        // Re-read under the lock to catch a concurrently committed edge.
        let new_edges = self.without_existing_set_memberships(op, new_edges).await?;
        if new_edges.is_empty() {
            return Ok(Ensured::Found(()));
        }
        let still_new: HashSet<SetMembership> = new_edges.iter().copied().collect();
        let edges: Vec<(JournalId, SetMembership)> = edges
            .into_iter()
            .filter(|(_, edge)| still_new.contains(edge))
            .collect();
        self.assert_member_sets_inactive_in_op(op, &edges)
            .await
            .lift()?;
        self.set_graph_cache
            .assert_valid_set_memberships_in_op(op, &new_edges)
            .await
            .lift()?;
        self.repo
            .insert_member_sets_if_absent(op, &new_edges)
            .await?;

        Ok(Ensured::Created(()))
    }

    async fn without_existing_set_memberships(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        edges: Vec<SetMembership>,
    ) -> Result<Vec<SetMembership>, CalaFault> {
        let existing = self.repo.existing_set_memberships_in_op(op, &edges).await?;
        Ok(edges
            .into_iter()
            .filter(|edge| !existing.contains(edge))
            .collect())
    }

    /// Resolution shared by `add_member_sets_in_op` and
    /// `ensure_member_sets_in_op`: both ends of every edge exist and share a
    /// journal. Returns each edge paired with that journal.
    async fn resolve_new_member_sets_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        members: &[SetMembership],
    ) -> Result<
        Vec<(JournalId, SetMembership)>,
        Fail<AddSetMembersRejection, lanes!(Transient, Fatal)>,
    > {
        let account_set_ids: Vec<AccountSetId> = {
            let mut ids: Vec<AccountSetId> = members
                .iter()
                .flat_map(|edge| [edge.account_set_id, edge.member_account_set_id])
                .collect();
            ids.sort_unstable();
            ids.dedup();
            ids
        };
        let sets = self
            .repo
            .find_all_in_op::<AccountSet>(&mut *op, &account_set_ids)
            .await?;

        let mut edges = Vec::with_capacity(members.len());
        for edge in members {
            let account_set = sets
                .get(&edge.account_set_id)
                .ok_or(AccountSetNotFound(edge.account_set_id))?;
            let member_account_set = sets
                .get(&edge.member_account_set_id)
                .ok_or(AccountSetNotFound(edge.member_account_set_id))?;

            if account_set.values().journal_id != member_account_set.values().journal_id {
                return Err(AccountSetJournalIdMismatch.into());
            }

            edges.push((account_set.values().journal_id, *edge));
        }
        Ok(edges)
    }

    /// The set-membership fence and the activity check under it, for a
    /// structure change. In order:
    ///
    /// 1. The subtree check, unlocked. Only a fast rejection: a call that is
    ///    going to be rejected anyway does not stall postings first.
    /// 2. [`AccountSetRepo::lock_for_set_membership_op`]: the exclusive
    ///    membership-graph lock, then ACCESS EXCLUSIVE on the epoch table,
    ///    which waits for every open posting to commit and holds back every
    ///    new one until this operation commits.
    /// 3. The full check, own id and subtree. This is the run that counts:
    ///    under the fence no posting under the member sets is in flight.
    async fn lock_and_check_member_sets_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        edges: &[(JournalId, SetMembership)],
    ) -> Result<(), Fail<MemberHasBalanceHistory, lanes!(Transient, Fatal)>> {
        self.reject_member_sets_with_leaf_entries_in_op(op, edges)
            .await?;
        self.repo.lock_for_set_membership_op(op).await?;
        self.assert_member_sets_inactive_in_op(op, edges).await
    }

    /// The no-history rule for **set** members (see
    /// [`Self::assert_member_history_empty_in_op`] for why it exists).
    ///
    /// A set member has activity when the set itself has balance history or
    /// entries (the own-id check, which catches a synchronous child), **or**
    /// when any leaf anywhere in its subtree has an entry in the journal. The
    /// second half is what catches an eventually-consistent child whose
    /// leaves have posted but whose rollup has not run yet: such a set has
    /// no history of its own, and attaching or detaching it then would leave
    /// the parent permanently out of step with its members.
    ///
    /// `edges` pairs each proposed edge with the journal of its sets.
    async fn assert_member_sets_inactive_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        edges: &[(JournalId, SetMembership)],
    ) -> Result<(), Fail<MemberHasBalanceHistory, lanes!(Transient, Fatal)>> {
        let own: Vec<(JournalId, AccountId)> = edges
            .iter()
            .map(|(journal_id, edge)| (*journal_id, AccountId::from(edge.member_account_set_id)))
            .collect();
        let with_history = self
            .balances
            .members_with_balance_history_in_op(op, &own)
            .await?;
        if let Some(member_id) = with_history.into_iter().next() {
            return Err(Self::member_set_has_history(edges, member_id));
        }
        self.reject_member_sets_with_leaf_entries_in_op(op, edges)
            .await
    }

    /// The subtree half of
    /// [`Self::assert_member_sets_inactive_in_op`]. Takes no locks.
    async fn reject_member_sets_with_leaf_entries_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        edges: &[(JournalId, SetMembership)],
    ) -> Result<(), Fail<MemberHasBalanceHistory, lanes!(Transient, Fatal)>> {
        let subtrees: Vec<(JournalId, AccountSetId)> = edges
            .iter()
            .map(|(journal_id, edge)| (*journal_id, edge.member_account_set_id))
            .collect();
        let with_entries = self
            .balances
            .member_sets_with_leaf_entries_in_op(op, &subtrees)
            .await?;
        if let Some(member_set_id) = with_entries.into_iter().next() {
            return Err(Self::member_set_has_history(
                edges,
                AccountId::from(member_set_id),
            ));
        }
        Ok(())
    }

    fn member_set_has_history(
        edges: &[(JournalId, SetMembership)],
        member_id: AccountId,
    ) -> Fail<MemberHasBalanceHistory, lanes!(Transient, Fatal)> {
        // The activity queries return only ids they were given.
        match edges
            .iter()
            .find(|(_, edge)| AccountId::from(edge.member_account_set_id) == member_id)
        {
            Some((_, edge)) => MemberHasBalanceHistory {
                account_set_id: edge.account_set_id,
                member_id,
            }
            .into(),
            None => es_entity::errlanes::Fatal::new(es_entity::errlanes::FatalKind::Invariant)
                .with_context("member with balance history is not in the input")
                .into(),
        }
    }

    /// `cala_balance_history` row in `journal_id`. Folding existing
    /// balance into a parent set after the fact is unsafe: the streaming
    /// rollup only folds in a member's activity from the point it joins,
    /// so pre-existing balance would be silently dropped, and the
    /// symmetric remove case has no safe unfold path either, so we forbid
    /// both.
    ///
    /// The check itself is run under an EXCLUSIVE lock on the candidate
    /// member in the EC-set lock namespace — the guard side of the
    /// attach fence (posters hold SHARED on their entry accounts from
    /// before the first entry insert) — so the existence query reflects
    /// committed state even with concurrent posters in flight.
    async fn assert_member_history_empty_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        account_set_id: AccountSetId,
        journal_id: JournalId,
        member_id: AccountId,
    ) -> Result<(), Fail<MemberHasBalanceHistory, lanes!(Transient, Fatal)>> {
        if self
            .balances
            .member_has_balance_history_in_op(op, journal_id, member_id)
            .await?
        {
            return Err(MemberHasBalanceHistory {
                account_set_id,
                member_id,
            }
            .into());
        }
        Ok(())
    }

    #[es_entity::errlanes::instrument(level = "debug", name = "cala_ledger.account_sets.remove_member", skip(self, member), fields(account_set_id = %account_set_id))]
    pub async fn remove_member(
        &self,
        account_set_id: AccountSetId,
        member: impl Into<AccountSetMemberId>,
    ) -> Result<AccountSet, Fail<RemoveMemberRejection, lanes!(Transient, Fatal)>> {
        let mut op = self.repo.begin_op_with_clock(&self.clock).await?;
        let account_set = self
            .remove_member_in_op(&mut op, account_set_id, member)
            .await?;
        op.commit().await?;
        Ok(account_set)
    }

    /// Remove `member` from `account_set_id` within `op`.
    ///
    /// **Set members stall postings**: for a set member this takes the
    /// set-membership fence, with the costs described on
    /// [`add_member_in_op`](Self::add_member_in_op).
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.remove_member_in_op",
        skip(self, op, member),
        fields(account_set_id = %account_set_id)
    )]
    pub async fn remove_member_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        account_set_id: AccountSetId,
        member: impl Into<AccountSetMemberId>,
    ) -> Result<AccountSet, Fail<RemoveMemberRejection, lanes!(Transient, Fatal)>> {
        let member = member.into();

        let (account_set, member_id) = match member {
            AccountSetMemberId::Account(id) => {
                let set = self
                    .repo
                    .maybe_find_by_id_in_op(&mut *op, account_set_id)
                    .await?
                    .ok_or(AccountSetNotFound(account_set_id))?;
                (set, id)
            }
            AccountSetMemberId::AccountSet(id) => {
                let mut sets = self
                    .repo
                    .find_all_in_op::<AccountSet>(&mut *op, &[account_set_id, id])
                    .await?;
                let target = sets
                    .remove(&account_set_id)
                    .ok_or(AccountSetNotFound(account_set_id))?;
                let member_set = sets.remove(&id).ok_or(AccountSetNotFound(id))?;

                if target.values().journal_id != member_set.values().journal_id {
                    return Err(AccountSetJournalIdMismatch.into());
                }

                (target, AccountId::from(id))
            }
        };

        let journal_id = account_set.values().journal_id;
        match member {
            AccountSetMemberId::Account(id) => {
                self.assert_member_history_empty_in_op(op, account_set_id, journal_id, member_id)
                    .await
                    .lift()?;
                self.repo.lock_graph_shared_in_op(op).await?;
                self.account_set_members
                    .lock_members_in_op(op, &[id])
                    .await?;
                self.account_set_members
                    .remove_in_op(op, account_set_id, id)
                    .await?;
            }
            AccountSetMemberId::AccountSet(id) => {
                let edge = SetMembership {
                    account_set_id,
                    member_account_set_id: id,
                };
                self.lock_and_check_member_sets_in_op(op, &[(journal_id, edge)])
                    .await
                    .lift()?;
                self.repo.remove_member_set(op, account_set_id, id).await?;
            }
        }

        Ok(account_set)
    }

    #[es_entity::errlanes::instrument(level = "debug", name = "cala_ledger.account_sets.find_all", skip(self, account_set_ids), fields(account_set_ids_count = account_set_ids.len()))]
    pub async fn find_all<T: From<AccountSet>>(
        &self,
        account_set_ids: &[AccountSetId],
    ) -> Result<HashMap<AccountSetId, T>, CalaFault> {
        self.repo.find_all(account_set_ids).await
    }

    #[es_entity::errlanes::instrument(level = "debug", name = "cala_ledger.account_sets.find_all_in_op", skip(self, op, account_set_ids), fields(account_set_ids_count = account_set_ids.len()))]
    pub async fn find_all_in_op<T: From<AccountSet>>(
        &self,
        op: impl es_entity::IntoOneTimeExecutor<'_>,
        account_set_ids: &[AccountSetId],
    ) -> Result<HashMap<AccountSetId, T>, CalaFault> {
        self.repo.find_all_in_op(op, account_set_ids).await
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.find",
        skip(self)
    )]
    pub async fn find(
        &self,
        account_set_id: AccountSetId,
    ) -> Result<AccountSet, Fail<AccountSetNotFound, lanes!(Transient, Fatal)>> {
        Ok(self
            .repo
            .maybe_find_by_id(account_set_id)
            .await?
            .ok_or(AccountSetNotFound(account_set_id))?)
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.find_in_op",
        skip(self, op)
    )]
    pub async fn find_in_op(
        &self,
        op: impl es_entity::IntoOneTimeExecutor<'_>,
        account_set_id: AccountSetId,
    ) -> Result<AccountSet, Fail<AccountSetNotFound, lanes!(Transient, Fatal)>> {
        Ok(self
            .repo
            .maybe_find_by_id_in_op(op, account_set_id)
            .await?
            .ok_or(AccountSetNotFound(account_set_id))?)
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.accounts_sets.find_by_external_id",
        skip(self)
    )]
    pub async fn find_by_external_id(
        &self,
        external_id: String,
    ) -> Result<AccountSet, Fail<AccountSetExternalIdNotFound, lanes!(Transient, Fatal)>> {
        Ok(self
            .repo
            .maybe_find_by_external_id(&external_id)
            .await?
            .ok_or(AccountSetExternalIdNotFound(external_id))?)
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.find_where_member",
        skip(self)
    )]
    pub async fn find_where_member(
        &self,
        member: impl Into<AccountSetMemberId> + std::fmt::Debug,
        query: es_entity::PaginatedQueryArgs<AccountSetByNameCursor>,
    ) -> Result<es_entity::PaginatedQueryRet<AccountSet, AccountSetByNameCursor>, CalaFault> {
        match member.into() {
            AccountSetMemberId::Account(account_id) => {
                self.repo
                    .find_where_account_is_member(account_id, query)
                    .await
            }
            AccountSetMemberId::AccountSet(account_set_id) => {
                self.repo
                    .find_where_account_set_is_member(account_set_id, query)
                    .await
            }
        }
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.list_for_name",
        skip(self)
    )]
    pub async fn list_for_name(
        &self,
        name: String,
        args: es_entity::PaginatedQueryArgs<AccountSetByCreatedAtCursor>,
    ) -> Result<es_entity::PaginatedQueryRet<AccountSet, AccountSetByCreatedAtCursor>, CalaFault>
    {
        self.repo
            .list_for_name_by_created_at(name, args, Default::default())
            .await
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.list_for_name_in_op",
        skip(self, op)
    )]
    pub async fn list_for_name_in_op(
        &self,
        op: impl es_entity::IntoOneTimeExecutor<'_>,
        name: String,
        args: es_entity::PaginatedQueryArgs<AccountSetByCreatedAtCursor>,
    ) -> Result<es_entity::PaginatedQueryRet<AccountSet, AccountSetByCreatedAtCursor>, CalaFault>
    {
        self.repo
            .list_for_name_by_created_at_in_op(op, name, args, Default::default())
            .await
    }

    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.find_where_member_in_op",
        skip(self, op)
    )]
    pub async fn find_where_member_in_op(
        &self,
        op: impl es_entity::IntoOneTimeExecutor<'_>,
        member: impl Into<AccountSetMemberId> + std::fmt::Debug,
        query: es_entity::PaginatedQueryArgs<AccountSetByNameCursor>,
    ) -> Result<es_entity::PaginatedQueryRet<AccountSet, AccountSetByNameCursor>, CalaFault> {
        match member.into() {
            AccountSetMemberId::Account(account_id) => {
                self.repo
                    .find_where_account_is_member_in_op(op, account_id, query)
                    .await
            }
            AccountSetMemberId::AccountSet(account_set_id) => {
                self.repo
                    .find_where_account_set_is_member_in_op(op, account_set_id, query)
                    .await
            }
        }
    }

    pub async fn list_members_by_created_at(
        &self,
        id: AccountSetId,
        args: es_entity::PaginatedQueryArgs<AccountSetMemberByCreatedAtCursor>,
    ) -> Result<
        es_entity::PaginatedQueryRet<AccountSetMember, AccountSetMemberByCreatedAtCursor>,
        CalaFault,
    > {
        self.account_set_members.list_by_created_at(id, args).await
    }

    pub async fn list_members_by_created_at_in_op(
        &self,
        op: impl es_entity::IntoOneTimeExecutor<'_>,
        id: AccountSetId,
        args: es_entity::PaginatedQueryArgs<AccountSetMemberByCreatedAtCursor>,
    ) -> Result<
        es_entity::PaginatedQueryRet<AccountSetMember, AccountSetMemberByCreatedAtCursor>,
        CalaFault,
    > {
        self.account_set_members
            .list_by_created_at_in_op(op, id, args)
            .await
    }

    pub async fn list_members_by_external_id(
        &self,
        id: AccountSetId,
        args: es_entity::PaginatedQueryArgs<AccountSetMemberByExternalIdCursor>,
    ) -> Result<
        es_entity::PaginatedQueryRet<
            AccountSetMemberByExternalId,
            AccountSetMemberByExternalIdCursor,
        >,
        CalaFault,
    > {
        self.account_set_members.list_by_external_id(id, args).await
    }

    pub async fn list_members_by_external_id_in_op(
        &self,
        op: impl es_entity::IntoOneTimeExecutor<'_>,
        id: AccountSetId,
        args: es_entity::PaginatedQueryArgs<AccountSetMemberByExternalIdCursor>,
    ) -> Result<
        es_entity::PaginatedQueryRet<
            AccountSetMemberByExternalId,
            AccountSetMemberByExternalIdCursor,
        >,
        CalaFault,
    > {
        self.account_set_members
            .list_by_external_id_in_op(op, id, args)
            .await
    }

    /// Resolve each entry account's ancestor-set mappings AND take the
    /// poster's per-balance locks on the non-EC ancestors, via the
    /// epoch-validated set-graph cache — see the `graph_cache` module docs for
    /// the resolution paths and lock doctrine.
    ///
    /// The membership probe itself is issued by the caller (the posting flow
    /// folds it into its single read statement), which is sound precisely
    /// because the probe takes no locks of its own.
    pub(crate) async fn resolve_mappings_from_probe_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        journal_id: JournalId,
        probe_epoch: i64,
        probe_seeds: &[AccountMembership],
        entry_pairs: &(Vec<AccountId>, Vec<&str>),
    ) -> Result<HashMap<AccountId, Vec<AccountSetId>>, CalaFault> {
        self.set_graph_cache
            .resolve_from_probe_in_op(op, journal_id, probe_epoch, probe_seeds, entry_pairs)
            .await
    }

    /// Every set in `journal_id` above each of `account_ids`, as of now and
    /// without locks, via the epoch-validated set-graph cache: the
    /// read-only sibling of the posting flow's locking resolution, for
    /// rollups that fold committed entries.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.find_ancestors_in_op",
        skip_all
    )]
    pub(crate) async fn find_ancestors_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        journal_id: JournalId,
        account_ids: &[AccountId],
    ) -> Result<HashMap<AccountId, Vec<AccountSetId>>, CalaFault> {
        self.set_graph_cache
            .find_ancestors_in_op(op, journal_id, account_ids)
            .await
    }

    /// The journal of each of `set_ids`; ids with no set are absent.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.account_sets.find_journal_ids_in_op",
        skip_all
    )]
    pub(crate) async fn find_journal_ids_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        set_ids: &[AccountSetId],
    ) -> Result<HashMap<AccountSetId, JournalId>, CalaFault> {
        self.repo.find_journal_ids_in_op(op, set_ids).await
    }
}

impl From<&AccountSetEvent> for OutboxEventPayload {
    fn from(event: &AccountSetEvent) -> Self {
        match event {
            AccountSetEvent::Initialized {
                values: account_set,
            } => OutboxEventPayload::AccountSetCreated {
                account_set: account_set.clone(),
            },
            AccountSetEvent::Updated { values, fields } => OutboxEventPayload::AccountSetUpdated {
                account_set: values.clone(),
                fields: fields.clone(),
            },
        }
    }
}

fn concurrent_set_creator<R>() -> Fail<R, lanes!(Transient, Fatal)> {
    Transient::new(TransientKind::OptimisticConflict)
        .with_context("cala_account_sets: concurrent creator")
        .into()
}

fn backing_account(set: &NewAccountSet) -> BackingAccount {
    BackingAccount {
        id: set.id,
        normal_balance_type: set.normal_balance_type,
        eventually_consistent: set.is_eventually_consistent(),
        context: set.context_values(),
    }
}
