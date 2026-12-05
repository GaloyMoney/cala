//! Benchmark harness for the pure account-set graph functions, for
//! `cala-perf/benches/graph_benchmarks.rs`. Exposed only under the `fuzz`
//! feature (as `cala_ledger::fuzz::account_set_graph`); not part of the
//! public API.
//!
//! Every case holds one generated input and runs it through **production**
//! and through the **oracle** (`graph_oracle`, the implementation as it was
//! before the proved one), so a single bench run shows both on the same
//! machine. Generation is deterministic: the shape and every id derive from
//! the `seed` argument. (Hash iteration order inside the functions is still
//! per-process.)
//!
//! Shapes are forests of balanced binary trees no deeper than the membership
//! bound, so validation takes the accept path.

use std::collections::{HashMap, HashSet};

use crate::primitives::{AccountId, AccountSetId, JournalId};

use super::{
    graph_cache::pure::ProductionSnapshot,
    graph_oracle::{self, GraphVerdict, OracleSetMeta, OracleSnapshot},
    graph_validation::{self, AccountMembership, SetMembership},
};

/// Depth of the trees the validate, connected-edges and duplicate-path cases
/// are built from.
const TREE_DEPTH: u32 = 9;
/// Edges of one full binary tree of [`TREE_DEPTH`]: `2^(depth + 1) - 2`.
const TREE_EDGES: usize = 1022;
/// Depth of the trees of the duplicate-path case.
const PATHS_TREE_DEPTH: u32 = 8;

/// SplitMix64: the deterministic id and choice source.
struct Source(u64);

impl Source {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn uuid(&mut self) -> uuid::Uuid {
        let high = self.next();
        let low = self.next();
        uuid::Uuid::from_u64_pair(high, low)
    }

    fn set(&mut self) -> AccountSetId {
        AccountSetId::from(self.uuid())
    }

    fn account(&mut self) -> AccountId {
        AccountId::from(self.uuid())
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        let len = u64::try_from(items.len()).ok()?;
        let index = usize::try_from(self.next().checked_rem(len)?).ok()?;
        items.get(index)
    }
}

/// A forest of balanced trees, filled breadth-first.
struct Forest {
    edges: Vec<SetMembership>,
    roots: Vec<AccountSetId>,
    /// Every set with its depth below its root (a root is at 0).
    sets: Vec<(AccountSetId, u32)>,
}

impl Forest {
    /// `trees` binary trees of `depth`, stopping once `max_edges` exist (the
    /// last tree is then cut short, level by level).
    fn build(source: &mut Source, trees: usize, depth: u32, max_edges: usize) -> Self {
        let mut forest = Self {
            edges: Vec::new(),
            roots: Vec::new(),
            sets: Vec::new(),
        };
        for _ in 0..trees {
            let root = source.set();
            forest.roots.push(root);
            forest.sets.push((root, 0));
            let mut level = vec![root];
            for level_depth in 1..=depth {
                let mut next = Vec::new();
                for parent in &level {
                    for _ in 0..2 {
                        if forest.edges.len() >= max_edges {
                            return forest;
                        }
                        let child = source.set();
                        forest.edges.push(SetMembership {
                            account_set_id: *parent,
                            member_account_set_id: child,
                        });
                        forest.sets.push((child, level_depth));
                        next.push(child);
                    }
                }
                level = next;
            }
        }
        forest
    }

    fn sets_at(&self, depth: u32) -> Vec<AccountSetId> {
        self.sets
            .iter()
            .filter_map(|(id, set_depth)| (*set_depth == depth).then_some(*id))
            .collect()
    }

    /// The forest as a snapshot in `journal_id`; sets at an odd depth are
    /// eventually consistent.
    fn snapshot(&self, journal_id: JournalId) -> OracleSnapshot {
        let mut snapshot = OracleSnapshot::default();
        for edge in &self.edges {
            snapshot
                .parents
                .entry(edge.member_account_set_id)
                .or_default()
                .push(edge.account_set_id);
            snapshot
                .children
                .entry(edge.account_set_id)
                .or_default()
                .push(edge.member_account_set_id);
        }
        for (id, depth) in &self.sets {
            snapshot.meta.insert(
                *id,
                OracleSetMeta {
                    journal_id,
                    eventually_consistent: depth % 2 == 1,
                },
            );
        }
        snapshot
    }
}

/// How many trees of `per_tree` units cover `wanted` units (at least one).
fn trees_for(wanted: usize, per_tree: usize) -> usize {
    wanted.checked_div(per_tree).map_or(1, |full| {
        if wanted.checked_rem(per_tree).unwrap_or(0) == 0 {
            full.max(1)
        } else {
            full.saturating_add(1)
        }
    })
}

