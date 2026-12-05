//! The account-set graph rules as they were before the formally proved
//! implementation, kept **only** as a test oracle.
//!
//! This is a verbatim copy of the five pure functions of
//! `graph_validation.rs` and `graph_cache.rs` (and of the private helpers
//! they need), taken before any behaviour change:
//!
//! * [`validate_set_memberships`]
//! * [`has_duplicate_account_membership_paths`]
//! * [`OracleSnapshot::edges_connected_to`]
//! * [`expand_mappings`]
//! * [`expand`]
//!
//! This module is compiled only under `cfg(test)` and the `fuzz` feature; it
//! is the reference `graph_differential_tests` compares production against,
//! and the "before" side of `cala-perf/benches/graph_benchmarks.rs`. It must
//! not be reachable from any other build, and it must not be edited to follow
//! production: a difference between the two is the thing it exists to show.
//!
//! The only departures from the copied code are the plain input and result
//! types ([`OracleSnapshot`], [`OracleOverlay`], [`OracleExpansion`],
//! [`GraphVerdict`]), which stand in for the cache's private ones so the
//! oracle depends on nothing production may change.

use es_entity::errlanes::{lanes, Fail, Fatal, FatalKind};
use std::collections::{HashMap, HashSet, VecDeque};

use crate::primitives::{AccountId, AccountSetId, JournalId};

use super::{
    error::{AddSetMembersRejection, MemberAlreadyAdded},
    graph_validation::{AccountMembership, SetMembership},
};

/// The oracle's own copy of the depth bound, so a change to production's
/// constant shows up as a difference instead of moving both sides.
pub(super) const ORACLE_MAX_MEMBERSHIP_DEPTH: i32 = 16;

/// The outcome of validating a batch of set memberships, reduced to what the
/// two implementations must agree on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GraphVerdict {
    Ok,
    /// Rejected: `edge` is the first proposed edge that closes a cycle.
    Cycle {
        edge: SetMembership,
    },
    /// Rejected: a set or an account would be contained twice.
    DuplicatePath,
    /// Rejected: `edge` is the first proposed edge that makes the combined
    /// graph deeper than the bound; `depth` is that graph's depth.
    DepthExceeded {
        edge: SetMembership,
        depth: i32,
    },
    /// A rejection the graph rules never produce.
    OtherRejection,
    /// A fault: the stored graph alone has a cycle or is too deep.
    Fatal,
}

impl GraphVerdict {
    /// The verdict carried by a `validate_set_memberships` result, production's
    /// or the oracle's.
    pub(super) fn of(result: &Result<(), Fail<AddSetMembersRejection, lanes!(Fatal)>>) -> Self {
        match result {
            Ok(()) => Self::Ok,
            Err(Fail::Rejected(AddSetMembersRejection::MembershipCycleDetected {
                account_set_id,
                member_account_set_id,
            })) => Self::Cycle {
                edge: SetMembership {
                    account_set_id: *account_set_id,
                    member_account_set_id: *member_account_set_id,
                },
            },
            Err(Fail::Rejected(AddSetMembersRejection::MemberAlreadyAdded(_))) => {
                Self::DuplicatePath
            }
            Err(Fail::Rejected(AddSetMembersRejection::MembershipDepthExceeded {
                account_set_id,
                member_account_set_id,
                depth,
                ..
            })) => Self::DepthExceeded {
                edge: SetMembership {
                    account_set_id: *account_set_id,
                    member_account_set_id: *member_account_set_id,
                },
                depth: *depth,
            },
            Err(Fail::Rejected(_)) => Self::OtherRejection,
            Err(_) => Self::Fatal,
        }
    }
}

/// Oracle copy of `graph_validation::has_duplicate_account_membership_paths`.
pub(super) fn has_duplicate_account_membership_paths<'a>(
    proposed: &[AccountMembership],
    existing: &[AccountMembership],
    parents_of: impl Fn(&AccountSetId) -> Option<&'a [AccountSetId]>,
) -> Option<bool> {
    let mut per_account: HashMap<AccountId, Vec<AccountSetId>> = HashMap::new();
    for membership in proposed.iter().chain(existing) {
        per_account
            .entry(membership.account_id)
            .or_default()
            .push(membership.account_set_id);
    }

    for seeds in per_account.into_values() {
        let mut path_counts: HashMap<AccountSetId, u32> = HashMap::new();
        let mut queue: VecDeque<AccountSetId> = seeds.into();
        while let Some(account_set_id) = queue.pop_front() {
            let parents = parents_of(&account_set_id)?;
            let count = path_counts.entry(account_set_id).or_default();
            // Returns as soon as a count reaches 2.
            *count = count.saturating_add(1);
            if *count > 1 {
                return Some(true);
            }
            queue.extend(parents);
        }
    }
    Some(false)
}

