//! Walks from an account's direct sets up through the sets above them.

// The `match` and `let else` are written out instead of `?`: Creusot gives
// the `Try` desugaring no specification to reason with.
#![allow(clippy::question_mark)]

use std::collections::{HashMap, HashSet, VecDeque};

use super::{AccountEdge, GraphView, Id, OrdId};

#[cfg(creusot)]
use super::{expand_spec::*, set_spec::*, spec::*};
#[cfg(creusot)]
use creusot_std::{
    logic::{Int, Seq},
    macros::*,
    model::DeepModel,
};

/// For each account, the sets it is in, directly or through the sets above.
#[derive(Debug)]
pub struct Expansion<N, A> {
    /// The sets of the requested group. An account in none has no entry.
    pub kept: HashMap<A, Vec<N>>,
    /// The sets of `kept` that are not lazy. An account with none has no
    /// entry.
    pub strict: HashMap<A, Vec<N>>,
}

/// Appends the set of each seed to the queue of its account.
#[cfg_attr(creusot, ensures(forall<a: A::DeepModelTy> queue_at((^by_account)@, a)
    == queue_at((*by_account)@, a).concat(direct_of(seeds@, a))))]
fn collect_seeds<N: Id, A: Id>(
    by_account: &mut HashMap<A, VecDeque<N>>,
    seeds: &[AccountEdge<N, A>],
) {
    #[cfg(creusot)]
    let old = snapshot!(by_account@);
    proof_assert!(forall<a: A::DeepModelTy>
        queue_at(*old, a).concat(Seq::empty()) == queue_at(*old, a));
    let mut i: usize = 0;
    #[cfg_attr(creusot, invariant(i@ <= seeds@.len()))]
    #[cfg_attr(creusot, invariant(forall<a: A::DeepModelTy> queue_at(by_account@, a)
        == queue_at(*old, a).concat(direct_of(seeds@.subsequence(0, i@), a))))]
    #[cfg_attr(creusot, variant(seeds@.len() - i@))]
    while let Some(seed) = seeds.get(i) {
        proof_assert!({
            lemma_direct_snoc(seeds@.subsequence(0, i@), *seed);
            true
        });
        proof_assert!(seeds@.subsequence(0, i@ + 1) == seeds@.subsequence(0, i@).snoc(*seed));
        proof_assert!(forall<a: A::DeepModelTy>
            queue_at(*old, a).concat(direct_of(seeds@.subsequence(0, i@), a)).snoc(seed.container)
            == queue_at(*old, a).concat(
                direct_of(seeds@.subsequence(0, i@), a).snoc(seed.container)));
        match by_account.get_mut(&seed.account) {
            Some(sets) => sets.push_back(seed.container),
            None => {
                let mut sets = VecDeque::new();
                sets.push_back(seed.container);
                proof_assert!(sets@ == Seq::empty().snoc(seed.container));
                by_account.insert(seed.account, sets);
            }
        }
        i = i.saturating_add(1);
    }
    proof_assert!(seeds@.subsequence(0, i@) == seeds@);
}

/// Collects the direct sets of each account.
#[cfg_attr(creusot, ensures(forall<a: A::DeepModelTy>
    queue_at(result@, a) == direct_of(seeds@, a)))]
fn seeds_by_account<N: Id, A: Id>(seeds: &[AccountEdge<N, A>]) -> HashMap<A, VecDeque<N>> {
    let mut by_account: HashMap<A, VecDeque<N>> = HashMap::new();
    collect_seeds(&mut by_account, seeds);
    proof_assert!(forall<a: A::DeepModelTy>
        Seq::<N>::empty().concat(direct_of(seeds@, a)) == direct_of(seeds@, a));
    by_account
}

