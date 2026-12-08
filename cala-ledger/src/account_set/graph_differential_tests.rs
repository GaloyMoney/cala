//! Differential tests: the production account-set graph functions against
//! `graph_oracle`, the implementation as it was before the proved one.
//!
//! Five functions are compared on generated graphs (trees and forests, DAGs
//! with diamonds, graphs with cycles and self-loops, chains around the depth
//! bound, duplicate edges, unknown sets, accounts reachable twice):
//!
//! * `validate_set_memberships`: the verdicts must be equal;
//! * `has_duplicate_account_membership_paths`: the answers must be equal,
//!   except when one account's walk meets an unknown set and another account's
//!   walk meets a duplicate, where the answer depends on hash order and either
//!   `None` or `Some(true)` is accepted;
//! * `edges_connected_to`: equal as sorted sets (the order is hash order);
//! * `expand_mappings` and `expand`: equal, including the order of each
//!   account's ancestors (breadth-first from the seeds, in seed order).
//!
//! The generators are deterministic (seeded `StdRng`), need no database, and
//! each random test asserts that it reached every outcome it is meant to.

use rand::{rngs::StdRng, seq::SliceRandom, RngExt, SeedableRng};

use std::collections::{HashMap, HashSet};

use crate::primitives::{AccountId, AccountSetId, JournalId};

use super::{
    graph_cache::pure::{ProductionOverlay, ProductionSnapshot},
    graph_oracle::{self, GraphVerdict, OracleOverlay, OracleSetMeta, OracleSnapshot},
    graph_validation::{self, AccountMembership, SetMembership},
};

const CASES: u64 = 3000;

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

fn sets(count: usize) -> Vec<AccountSetId> {
    (0..count).map(|_| AccountSetId::new()).collect()
}

fn accounts(count: usize) -> Vec<AccountId> {
    (0..count).map(|_| AccountId::new()).collect()
}

fn chain(sets: &[AccountSetId]) -> Vec<SetMembership> {
    sets.windows(2).map(|pair| edge(pair[0], pair[1])).collect()
}

fn pick<T: Copy>(rng: &mut StdRng, items: &[T]) -> T {
    items[rng.random_range(0..items.len())]
}

// ---------------------------------------------------------------------------
// Graph generators
// ---------------------------------------------------------------------------

/// The shapes the random tests draw from.
#[derive(Debug, Clone, Copy)]
enum Shape {
    /// Every set but the first hangs under one earlier set.
    Tree,
    /// As `Tree`, but some sets stay roots.
    Forest,
    /// Edges only from earlier to later sets: acyclic, with diamonds.
    Dag,
    /// Arbitrary edges: cycles and self-loops.
    Digraph,
    /// One chain of 15 to 18 edges, with a small tree beside it.
    DeepChain,
    /// A tree with some of its edges repeated.
    DuplicateEdges,
    /// A tree plus one self-loop.
    SelfLoop,
    /// A tree plus one edge back to an ancestor or across.
    ExtraEdge,
}

const SHAPES: [Shape; 8] = [
    Shape::Tree,
    Shape::Forest,
    Shape::Dag,
    Shape::Digraph,
    Shape::DeepChain,
    Shape::DuplicateEdges,
    Shape::SelfLoop,
    Shape::ExtraEdge,
];

fn tree(rng: &mut StdRng, sets: &[AccountSetId], root_chance: f64) -> Vec<SetMembership> {
    let mut edges = Vec::new();
    for index in 1..sets.len() {
        if !rng.random_bool(root_chance) {
            edges.push(edge(sets[rng.random_range(0..index)], sets[index]));
        }
    }
    edges
}

