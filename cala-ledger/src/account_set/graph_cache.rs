//! Epoch-validated in-process cache of the account-set membership graph.
//!
//! Ancestor resolution on the posting hot path used to be a recursive
//! walk over `cala_account_set_member_account_sets` — measured at
//! ~40 ms/call under heavy posting load, one of the largest DB-time
//! consumers. This module replaces it with **two cheap indexed reads**
//! (a direct-membership
//! probe with a piggybacked epoch check, then one lock statement) plus
//! ancestor expansion in memory, keeping the fused walk+locks SQL only
//! as the rare-path fallback.
//!
//! The same snapshot also backs the attach path's **double-membership
//! check** (`assert_no_double_membership_in_op`): under the
//! account-member lock protocol the SHARED coarse lock excludes set-edge
//! writers for the whole op, so an epoch-matched snapshot can answer the
//! path-uniqueness question in memory — one indexed probe instead of the
//! recursive SQL walk that ran on every account attach (~5x per loan in
//! lana, ~0.45 DB cores at the 2026-08-08 stress soak).
//!
//! Layering: `AccountSets` (service) calls this cache; this cache holds
//! a handle on `AccountSetRepo` and orchestrates — ALL SQL lives in
//! `repo.rs`, cache state and snapshot adaptation live here, and the pure graph
//! rules and walks live in `cala_core::graph` (`graph_validation.rs` maps its
//! verdicts to the ledger's rejections). The call graph is strictly
//! service -> cache -> repo; the repo never calls back up into the cache.
//!
//! Why the split read is safe — the two inputs have opposite write
//! rates:
//!
//! - **Direct memberships** (`cala_account_set_member_accounts`, hot):
//!   always probed live, in-op. The attach fence's correctness
//!   depends on reading these fresh — an account-attach mutates exactly
//!   the rows we still read from the DB, never the cache.
//! - **Set->set edges + per-set metadata** (cold, small; edges mutated
//!   only by `add_member_set` / `add_member_sets` / `remove_member_set`,
//!   all already serialized under the exclusive coarse membership lock): cached
//!   in-process, validated by the `cala_account_set_graph_epoch`
//!   counter read in the SAME statement/snapshot as the probe. Per-set
//!   metadata (`journal_id`, `eventually_consistent`) is immutable
//!   after creation, so only the edge set needs the epoch guard.
//!
//! Equivalence with the single-statement walk: when the probed epoch
//! matches the snapshot's, the cached graph provably equals the
//! committed graph at the probe's snapshot S1, so in-memory expansion
//! resolves exactly what the walk statement would have at S1. A
//! structure op committing after S1 was equally invisible to the
//! atomic walk statement — no correctness delta.
//!
//! Fallbacks (all correctness-critical, all rare) — each runs the
//! original fused walk+locks statement
//! (`AccountSetRepo::walk_mappings_and_lock_in_op`), so a fallback
//! resolution costs one round trip, exactly like the pre-cache path:
//!
//! - **Epoch mismatch** (structure op committed since the last refresh,
//!   or a same-op `add_member_set` / `add_member_sets` bumped it
//!   locally): walk op-locally
//!   and separately trigger a background refresh from the **pool**.
//!   Op-local results are NEVER installed into the shared snapshot — an
//!   in-op read can see the op's own uncommitted writes, and installing
//!   them would poison other transactions.
//! - **Unknown seed set id** (set created after the last refresh —
//!   including the same-op create+attach+post pattern, which bumps
//!   no epoch): fetch the missing ids' meta and edges in-op as an
//!   op-local supplement; don't install. Fresh sets normally have no
//!   upward edges (adding one bumps the epoch), so this stays a single
//!   indexed read.
//!
//! Lock-free resolution (`find_ancestors_in_op`, for rollups folding
//! committed entries) shares the probe and the in-memory expansion but
//! takes no locks, so its rare path needs no fused walk: it reads the
//! whole graph flat in-op (the refresh statement on the op executor) and
//! expands against that, bounded by the edge table rather than graph
//! depth. Like every op-local result, it is never installed.
//!
//! Locking: every posting takes exactly ONE Rust-or-SQL-sorted ancestor
//! lock batch — the memory path computes the non-EC `(set, currency)`
//! pairs from cached meta and takes them via
//! `AccountSetRepo::lock_resolved_ancestors_in_op` immediately after
//! expansion; the fallback takes the identical keys inside its walk
//! statement. Locks are never taken from guessed/assumed ancestors in
//! the probe round trip: an advisory-lock wait inside a statement does
//! not refresh that statement's snapshot (the stale-read class the
//! attach fence closes), and a wrong guess would force a second
//! corrective batch, breaking the single-sorted-batch acquisition that
//! poster-vs-poster deadlock-freedom rests on.
//!
//! Multi-instance: each process has its own cache; the per-op epoch
//! check makes cross-instance staleness harmless (worst case = one
//! op-local walk + refresh). A 60 s timer refresh runs as belt and
//! braces against any missed-bump path; correctness never depends on
//! it. Memory: the whole graph is ~thousands of edges + meta — trivial,
//! no eviction needed.