/// `validate_set_memberships` on the accept path: a stored forest, and
/// proposed edges that each hang one new set (holding one account) under a
/// stored set.
pub struct ValidateCase {
    existing: Vec<SetMembership>,
    proposed: Vec<SetMembership>,
    account_members: Vec<AccountMembership>,
}

impl ValidateCase {
    pub fn forest(stored_edges: usize, proposed_edges: usize, seed: u64) -> Self {
        let mut source = Source(seed);
        let forest = Forest::build(
            &mut source,
            trees_for(stored_edges, TREE_EDGES),
            TREE_DEPTH,
            stored_edges,
        );
        let stored_sets: Vec<AccountSetId> = forest.sets.iter().map(|(id, _)| *id).collect();
        let mut proposed = Vec::with_capacity(proposed_edges);
        let mut account_members = Vec::with_capacity(proposed_edges);
        for _ in 0..proposed_edges {
            let Some(parent) = source.pick(&stored_sets) else {
                break;
            };
            let member = source.set();
            proposed.push(SetMembership {
                account_set_id: *parent,
                member_account_set_id: member,
            });
            account_members.push(AccountMembership {
                account_set_id: member,
                account_id: source.account(),
            });
        }
        Self {
            existing: forest.edges,
            proposed,
            account_members,
        }
    }

    pub fn stored_edges(&self) -> usize {
        self.existing.len()
    }

    /// Production; `true` when the batch is accepted.
    pub fn production(&self) -> bool {
        graph_validation::validate_set_memberships(
            &self.existing,
            &self.proposed,
            &self.account_members,
        )
        .is_ok()
    }

    /// Oracle; `true` when the batch is accepted.
    pub fn oracle(&self) -> bool {
        graph_oracle::validate_set_memberships(
            &self.existing,
            &self.proposed,
            &self.account_members,
        ) == GraphVerdict::Ok
    }
}

/// `expand_mappings` / `expand` on the posting path: each seed account is a
/// direct member of its own leaf of a full binary tree of the given depth.
pub struct ExpandCase {
    journal_id: JournalId,
    plain: OracleSnapshot,
    production: ProductionSnapshot,
    seeds: Vec<AccountMembership>,
    entry_pairs: (Vec<AccountId>, Vec<&'static str>),
}

impl ExpandCase {
    pub fn forest(depth: u32, seed_accounts: usize, seed: u64) -> Self {
        let mut source = Source(seed);
        let journal_id = JournalId::from(source.uuid());
        let leaves_per_tree = 1usize.checked_shl(depth).unwrap_or(usize::MAX);
        let forest = Forest::build(
            &mut source,
            trees_for(seed_accounts, leaves_per_tree),
            depth,
            usize::MAX,
        );
        let mut seeds = Vec::with_capacity(seed_accounts);
        let mut entry_pairs = (Vec::new(), Vec::new());
        for (leaf, currency) in forest
            .sets_at(depth)
            .into_iter()
            .take(seed_accounts)
            .zip(["USD", "BTC"].into_iter().cycle())
        {
            let account_id = source.account();
            seeds.push(AccountMembership {
                account_set_id: leaf,
                account_id,
            });
            entry_pairs.0.push(account_id);
            entry_pairs.1.push(currency);
        }
        let plain = forest.snapshot(journal_id);
        Self {
            journal_id,
            production: ProductionSnapshot::new(&plain),
            plain,
            seeds,
            entry_pairs,
        }
    }

    pub fn seed_accounts(&self) -> usize {
        self.seeds.len()
    }

    /// Production `expand_mappings`; the number of accounts mapped.
    pub fn production_expand_mappings(&self) -> usize {
        self.production
            .expand_mappings(None, self.journal_id, &self.seeds)
            .map_or(0, |expansion| expansion.mappings.len())
    }

    /// Oracle `expand_mappings`; the number of accounts mapped.
    pub fn oracle_expand_mappings(&self) -> usize {
        graph_oracle::expand_mappings(&self.plain, None, self.journal_id, &self.seeds)
            .map_or(0, |expansion| expansion.mappings.len())
    }

    /// Production `expand`; the length of the lock list.
    pub fn production_expand(&self) -> usize {
        self.production
            .expand(None, self.journal_id, &self.seeds, &self.entry_pairs)
            .map_or(0, |(_, (lock_sets, _))| lock_sets.len())
    }