/// A generated set graph: the sets it is drawn over and its edges, in an
/// order that is sometimes shuffled.
fn random_graph(rng: &mut StdRng) -> (Vec<AccountSetId>, Vec<SetMembership>) {
    let shape = pick(rng, &SHAPES);
    let pool = sets(rng.random_range(1..=14));
    let mut all_sets = pool.clone();
    let mut edges = match shape {
        Shape::Tree => tree(rng, &pool, 0.0),
        Shape::Forest => tree(rng, &pool, 0.3),
        Shape::Dag => {
            let density = pick(rng, &[0.05, 0.15, 0.4]);
            let mut edges = Vec::new();
            for from in 0..pool.len() {
                for to in from + 1..pool.len() {
                    if rng.random_bool(density) {
                        edges.push(edge(pool[from], pool[to]));
                    }
                }
            }
            edges
        }
        Shape::Digraph => (0..rng.random_range(0..=pool.len() + 2))
            .map(|_| edge(pick(rng, &pool), pick(rng, &pool)))
            .collect(),
        Shape::DeepChain => {
            let links = sets(rng.random_range(16..=19));
            let mut edges = chain(&links);
            edges.extend(tree(rng, &pool, 0.2));
            if rng.random_bool(0.3) {
                // Hang the tree under some link, deepening it further.
                edges.push(edge(pick(rng, &links), pool[0]));
            }
            all_sets.extend(links);
            edges
        }
        Shape::DuplicateEdges => {
            let mut edges = tree(rng, &pool, 0.1);
            for _ in 0..rng.random_range(1..=3) {
                if !edges.is_empty() {
                    let repeated = pick(rng, &edges);
                    edges.push(repeated);
                }
            }
            edges
        }
        Shape::SelfLoop => {
            let mut edges = tree(rng, &pool, 0.1);
            let looped = pick(rng, &pool);
            edges.push(edge(looped, looped));
            edges
        }
        Shape::ExtraEdge => {
            let mut edges = tree(rng, &pool, 0.1);
            edges.push(edge(pick(rng, &pool), pick(rng, &pool)));
            edges
        }
    };
    if rng.random_bool(0.5) {
        edges.shuffle(rng);
    }
    (all_sets, edges)
}

/// Split edges into `(existing, proposed)`, keeping their order.
fn split(rng: &mut StdRng, edges: Vec<SetMembership>) -> (Vec<SetMembership>, Vec<SetMembership>) {
    match rng.random_range(0..5) {
        // Empty proposed: the stored graph alone.
        0 => (edges, Vec::new()),
        1 => (Vec::new(), edges),
        // The stored graph is a prefix: e.g. a stored chain that is too deep.
        2 => {
            let at = rng.random_range(0..=edges.len());
            let (existing, proposed) = edges.split_at(at);
            (existing.to_vec(), proposed.to_vec())
        }
        _ => {
            let stored_chance = pick(rng, &[0.2, 0.5, 0.8]);
            edges
                .into_iter()
                .partition(|_| rng.random_bool(stored_chance))
        }
    }
}