use crate::error::CalaFault;
use cala_core::graph::{
    expand_ancestors, has_duplicate_account_paths, lock_pairs, Expansion, GraphView, SetGraph,
    SetMeta, SetNode,
};
use es_entity::errlanes::{lanes, Fail, ResultExt};
#[cfg(test)]
use std::collections::HashSet;
use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use crate::primitives::{AccountId, AccountSetId, JournalId};

use super::{
    error::{AddSetMembersRejection, MemberAlreadyAdded},
    graph_validation::{
        account_edges, set_edges, validate_set_memberships, AccountMembership, SetMembership,
    },
    repo::{AccountSetRepo, DirectMembershipProbe, SetGraphNode},
};

/// Interval of the belt-and-braces timer refresh. Correctness never
/// depends on it (the epoch check catches staleness per op); it only
/// bounds how long the fallback path stays hot if no posting triggers
/// a refresh.
const TIMER_REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

/// Epoch of the cold-start snapshot. The DB epoch starts at 0 and only
/// increments, so this never matches and the first resolution always
/// takes the op-local fallback (and triggers the installing refresh).
const COLD_EPOCH: i64 = -1;

/// The set graph as `cala_core::graph` indexes it: a set's group is its
/// journal, and a lazy set is an eventually consistent one.
type Graph = SetGraph<AccountSetId, JournalId>;

#[derive(Debug)]
struct GraphSnapshot {
    epoch: i64,
    /// Every set known at snapshot time, with the set->set edges indexed
    /// both ways. Also the known-set universe for expansion: an id absent
    /// here forces the supplement/fallback path.
    graph: Graph,
}

impl GraphSnapshot {
    fn cold() -> Self {
        Self {
            epoch: COLD_EPOCH,
            graph: Graph::empty(),
        }
    }

    /// The snapshot with `overlay` — the op-local supplement for set ids
    /// unknown to it (sets created after the last refresh), never
    /// installed — laid over it.
    fn view<'a>(&'a self, overlay: Option<&'a Graph>) -> GraphView<'a, AccountSetId, JournalId> {
        GraphView {
            base: &self.graph,
            overlay,
        }
    }

    fn edges_connected_to(&self, members: &[SetMembership]) -> Vec<SetMembership> {
        self.graph
            .edges_connected_to(&set_edges(members))
            .into_iter()
            .map(SetMembership::from)
            .collect()
    }

    /// Whether some account reaches a set along two paths, walking up from
    /// its `proposed` and `existing` direct memberships. `None` when a set
    /// on the way is known to neither the snapshot nor the overlay.
    fn has_duplicate_account_paths(
        &self,
        overlay: Option<&Graph>,
        proposed: &[AccountMembership],
        existing: &[AccountMembership],
    ) -> Option<bool> {
        has_duplicate_account_paths(
            &account_edges(proposed),
            &account_edges(existing),
            self.view(overlay),
        )
    }
}

/// The per-process set-graph cache — an internal detail of the
/// `account_set` module, constructed by `AccountSets::new` and shared
/// across its clones. (The streaming EC rollup applier's per-batch
/// resolution deliberately stays a plain walk in
/// `BalanceRepo::fetch_ec_set_mappings`: `Balances` cannot depend on
/// this module without a cycle, and one walk per outbox batch is
/// amortized far below the poster's per-posting rate. The calculation
/// fold, which does depend on `AccountSets`, resolves through
/// `find_ancestors_in_op`.)
#[derive(Clone)]
pub(super) struct SetGraphCache {
    inner: Arc<SetGraphCacheInner>,
}

struct SetGraphCacheInner {
    repo: AccountSetRepo,
    /// Immutable snapshot; readers take a brief uncontended read lock,
    /// clone the `Arc`, and release before any await. Refreshes build a
    /// fresh snapshot and swap it in whole.
    snapshot: SnapshotCell,
    /// Single-flight for refreshes: only one runs at a time; concurrent
    /// triggers are dropped (`try_lock`), which is self-healing — a
    /// still-stale snapshot fails the next op's epoch check and triggers
    /// again.
    refresh_lock: tokio::sync::Mutex<()>,
}

impl std::fmt::Debug for SetGraphCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetGraphCache").finish_non_exhaustive()
    }
}

