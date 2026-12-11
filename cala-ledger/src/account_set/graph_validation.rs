use cala_core::graph::{check_set_memberships, AccountEdge, MembershipRejection, SetEdge};
use es_entity::errlanes::{lanes, Fail, Fatal, FatalKind};
#[cfg(test)]
use std::collections::{HashMap, HashSet};

use crate::primitives::{AccountId, AccountSetId};

use super::error::AddSetMembersRejection;

/// Maximum depth (in set->set edges) of any root-to-leaf membership
/// chain. Rejecting edges past this bound keeps the read-time ancestor
/// walk cheap and terminating. Real hierarchies are <=10 deep; 16 leaves
/// headroom.
const MAX_MEMBERSHIP_DEPTH: usize = 16;

/// A directed hierarchy edge: `member_account_set_id` is a direct member of
/// `account_set_id`.
///
/// Both ends are `AccountSetId`, so a bare pair offers no protection against
/// transposing container and member — a swap type-checks and silently inverts
/// the graph. Naming the ends makes the direction explicit at every call site.
/// The field names mirror the `cala_account_set_member_account_sets` columns
/// and the outbox payload, so one vocabulary carries from SQL through the cache
/// into this validator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct SetMembership {
    pub account_set_id: AccountSetId,
    pub member_account_set_id: AccountSetId,
}

impl From<(AccountSetId, AccountSetId)> for SetMembership {
    fn from((account_set_id, member_account_set_id): (AccountSetId, AccountSetId)) -> Self {
        Self {
            account_set_id,
            member_account_set_id,
        }
    }
}

impl From<SetMembership> for SetEdge<AccountSetId> {
    fn from(membership: SetMembership) -> Self {
        Self {
            container: membership.account_set_id,
            member: membership.member_account_set_id,
        }
    }
}

impl From<SetEdge<AccountSetId>> for SetMembership {
    fn from(edge: SetEdge<AccountSetId>) -> Self {
        Self {
            account_set_id: edge.container,
            member_account_set_id: edge.member,
        }
    }
}

/// An account's direct membership in a set.
///
/// This replaces the two transposed pair shapes the module previously carried
/// for one concept — `(set, account)` for proposed members and account-member
/// rows, `(account, set)` for probed seeds. A single orientation means code
/// that consumes both sources (the path walk below) can no longer read one of
/// them backwards. Only the canonical `(set, account)` `From` is provided, so
/// the transposed order cannot be converted in by accident.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct AccountMembership {
    pub account_set_id: AccountSetId,
    pub account_id: AccountId,
}

impl From<(AccountSetId, AccountId)> for AccountMembership {
    fn from((account_set_id, account_id): (AccountSetId, AccountId)) -> Self {
        Self {
            account_set_id,
            account_id,
        }
    }
}

impl From<AccountMembership> for AccountEdge<AccountSetId, AccountId> {
    fn from(membership: AccountMembership) -> Self {
        Self {
            container: membership.account_set_id,
            account: membership.account_id,
        }
    }
}

/// The memberships as the edges `cala_core::graph` takes.
pub(super) fn set_edges(memberships: &[SetMembership]) -> Vec<SetEdge<AccountSetId>> {
    memberships.iter().copied().map(SetEdge::from).collect()
}

/// The memberships as the edges `cala_core::graph` takes.
pub(super) fn account_edges(
    memberships: &[AccountMembership],
) -> Vec<AccountEdge<AccountSetId, AccountId>> {
    memberships.iter().copied().map(AccountEdge::from).collect()
}

/// `cala_core::graph::has_duplicate_account_paths` over a graph given as a
/// lookup, for the tests: `None` for a set the graph does not know,
/// `Some(&[])` for a known root, and `Some(parents)` otherwise. The sets
/// reachable from the memberships are collected into a `SetGraph` first.
#[cfg(test)]
pub(super) fn has_duplicate_account_membership_paths<'a>(
    proposed: &[AccountMembership],
    existing: &[AccountMembership],
    parents_of: impl Fn(&AccountSetId) -> Option<&'a [AccountSetId]>,
) -> Option<bool> {
    use cala_core::graph::{GraphView, SetGraph, SetMeta, SetNode};

    let meta = SetMeta {
        group: (),
        lazy: false,
    };
    let mut pending: Vec<AccountSetId> = proposed
        .iter()
        .chain(existing)
        .map(|membership| membership.account_set_id)
        .collect();
    let mut visited = HashSet::new();
    let mut nodes = Vec::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        let Some(parents) = parents_of(&id) else {
            continue;
        };
        if parents.is_empty() {
            nodes.push(SetNode {
                id,
                meta,
                parent: None,
            });
        }
        for parent in parents {
            nodes.push(SetNode {
                id,
                meta,
                parent: Some(*parent),
            });
            pending.push(*parent);
        }
    }
    let graph = SetGraph::from_nodes(&nodes);
    cala_core::graph::has_duplicate_account_paths(
        &account_edges(proposed),
        &account_edges(existing),
        GraphView {
            base: &graph,
            overlay: None,
        },
    )
}

