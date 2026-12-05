//! Walks from an account's direct sets up through the sets above them.

// The `match` and `let else` are written out instead of `?`: Creusot gives
// the `Try` desugaring no specification to reason with.
#![allow(clippy::question_mark)]

use std::collections::{HashMap, HashSet, VecDeque};

use super::{AccountEdge, GraphView, Id, OrdId};

/// For each account, the sets it is in, directly or through the sets above.
#[derive(Debug)]
pub struct Expansion<N, A> {
    /// The sets of the requested group. An account in none has no entry.
    pub kept: HashMap<A, Vec<N>>,
    /// The sets of `kept` that are not lazy. An account with none has no
    /// entry.
    pub strict: HashMap<A, Vec<N>>,
}

/// Collects the direct sets of each account.
fn seeds_by_account<N: Id, A: Id>(seeds: &[AccountEdge<N, A>]) -> HashMap<A, VecDeque<N>> {
    let mut by_account: HashMap<A, VecDeque<N>> = HashMap::new();
    for seed in seeds {
        match by_account.get_mut(&seed.account) {
            Some(sets) => sets.push_back(seed.container),
            None => {
                let mut sets = VecDeque::new();
                sets.push_back(seed.container);
                by_account.insert(seed.account, sets);
            }
        }
    }
    by_account
}

/// Whether some account of `proposed` and `existing` reaches a set along
/// two paths, walking up from its direct sets.
///
/// `None` when a set on the way is unknown to the view; the caller then asks
/// the database. When a set is reached twice and another is unknown, either
/// answer is given.
pub fn has_duplicate_account_paths<N: Id, A: Id, J: Id>(
    proposed: &[AccountEdge<N, A>],
    existing: &[AccountEdge<N, A>],
    view: GraphView<'_, N, J>,
) -> Option<bool> {
    let mut by_account: HashMap<A, VecDeque<N>> = seeds_by_account(proposed);
    for seed in existing {
        match by_account.get_mut(&seed.account) {
            Some(sets) => sets.push_back(seed.container),
            None => {
                let mut sets = VecDeque::new();
                sets.push_back(seed.container);
                by_account.insert(seed.account, sets);
            }
        }
    }

    for (_account, mut queue) in by_account {
        let mut reached: HashSet<N> = HashSet::new();
        while let Some(set) = queue.pop_front() {
            if view.meta(&set).is_none() {
                return None;
            }
            if !reached.insert(set) {
                return Some(true);
            }
            for parent in view.parents(&set) {
                queue.push_back(*parent);
            }
        }
    }
    Some(false)
}

/// The sets above each account of `seeds`, walked through every group and
/// kept when they belong to `group`.
///
/// `None` when a set on the way is unknown to the view.
pub fn expand_ancestors<N: Id, A: Id, J: Id>(
    seeds: &[AccountEdge<N, A>],
    view: GraphView<'_, N, J>,
    group: &J,
) -> Option<Expansion<N, A>> {
    let by_account = seeds_by_account(seeds);

    let mut kept: HashMap<A, Vec<N>> = HashMap::new();
    let mut strict: HashMap<A, Vec<N>> = HashMap::new();
    for (account, mut queue) in by_account {
        let mut visited: HashSet<N> = HashSet::new();
        let mut account_kept = Vec::new();
        let mut account_strict = Vec::new();
        while let Some(set) = queue.pop_front() {
            if !visited.insert(set) {
                continue;
            }
            let Some(meta) = view.meta(&set) else {
                return None;
            };
            if meta.group == *group {
                account_kept.push(set);
                if !meta.lazy {
                    account_strict.push(set);
                }
            }
            for parent in view.parents(&set) {
                queue.push_back(*parent);
            }
        }
        if !account_strict.is_empty() {
            strict.insert(account, account_strict);
        }
        if !account_kept.is_empty() {
            kept.insert(account, account_kept);
        }
    }
    Some(Expansion { kept, strict })
}

/// The pairs (strict set above the entry's account, the entry's key), over
/// the entries `(accounts[i], keys[i])`, sorted and each once.
pub fn lock_pairs<N: OrdId, A: Id, K: OrdId>(
    strict: &HashMap<A, Vec<N>>,
    accounts: &[A],
    keys: &[K],
) -> Vec<(N, K)> {
    let mut pairs = Vec::new();
    let mut index: usize = 0;
    for account in accounts {
        let Some(key) = keys.get(index) else {
            break;
        };
        if let Some(sets) = strict.get(account) {
            for set in sets {
                pairs.push((*set, *key));
            }
        }
        index = index.saturating_add(1);
    }
    pairs.sort_unstable();
    pairs.dedup();
    pairs
}
