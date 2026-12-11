use super::*;

const MAX: usize = 16;

fn edge(container: u32, member: u32) -> SetEdge<u32> {
    SetEdge { container, member }
}

fn account(container: u32, account: u64) -> AccountEdge<u32, u64> {
    AccountEdge { container, account }
}

fn chain(nodes: u32) -> Vec<SetEdge<u32>> {
    (1..nodes).map(|n| edge(n, n + 1)).collect()
}

fn check(
    existing: &[SetEdge<u32>],
    proposed: &[SetEdge<u32>],
    accounts: &[AccountEdge<u32, u64>],
) -> Result<(), MembershipRejection> {
    check_set_memberships(existing, proposed, accounts, MAX)
}

#[test]
fn accepts_a_tree() {
    let existing = [edge(1, 2), edge(1, 3)];
    let proposed = [edge(2, 4), edge(3, 5)];
    let accounts = [account(4, 100), account(5, 300), account(1, 200)];
    assert_eq!(check(&existing, &proposed, &accounts), Ok(()));
    assert_eq!(check(&[], &[], &[]), Ok(()));
}

#[test]
fn rejects_the_first_proposed_edge_on_a_cycle() {
    let existing = [edge(1, 2), edge(2, 3)];
    assert_eq!(
        check(&existing, &[edge(4, 5), edge(3, 1)], &[]),
        Err(MembershipRejection::Cycle { proposed: 1 })
    );
    assert_eq!(
        check(&[], &[edge(7, 7)], &[]),
        Err(MembershipRejection::Cycle { proposed: 0 })
    );
}

#[test]
fn a_cycle_no_proposed_edge_is_on_is_stored() {
    let existing = [edge(1, 2), edge(2, 1)];
    assert_eq!(
        check(&existing, &[edge(8, 9)], &[]),
        Err(MembershipRejection::StoredCycle)
    );
}

#[test]
fn rejects_two_paths_between_sets() {
    let existing = [edge(1, 2), edge(2, 3)];
    assert_eq!(
        check(&existing, &[edge(1, 3)], &[]),
        Err(MembershipRejection::DuplicatePath)
    );
    assert_eq!(
        check(&[edge(1, 2)], &[edge(1, 2)], &[]),
        Err(MembershipRejection::DuplicatePath)
    );
}

#[test]
fn rejects_an_account_reachable_twice() {
    let existing = [edge(1, 2), edge(1, 3)];
    let accounts = [account(2, 100), account(3, 100)];
    assert_eq!(
        check(&existing, &[], &accounts),
        Err(MembershipRejection::DuplicatePath)
    );
    assert_eq!(
        check(&[], &[], &[account(1, 100), account(1, 100)]),
        Err(MembershipRejection::DuplicatePath)
    );
}

#[test]
fn attributes_the_depth_to_the_first_edge_that_exceeds_it() {
    // 17 nodes: depth 16, allowed. 18 nodes: depth 17.
    assert_eq!(check(&[], &chain(17), &[]), Ok(()));
    assert_eq!(
        check(&[], &chain(18), &[]),
        Err(MembershipRejection::DepthExceeded {
            proposed: 16,
            depth: 17
        })
    );
    // The stored chain has depth 15; the second proposed edge makes it 17.
    assert_eq!(
        check(&chain(16), &[edge(16, 17), edge(17, 18)], &[]),
        Err(MembershipRejection::DepthExceeded {
            proposed: 1,
            depth: 17
        })
    );
}

#[test]
fn a_stored_graph_that_is_too_deep_is_reported_as_stored() {
    for proposed in [vec![], vec![edge(100, 101)]] {
        assert_eq!(
            check(&chain(18), &proposed, &[]),
            Err(MembershipRejection::StoredDepthExceeded { depth: 17 })
        );
    }
}

fn node(id: u32, group: u8, lazy: bool, parent: Option<u32>) -> SetNode<u32, u8> {
    SetNode {
        id,
        meta: SetMeta { group, lazy },
        parent,
    }
}

/// `3 (group 1, lazy)` in `2 (group 2)` in `1 (group 1)`.
fn stored() -> SetGraph<u32, u8> {
    SetGraph::from_nodes(&[
        node(1, 1, false, None),
        node(2, 2, false, Some(1)),
        node(3, 1, true, Some(2)),
    ])
}

fn view(base: &SetGraph<u32, u8>) -> GraphView<'_, u32, u8> {
    GraphView {
        base,
        overlay: None,
    }
}

#[test]
fn a_graph_indexes_its_edges_both_ways() {
    let graph = stored();
    assert_eq!(graph.len(), 3);
    assert_eq!(graph.parents(&3), &[2]);
    assert_eq!(graph.children(&1), &[2]);
    assert!(graph.parents(&1).is_empty());
    assert!(graph.meta(&9).is_none());
}

#[test]
fn connected_edges_cover_the_component_once() {
    let graph = SetGraph::from_nodes(&[
        node(1, 1, false, None),
        node(2, 1, false, Some(1)),
        node(3, 1, false, Some(1)),
        node(10, 1, false, None),
        node(11, 1, false, Some(10)),
    ]);
    let mut edges: Vec<_> = graph
        .edges_connected_to(&[edge(3, 99)])
        .into_iter()
        .map(|edge| (edge.container, edge.member))
        .collect();
    edges.sort_unstable();
    assert_eq!(edges, vec![(1, 2), (1, 3)]);
    assert!(graph.edges_connected_to(&[edge(98, 99)]).is_empty());
}

#[test]
fn expansion_walks_through_other_groups_and_keeps_the_requested_one() {
    let graph = stored();
    let expansion = expand_ancestors(&[account(3, 100)], view(&graph), &1).unwrap();
    assert_eq!(expansion.kept.get(&100), Some(&vec![3, 1]));
    assert_eq!(expansion.strict.get(&100), Some(&vec![1]));

    let other = expand_ancestors(&[account(3, 100)], view(&graph), &7).unwrap();
    assert!(other.kept.is_empty() && other.strict.is_empty());
}

#[test]
fn expansion_is_unknown_when_a_set_on_the_way_is() {
    let graph = stored();
    assert!(expand_ancestors(&[account(9, 100)], view(&graph), &1).is_none());

    let overlay = SetGraph::from_nodes(&[node(9, 1, false, Some(3))]);
    let with_overlay = GraphView {
        base: &graph,
        overlay: Some(&overlay),
    };
    let expansion = expand_ancestors(&[account(9, 100)], with_overlay, &1).unwrap();
    assert_eq!(expansion.kept.get(&100), Some(&vec![9, 3, 1]));
}

#[test]
fn duplicate_account_paths_are_found_walking_up() {
    let graph = stored();
    assert_eq!(
        has_duplicate_account_paths(&[account(3, 100)], &[account(1, 200)], view(&graph)),
        Some(false)
    );
    assert_eq!(
        has_duplicate_account_paths(&[account(3, 100)], &[account(1, 100)], view(&graph)),
        Some(true)
    );
    assert_eq!(
        has_duplicate_account_paths(&[account(9, 100)], &[], view(&graph)),
        None
    );
}

#[test]
fn lock_pairs_are_sorted_and_distinct() {
    let graph = stored();
    let expansion =
        expand_ancestors(&[account(3, 100), account(1, 200)], view(&graph), &1).unwrap();
    let pairs = lock_pairs(
        &expansion.strict,
        &[200, 100, 100, 300],
        &["USD", "EUR", "EUR", "BTC"],
    );
    assert_eq!(pairs, vec![(1, "EUR"), (1, "USD")]);
}