/// Whether some set is reached twice walking up from the sets of `queue`,
/// without skipping a set that was seen. `None` when a set on the way is
/// unknown to the view.
///
/// Every set waiting in the queue stands for one climb, and every climb is
/// either recorded as the only one to its set or begins with a climb that
/// waits. When none waits, no two climbs end at the same set.
#[cfg_attr(creusot, ensures(match result {
    Some(false) => all_known(view.ups(), view.metas(), queue@) && !twice(view.ups(), queue@),
    Some(true) => twice(view.ups(), queue@),
    None => unknown_above(view.ups(), view.metas(), queue@),
}))]
fn reaches_twice<N: Id, J: Id>(mut queue: VecDeque<N>, view: GraphView<'_, N, J>) -> Option<bool> {
    #[cfg(creusot)]
    let starts = snapshot!(queue@);
    #[cfg(creusot)]
    let up = snapshot!(view.ups());
    #[cfg(creusot)]
    let known = snapshot!(view.metas());
    let mut reached: HashSet<N> = HashSet::new();
    // The climb each waiting set stands for, and the climb recorded for
    // each reached set.
    #[cfg(creusot)]
    let mut routes = snapshot!(firsts(starts.len()));
    #[cfg(creusot)]
    let mut via = snapshot!(|_s: N::DeepModelTy| Seq::<Int>::empty());
    proof_assert!(lemma_start(*up, *starts, *via));
    #[cfg_attr(creusot, invariant(tracked(*up, *starts, queue@, *routes)))]
    #[cfg_attr(creusot, invariant(complete(*up, *starts, reached@, *via, *routes)))]
    #[cfg_attr(creusot, invariant(apart(reached@, *via, *routes)))]
    #[cfg_attr(creusot, invariant(forall<s: N::DeepModelTy> reached@.contains(&s)
        ==> climbs(*up, *starts, via.get(s)) && top(*up, *starts, via.get(s)) == s
            && known.get(s) != None))]
    // Every turn that goes on reaches a known set not reached before.
    #[cfg_attr(creusot, variant(view.known_sets().len() - reached@.len()))]
    // Not `while let`: the proof names the queue as it is before the pop.
    #[allow(clippy::while_let_loop)]
    loop {
        #[cfg(creusot)]
        let queue0 = snapshot!(queue@);
        #[cfg(creusot)]
        let routes0 = snapshot!(*routes);
        #[cfg(creusot)]
        let reached0 = snapshot!(reached@);
        #[cfg(creusot)]
        let via0 = snapshot!(*via);
        let Some(set) = queue.pop_front() else {
            break;
        };
        proof_assert!({
            lemma_subset_len(reached@, view.known_sets());
            true
        });
        proof_assert!(set == queue0[0]);
        proof_assert!(
            climbs(*up, *starts, routes0[0]) && top(*up, *starts, routes0[0]) == set.deep_model()
        );
        if view.meta(&set).is_none() {
            proof_assert!(unknown_above(*up, *known, *starts));
            return None;
        }
        if !reached.insert(set) {
            proof_assert!(prefix(routes0[0], routes0[0]));
            proof_assert!(routes0[0] != via.get(set.deep_model()));
            proof_assert!(twice(*up, *starts));
            return Some(true);
        }
        let parents = view.parents(&set);
        #[cfg(creusot)]
        {
            via = snapshot!(via0.set(set.deep_model(), routes0[0]));
            routes = snapshot!(routes0.subsequence(1, routes0.len()));
        }
        let mut i: usize = 0;
        #[cfg_attr(creusot, invariant(i@ <= parents@.len()))]
        #[cfg_attr(creusot, invariant(routes.len() == routes0.len() - 1 + i@))]
        #[cfg_attr(creusot, invariant(queue@.len() == routes.len()))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < routes0.len() - 1
            ==> routes[k] == routes0[k + 1] && queue@[k] == queue0[k + 1]))]
        #[cfg_attr(creusot, invariant(forall<k: Int> routes0.len() - 1 <= k && k < routes.len()
            ==> routes[k] == routes0[0].snoc(k - (routes0.len() - 1))
                && queue@[k] == parents@[k - (routes0.len() - 1)]))]
        #[cfg_attr(creusot, variant(parents@.len() - i@))]
        while let Some(parent) = parents.get(i) {
            queue.push_back(*parent);
            #[cfg(creusot)]
            {
                routes = snapshot!((*routes).snoc(routes0[0].snoc(i@)));
            }
            i = i.saturating_add(1);
        }
        proof_assert!(advanced(*routes0, *routes, up.get(set.deep_model()).len()));
        proof_assert!(lemma_advance(
            *up, *starts, *reached0, *via0, *routes0, *routes
        ));
        proof_assert!(forall<k: Int> 0 <= k && k < parents@.len() ==> {
            lemma_climb_step(*up, *starts, routes0[0], k);
            climbs(*up, *starts, routes0[0].snoc(k))
                && top(*up, *starts, routes0[0].snoc(k)) == parents@[k].deep_model()
        });
        proof_assert!(tracked(*up, *starts, queue@, *routes));
    }
    proof_assert!(*routes == Seq::empty());
    proof_assert!({
        lemma_walked(*up, *starts, reached@, *via);
        !twice(*up, *starts) && all_known(*up, *known, *starts)
    });
    Some(false)
}