impl SetGraphCache {
    pub(super) fn new(repo: AccountSetRepo) -> Self {
        let inner = Arc::new(SetGraphCacheInner {
            repo,
            snapshot: SnapshotCell::new(GraphSnapshot::cold()),
            refresh_lock: tokio::sync::Mutex::new(()),
        });
        // Belt-and-braces timer refresh. Holds only a Weak handle so the
        // task exits (and cannot leak) once every cache clone is dropped.
        let weak = Arc::downgrade(&inner);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(TIMER_REFRESH_INTERVAL);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // The first tick completes immediately; skip it — the first
            // resolution installs the snapshot via its fallback refresh.
            interval.tick().await;
            loop {
                interval.tick().await;
                let Some(inner) = weak.upgrade() else { break };
                if let Err(error) = Self::refresh(&inner).await {
                    tracing::warn!(%error, "set_graph_cache timer refresh failed");
                }
            }
        });
        Self { inner }
    }

    /// Resolve each entry account's ancestor sets for `journal_id` AND
    /// take the poster's per-balance locks on the non-EC ancestors.
    /// Input is the posting's distinct `(account_id, currency)` entry
    /// pairs (parallel arrays), exactly like the pre-cache walk.
    ///
    /// The posting flow reads the direct memberships and the graph epoch
    /// as part of its single read statement, so it arrives here with the
    /// probe already in hand — the probe deliberately takes no locks,
    /// which is what lets it share a statement with the flow's other
    /// reads. Hot path from there: in-memory expansion against the cached
    /// edge graph, then one lock statement for the resolved non-EC
    /// ancestor pairs. Rare paths fall back to the fused walk+locks
    /// statement — see the module doc. Every path reads only the
    /// membership graph, never balance values, and completes its single
    /// ancestor lock batch strictly before any balance data fetch, so the
    /// lock-before-read doctrine holds unchanged.
    ///
    /// `probe_seeds` may cover accounts outside `journal_id` (a batch spanning
    /// journals resolves one journal at a time); expansion filters by journal,
    /// and the lock batch is built from `entry_pairs`, so extra seeds are inert.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "account_set.resolve_from_probe_in_op",
        skip(self, op, probe_seeds, entry_pairs),
        fields(accounts = entry_pairs.0.len(), path = tracing::field::Empty)
    )]
    pub(super) async fn resolve_from_probe_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        journal_id: JournalId,
        probe_epoch: i64,
        probe_seeds: &[AccountMembership],
        entry_pairs: &(Vec<AccountId>, Vec<&str>),
    ) -> Result<HashMap<AccountId, Vec<AccountSetId>>, CalaFault> {
        let span = tracing::Span::current();
        let probe = DirectMembershipProbe {
            epoch: probe_epoch,
            seeds: probe_seeds.to_vec(),
        };
        if probe.seeds.is_empty() {
            // No direct memberships => no ancestors, no locks to take.
            span.record("path", "no_memberships");
            return Ok(HashMap::new());
        }

        let snapshot = self.load();
        if snapshot.epoch != probe.epoch {
            // Structure change committed since the last refresh (or this
            // op bumped the epoch itself). Resolve op-locally — the walk
            // sees the op's own writes and takes the ancestor locks in
            // the same statement — and let a background refresh
            // (committed data only) update the shared snapshot.
            span.record(
                "path",
                if snapshot.epoch == COLD_EPOCH {
                    "fallback_cold"
                } else {
                    "fallback_epoch"
                },
            );
            self.spawn_refresh();
            return self
                .inner
                .repo
                .walk_mappings_and_lock_in_op(&mut *op, journal_id, entry_pairs)
                .await;
        }

        // Seed sets are not epoch-guarded (attaching an account bumps
        // nothing), so a set created after the last refresh can appear
        // here — fetch it op-locally as an overlay.
        let overlay = self
            .load_overlay(
                op,
                &snapshot,
                probe.seeds.iter().map(|seed| seed.account_set_id),
            )
            .await?;

        match Self::expand(
            &snapshot,
            overlay.as_ref(),
            journal_id,
            &probe.seeds,
            entry_pairs,
        ) {
            Some((mappings, lock_pairs)) => {
                span.record(
                    "path",
                    if overlay.is_some() {
                        "supplement"
                    } else {
                        "memory"
                    },
                );
                self.inner
                    .repo
                    .lock_resolved_ancestors_in_op(op, journal_id, &lock_pairs)
                    .await?;
                Ok(mappings)
            }
            // Expansion hit a set unknown to snapshot + overlay. With a
            // matching epoch this should be unreachable (every committed
            // edge's endpoints were seen by the refresh; new edges bump
            // the epoch) — but the walk is always correct, so fall back
            // rather than reason about it. No locks were taken yet, so
            // the walk's in-statement batch stays the posting's only one.
            None => {
                span.record("path", "fallback_unknown");
                self.inner
                    .repo
                    .walk_mappings_and_lock_in_op(&mut *op, journal_id, entry_pairs)
                    .await
            }
        }
    }

    /// Path-uniqueness validation for account-member attaches — the
    /// cache-surface form of
    /// [`AccountSetRepo::assert_no_double_membership`], which remains the
    /// rare-path fallback. Returns
    /// [`MemberAlreadyAdded`] if any `(account, set)`
    /// containment would be reachable via more than one membership path.
    ///
    /// Hot path: one probe statement (the accounts' live direct
    /// memberships + the graph epoch, same snapshot), then an in-memory
    /// path count over the cached edge graph — no recursive SQL. This
    /// runs ~5x per loan in lana (every facility/collateral/deposit
    /// account attach); the SQL walk it replaces was ~0.45 DB cores at
    /// the 2026-08-08 stress soak.
    ///
    /// Why the cached graph is sound to check against, given the caller
    /// holds the account-member lock protocol (SHARED coarse +
    /// EXCLUSIVE per-member, see `ADDVISORY_LOCK_ID` in `repo.rs`):
    ///
    /// - Set->set edges are mutated only under the EXCLUSIVE coarse
    ///   lock, so no edge change can commit between the probe and this
    ///   op's own commit — an epoch match therefore proves the cached
    ///   edge graph equals the committed graph for the *whole op*, not
    ///   just the probe instant. (Stronger than the posting path's
    ///   guarantee, which is snapshot-point only.)
    /// - Direct memberships are read live, in-op: the probe sees this
    ///   op's own earlier attaches, and the per-member EXCLUSIVE lock
    ///   serializes concurrent mutations of the same member — the only
    ///   interleavings that could invalidate the count.
    /// - A same-op `add_member_set` / `add_member_sets` bumps the epoch
    ///   in-op, so the probe reads the bumped value, mismatches every
    ///   shared snapshot, and this method falls back to the SQL walk, which sees the op's
    ///   uncommitted edge.
    ///
    /// Fallbacks (epoch mismatch, unknown set id mid-walk) run the SQL
    /// walk — one round trip, exactly the pre-cache behavior. Set ids
    /// unknown only as *seeds* (fresh sets attached in this op, no epoch
    /// bump) are resolved via the op-local overlay first, mirroring
    /// `fetch_mappings_in_op`'s supplement path.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "account_set.assert_no_double_membership",
        skip(self, op, members),
        fields(pairs = members.len(), path = tracing::field::Empty)
    )]
    pub(super) async fn assert_no_double_membership_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        members: &[AccountMembership],
    ) -> Result<(), Fail<MemberAlreadyAdded, lanes!(Transient, Fatal)>> {
        let span = tracing::Span::current();

        let distinct_account_ids: Vec<AccountId> = {
            let mut ids: Vec<AccountId> = members.iter().map(|m| m.account_id).collect();
            ids.sort_unstable();
            ids.dedup();
            ids
        };
        let probe = self
            .inner
            .repo
            .probe_direct_memberships_in_op(op, &distinct_account_ids)
            .await?;

        let snapshot = self.load();
        if snapshot.epoch != probe.epoch {
            span.record(
                "path",
                if snapshot.epoch == COLD_EPOCH {
                    "fallback_cold"
                } else {
                    "fallback_epoch"
                },
            );
            self.spawn_refresh();
            return self
                .inner
                .repo
                .assert_no_double_membership(op, members)
                .await;
        }

        // Target sets of the new pairs (and, in principle, seed sets from
        // the probe) can be unknown to the snapshot when created after the
        // last refresh — including in this op. Fetch them op-locally as an
        // overlay; never installed.
        let overlay = self
            .load_overlay(
                op,
                &snapshot,
                members
                    .iter()
                    .chain(probe.seeds.iter())
                    .map(|membership| membership.account_set_id),
            )
            .await?;

        match snapshot.has_duplicate_account_paths(overlay.as_ref(), members, &probe.seeds) {
            Some(false) => {
                span.record(
                    "path",
                    if overlay.is_some() {
                        "supplement"
                    } else {
                        "memory"
                    },
                );
                Ok(())
            }
            Some(true) => Err(MemberAlreadyAdded.into()),
            // A set unknown to snapshot + overlay surfaced mid-walk. With
            // a matching epoch this should be unreachable — but the SQL
            // walk is always correct, so fall back rather than reason
            // about it (mirrors fetch_mappings_in_op).
            None => {
                span.record("path", "fallback_unknown");
                self.inner
                    .repo
                    .assert_no_double_membership(op, members)
                    .await
            }
        }
    }

    /// Validate a batch of set-to-set memberships against the graph read
    /// inside `op`. The caller must hold the exclusive structure lock so the
    /// graph cannot change between this check and persistence.
    ///
    /// An epoch match proves the cached edges equal the committed graph, so the
    /// affected components are selected in memory. A cold or stale snapshot
    /// falls back to one flat op-local edge read, which also sees same-op
    /// mutations that have already bumped the epoch.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "account_set.assert_valid_set_memberships",
        skip_all,
        fields(count = members.len(), path = tracing::field::Empty)
    )]
    pub(super) async fn assert_valid_set_memberships_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        members: &[SetMembership],
    ) -> Result<(), Fail<AddSetMembersRejection, lanes!(Transient, Fatal)>> {
        let span = tracing::Span::current();
        let snapshot = self.load();
        let epoch = self.inner.repo.fetch_set_graph_epoch_in_op(op).await?;
        let existing_edges = if snapshot.epoch == epoch {
            span.record("path", "memory");
            snapshot.edges_connected_to(members)
        } else {
            span.record(
                "path",
                if snapshot.epoch == COLD_EPOCH {
                    "fallback_cold"
                } else {
                    "fallback_epoch"
                },
            );
            self.spawn_refresh();
            self.inner.repo.fetch_set_membership_edges_in_op(op).await?
        };
        let account_members = self
            .inner
            .repo
            .fetch_affected_account_memberships_in_op(op, &existing_edges, members)
            .await?;
        validate_set_memberships(&existing_edges, members, &account_members).lift()?;
        Ok(())
    }

    /// Every set in `journal_id` above each of `account_ids`, as of now
    /// and without locks — the rollup folds' resolution. Hot path: the
    /// direct-membership probe, then in-memory expansion against the
    /// epoch-matched snapshot (plus an overlay for seed sets created since
    /// the last refresh). Rare path (cold or stale snapshot, or a set
    /// unknown to snapshot + overlay): one flat op-local read of the
    /// whole graph, expanded the same way. Same semantics as the posting
    /// path's resolution minus the locks: ancestors are walked through
    /// other journals and only sets in `journal_id` are returned.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "account_set.find_ancestors_in_op",
        skip(self, op, account_ids),
        fields(accounts = account_ids.len(), path = tracing::field::Empty)
    )]
    pub(super) async fn find_ancestors_in_op(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        journal_id: JournalId,
        account_ids: &[AccountId],
    ) -> Result<HashMap<AccountId, Vec<AccountSetId>>, CalaFault> {
        let span = tracing::Span::current();
        let probe = self
            .inner
            .repo
            .probe_direct_memberships_in_op(op, account_ids)
            .await?;
        if probe.seeds.is_empty() {
            span.record("path", "no_memberships");
            return Ok(HashMap::new());
        }

        let snapshot = self.load();
        if snapshot.epoch != probe.epoch {
            span.record(
                "path",
                if snapshot.epoch == COLD_EPOCH {
                    "fallback_cold"
                } else {
                    "fallback_epoch"
                },
            );
            self.spawn_refresh();
            return self.expand_op_local(op, journal_id, &probe.seeds).await;
        }

        let overlay = self
            .load_overlay(
                op,
                &snapshot,
                probe.seeds.iter().map(|seed| seed.account_set_id),
            )
            .await?;

        match Self::expand_mappings(&snapshot, overlay.as_ref(), journal_id, &probe.seeds) {
            Some(expansion) => {
                span.record(
                    "path",
                    if overlay.is_some() {
                        "supplement"
                    } else {
                        "memory"
                    },
                );
                Ok(expansion.kept)
            }
            None => {
                span.record("path", "fallback_unknown");
                self.expand_op_local(op, journal_id, &probe.seeds).await
            }
        }
    }

    /// Lock-free rare path: read the whole graph in one statement on the
    /// op executor and expand the seeds against it. Every edge endpoint
    /// in that read is also a node in it, so expansion cannot hit an
    /// unknown set once seeds whose set is absent (removed between the
    /// probe and this read) are dropped — exactly the rows the walk's
    /// join to `cala_account_sets` would have dropped.
    async fn expand_op_local(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        journal_id: JournalId,
        seeds: &[AccountMembership],
    ) -> Result<HashMap<AccountId, Vec<AccountSetId>>, CalaFault> {
        let data = self.inner.repo.fetch_set_graph_in_op(op).await?;
        let local = GraphSnapshot {
            epoch: data.epoch,
            graph: Self::index_nodes(data.nodes),
        };
        let seeds: Vec<AccountMembership> = seeds
            .iter()
            .filter(|seed| local.graph.meta(&seed.account_set_id).is_some())
            .copied()
            .collect();
        Ok(Self::expand_mappings(&local, None, journal_id, &seeds)
            .map(|expansion| expansion.kept)
            .unwrap_or_default())
    }

    /// Op-local overlay for the given set ids unknown to `snapshot`
    /// (created after the last refresh, possibly in this op). `None`
    /// when every id is known. Never installed.
    async fn load_overlay(
        &self,
        op: &mut impl es_entity::AtomicOperation,
        snapshot: &GraphSnapshot,
        set_ids: impl Iterator<Item = AccountSetId>,
    ) -> Result<Option<Graph>, CalaFault> {
        let mut missing: Vec<AccountSetId> = set_ids
            .filter(|set_id| snapshot.graph.meta(set_id).is_none())
            .collect();
        missing.sort_unstable();
        missing.dedup();
        if missing.is_empty() {
            return Ok(None);
        }
        let nodes = self
            .inner
            .repo
            .fetch_set_graph_nodes_in_op(op, &missing)
            .await?;
        Ok(Some(Self::index_nodes(nodes)))
    }

    fn load(&self) -> Arc<GraphSnapshot> {
        self.inner.snapshot.load()
    }

    fn index_nodes(nodes: Vec<SetGraphNode>) -> Graph {
        let nodes: Vec<SetNode<AccountSetId, JournalId>> = nodes
            .into_iter()
            .map(|node| SetNode {
                id: node.id,
                meta: SetMeta {
                    group: node.journal_id,
                    lazy: node.eventually_consistent,
                },
                parent: node.parent_id,
            })
            .collect();
        Graph::from_nodes(&nodes)
    }

    /// The posting path's expansion: [`Self::expand_mappings`] plus the
    /// fallback CTE's lock list — the distinct non-EC `(ancestor,
    /// currency)` pairs with per-leaf currency semantics (each leaf's
    /// currencies propagate to exactly *its own* ancestors), returned
    /// deduped and Rust-sorted for canonical acquisition. Returns `None`
    /// if any set id is unknown — caller falls back to the walk.
    #[allow(clippy::type_complexity)]
    fn expand<'c>(
        snapshot: &GraphSnapshot,
        overlay: Option<&Graph>,
        journal_id: JournalId,
        seeds: &[AccountMembership],
        (entry_account_ids, entry_currencies): &(Vec<AccountId>, Vec<&'c str>),
    ) -> Option<(
        HashMap<AccountId, Vec<AccountSetId>>,
        (Vec<AccountSetId>, Vec<&'c str>),
    )> {
        let Expansion { kept, strict } =
            Self::expand_mappings(snapshot, overlay, journal_id, seeds)?;
        let lock_pairs = lock_pairs(&strict, entry_account_ids, entry_currencies);
        Some((kept, lock_pairs.into_iter().unzip()))
    }

    /// In-memory BFS expansion of the probed seeds over snapshot +
    /// overlay. Mirrors the walk SQL exactly: ancestors are walked
    /// across ALL journals (a set in another journal is walked
    /// *through*), and only sets whose `journal_id` matches are included
    /// in the result: `kept` holds every such ancestor per account,
    /// `strict` the non-EC subset the posting path locks. Returns `None`
    /// if any set id is unknown.
    fn expand_mappings(
        snapshot: &GraphSnapshot,
        overlay: Option<&Graph>,
        journal_id: JournalId,
        seeds: &[AccountMembership],
    ) -> Option<Expansion<AccountSetId, AccountId>> {
        expand_ancestors(&account_edges(seeds), snapshot.view(overlay), &journal_id)
    }

    fn spawn_refresh(&self) {
        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
            if let Err(error) = Self::refresh(&inner).await {
                tracing::warn!(%error, "set_graph_cache refresh failed");
            }
        });
    }

    /// Rebuild the shared snapshot from **committed** data (the repo's
    /// pool-side read — never an op executor, so uncommitted writes
    /// can't leak in). The epoch-monotonic install guard makes a slow
    /// refresh racing a faster one harmless.
    #[es_entity::errlanes::instrument(
        level = "debug",
        name = "cala_ledger.set_graph_cache.refresh",
        skip_all,
        fields(
            epoch = tracing::field::Empty,
            sets = tracing::field::Empty,
            poisoned = tracing::field::Empty
        )
    )]
    async fn refresh(inner: &SetGraphCacheInner) -> Result<(), CalaFault> {
        let Ok(_guard) = inner.refresh_lock.try_lock() else {
            return Ok(());
        };
        let data = inner.repo.fetch_set_graph().await?;
        let new = GraphSnapshot {
            epoch: data.epoch,
            graph: Self::index_nodes(data.nodes),
        };
        tracing::Span::current().record("epoch", new.epoch);
        tracing::Span::current().record("sets", new.graph.len());

        inner.snapshot.install(new);
        Ok(())
    }
}