    /// Oracle `expand`; the length of the lock list.
    pub fn oracle_expand(&self) -> usize {
        graph_oracle::expand(
            &self.plain,
            None,
            self.journal_id,
            &self.seeds,
            &self.entry_pairs,
        )
        .map_or(0, |(_, (lock_sets, _))| lock_sets.len())
    }
}

/// `has_duplicate_account_membership_paths` answering "every path is unique"
/// (the full walk): each account is proposed into a leaf of one tree and
/// already sits in a leaf of another.
pub struct DuplicatePathsCase {
    parents: HashMap<AccountSetId, Vec<AccountSetId>>,
    known: HashSet<AccountSetId>,
    production: ProductionSnapshot,
    proposed: Vec<AccountMembership>,
    existing: Vec<AccountMembership>,
}

impl DuplicatePathsCase {
    pub fn forest(memberships: usize, seed: u64) -> Self {
        let mut source = Source(seed);
        let leaves_per_tree = 1usize.checked_shl(PATHS_TREE_DEPTH).unwrap_or(usize::MAX);
        let trees = trees_for(memberships, leaves_per_tree);
        let proposed_forest = Forest::build(&mut source, trees, PATHS_TREE_DEPTH, usize::MAX);
        let existing_forest = Forest::build(&mut source, trees, PATHS_TREE_DEPTH, usize::MAX);

        let mut parents: HashMap<AccountSetId, Vec<AccountSetId>> = HashMap::new();
        let mut known = HashSet::new();
        for forest in [&proposed_forest, &existing_forest] {
            for edge in &forest.edges {
                parents
                    .entry(edge.member_account_set_id)
                    .or_default()
                    .push(edge.account_set_id);
            }
            known.extend(forest.sets.iter().map(|(id, _)| *id));
        }

        let mut proposed = Vec::with_capacity(memberships);
        let mut existing = Vec::with_capacity(memberships);
        for (proposed_leaf, existing_leaf) in proposed_forest
            .sets_at(PATHS_TREE_DEPTH)
            .into_iter()
            .zip(existing_forest.sets_at(PATHS_TREE_DEPTH))
            .take(memberships)
        {
            let account_id = source.account();
            proposed.push(AccountMembership {
                account_set_id: proposed_leaf,
                account_id,
            });
            existing.push(AccountMembership {
                account_set_id: existing_leaf,
                account_id,
            });
        }
        let journal_id = JournalId::from(source.uuid());
        let plain = OracleSnapshot {
            parents: parents.clone(),
            children: HashMap::new(),
            meta: known
                .iter()
                .map(|id| {
                    (
                        *id,
                        OracleSetMeta {
                            journal_id,
                            eventually_consistent: false,
                        },
                    )
                })
                .collect(),
        };
        Self {
            parents,
            known,
            production: ProductionSnapshot::new(&plain),
            proposed,
            existing,
        }
    }

    pub fn memberships(&self) -> usize {
        self.proposed.len()
    }

    fn parents_of(&self, account_set_id: &AccountSetId) -> Option<&[AccountSetId]> {
        self.known.contains(account_set_id).then(|| {
            self.parents
                .get(account_set_id)
                .map(Vec::as_slice)
                .unwrap_or(&[])
        })
    }

    pub fn production(&self) -> Option<bool> {
        self.production
            .has_duplicate_account_paths(&self.proposed, &self.existing)
    }

    pub fn oracle(&self) -> Option<bool> {
        graph_oracle::has_duplicate_account_membership_paths(
            &self.proposed,
            &self.existing,
            |account_set_id| self.parents_of(account_set_id),
        )
    }
}

/// `edges_connected_to` selecting the whole stored forest: one proposed edge
/// hangs a new set under each tree's root.
pub struct ConnectedEdgesCase {
    plain: OracleSnapshot,
    production: ProductionSnapshot,
    members: Vec<SetMembership>,
}

impl ConnectedEdgesCase {
    pub fn forest(stored_edges: usize, seed: u64) -> Self {
        let mut source = Source(seed);
        let journal_id = JournalId::from(source.uuid());
        let forest = Forest::build(
            &mut source,
            trees_for(stored_edges, TREE_EDGES),
            TREE_DEPTH,
            stored_edges,
        );
        let members = forest
            .roots
            .iter()
            .map(|root| SetMembership {
                account_set_id: *root,
                member_account_set_id: source.set(),
            })
            .collect();
        let plain = forest.snapshot(journal_id);
        let production = ProductionSnapshot::new(&plain);
        // The production snapshot is indexed from rows, set by set in the
        // order of `meta`. The oracle's is indexed the same way here, so
        // that both walk lists that were allocated in the same order.
        let mut indexed = OracleSnapshot {
            meta: plain.meta.clone(),
            ..OracleSnapshot::default()
        };
        for set in plain.meta.keys() {
            for parent in plain.parents.get(set).into_iter().flatten() {
                indexed.parents.entry(*set).or_default().push(*parent);
                indexed.children.entry(*parent).or_default().push(*set);
            }
        }
        let plain = indexed;
        Self {
            production,
            plain,
            members,
        }
    }

    /// Production; the number of stored edges selected.
    pub fn production(&self) -> usize {
        self.production.edges_connected_to(&self.members).len()
    }

    /// Oracle; the number of stored edges selected.
    pub fn oracle(&self) -> usize {
        self.plain.edges_connected_to(&self.members).len()
    }
}