/// Whether some account of `proposed` and `existing` reaches a set along
/// two paths, walking up from its direct sets.
///
/// `None` when a set on the way is unknown to the view; the caller then asks
/// the database. When a set is reached twice and another is unknown, either
/// answer is given.
#[cfg_attr(creusot, ensures(match result {
    Some(false) => forall<a: A::DeepModelTy>
        all_known(view.ups(), view.metas(), direct_of(proposed@.concat(existing@), a))
        && !twice(view.ups(), direct_of(proposed@.concat(existing@), a)),
    Some(true) => exists<a: A::DeepModelTy>
        twice(view.ups(), direct_of(proposed@.concat(existing@), a)),
    None => exists<a: A::DeepModelTy>
        unknown_above(view.ups(), view.metas(), direct_of(proposed@.concat(existing@), a)),
}))]
#[cfg_attr(creusot, ensures((forall<a: A::DeepModelTy>
    all_known(view.ups(), view.metas(), direct_of(proposed@.concat(existing@), a))
    && !twice(view.ups(), direct_of(proposed@.concat(existing@), a)))
    ==> result == Some(false)))]
pub fn has_duplicate_account_paths<N: Id, A: Id, J: Id>(
    proposed: &[AccountEdge<N, A>],
    existing: &[AccountEdge<N, A>],
    view: GraphView<'_, N, J>,
) -> Option<bool> {
    let mut by_account: HashMap<A, VecDeque<N>> = seeds_by_account(proposed);
    collect_seeds(&mut by_account, existing);
    #[cfg(creusot)]
    let all = snapshot!(proposed@.concat(existing@));
    #[cfg(creusot)]
    let up = snapshot!(view.ups());
    #[cfg(creusot)]
    let known = snapshot!(view.metas());
    proof_assert!(forall<a: A::DeepModelTy> {
        lemma_direct_concat(proposed@, existing@, a);
        queue_at(by_account@, a) == direct_of(*all, a)
    });
    #[cfg(creusot)]
    let by0 = snapshot!(by_account@);

    #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < produced.len()
        ==> all_known(*up, *known, direct_of(*all, produced[i].0.deep_model()))
            && !twice(*up, direct_of(*all, produced[i].0.deep_model()))))]
    #[cfg_attr(creusot, variant(by0.len() - produced.len()))]
    // Only the proof names the account.
    #[cfg_attr(not(creusot), allow(unused_variables))]
    for (account, queue) in by_account {
        proof_assert!(by0.lookup(account.deep_model()) == Some(queue));
        proof_assert!(queue@ == direct_of(*all, account.deep_model()));
        match reaches_twice(queue, view) {
            Some(false) => {}
            answer => {
                proof_assert!(
                    !(all_known(*up, *known, direct_of(*all, account.deep_model()))
                        && !twice(*up, direct_of(*all, account.deep_model())))
                );
                return answer;
            }
        }
    }
    // An account with no queue has no seed, and so no climb.
    proof_assert!(forall<a: A::DeepModelTy> by0.lookup(a) == None ==> {
        lemma_no_start(*up, direct_of(*all, a));
        all_known(*up, *known, direct_of(*all, a)) && !twice(*up, direct_of(*all, a))
    });
    proof_assert!(forall<a: A::DeepModelTy> by0.lookup(a) != None
        ==> all_known(*up, *known, direct_of(*all, a)) && !twice(*up, direct_of(*all, a)));
    Some(false)
}