/// Check the combined existing-plus-proposed set graph, with the accounts
/// its sets hold directly: no cycle, no set or account contained along two
/// paths, bounded depth.
///
/// Only a proposed edge can be corrected by the caller, so a cycle or an
/// excess depth is a rejection naming the first proposed edge responsible.
/// A stored graph that is cyclic or too deep on its own is a fault.
pub(super) fn validate_set_memberships(
    existing_edges: &[SetMembership],
    proposed_edges: &[SetMembership],
    account_members: &[AccountMembership],
) -> Result<(), Fail<AddSetMembersRejection, lanes!(Fatal)>> {
    let Err(rejection) = check_set_memberships(
        &set_edges(existing_edges),
        &set_edges(proposed_edges),
        &account_edges(account_members),
        MAX_MEMBERSHIP_DEPTH,
    ) else {
        return Ok(());
    };
    Err(match rejection {
        MembershipRejection::Cycle { proposed } => {
            let edge = proposed_edge(proposed_edges, proposed)?;
            AddSetMembersRejection::MembershipCycleDetected {
                account_set_id: edge.account_set_id,
                member_account_set_id: edge.member_account_set_id,
            }
            .into()
        }
        MembershipRejection::DuplicatePath => super::error::MemberAlreadyAdded.into(),
        MembershipRejection::DepthExceeded { proposed, depth } => {
            let edge = proposed_edge(proposed_edges, proposed)?;
            AddSetMembersRejection::MembershipDepthExceeded {
                account_set_id: edge.account_set_id,
                member_account_set_id: edge.member_account_set_id,
                depth: reported_depth(depth)?,
                max: reported_depth(MAX_MEMBERSHIP_DEPTH)?,
            }
            .into()
        }
        MembershipRejection::StoredCycle => Fatal::new(FatalKind::CorruptState)
            .with_context("cycle in the stored account-set graph")
            .into(),
        MembershipRejection::StoredDepthExceeded { .. } => Fatal::new(FatalKind::CorruptState)
            .with_context("the stored account-set graph exceeds the membership depth")
            .into(),
    })
}

/// The proposed edge a rejection attributes itself to.
fn proposed_edge(proposed_edges: &[SetMembership], index: usize) -> Result<SetMembership, Fatal> {
    proposed_edges.get(index).copied().ok_or_else(|| {
        Fatal::new(FatalKind::Invariant)
            .with_context("an account-set graph rejection names no proposed membership")
    })
}