/// The installed snapshot behind its lock.
///
/// The lock is held only to clone or to replace the `Arc`, so the value
/// under it is a whole snapshot at every instant, also when a thread
/// panicked while holding it. A poisoned lock is therefore recovered and not
/// propagated: the guard is taken from the poison error, a warning is
/// emitted, and the poison is cleared so one incident warns once.
struct SnapshotCell {
    lock: RwLock<Arc<GraphSnapshot>>,
}

impl SnapshotCell {
    fn new(snapshot: GraphSnapshot) -> Self {
        Self {
            lock: RwLock::new(Arc::new(snapshot)),
        }
    }

    fn load(&self) -> Arc<GraphSnapshot> {
        match self.lock.read() {
            Ok(current) => Arc::clone(&current),
            Err(poisoned) => {
                let snapshot = Arc::clone(&poisoned.into_inner());
                self.recovered_from_poison();
                snapshot
            }
        }
    }

    /// Installs `new` unless a newer epoch is already installed. A
    /// same-epoch reinstall is fine (the graph is identical modulo sets
    /// created since — a superset); an older epoch never overwrites a newer
    /// one.
    fn install(&self, new: GraphSnapshot) {
        let (mut current, was_poisoned) = match self.lock.write() {
            Ok(current) => (current, false),
            Err(poisoned) => (poisoned.into_inner(), true),
        };
        if new.epoch >= current.epoch {
            *current = Arc::new(new);
        }
        drop(current);
        if was_poisoned {
            self.recovered_from_poison();
        }
    }