/// The sets at or above the sets of `queue`, each once: those of `group`,
/// and those of them that are not lazy. `None` when a set on the way is
/// unknown to the view.
///
/// Every set waiting in the queue is at or above one of the starts. When
/// none waits, the visited sets hold the starts and the containers of every
/// set they hold, so they are all the sets at or above the starts.
#[cfg_attr(creusot, ensures(match result {
    None => unknown_above(view.ups(), view.metas(), queue@),
    Some((kept, strict)) => all_known(view.ups(), view.metas(), queue@)
        && kept_ok(view.ups(), view.metas(), queue@, group.deep_model(), kept@)
        && strict_ok(view.ups(), view.metas(), queue@, group.deep_model(), strict@),
}))]
fn sets_above<N: Id, J: Id>(
    mut queue: VecDeque<N>,
    view: GraphView<'_, N, J>,
    group: &J,
) -> Option<(Vec<N>, Vec<N>)> {
    #[cfg(creusot)]
    let starts = snapshot!(queue@);
    #[cfg(creusot)]
    let up = snapshot!(view.ups());
    #[cfg(creusot)]
    let known = snapshot!(view.metas());
    #[cfg(creusot)]
    let g = snapshot!(group.deep_model());
    proof_assert!(forall<k: Int> 0 <= k && k < queue@.len() ==> {
        lemma_climb_seed(*up, *starts, k);
        above(*up, *starts, queue@[k].deep_model())
    });
    proof_assert!(forall<j: Int> 0 <= j && j < starts.len()
        ==> has(queue@, starts[j].deep_model()));
    let mut visited: HashSet<N> = HashSet::new();
    let mut kept: Vec<N> = Vec::new();
    let mut strict: Vec<N> = Vec::new();
    #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < queue@.len()
        ==> above(*up, *starts, queue@[k].deep_model())))]
    #[cfg_attr(creusot, invariant(forall<n: N::DeepModelTy> visited@.contains(&n)
        ==> above(*up, *starts, n) && known.get(n) != None))]
    #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < starts.len()
        ==> visited@.contains(&starts[j].deep_model()) || has(queue@, starts[j].deep_model())))]
    #[cfg_attr(creusot, invariant(forall<x: N::DeepModelTy, k: Int>
        visited@.contains(&x) && 0 <= k && k < up.get(x).len()
        ==> visited@.contains(&up.get(x)[k].deep_model())
            || has(queue@, up.get(x)[k].deep_model())))]
    #[cfg_attr(creusot, invariant(distinct(kept@)))]
    #[cfg_attr(creusot, invariant(forall<s: N::DeepModelTy> has(kept@, s)
        == (visited@.contains(&s) && in_group(known.get(s), *g))))]
    #[cfg_attr(creusot, invariant(distinct(strict@)))]
    #[cfg_attr(creusot, invariant(forall<s: N::DeepModelTy> has(strict@, s)
        == (visited@.contains(&s) && in_strict(known.get(s), *g))))]
    // A turn that goes on visits a known set not visited before, or only
    // takes one off the queue.
    #[cfg_attr(creusot, variant((view.known_sets().len() - visited@.len(), queue@.len())))]
    // Not `while let`: the proof names the queue as it is before the pop.
    #[allow(clippy::while_let_loop)]
    loop {
        #[cfg(creusot)]
        let queue0 = snapshot!(queue@);
        let Some(set) = queue.pop_front() else {
            break;
        };
        proof_assert!(set == queue0[0]);
        proof_assert!({
            lemma_has_tail(*queue0);
            lemma_subset_len(visited@, view.known_sets());
            true
        });
        if !visited.insert(set) {
            continue;
        }
        let Some(meta) = view.meta(&set) else {
            proof_assert!(unknown_above(*up, *known, *starts));
            return None;
        };
        if meta.group == *group {
            proof_assert!({
                lemma_has_snoc_iff(kept@, set);
                lemma_distinct_snoc(kept@, set);
                true
            });
            kept.push(set);
            if !meta.lazy {
                proof_assert!({
                    lemma_has_snoc_iff(strict@, set);
                    lemma_distinct_snoc(strict@, set);
                    true
                });
                strict.push(set);
            }
        }
        let parents = view.parents(&set);
        let mut i: usize = 0;
        #[cfg_attr(creusot, invariant(i@ <= parents@.len()))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < queue@.len()
            ==> above(*up, *starts, queue@[k].deep_model())))]
        #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < starts.len()
            ==> visited@.contains(&starts[j].deep_model())
                || has(queue@, starts[j].deep_model())))]
        #[cfg_attr(creusot, invariant(forall<x: N::DeepModelTy, k: Int>
            visited@.contains(&x) && x != set.deep_model() && 0 <= k && k < up.get(x).len()
            ==> visited@.contains(&up.get(x)[k].deep_model())
                || has(queue@, up.get(x)[k].deep_model())))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < i@
            ==> has(queue@, parents@[k].deep_model())))]
        #[cfg_attr(creusot, variant(parents@.len() - i@))]
        while let Some(parent) = parents.get(i) {
            proof_assert!({
                lemma_above_step(*up, *starts, set.deep_model(), i@);
                above(*up, *starts, parent.deep_model())
            });
            proof_assert!({
                lemma_has_snoc_iff(queue@, *parent);
                true
            });
            queue.push_back(*parent);
            i = i.saturating_add(1);
        }
    }
    proof_assert!(queue@.len() == 0);
    #[cfg(creusot)]
    let inside = snapshot!(|n: N::DeepModelTy| visited@.contains(&n));
    proof_assert!(up_closed(*up, *starts, *inside));
    proof_assert!({
        lemma_above_closed(*up, *starts, *inside);
        forall<s: N::DeepModelTy> above(*up, *starts, s) == visited@.contains(&s)
    });
    proof_assert!(all_known(*up, *known, *starts));
    Some((kept, strict))
}