struct SetDag {
    adjacency: HashMap<AccountSetId, Vec<AccountSetId>>,
    indegree: HashMap<AccountSetId, usize>,
}

struct Traversal {
    order: Vec<AccountSetId>,
    depths: HashMap<AccountSetId, i32>,
}

impl Traversal {
    fn max_depth(&self) -> i32 {
        self.depths.values().copied().max().unwrap_or(0)
    }
}

impl SetDag {
    fn new<'a>(edges: impl IntoIterator<Item = &'a SetMembership>) -> Self {
        let mut adjacency: HashMap<AccountSetId, Vec<AccountSetId>> = HashMap::new();
        let mut indegree: HashMap<AccountSetId, usize> = HashMap::new();
        for edge in edges {
            adjacency
                .entry(edge.account_set_id)
                .or_default()
                .push(edge.member_account_set_id);
            // An indegree is at most the number of edges, the length of a
            // slice, so the addition never saturates.
            let degree = indegree.entry(edge.member_account_set_id).or_default();
            *degree = degree.saturating_add(1);
            indegree.entry(edge.account_set_id).or_default();
        }
        Self {
            adjacency,
            indegree,
        }
    }

    fn add_isolated(&mut self, account_set_id: AccountSetId) {
        self.indegree.entry(account_set_id).or_default();
    }

    fn node_count(&self) -> usize {
        self.indegree.len()
    }

    fn children(&self, account_set_id: &AccountSetId) -> &[AccountSetId] {
        self.adjacency
            .get(account_set_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn try_traverse(&self) -> Result<Traversal, Fatal> {
        // Cloned because the walk consumes indegrees and `&self` may be
        // traversed more than once; O(V), dominated by the O(V + E) walk.
        let mut remaining = self.indegree.clone();
        let mut queue: VecDeque<AccountSetId> = remaining
            .iter()
            .filter_map(|(id, degree)| (*degree == 0).then_some(*id))
            .collect();
        let mut order = Vec::with_capacity(remaining.len());
        let mut depths: HashMap<AccountSetId, i32> = HashMap::new();

        while let Some(account_set_id) = queue.pop_front() {
            order.push(account_set_id);
            let parent_depth = *depths.get(&account_set_id).unwrap_or(&0);
            // A saturated depth still exceeds every limit.
            let child_depth = parent_depth.saturating_add(1);
            for child in self.children(&account_set_id) {
                depths
                    .entry(*child)
                    .and_modify(|depth| *depth = (*depth).max(child_depth))
                    .or_insert(child_depth);
                // Every child has an indegree, and it counts this edge.
                let Some(degree) = remaining
                    .get_mut(child)
                    .and_then(|degree| Some((degree.checked_sub(1)?, degree)))
                    .map(|(decremented, degree)| {
                        *degree = decremented;
                        decremented
                    })
                else {
                    return Err(Fatal::new(FatalKind::Invariant)
                        .with_context("an account-set graph edge is missing from its indegree"));
                };
                if degree == 0 {
                    queue.push_back(*child);
                }
            }
        }
        Ok(Traversal { order, depths })
    }

    fn has_path(&self, from: AccountSetId, to: AccountSetId) -> bool {
        let mut pending = vec![from];
        let mut visited = HashSet::new();
        while let Some(current) = pending.pop() {
            if current == to {
                return true;
            }
            if visited.insert(current) {
                pending.extend(self.children(&current));
            }
        }
        false
    }
}

/// Oracle copy of `graph_validation::validate_set_memberships`, reduced to
/// its [`GraphVerdict`].
pub(super) fn validate_set_memberships(
    existing_edges: &[SetMembership],
    proposed_edges: &[SetMembership],
    account_members: &[AccountMembership],
) -> GraphVerdict {
    GraphVerdict::of(&validate_set_memberships_result(
        existing_edges,
        proposed_edges,
        account_members,
    ))
}

fn validate_set_memberships_result(
    existing_edges: &[SetMembership],
    proposed_edges: &[SetMembership],
    account_members: &[AccountMembership],
) -> Result<(), Fail<AddSetMembersRejection, lanes!(Fatal)>> {
    let mut dag = SetDag::new(existing_edges.iter().chain(proposed_edges));
    for membership in account_members {
        dag.add_isolated(membership.account_set_id);
    }
    let traversal = dag.try_traverse()?;

    if traversal.order.len() != dag.node_count() {
        // Only a cycle involving the proposed input can be corrected by
        // this caller. An unrelated cycle in committed state is a fault.
        let Some(edge) = proposed_edges
            .iter()
            .find(|edge| {
                edge.account_set_id == edge.member_account_set_id
                    || dag.has_path(edge.member_account_set_id, edge.account_set_id)
            })
            .copied()
        else {
            return Err(Fatal::new(FatalKind::CorruptState)
                .with_context("cycle in the stored account-set graph")
                .into());
        };
        return Err(AddSetMembersRejection::MembershipCycleDetected {
            account_set_id: edge.account_set_id,
            member_account_set_id: edge.member_account_set_id,
        }
        .into());
    }

    // In topological order, every parent's ancestor set is complete before
    // its contribution reaches a child. An overlap means the child has two
    // paths to the same ancestor. Hash-set union caps work at O(V^2) in the
    // worst case instead of enumerating exponentially many paths.
    let mut ancestors: HashMap<AccountSetId, HashSet<AccountSetId>> = HashMap::new();
    for account_set_id in &traversal.order {
        let mut contribution = ancestors.get(account_set_id).cloned().unwrap_or_default();
        contribution.insert(*account_set_id);

        for child in dag.children(account_set_id) {
            let child_ancestors = ancestors.entry(*child).or_default();
            if !child_ancestors.is_disjoint(&contribution) {
                return Err(MemberAlreadyAdded.into());
            }
            child_ancestors.extend(contribution.iter().copied());
        }
    }

    // Every containment an account gains, direct or inherited, must be
    // reached exactly once. `AccountMembership` is the natural set element:
    // a repeated insert *is* a duplicate containment path.
    let mut account_paths = HashSet::new();
    for membership in account_members {
        if !account_paths.insert(*membership) {
            return Err(MemberAlreadyAdded.into());
        }
        if let Some(containers) = ancestors.get(&membership.account_set_id) {
            for container in containers {
                if !account_paths.insert(AccountMembership {
                    account_set_id: *container,
                    account_id: membership.account_id,
                }) {
                    return Err(MemberAlreadyAdded.into());
                }
            }
        }
    }

    if traversal.max_depth() > ORACLE_MAX_MEMBERSHIP_DEPTH {
        // Only a proposed edge can be corrected by this caller. A stored
        // graph that is too deep on its own is a fault.
        let Some((edge, depth)) = first_depth_overflow(existing_edges, proposed_edges)? else {
            return Err(Fatal::new(FatalKind::CorruptState)
                .with_context("the stored account-set graph exceeds the membership depth")
                .into());
        };
        return Err(AddSetMembersRejection::MembershipDepthExceeded {
            account_set_id: edge.account_set_id,
            member_account_set_id: edge.member_account_set_id,
            depth,
            max: ORACLE_MAX_MEMBERSHIP_DEPTH,
        }
        .into());
    }

    Ok(())
}

fn first_depth_overflow(
    existing_edges: &[SetMembership],
    proposed_edges: &[SetMembership],
) -> Result<Option<(SetMembership, i32)>, Fatal> {
    let prefix_depth = |take: usize| {
        let prefix = proposed_edges.get(..take).unwrap_or(proposed_edges);
        SetDag::new(existing_edges.iter().chain(prefix))
            .try_traverse()
            .map(|traversal| traversal.max_depth())
    };
    if prefix_depth(0)? > ORACLE_MAX_MEMBERSHIP_DEPTH {
        return Ok(None);
    }
    // The least `take` in `1..=len` whose prefix is too deep: the prefix of
    // 0 is not, and the prefix of `len` is.
    let mut low: usize = 1;
    let mut high = proposed_edges.len();
    while low < high {
        let middle = low.midpoint(high);
        if prefix_depth(middle)? > ORACLE_MAX_MEMBERSHIP_DEPTH {
            high = middle;
        } else {
            low = middle.saturating_add(1);
        }
    }
    let Some(edge) = proposed_edges.get(low.saturating_sub(1)) else {
        return Ok(None);
    };
    Ok(Some((*edge, prefix_depth(low)?)))
}

/// Plain stand-in for the cache's `SetMeta`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct OracleSetMeta {
    pub journal_id: JournalId,
    pub eventually_consistent: bool,
}