/// A depth as the rejection carries it.
fn reported_depth(depth: usize) -> Result<i32, Fatal> {
    i32::try_from(depth).map_err(|_| {
        Fatal::new(FatalKind::Invariant)
            .with_context("an account-set graph depth exceeds the reported range")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_ids<const N: usize>() -> [AccountSetId; N] {
        std::array::from_fn(|_| AccountSetId::new())
    }

    fn edge(account_set_id: AccountSetId, member_account_set_id: AccountSetId) -> SetMembership {
        SetMembership {
            account_set_id,
            member_account_set_id,
        }
    }

    fn member(account_set_id: AccountSetId, account_id: AccountId) -> AccountMembership {
        AccountMembership {
            account_set_id,
            account_id,
        }
    }

    #[test]
    fn account_paths_accept_distinct_ancestors() {
        let [left, right] = set_ids();
        let account_id = AccountId::new();
        let known = HashSet::from([left, right]);
        let parents: HashMap<AccountSetId, Vec<AccountSetId>> = HashMap::new();

        assert_eq!(
            has_duplicate_account_membership_paths(
                &[member(left, account_id), member(right, account_id)],
                &[],
                |account_set_id| known.contains(account_set_id).then(|| parents
                    .get(account_set_id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[])),
            ),
            Some(false)
        );
    }

    #[test]
    fn account_paths_reject_a_shared_ancestor() {
        let [root, left, right] = set_ids();
        let account_id = AccountId::new();
        let known = HashSet::from([root, left, right]);
        let parents = HashMap::from([(left, vec![root]), (right, vec![root])]);

        assert_eq!(
            has_duplicate_account_membership_paths(
                &[member(left, account_id), member(right, account_id)],
                &[],
                |account_set_id| known.contains(account_set_id).then(|| parents
                    .get(account_set_id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[])),
            ),
            Some(true)
        );
    }

    #[test]
    fn account_paths_defer_an_unknown_set() {
        let [unknown] = set_ids();

        assert_eq!(
            has_duplicate_account_membership_paths(
                &[member(unknown, AccountId::new())],
                &[],
                |_| None,
            ),
            None
        );
    }

    #[test]
    fn set_paths_accept_a_valid_combined_tree() {
        let [root, branch, existing_leaf, proposed_leaf] = set_ids();
        let existing = [edge(root, branch), edge(branch, existing_leaf)];
        let proposed = [edge(branch, proposed_leaf)];

        assert!(validate_set_memberships(&existing, &proposed, &[]).is_ok());
    }

    #[test]
    fn set_paths_reject_a_cycle_created_within_the_batch() {
        let [a, b, c] = set_ids();
        let proposed = [edge(a, b), edge(b, c), edge(c, a)];

        assert!(matches!(
            validate_set_memberships(&[], &proposed, &[]),
            Err(Fail::Rejected(
                AddSetMembersRejection::MembershipCycleDetected { .. }
            ))
        ));
    }

    #[test]
    fn stored_cycles_are_faults_instead_of_rejecting_unrelated_input() {
        let [a, b, c, d] = set_ids();
        let existing = [edge(a, b), edge(b, a)];
        for proposed in [vec![], vec![edge(c, d)]] {
            assert!(matches!(
                validate_set_memberships(&existing, &proposed, &[]),
                Err(Fail::Fatal(fatal)) if fatal.kind == es_entity::errlanes::FatalKind::CorruptState
            ));
        }
    }

    #[test]
    fn set_paths_reject_a_duplicate_existing_and_proposed_path() {
        let [root, branch, leaf] = set_ids();
        let existing = [edge(root, branch), edge(branch, leaf)];
        let proposed = [edge(root, leaf)];

        assert!(matches!(
            validate_set_memberships(&existing, &proposed, &[]),
            Err(Fail::Rejected(AddSetMembersRejection::MemberAlreadyAdded(
                _
            )))
        ));
    }

    #[test]
    fn set_paths_reject_an_account_reachable_twice() {
        let [root, left, right] = set_ids();
        let account_id = AccountId::new();
        let existing = [edge(root, left), edge(root, right)];
        let account_members = [member(left, account_id), member(right, account_id)];

        assert!(matches!(
            validate_set_memberships(&existing, &[], &account_members),
            Err(Fail::Rejected(AddSetMembersRejection::MemberAlreadyAdded(
                _
            )))
        ));
    }

    #[test]
    fn set_paths_attribute_the_first_depth_overflow() {
        let sets: [AccountSetId; 18] = set_ids();
        let proposed: Vec<_> = sets.windows(2).map(|pair| edge(pair[0], pair[1])).collect();

        assert!(matches!(
            validate_set_memberships(&[], &proposed, &[]),
            Err(Fail::Rejected(AddSetMembersRejection::MembershipDepthExceeded {
                account_set_id,
                member_account_set_id,
                depth: 17,
                max: 16,
            })) if account_set_id == sets[16] && member_account_set_id == sets[17]
        ));
    }

    #[test]
    fn a_stored_graph_that_is_too_deep_is_a_fault() {
        let sets: [AccountSetId; 18] = set_ids();
        let existing: Vec<_> = sets.windows(2).map(|pair| edge(pair[0], pair[1])).collect();
        let [other, another] = set_ids();

        for proposed in [vec![], vec![edge(other, another)]] {
            assert!(matches!(
                validate_set_memberships(&existing, &proposed, &[]),
                Err(Fail::Fatal(_))
            ));
        }
    }
}