/// The sets above each account of `seeds`, walked through every group and
/// kept when they belong to `group`.
///
/// `None` when a set on the way is unknown to the view.
#[cfg_attr(creusot, ensures(match result {
    None => exists<a: A::DeepModelTy>
        unknown_above(view.ups(), view.metas(), direct_of(seeds@, a)),
    Some(expansion) => forall<a: A::DeepModelTy>
        all_known(view.ups(), view.metas(), direct_of(seeds@, a))
        && kept_ok(view.ups(), view.metas(), direct_of(seeds@, a), group.deep_model(),
            list_at(expansion.kept@, a))
        && strict_ok(view.ups(), view.metas(), direct_of(seeds@, a), group.deep_model(),
            list_at(expansion.strict@, a)),
}))]
pub fn expand_ancestors<N: Id, A: Id, J: Id>(
    seeds: &[AccountEdge<N, A>],
    view: GraphView<'_, N, J>,
    group: &J,
) -> Option<Expansion<N, A>> {
    let by_account = seeds_by_account(seeds);
    #[cfg(creusot)]
    let up = snapshot!(view.ups());
    #[cfg(creusot)]
    let known = snapshot!(view.metas());
    #[cfg(creusot)]
    let g = snapshot!(group.deep_model());
    #[cfg(creusot)]
    let by0 = snapshot!(by_account@);

    let mut kept: HashMap<A, Vec<N>> = HashMap::new();
    let mut strict: HashMap<A, Vec<N>> = HashMap::new();
    #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < produced.len()
        ==> all_known(*up, *known, direct_of(seeds@, produced[i].0.deep_model()))
            && kept_ok(*up, *known, direct_of(seeds@, produced[i].0.deep_model()), *g,
                list_at(kept@, produced[i].0.deep_model()))
            && strict_ok(*up, *known, direct_of(seeds@, produced[i].0.deep_model()), *g,
                list_at(strict@, produced[i].0.deep_model()))))]
    // A list that is there is the right one, whenever it was put there.
    #[cfg_attr(creusot, invariant(forall<a: A::DeepModelTy> kept@.lookup(a) != None
        ==> kept_ok(*up, *known, direct_of(seeds@, a), *g, list_at(kept@, a))))]
    #[cfg_attr(creusot, invariant(forall<a: A::DeepModelTy> strict@.lookup(a) != None
        ==> strict_ok(*up, *known, direct_of(seeds@, a), *g, list_at(strict@, a))))]
    #[cfg_attr(creusot, invariant(forall<a: A::DeepModelTy> by0.lookup(a) == None
        ==> kept@.lookup(a) == None && strict@.lookup(a) == None))]
    #[cfg_attr(creusot, variant(by0.len() - produced.len()))]
    for (account, queue) in by_account {
        proof_assert!(by0.lookup(account.deep_model()) == Some(queue));
        proof_assert!(queue@ == direct_of(seeds@, account.deep_model()));
        let Some((account_kept, account_strict)) = sets_above(queue, view, group) else {
            return None;
        };
        // A list left out is empty, and so is right too.
        proof_assert!(account_strict@.len() == 0 ==> strict_ok(*up, *known,
            direct_of(seeds@, account.deep_model()), *g, Seq::empty()));
        proof_assert!(account_kept@.len() == 0 ==> kept_ok(*up, *known,
            direct_of(seeds@, account.deep_model()), *g, Seq::empty()));
        if !account_strict.is_empty() {
            strict.insert(account, account_strict);
        }
        if !account_kept.is_empty() {
            kept.insert(account, account_kept);
        }
    }
    // An account with no queue has no seed, and so no set above it.
    proof_assert!(forall<a: A::DeepModelTy> by0.lookup(a) == None ==> {
        lemma_no_start(*up, direct_of(seeds@, a));
        all_known(*up, *known, direct_of(seeds@, a))
            && kept_ok(*up, *known, direct_of(seeds@, a), *g, Seq::empty())
            && strict_ok(*up, *known, direct_of(seeds@, a), *g, Seq::empty())
    });
    proof_assert!(forall<a: A::DeepModelTy> by0.lookup(a) != None
        ==> all_known(*up, *known, direct_of(seeds@, a))
            && kept_ok(*up, *known, direct_of(seeds@, a), *g, list_at(kept@, a))
            && strict_ok(*up, *known, direct_of(seeds@, a), *g, list_at(strict@, a)));
    Some(Expansion { kept, strict })
}