/// Plain stand-in for the cache's `GraphSnapshot` (without the epoch, which
/// none of the pure functions read).
#[derive(Debug, Clone, Default)]
pub(super) struct OracleSnapshot {
    /// member set -> direct parent sets (upward edges).
    pub parents: HashMap<AccountSetId, Vec<AccountSetId>>,
    /// parent set -> direct member sets (downward edges).
    pub children: HashMap<AccountSetId, Vec<AccountSetId>>,
    /// Every set known to the snapshot.
    pub meta: HashMap<AccountSetId, OracleSetMeta>,
}

/// Plain stand-in for the cache's `Overlay`.
#[derive(Debug, Clone, Default)]
pub(super) struct OracleOverlay {
    pub parents: HashMap<AccountSetId, Vec<AccountSetId>>,
    pub meta: HashMap<AccountSetId, OracleSetMeta>,
}

/// Plain stand-in for the cache's `Expansion`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OracleExpansion {
    pub mappings: HashMap<AccountId, Vec<AccountSetId>>,
    pub non_ec: HashMap<AccountId, Vec<AccountSetId>>,
}

/// What [`expand`] returns: the mappings and the sorted, deduped lock list.
pub(super) type OracleExpanded<'c> = (
    HashMap<AccountId, Vec<AccountSetId>>,
    (Vec<AccountSetId>, Vec<&'c str>),
);