    /// Called with no guard held.
    fn recovered_from_poison(&self) {
        self.lock.clear_poison();
        tracing::Span::current().record("poisoned", true);
        tracing::warn!(
            "set_graph_cache snapshot lock was poisoned by a panic; recovered the snapshot and cleared the poison"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_at(epoch: i64) -> GraphSnapshot {
        GraphSnapshot {
            epoch,
            ..GraphSnapshot::cold()
        }
    }

    /// Poisons the cell's lock: a thread panics while holding the write
    /// guard.
    fn poison(cell: &Arc<SnapshotCell>) {
        let held = Arc::clone(cell);
        let panicked = std::thread::spawn(move || {
            let _guard = held.lock.write().unwrap();
            panic!("poison the snapshot lock");
        })
        .join();
        assert!(panicked.is_err());
        assert!(cell.lock.is_poisoned());
    }

    #[test]
    fn load_recovers_the_snapshot_from_a_poisoned_lock() {
        let cell = Arc::new(SnapshotCell::new(snapshot_at(7)));
        poison(&cell);

        assert_eq!(cell.load().epoch, 7);
        assert!(!cell.lock.is_poisoned());
        assert_eq!(cell.load().epoch, 7);
    }

    #[test]
    fn install_recovers_from_a_poisoned_lock() {
        let cell = Arc::new(SnapshotCell::new(snapshot_at(7)));
        poison(&cell);

        cell.install(snapshot_at(8));
        assert!(!cell.lock.is_poisoned());
        assert_eq!(cell.load().epoch, 8);
    }

    #[test]
    fn install_never_replaces_a_newer_epoch() {
        let cell = SnapshotCell::new(snapshot_at(7));
        cell.install(snapshot_at(6));
        assert_eq!(cell.load().epoch, 7);
    }

    fn edge(account_set_id: AccountSetId, member_account_set_id: AccountSetId) -> SetMembership {
        SetMembership {
            account_set_id,
            member_account_set_id,
        }
    }

    /// A snapshot holding exactly `edges`; every member set is known.
    fn snapshot_of(edges: &[SetMembership]) -> GraphSnapshot {
        let journal_id = JournalId::new();
        let nodes = edges
            .iter()
            .map(|edge| SetGraphNode {
                id: edge.member_account_set_id,
                journal_id,
                eventually_consistent: false,
                parent_id: Some(edge.account_set_id),
            })
            .collect();
        GraphSnapshot {
            epoch: 1,
            graph: SetGraphCache::index_nodes(nodes),
        }
    }

    /// `leaf (journal, EC)` -> `mid (other journal)` -> `root (journal)`,
    /// with `account` a direct member of `leaf`.
    struct Chain {
        journal: JournalId,
        account: AccountId,
        leaf: AccountSetId,
        mid: AccountSetId,
        root: AccountSetId,
    }

    impl Chain {
        fn new() -> Self {
            Self {
                journal: JournalId::new(),
                account: AccountId::new(),
                leaf: AccountSetId::new(),
                mid: AccountSetId::new(),
                root: AccountSetId::new(),
            }
        }

        fn seeds(&self) -> Vec<AccountMembership> {
            vec![AccountMembership {
                account_set_id: self.leaf,
                account_id: self.account,
            }]
        }

        fn snapshot(&self) -> GraphSnapshot {
            GraphSnapshot {
                epoch: 1,
                graph: SetGraphCache::index_nodes(self.nodes()),
            }
        }

        /// The chain as the flat graph read returns it: one row per
        /// upward edge, a parentless row for the root.
        fn nodes(&self) -> Vec<SetGraphNode> {
            let other = JournalId::new();
            vec![
                SetGraphNode {
                    id: self.leaf,
                    journal_id: self.journal,
                    eventually_consistent: true,
                    parent_id: Some(self.mid),
                },
                SetGraphNode {
                    id: self.mid,
                    journal_id: other,
                    eventually_consistent: false,
                    parent_id: Some(self.root),
                },
                SetGraphNode {
                    id: self.root,
                    journal_id: self.journal,
                    eventually_consistent: false,
                    parent_id: None,
                },
            ]
        }

        fn assert_expansion(&self, expansion: Expansion<AccountSetId, AccountId>) {
            assert_eq!(
                expansion.kept,
                HashMap::from([(self.account, vec![self.leaf, self.root])])
            );
            assert_eq!(
                expansion.strict,
                HashMap::from([(self.account, vec![self.root])])
            );
        }
    }

    #[test]
    fn expansion_walks_through_other_journals_and_keeps_only_the_journals_sets() {
        let chain = Chain::new();
        let expansion =
            SetGraphCache::expand_mappings(&chain.snapshot(), None, chain.journal, &chain.seeds())
                .expect("every set is known");
        chain.assert_expansion(expansion);
    }

    #[test]
    fn expansion_defers_when_a_set_is_unknown() {
        let chain = Chain::new();
        let mut nodes = chain.nodes();
        nodes.retain(|node| node.id != chain.root);
        let snapshot = GraphSnapshot {
            epoch: 1,
            graph: SetGraphCache::index_nodes(nodes),
        };
        assert!(
            SetGraphCache::expand_mappings(&snapshot, None, chain.journal, &chain.seeds())
                .is_none()
        );
    }

    #[test]
    fn op_local_graph_expands_like_the_snapshot() {
        let chain = Chain::new();
        let local = GraphSnapshot {
            epoch: 7,
            graph: SetGraphCache::index_nodes(chain.nodes()),
        };
        let expansion = SetGraphCache::expand_mappings(&local, None, chain.journal, &chain.seeds())
            .expect("the flat read carries every edge endpoint");
        chain.assert_expansion(expansion);
    }

    #[test]
    fn batch_validation_selects_only_connected_snapshot_edges() {
        let root = AccountSetId::new();
        let branch = AccountSetId::new();
        let leaf = AccountSetId::new();
        let proposed_leaf = AccountSetId::new();
        let unrelated_root = AccountSetId::new();
        let unrelated_leaf = AccountSetId::new();
        let snapshot = snapshot_of(&[
            edge(root, branch),
            edge(branch, leaf),
            edge(unrelated_root, unrelated_leaf),
        ]);

        let edges: HashSet<_> = snapshot
            .edges_connected_to(&[edge(branch, proposed_leaf)])
            .into_iter()
            .collect();

        assert_eq!(
            edges,
            HashSet::from([edge(root, branch), edge(branch, leaf)])
        );
    }

    #[test]
    fn batch_validation_selects_each_component_joined_by_proposed_edges() {
        let left_root = AccountSetId::new();
        let left_leaf = AccountSetId::new();
        let right_root = AccountSetId::new();
        let right_leaf = AccountSetId::new();
        let unrelated_root = AccountSetId::new();
        let unrelated_leaf = AccountSetId::new();
        let snapshot = snapshot_of(&[
            edge(left_root, left_leaf),
            edge(right_root, right_leaf),
            edge(unrelated_root, unrelated_leaf),
        ]);

        let edges: HashSet<_> = snapshot
            .edges_connected_to(&[edge(left_leaf, right_root)])
            .into_iter()
            .collect();

        assert_eq!(
            edges,
            HashSet::from([edge(left_root, left_leaf), edge(right_root, right_leaf)])
        );
    }
}

/// The cache's pure functions, reachable over the oracle's plain input
/// types. Compiled only for the differential tests and the `fuzz`-feature
/// benchmark harness; it adds no behaviour, only a way in.
#[cfg(any(test, feature = "fuzz"))]
pub(super) mod pure {
    use std::collections::HashMap;

    use crate::{
        account_set::{
            graph_oracle::{
                OracleExpanded, OracleExpansion, OracleOverlay, OracleSetMeta, OracleSnapshot,
            },
            graph_validation::{AccountMembership, SetMembership},
        },
        primitives::{AccountSetId, JournalId},
    };

    use super::{Expansion, Graph, GraphSnapshot, SetGraphCache, SetGraphNode};

    /// A production `GraphSnapshot` built from the oracle's plain one.
    pub(in crate::account_set) struct ProductionSnapshot(GraphSnapshot);

    /// A production overlay graph built from the oracle's plain one.
    pub(in crate::account_set) struct ProductionOverlay(Graph);

    /// The graph of the sets in `meta` and their upward edges in `parents`,
    /// indexed as the stored graph read is: one row per upward edge, a
    /// parentless row for a set with none. The rows carry a set's meta with
    /// its edges, so the upward edges of a set without meta are left out.
    fn graph_of(
        parents: &HashMap<AccountSetId, Vec<AccountSetId>>,
        meta: &HashMap<AccountSetId, OracleSetMeta>,
    ) -> Graph {
        let mut nodes = Vec::new();
        for (id, meta) in meta {
            let node = |parent_id| SetGraphNode {
                id: *id,
                journal_id: meta.journal_id,
                eventually_consistent: meta.eventually_consistent,
                parent_id,
            };
            match parents.get(id) {
                Some(parents) if !parents.is_empty() => {
                    nodes.extend(parents.iter().map(|parent| node(Some(*parent))));
                }
                _ => nodes.push(node(None)),
            }
        }
        SetGraphCache::index_nodes(nodes)
    }

    impl ProductionOverlay {
        #[cfg_attr(
            not(test),
            expect(
                dead_code,
                reason = "only the differential tests pass an overlay; the benchmarks do not"
            )
        )]
        pub(in crate::account_set) fn new(plain: &OracleOverlay) -> Self {
            Self(graph_of(&plain.parents, &plain.meta))
        }
    }