fn random_account_members(
    rng: &mut StdRng,
    sets: &[AccountSetId],
    accounts: &[AccountId],
) -> Vec<AccountMembership> {
    if rng.random_bool(0.35) {
        return Vec::new();
    }
    (0..rng.random_range(1..=5))
        .map(|_| {
            // Mostly sets of the graph, sometimes one no edge mentions.
            let set = if rng.random_bool(0.1) {
                AccountSetId::new()
            } else {
                pick(rng, sets)
            };
            member(set, pick(rng, accounts))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// validate_set_memberships
// ---------------------------------------------------------------------------

/// Run both implementations, require equal verdicts, return the verdict.
fn validate_both(
    existing: &[SetMembership],
    proposed: &[SetMembership],
    account_members: &[AccountMembership],
) -> GraphVerdict {
    let production = GraphVerdict::of(&graph_validation::validate_set_memberships(
        existing,
        proposed,
        account_members,
    ));
    let oracle = graph_oracle::validate_set_memberships(existing, proposed, account_members);
    assert_eq!(
        production, oracle,
        "validate_set_memberships differs\nexisting: {existing:?}\nproposed: {proposed:?}\naccount members: {account_members:?}"
    );
    oracle
}

#[test]
fn validate_agrees_on_random_graphs() {
    let mut seen_ok = 0;
    let mut seen_cycle = 0;
    let mut seen_duplicate = 0;
    let mut seen_depth = 0;
    let mut seen_fatal = 0;
    for seed in 0..CASES {
        let mut rng = StdRng::seed_from_u64(seed);
        let (sets, edges) = random_graph(&mut rng);
        let (existing, proposed) = split(&mut rng, edges);
        let accounts = accounts(rng.random_range(1..=3));
        let account_members = random_account_members(&mut rng, &sets, &accounts);

        match validate_both(&existing, &proposed, &account_members) {
            GraphVerdict::Ok => seen_ok += 1,
            GraphVerdict::Cycle { .. } => seen_cycle += 1,
            GraphVerdict::DuplicatePath => seen_duplicate += 1,
            GraphVerdict::DepthExceeded { .. } => seen_depth += 1,
            GraphVerdict::Fatal => seen_fatal += 1,
            GraphVerdict::OtherRejection => panic!("seed {seed}: not a graph verdict"),
        }
    }
    for (name, seen) in [
        ("ok", seen_ok),
        ("cycle", seen_cycle),
        ("duplicate path", seen_duplicate),
        ("depth exceeded", seen_depth),
        ("fatal", seen_fatal),
    ] {
        assert!(seen >= 20, "only {seen} cases reached the {name} verdict");
    }
}

#[test]
fn validate_agrees_on_nothing_at_all() {
    assert_eq!(validate_both(&[], &[], &[]), GraphVerdict::Ok);
    let lone = member(AccountSetId::new(), AccountId::new());
    assert_eq!(validate_both(&[], &[], &[lone]), GraphVerdict::Ok);
}

#[test]
fn validate_agrees_on_chains_around_the_depth_bound() {
    // A chain of `depth` edges, stored up to every split point.
    for depth in [15usize, 16, 17, 18] {
        let links = sets(depth + 1);
        let edges = chain(&links);
        for stored in 0..=depth {
            let (existing, proposed) = edges.split_at(stored);
            let verdict = validate_both(existing, proposed, &[]);
            let expected = if depth <= 16 {
                GraphVerdict::Ok
            } else if stored >= 17 {
                // The stored graph alone is too deep.
                GraphVerdict::Fatal
            } else {
                GraphVerdict::DepthExceeded {
                    edge: edges[16],
                    depth: 17,
                }
            };
            assert_eq!(verdict, expected, "depth {depth}, {stored} edges stored");
        }
    }
}

#[test]
fn validate_agrees_on_deep_chains_proposed_in_any_order() {
    for depth in [15usize, 16, 17, 18] {
        let edges = chain(&sets(depth + 1));
        for seed in 0..40 {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut shuffled = edges.clone();
            shuffled.shuffle(&mut rng);
            let stored = rng.random_range(0..=shuffled.len());
            let (existing, proposed) = shuffled.split_at(stored);
            let verdict = validate_both(existing, proposed, &[]);
            if depth <= 16 {
                assert_eq!(verdict, GraphVerdict::Ok);
            } else {
                assert!(
                    matches!(
                        verdict,
                        GraphVerdict::DepthExceeded { .. } | GraphVerdict::Fatal
                    ),
                    "depth {depth}: {verdict:?}"
                );
            }
        }
    }
}

#[test]
fn validate_agrees_on_a_stored_graph_that_is_too_deep() {
    for depth in [17usize, 18] {
        let existing = chain(&sets(depth + 1));
        let [other, another] = [AccountSetId::new(), AccountSetId::new()];
        for proposed in [vec![], vec![edge(other, another)]] {
            assert_eq!(
                validate_both(&existing, &proposed, &[]),
                GraphVerdict::Fatal
            );
        }
        // A proposed edge that deepens it further is still not responsible.
        let tail = existing[existing.len() - 1].member_account_set_id;
        assert_eq!(
            validate_both(&existing, &[edge(tail, other)], &[]),
            GraphVerdict::Fatal
        );
    }
}

/// Every way to split `edges` into stored and proposed, keeping their order.
fn every_split(edges: &[SetMembership]) -> Vec<(Vec<SetMembership>, Vec<SetMembership>)> {
    (0..1u32 << edges.len())
        .map(|mask| {
            let mut existing = Vec::new();
            let mut proposed = Vec::new();
            for (index, edge) in edges.iter().enumerate() {
                if (mask >> index) & 1 == 1 {
                    existing.push(*edge);
                } else {
                    proposed.push(*edge);
                }
            }
            (existing, proposed)
        })
        .collect()
}

#[test]
fn validate_agrees_on_diamonds() {
    let [root, left, right, leaf] = [(); 4].map(|_| AccountSetId::new());
    let diamond = [
        edge(root, left),
        edge(root, right),
        edge(left, leaf),
        edge(right, leaf),
    ];
    for (existing, proposed) in every_split(&diamond) {
        assert_eq!(
            validate_both(&existing, &proposed, &[]),
            GraphVerdict::DuplicatePath
        );
    }
    // A shortcut beside a longer path is a diamond too.
    let shortcut = [edge(root, left), edge(left, leaf), edge(root, leaf)];
    for (existing, proposed) in every_split(&shortcut) {
        assert_eq!(
            validate_both(&existing, &proposed, &[]),
            GraphVerdict::DuplicatePath
        );
    }
}

#[test]
fn validate_agrees_on_duplicate_edges() {
    let [root, branch, leaf] = [(); 3].map(|_| AccountSetId::new());
    let repeated = [
        edge(root, branch),
        edge(branch, leaf),
        edge(root, branch),
        edge(branch, leaf),
    ];
    for (existing, proposed) in every_split(&repeated) {
        assert_eq!(
            validate_both(&existing, &proposed, &[]),
            GraphVerdict::DuplicatePath
        );
    }
}

#[test]
fn validate_agrees_on_self_loops() {
    let [root, branch] = [(); 2].map(|_| AccountSetId::new());
    let looped = edge(branch, branch);

    assert_eq!(
        validate_both(&[edge(root, branch)], &[looped], &[]),
        GraphVerdict::Cycle { edge: looped }
    );
    assert_eq!(
        validate_both(&[], &[edge(root, branch), looped], &[]),
        GraphVerdict::Cycle { edge: looped }
    );
    // A stored self-loop is a fault, whatever is proposed beside it.
    assert_eq!(validate_both(&[looped], &[], &[]), GraphVerdict::Fatal);
    assert_eq!(
        validate_both(&[looped], &[edge(AccountSetId::new(), root)], &[]),
        GraphVerdict::Fatal
    );
}

#[test]
fn validate_agrees_on_cycles() {
    let [a, b, c, d] = [(); 4].map(|_| AccountSetId::new());
    let ring = [edge(a, b), edge(b, c), edge(c, a)];
    for (existing, proposed) in every_split(&ring) {
        let verdict = validate_both(&existing, &proposed, &[]);
        match proposed.first() {
            // Every edge of the ring closes it, so the first proposed one is named.
            Some(first) => assert_eq!(verdict, GraphVerdict::Cycle { edge: *first }),
            None => assert_eq!(verdict, GraphVerdict::Fatal),
        }
    }
    // An edge outside the stored ring is not responsible for it.
    assert_eq!(
        validate_both(&ring, &[edge(d, AccountSetId::new())], &[]),
        GraphVerdict::Fatal
    );
    // The first proposed edge *on* a cycle is named, not the first proposed edge.
    assert_eq!(
        validate_both(&[edge(a, b)], &[edge(c, d), edge(b, a)], &[]),
        GraphVerdict::Cycle { edge: edge(b, a) }
    );
}

#[test]
fn validate_agrees_on_accounts_reachable_twice() {
    let [root, left, right] = [(); 3].map(|_| AccountSetId::new());
    let account = AccountId::new();
    let edges = [edge(root, left), edge(root, right)];
    let twice = [member(left, account), member(right, account)];
    for (existing, proposed) in every_split(&edges) {
        assert_eq!(
            validate_both(&existing, &proposed, &twice),
            GraphVerdict::DuplicatePath
        );
        // Directly in a set and in one of its member sets.
        assert_eq!(
            validate_both(
                &existing,
                &proposed,
                &[member(root, account), member(left, account)]
            ),
            GraphVerdict::DuplicatePath
        );
        // Two accounts, one in each branch, are each reached once.
        assert_eq!(
            validate_both(
                &existing,
                &proposed,
                &[member(left, account), member(right, AccountId::new())]
            ),
            GraphVerdict::Ok
        );
    }
    // The same direct membership listed twice.
    assert_eq!(
        validate_both(&[], &[], &[member(left, account), member(left, account)]),
        GraphVerdict::DuplicatePath
    );
}

#[test]
fn validate_checks_cycles_before_paths_before_depth() {
    // Too deep, with a diamond: the duplicate path is reported.
    let links = sets(19);
    let mut proposed = chain(&links);
    proposed.push(edge(links[0], links[2]));
    assert_eq!(
        validate_both(&[], &proposed, &[]),
        GraphVerdict::DuplicatePath
    );
    // Too deep, with a diamond and a cycle: the cycle is reported.
    let closing = edge(links[18], links[0]);
    proposed.push(closing);
    assert!(matches!(
        validate_both(&[], &proposed, &[]),
        GraphVerdict::Cycle { .. }
    ));
}

// ---------------------------------------------------------------------------
// has_duplicate_account_membership_paths
// ---------------------------------------------------------------------------

struct PathsCase {
    parents: HashMap<AccountSetId, Vec<AccountSetId>>,
    known: HashSet<AccountSetId>,
    proposed: Vec<AccountMembership>,
    existing: Vec<AccountMembership>,
}

#[derive(Debug, PartialEq, Eq)]
enum PathsOutcome {
    Unique,
    Duplicate,
    Unknown,
    /// One account meets an unknown set and another a duplicate: the answer
    /// is `None` or `Some(true)` by hash order.
    UnknownOrDuplicate,
}

impl PathsCase {
    fn parents_of(&self, account_set_id: &AccountSetId) -> Option<&[AccountSetId]> {
        self.known.contains(account_set_id).then(|| {
            self.parents
                .get(account_set_id)
                .map(Vec::as_slice)
                .unwrap_or(&[])
        })
    }

    fn production(
        &self,
        proposed: &[AccountMembership],
        existing: &[AccountMembership],
    ) -> Option<bool> {
        graph_validation::has_duplicate_account_membership_paths(proposed, existing, |id| {
            self.parents_of(id)
        })
    }

    fn oracle(
        &self,
        proposed: &[AccountMembership],
        existing: &[AccountMembership],
    ) -> Option<bool> {
        graph_oracle::has_duplicate_account_membership_paths(proposed, existing, |id| {
            self.parents_of(id)
        })
    }

    /// Compare both implementations on the whole input and on each account's
    /// memberships alone (where no hash order is involved).
    fn check(&self) -> PathsOutcome {
        let mut account_ids: Vec<AccountId> = self
            .proposed
            .iter()
            .chain(&self.existing)
            .map(|membership| membership.account_id)
            .collect();
        account_ids.sort_unstable();
        account_ids.dedup();

        let mut any_unknown = false;
        let mut any_duplicate = false;
        for account_id in account_ids {
            let of_account = |memberships: &[AccountMembership]| -> Vec<AccountMembership> {
                memberships
                    .iter()
                    .filter(|membership| membership.account_id == account_id)
                    .copied()
                    .collect()
            };
            let (proposed, existing) = (of_account(&self.proposed), of_account(&self.existing));
            let oracle = self.oracle(&proposed, &existing);
            assert_eq!(
                self.production(&proposed, &existing),
                oracle,
                "one account's paths differ\nproposed: {proposed:?}\nexisting: {existing:?}"
            );
            match oracle {
                None => any_unknown = true,
                Some(true) => any_duplicate = true,
                Some(false) => {}
            }
        }

        let production = self.production(&self.proposed, &self.existing);
        let oracle = self.oracle(&self.proposed, &self.existing);
        if any_unknown && any_duplicate {
            for answer in [production, oracle] {
                assert!(
                    matches!(answer, None | Some(true)),
                    "an unknown set and a duplicate answered {answer:?}"
                );
            }
            return PathsOutcome::UnknownOrDuplicate;
        }
        let (expected, outcome) = if any_unknown {
            (None, PathsOutcome::Unknown)
        } else if any_duplicate {
            (Some(true), PathsOutcome::Duplicate)
        } else {
            (Some(false), PathsOutcome::Unique)
        };
        assert_eq!(oracle, expected);
        assert_eq!(
            production, oracle,
            "has_duplicate_account_membership_paths differs\nproposed: {:?}\nexisting: {:?}",
            self.proposed, self.existing
        );
        outcome
    }
}

fn parents_from(edges: &[SetMembership]) -> HashMap<AccountSetId, Vec<AccountSetId>> {
    let mut parents: HashMap<AccountSetId, Vec<AccountSetId>> = HashMap::new();
    for edge in edges {
        parents
            .entry(edge.member_account_set_id)
            .or_default()
            .push(edge.account_set_id);
    }
    parents
}

fn random_paths_case(rng: &mut StdRng) -> PathsCase {
    let (sets, edges) = random_graph(rng);
    let unknown_chance = pick(rng, &[0.0, 0.0, 0.1, 0.3]);
    let known = sets
        .iter()
        .copied()
        .filter(|_| !rng.random_bool(unknown_chance))
        .collect();
    let accounts = accounts(rng.random_range(1..=4));
    let memberships = |rng: &mut StdRng| -> Vec<AccountMembership> {
        (0..rng.random_range(0..=3))
            .map(|_| member(pick(rng, &sets), pick(rng, &accounts)))
            .collect()
    };
    let proposed = memberships(rng);
    let existing = memberships(rng);
    PathsCase {
        parents: parents_from(&edges),
        known,
        proposed,
        existing,
    }
}

#[test]
fn duplicate_paths_agree_on_random_graphs() {
    let mut seen: HashMap<&str, u32> = HashMap::new();
    for seed in 0..CASES {
        let mut rng = StdRng::seed_from_u64(seed);
        let name = match random_paths_case(&mut rng).check() {
            PathsOutcome::Unique => "unique",
            PathsOutcome::Duplicate => "duplicate",
            PathsOutcome::Unknown => "unknown",
            PathsOutcome::UnknownOrDuplicate => "unknown or duplicate",
        };
        *seen.entry(name).or_default() += 1;
    }
    for name in ["unique", "duplicate", "unknown", "unknown or duplicate"] {
        let count = seen.get(name).copied().unwrap_or(0);
        assert!(count >= 20, "only {count} cases reached {name}");
    }
}

#[test]
fn duplicate_paths_agree_on_named_shapes() {
    let [root, left, right, leaf, unknown] = [(); 5].map(|_| AccountSetId::new());
    let account = AccountId::new();
    let other = AccountId::new();
    let diamond = [
        edge(root, left),
        edge(root, right),
        edge(left, leaf),
        edge(right, leaf),
    ];
    let case = |edges: &[SetMembership],
                proposed: Vec<AccountMembership>,
                existing: Vec<AccountMembership>| PathsCase {
        parents: parents_from(edges),
        known: HashSet::from([root, left, right, leaf]),
        proposed,
        existing,
    };

    // Nothing proposed, nothing stored.
    assert_eq!(case(&diamond, vec![], vec![]).check(), PathsOutcome::Unique);
    // Two branches of one root, proposed and existing.
    let tree = &diamond[..2];
    assert_eq!(
        case(
            tree,
            vec![member(left, account)],
            vec![member(right, account)]
        )
        .check(),
        PathsOutcome::Duplicate
    );
    // Different accounts in the two branches.
    assert_eq!(
        case(
            tree,
            vec![member(left, account)],
            vec![member(right, other)]
        )
        .check(),
        PathsOutcome::Unique
    );
    // One membership below a diamond reaches the root twice.
    assert_eq!(
        case(&diamond, vec![member(leaf, account)], vec![]).check(),
        PathsOutcome::Duplicate
    );
    // The same direct membership twice.
    assert_eq!(
        case(
            tree,
            vec![member(left, account)],
            vec![member(left, account)]
        )
        .check(),
        PathsOutcome::Duplicate
    );
    // An unknown seed, and an unknown set met on the way up.
    assert_eq!(
        case(tree, vec![member(unknown, account)], vec![]).check(),
        PathsOutcome::Unknown
    );
    assert_eq!(
        case(&[edge(unknown, left)], vec![member(left, account)], vec![]).check(),
        PathsOutcome::Unknown
    );
    // One account meets the unknown set, another the duplicate.
    assert_eq!(
        case(
            tree,
            vec![member(unknown, account), member(left, other)],
            vec![member(right, other)]
        )
        .check(),
        PathsOutcome::UnknownOrDuplicate
    );
    // A cycle among the parents is a duplicate, not a loop.
    assert_eq!(
        case(
            &[edge(left, right), edge(right, left)],
            vec![member(left, account)],
            vec![]
        )
        .check(),
        PathsOutcome::Duplicate
    );
}

#[test]
fn duplicate_paths_agree_on_deep_chains() {
    for depth in [15usize, 16, 17, 18] {
        let links = sets(depth + 1);
        let leaf = links[depth];
        let case = PathsCase {
            parents: parents_from(&chain(&links)),
            known: links.iter().copied().collect(),
            proposed: vec![member(leaf, AccountId::new())],
            existing: vec![],
        };
        // The walk has no depth bound of its own.
        assert_eq!(case.check(), PathsOutcome::Unique);
    }
}

// ---------------------------------------------------------------------------
// edges_connected_to, expand_mappings, expand
// ---------------------------------------------------------------------------

struct SnapshotCase {
    journal_id: JournalId,
    plain: OracleSnapshot,
    overlay: Option<OracleOverlay>,
    seeds: Vec<AccountMembership>,
    entry_pairs: (Vec<AccountId>, Vec<&'static str>),
    members: Vec<SetMembership>,
}

/// What a [`SnapshotCase`] reached, for the coverage assertions.
struct SnapshotOutcome {
    connected_edges: usize,
    expanded: bool,
    mapped_accounts: usize,
    lock_pairs: usize,
}

impl SnapshotCase {
    fn check(&self) -> SnapshotOutcome {
        let production = ProductionSnapshot::new(&self.plain);
        let production_overlay = self.overlay.as_ref().map(ProductionOverlay::new);

        let sorted = |mut edges: Vec<SetMembership>| {
            edges.sort_unstable();
            edges
        };
        let connected = sorted(self.plain.edges_connected_to(&self.members));
        assert_eq!(
            sorted(production.edges_connected_to(&self.members)),
            connected,
            "edges_connected_to differs for {:?}",
            self.members
        );

        let mappings = graph_oracle::expand_mappings(
            &self.plain,
            self.overlay.as_ref(),
            self.journal_id,
            &self.seeds,
        );
        assert_eq!(
            production.expand_mappings(production_overlay.as_ref(), self.journal_id, &self.seeds),
            mappings,
            "expand_mappings differs for {:?}",
            self.seeds
        );

        let expanded = graph_oracle::expand(
            &self.plain,
            self.overlay.as_ref(),
            self.journal_id,
            &self.seeds,
            &self.entry_pairs,
        );
        assert_eq!(
            production.expand(
                production_overlay.as_ref(),
                self.journal_id,
                &self.seeds,
                &self.entry_pairs
            ),
            expanded,
            "expand differs for {:?} and {:?}",
            self.seeds,
            self.entry_pairs
        );
        // `expand` is `expand_mappings` plus the lock list.
        assert_eq!(
            expanded.as_ref().map(|(mappings, _)| mappings),
            mappings.as_ref().map(|expansion| &expansion.mappings)
        );

        SnapshotOutcome {
            connected_edges: connected.len(),
            expanded: expanded.is_some(),
            mapped_accounts: mappings.map_or(0, |expansion| expansion.mappings.len()),
            lock_pairs: expanded.map_or(0, |(_, (lock_sets, _))| lock_sets.len()),
        }
    }
}

/// A snapshot of `edges` over `sets`. Each set is known to the snapshot, known
/// only to the overlay (with its upward edges), or unknown to both; `children`
/// is always the exact inverse of the snapshot's `parents`.
fn snapshot_case(
    rng: &mut StdRng,
    journal_id: JournalId,
    sets: &[AccountSetId],
    edges: &[SetMembership],
    overlay_chance: f64,
    unknown_chance: f64,
) -> (OracleSnapshot, Option<OracleOverlay>) {
    let other_journal = JournalId::new();
    let mut plain = OracleSnapshot::default();
    let mut overlay = OracleOverlay::default();
    let mut in_overlay = HashSet::new();
    let mut unknown = HashSet::new();
    for set in sets {
        let meta = OracleSetMeta {
            journal_id: if rng.random_bool(0.7) {
                journal_id
            } else {
                other_journal
            },
            eventually_consistent: rng.random_bool(0.4),
        };
        if rng.random_bool(unknown_chance) {
            unknown.insert(*set);
        } else if rng.random_bool(overlay_chance) {
            in_overlay.insert(*set);
            overlay.meta.insert(*set, meta);
        } else {
            plain.meta.insert(*set, meta);
        }
    }
    for edge in edges {
        let member = edge.member_account_set_id;
        if unknown.contains(&member) {
            continue;
        }
        if in_overlay.contains(&member) {
            overlay
                .parents
                .entry(member)
                .or_default()
                .push(edge.account_set_id);
        } else {
            plain
                .parents
                .entry(member)
                .or_default()
                .push(edge.account_set_id);
            plain
                .children
                .entry(edge.account_set_id)
                .or_default()
                .push(member);
        }
    }
    let overlay = (!in_overlay.is_empty() || rng.random_bool(0.1)).then_some(overlay);
    (plain, overlay)
}

fn random_snapshot_case(rng: &mut StdRng) -> SnapshotCase {
    let (sets, edges) = random_graph(rng);
    let journal_id = JournalId::new();
    let overlay_chance = pick(rng, &[0.0, 0.0, 0.2]);
    let unknown_chance = pick(rng, &[0.0, 0.0, 0.0, 0.1]);
    let (plain, overlay) = snapshot_case(
        rng,
        journal_id,
        &sets,
        &edges,
        overlay_chance,
        unknown_chance,
    );

    let accounts = accounts(rng.random_range(1..=4));
    let seeds = (0..rng.random_range(0..=6))
        .map(|_| member(pick(rng, &sets), pick(rng, &accounts)))
        .collect();
    let entry_accounts: Vec<AccountId> = (0..rng.random_range(0..=6))
        .map(|_| {
            // Mostly seeded accounts (with repeats), sometimes one in no set.
            if rng.random_bool(0.15) {
                AccountId::new()
            } else {
                pick(rng, &accounts)
            }
        })
        .collect();
    let entry_currencies = entry_accounts
        .iter()
        .map(|_| pick(rng, &["USD", "BTC", "EUR"]))
        .collect();
    let members = (0..rng.random_range(0..=3))
        .map(|_| {
            let fresh_member = rng.random_bool(0.5);
            edge(
                pick(rng, &sets),
                if fresh_member {
                    AccountSetId::new()
                } else {
                    pick(rng, &sets)
                },
            )
        })
        .collect();

    SnapshotCase {
        journal_id,
        plain,
        overlay,
        seeds,
        entry_pairs: (entry_accounts, entry_currencies),
        members,
    }
}

#[test]
fn snapshot_functions_agree_on_random_graphs() {
    let mut connected = 0;
    let mut expanded = 0;
    let mut deferred = 0;
    let mut mapped = 0;
    let mut locked = 0;
    for seed in 0..CASES {
        let mut rng = StdRng::seed_from_u64(seed);
        let outcome = random_snapshot_case(&mut rng).check();
        connected += u32::from(outcome.connected_edges > 0);
        expanded += u32::from(outcome.expanded);
        deferred += u32::from(!outcome.expanded);
        mapped += u32::from(outcome.mapped_accounts > 1);
        locked += u32::from(outcome.lock_pairs > 1);
    }
    for (name, seen) in [
        ("connected edges", connected),
        ("an expansion", expanded),
        ("an unknown set", deferred),
        ("several mapped accounts", mapped),
        ("several lock pairs", locked),
    ] {
        assert!(seen >= 20, "only {seen} cases reached {name}");
    }
}

/// A snapshot in which every set is known, in `journal_id`, and not EC.
fn plain_snapshot(journal_id: JournalId, edges: &[SetMembership]) -> OracleSnapshot {
    let mut plain = OracleSnapshot::default();
    for edge in edges {
        plain
            .parents
            .entry(edge.member_account_set_id)
            .or_default()
            .push(edge.account_set_id);
        plain
            .children
            .entry(edge.account_set_id)
            .or_default()
            .push(edge.member_account_set_id);
        for set in [edge.account_set_id, edge.member_account_set_id] {
            plain.meta.insert(
                set,
                OracleSetMeta {
                    journal_id,
                    eventually_consistent: false,
                },
            );
        }
    }
    plain
}

#[test]
fn snapshot_functions_agree_on_deep_chains() {
    for depth in [15usize, 16, 17, 18] {
        let journal_id = JournalId::new();
        let links = sets(depth + 1);
        let edges = chain(&links);
        let account = AccountId::new();
        let case = SnapshotCase {
            journal_id,
            plain: plain_snapshot(journal_id, &edges),
            overlay: None,
            seeds: vec![member(links[depth], account)],
            entry_pairs: (vec![account, account], vec!["USD", "BTC"]),
            members: vec![edge(links[depth], AccountSetId::new())],
        };
        let outcome = case.check();
        // Neither function has a depth bound: the whole chain comes back.
        assert_eq!(outcome.connected_edges, depth);
        assert!(outcome.expanded);
        assert_eq!(outcome.lock_pairs, 2 * (depth + 1));
        let mappings =
            graph_oracle::expand_mappings(&case.plain, None, journal_id, &case.seeds).unwrap();
        let mut leaf_to_root = links.clone();
        leaf_to_root.reverse();
        assert_eq!(mappings.mappings, HashMap::from([(account, leaf_to_root)]));
    }
}

#[test]
fn snapshot_functions_agree_on_named_shapes() {
    let journal_id = JournalId::new();
    let [root, left, right, leaf, fresh] = [(); 5].map(|_| AccountSetId::new());
    let account = AccountId::new();
    let diamond = [
        edge(root, left),
        edge(root, right),
        edge(left, leaf),
        edge(right, leaf),
    ];
    let case = |edges: &[SetMembership],
                overlay: Option<OracleOverlay>,
                seeds: Vec<AccountMembership>,
                members: Vec<SetMembership>| SnapshotCase {
        journal_id,
        plain: plain_snapshot(journal_id, edges),
        overlay,
        seeds,
        entry_pairs: (vec![account], vec!["USD"]),
        members,
    };

    // A diamond: the root is reached twice and listed once.
    let outcome = case(
        &diamond,
        None,
        vec![member(leaf, account)],
        vec![edge(leaf, fresh)],
    )
    .check();
    assert_eq!(outcome.connected_edges, 4);
    assert_eq!(outcome.lock_pairs, 4);

    // An account in two branches of one root.
    let outcome = case(
        &diamond[..2],
        None,
        vec![member(left, account), member(right, account)],
        vec![],
    )
    .check();
    assert_eq!(outcome.connected_edges, 0);
    assert_eq!(outcome.lock_pairs, 3);

    // Duplicate edges, a self-loop and a cycle in the snapshot all terminate.
    let tangled = [
        edge(root, left),
        edge(root, left),
        edge(left, left),
        edge(left, right),
        edge(right, root),
    ];
    let outcome = case(
        &tangled,
        None,
        vec![member(left, account)],
        vec![edge(root, fresh), edge(fresh, fresh)],
    )
    .check();
    assert_eq!(outcome.connected_edges, 4);
    assert_eq!(outcome.lock_pairs, 3);

    // A seed in a set nobody knows defers.
    let outcome = case(&diamond, None, vec![member(fresh, account)], vec![]).check();
    assert!(!outcome.expanded);

    // The same seed, known to the overlay with an upward edge, expands.
    let overlay = OracleOverlay {
        parents: HashMap::from([(fresh, vec![leaf])]),
        meta: HashMap::from([(
            fresh,
            OracleSetMeta {
                journal_id,
                eventually_consistent: true,
            },
        )]),
    };
    let outcome = case(
        &diamond,
        Some(overlay),
        vec![member(fresh, account)],
        vec![],
    )
    .check();
    assert!(outcome.expanded);
    assert_eq!(outcome.mapped_accounts, 1);
    assert_eq!(outcome.lock_pairs, 4);

    // No seeds and no proposed edges.
    let outcome = case(&diamond, None, vec![], vec![]).check();
    assert!(outcome.expanded);
    assert_eq!(outcome.mapped_accounts, 0);
    assert_eq!(outcome.connected_edges, 0);
}