impl OracleSnapshot {
    /// Oracle copy of `GraphSnapshot::edges_connected_to`.
    pub(super) fn edges_connected_to(&self, members: &[SetMembership]) -> Vec<SetMembership> {
        let mut pending: Vec<_> = members
            .iter()
            .flat_map(|edge| [edge.account_set_id, edge.member_account_set_id])
            .collect();
        let mut visited = HashSet::new();
        let mut edges = HashSet::new();
        while let Some(account_set_id) = pending.pop() {
            if !visited.insert(account_set_id) {
                continue;
            }
            for parent_id in self.parents.get(&account_set_id).into_iter().flatten() {
                edges.insert(SetMembership {
                    account_set_id: *parent_id,
                    member_account_set_id: account_set_id,
                });
                pending.push(*parent_id);
            }
            for member_id in self.children.get(&account_set_id).into_iter().flatten() {
                edges.insert(SetMembership {
                    account_set_id,
                    member_account_set_id: *member_id,
                });
                pending.push(*member_id);
            }
        }
        edges.into_iter().collect()
    }
}

/// Oracle copy of `SetGraphCache::expand`.
pub(super) fn expand<'c>(
    snapshot: &OracleSnapshot,
    overlay: Option<&OracleOverlay>,
    journal_id: JournalId,
    seeds: &[AccountMembership],
    (entry_account_ids, entry_currencies): &(Vec<AccountId>, Vec<&'c str>),
) -> Option<OracleExpanded<'c>> {
    let OracleExpansion { mappings, non_ec } =
        expand_mappings(snapshot, overlay, journal_id, seeds)?;

    let mut lock_pairs: Vec<(AccountSetId, &str)> = entry_account_ids
        .iter()
        .zip(entry_currencies.iter())
        .flat_map(|(account_id, currency)| {
            non_ec
                .get(account_id)
                .into_iter()
                .flatten()
                .map(move |set_id| (*set_id, *currency))
        })
        .collect();
    lock_pairs.sort_unstable();
    lock_pairs.dedup();

    Some((mappings, lock_pairs.into_iter().unzip()))
}

/// Oracle copy of `SetGraphCache::expand_mappings`.
pub(super) fn expand_mappings(
    snapshot: &OracleSnapshot,
    overlay: Option<&OracleOverlay>,
    journal_id: JournalId,
    seeds: &[AccountMembership],
) -> Option<OracleExpansion> {
    let meta_of = |set_id: &AccountSetId| -> Option<OracleSetMeta> {
        snapshot
            .meta
            .get(set_id)
            .or_else(|| overlay.and_then(|o| o.meta.get(set_id)))
            .copied()
    };
    let parents_of = |set_id: &AccountSetId| -> &[AccountSetId] {
        snapshot
            .parents
            .get(set_id)
            .or_else(|| overlay.and_then(|o| o.parents.get(set_id)))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    };

    let mut per_account: HashMap<AccountId, Vec<AccountSetId>> = HashMap::new();
    for seed in seeds {
        per_account
            .entry(seed.account_id)
            .or_default()
            .push(seed.account_set_id);
    }

    let mut mappings = HashMap::new();
    let mut non_ec: HashMap<AccountId, Vec<AccountSetId>> = HashMap::new();
    for (account_id, seed_sets) in per_account {
        let mut visited: HashSet<AccountSetId> = HashSet::new();
        let mut queue: VecDeque<AccountSetId> = seed_sets.into();
        let mut ancestors = Vec::new();
        let mut non_ec_ancestors = Vec::new();
        while let Some(set_id) = queue.pop_front() {
            if !visited.insert(set_id) {
                continue;
            }
            let meta = meta_of(&set_id)?;
            if meta.journal_id == journal_id {
                ancestors.push(set_id);
                if !meta.eventually_consistent {
                    non_ec_ancestors.push(set_id);
                }
            }
            queue.extend(parents_of(&set_id));
        }
        if !non_ec_ancestors.is_empty() {
            non_ec.insert(account_id, non_ec_ancestors);
        }
        if !ancestors.is_empty() {
            mappings.insert(account_id, ancestors);
        }
    }

    Some(OracleExpansion { mappings, non_ec })
}