    impl ProductionSnapshot {
        /// The downward edges are indexed from the upward ones; the plain
        /// snapshot's `children` is not read.
        pub(in crate::account_set) fn new(plain: &OracleSnapshot) -> Self {
            Self(GraphSnapshot {
                epoch: 0,
                graph: graph_of(&plain.parents, &plain.meta),
            })
        }

        /// Production `GraphSnapshot::has_duplicate_account_paths`.
        #[cfg_attr(
            not(feature = "fuzz"),
            expect(
                dead_code,
                reason = "only the benchmarks use it; the differential tests give the graph as a lookup"
            )
        )]
        pub(in crate::account_set) fn has_duplicate_account_paths(
            &self,
            proposed: &[AccountMembership],
            existing: &[AccountMembership],
        ) -> Option<bool> {
            self.0.has_duplicate_account_paths(None, proposed, existing)
        }

        /// Production `GraphSnapshot::edges_connected_to`.
        pub(in crate::account_set) fn edges_connected_to(
            &self,
            members: &[SetMembership],
        ) -> Vec<SetMembership> {
            self.0.edges_connected_to(members)
        }

        /// Production `SetGraphCache::expand_mappings`.
        pub(in crate::account_set) fn expand_mappings(
            &self,
            overlay: Option<&ProductionOverlay>,
            journal_id: JournalId,
            seeds: &[AccountMembership],
        ) -> Option<OracleExpansion> {
            let Expansion { kept, strict } = SetGraphCache::expand_mappings(
                &self.0,
                overlay.map(|overlay| &overlay.0),
                journal_id,
                seeds,
            )?;
            Some(OracleExpansion {
                mappings: kept,
                non_ec: strict,
            })
        }

        /// Production `SetGraphCache::expand`.
        pub(in crate::account_set) fn expand<'c>(
            &self,
            overlay: Option<&ProductionOverlay>,
            journal_id: JournalId,
            seeds: &[AccountMembership],
            entry_pairs: &(Vec<crate::primitives::AccountId>, Vec<&'c str>),
        ) -> Option<OracleExpanded<'c>> {
            SetGraphCache::expand(
                &self.0,
                overlay.map(|overlay| &overlay.0),
                journal_id,
                seeds,
                entry_pairs,
            )
        }
    }
}