/// The pairs (strict set above the entry's account, the entry's key), over
/// the entries `(accounts[i], keys[i])`, sorted and each once.
#[cfg_attr(creusot, ensures(forall<i: Int, j: Int> 0 <= i && i < j && j < result@.len()
    ==> result.deep_model()[i] < result.deep_model()[j]))]
#[cfg_attr(creusot, ensures(forall<n: N::DeepModelTy, key: K::DeepModelTy>
    pair_in(result@, n, key) == locked(strict@, accounts@, keys@, accounts@.len(), n, key)))]
pub fn lock_pairs<N: OrdId, A: Id, K: OrdId>(
    strict: &HashMap<A, Vec<N>>,
    accounts: &[A],
    keys: &[K],
) -> Vec<(N, K)> {
    let mut pairs: Vec<(N, K)> = Vec::new();
    let mut index: usize = 0;
    #[cfg_attr(creusot, invariant(index@ <= accounts@.len()))]
    #[cfg_attr(creusot, invariant(forall<n: N::DeepModelTy, key: K::DeepModelTy>
        pair_in(pairs@, n, key) == locked(strict@, accounts@, keys@, index@, n, key)))]
    #[cfg_attr(creusot, variant(accounts@.len() - index@))]
    while let Some(account) = accounts.get(index) {
        let Some(key) = keys.get(index) else {
            break;
        };
        #[cfg(creusot)]
        let pairs0 = snapshot!(pairs@);
        if let Some(sets) = strict.get(account) {
            proof_assert!(sets@ == list_at(strict@, account.deep_model()));
            let mut j: usize = 0;
            #[cfg_attr(creusot, invariant(j@ <= sets@.len()))]
            #[cfg_attr(creusot, invariant(forall<n: N::DeepModelTy, other: K::DeepModelTy>
                pair_in(pairs@, n, other) == (pair_in(*pairs0, n, other)
                    || (other == key.deep_model()
                        && has(sets@.subsequence(0, j@), n)))))]
            #[cfg_attr(creusot, variant(sets@.len() - j@))]
            while let Some(set) = sets.get(j) {
                proof_assert!({
                    lemma_pair_in_snoc(pairs@, (*set, *key));
                    lemma_has_snoc_iff(sets@.subsequence(0, j@), *set);
                    true
                });
                proof_assert!(sets@.subsequence(0, j@ + 1) == sets@.subsequence(0, j@).snoc(*set));
                pairs.push((*set, *key));
                j = j.saturating_add(1);
            }
            proof_assert!(sets@.subsequence(0, j@) == sets@);
        }
        proof_assert!(forall<n: N::DeepModelTy, other: K::DeepModelTy>
            locked(strict@, accounts@, keys@, index@ + 1, n, other)
            == (locked(strict@, accounts@, keys@, index@, n, other)
                || (other == key.deep_model()
                    && has(list_at(strict@, account.deep_model()), n))));
        index = index.saturating_add(1);
    }
    // Past the shorter of the two lists there is no entry.
    proof_assert!(forall<n: N::DeepModelTy, key: K::DeepModelTy>
        locked(strict@, accounts@, keys@, index@, n, key)
        == locked(strict@, accounts@, keys@, accounts@.len(), n, key));
    #[cfg(creusot)]
    let unsorted = snapshot!(pairs@);
    pairs.sort_unstable();
    #[cfg(creusot)]
    let sorted = snapshot!(pairs);
    proof_assert!(forall<n: N::DeepModelTy, key: K::DeepModelTy>
        pair_in(pairs@, n, key) == pair_in(*unsorted, n, key));
    pairs.dedup();
    proof_assert!(forall<n: N::DeepModelTy, key: K::DeepModelTy>
        pair_in(pairs@, n, key) == pair_in(sorted@, n, key));
    proof_assert!(pairs.deep_model().sorted());
    proof_assert!(forall<i: Int, j: Int> 0 <= i && i < j && j < pairs@.len() ==> {
        lemma_sorted_strict(pairs.deep_model(), i, j);
        pairs.deep_model()[i] < pairs.deep_model()[j]
    });
    pairs
}
