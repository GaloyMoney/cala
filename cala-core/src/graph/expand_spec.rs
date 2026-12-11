//! Specifications and lemmas for the walks up from an account's direct
//! sets. This module exists only under `cfg(creusot)`; nothing here is
//! executable. See `VERIFICATION.md`.
//!
//! A climb is a sequence of integers: the position of one of the direct
//! sets, then, for each step up, the position of the container taken in the
//! list of the set it leaves. Two climbs are the same only when they start
//! at the same entry and take the same entries, so a set listed twice gives
//! two climbs.

use std::collections::VecDeque;

use creusot_std::{
    logic::{FMap, FSet, Int, Mapping, OrdLogic, Seq, such_that},
    macros::*,
};

use super::{
    AccountEdge, Id, SetMeta,
    set_spec::{init, list_at},
    spec::{distinct, has, lemma_has_snoc},
};

/// The queue under `key`, empty when `key` is not a key.
#[logic(open)]
pub fn queue_at<K, N>(queues: FMap<K, VecDeque<N>>, key: K) -> Seq<N> {
    pearlite! {
        match queues.lookup(key) {
            Some(queue) => queue@,
            None => Seq::empty(),
        }
    }
}

/// The sets the account `a` is directly in, in seed order.
#[logic(open)]
#[variant(seeds.len())]
pub fn direct_of<N: Id, A: Id>(seeds: Seq<AccountEdge<N, A>>, a: A::DeepModelTy) -> Seq<N> {
    pearlite! {
        if seeds.len() <= 0 {
            Seq::empty()
        } else if seeds[seeds.len() - 1].account.deep_model() == a {
            direct_of(init(seeds), a).snoc(seeds[seeds.len() - 1].container)
        } else {
            direct_of(init(seeds), a)
        }
    }
}

/// What one more seed adds to each account.
#[logic]
#[ensures(forall<a: A::DeepModelTy> direct_of(seeds.snoc(seed), a)
    == if seed.account.deep_model() == a {
        direct_of(seeds, a).snoc(seed.container)
    } else {
        direct_of(seeds, a)
    })]
pub fn lemma_direct_snoc<N: Id, A: Id>(seeds: Seq<AccountEdge<N, A>>, seed: AccountEdge<N, A>) {
    proof_assert!(init(seeds.snoc(seed)) == seeds);
    proof_assert!(seeds.snoc(seed)[seeds.len()] == seed);
}

/// The direct sets over two lists of seeds are those of the first followed
/// by those of the second.
#[logic]
#[ensures(direct_of(p.concat(e), a) == direct_of(p, a).concat(direct_of(e, a)))]
#[variant(e.len())]
pub fn lemma_direct_concat<N: Id, A: Id>(
    p: Seq<AccountEdge<N, A>>,
    e: Seq<AccountEdge<N, A>>,
    a: A::DeepModelTy,
) {
    pearlite! {
        if e.len() > 0 {
            lemma_direct_concat(p, init(e), a);
            proof_assert!(init(p.concat(e)) == p.concat(init(e)));
            proof_assert!(p.concat(e)[p.len() + e.len() - 1] == e[e.len() - 1]);
            proof_assert!(direct_of(p, a).concat(direct_of(init(e), a)).snoc(e[e.len() - 1].container)
                == direct_of(p, a).concat(direct_of(init(e), a).snoc(e[e.len() - 1].container)))
        } else {
            proof_assert!(p.concat(e) == p);
            proof_assert!(direct_of(p, a).concat(Seq::empty()) == direct_of(p, a))
        }
    }
}

/// The set a climb from `starts` ends at.
#[logic(open)]
#[variant(c.len())]
pub fn top<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    c: Seq<Int>,
) -> N::DeepModelTy {
    pearlite! {
        if c.len() <= 1 {
            starts[c[0]].deep_model()
        } else {
            up.get(top(up, starts, init(c)))[c[c.len() - 1]].deep_model()
        }
    }
}

/// `c` is a climb from `starts`: it begins at one of them, and every step
/// takes an entry of the list of the set it leaves.
#[logic(open)]
#[variant(c.len())]
pub fn climbs<N: Id>(up: Mapping<N::DeepModelTy, Seq<N>>, starts: Seq<N>, c: Seq<Int>) -> bool {
    pearlite! {
        if c.len() <= 0 {
            false
        } else if c.len() == 1 {
            0 <= c[0] && c[0] < starts.len()
        } else {
            climbs(up, starts, init(c))
                && 0 <= c[c.len() - 1]
                && c[c.len() - 1] < up.get(top(up, starts, init(c))).len()
        }
    }
}

/// The set `s` is one of `starts` or is above one.
#[logic(open)]
pub fn above<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    s: N::DeepModelTy,
) -> bool {
    pearlite! { exists<c: Seq<Int>> climbs(up, starts, c) && top(up, starts, c) == s }
}

/// Every set at or above one of `starts` is known.
#[logic(open)]
pub fn all_known<N: Id, J>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    known: Mapping<N::DeepModelTy, Option<SetMeta<J>>>,
    starts: Seq<N>,
) -> bool {
    pearlite! {
        forall<c: Seq<Int>> climbs(up, starts, c) ==> known.get(top(up, starts, c)) != None
    }
}

/// Some set at or above one of `starts` is unknown.
#[logic(open)]
pub fn unknown_above<N: Id, J>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    known: Mapping<N::DeepModelTy, Option<SetMeta<J>>>,
    starts: Seq<N>,
) -> bool {
    pearlite! {
        exists<c: Seq<Int>> climbs(up, starts, c) && known.get(top(up, starts, c)) == None
    }
}

/// The climb that stays at one of the starts.
#[logic]
#[requires(0 <= j && j < starts.len())]
#[ensures(climbs(up, starts, Seq::singleton(j)))]
#[ensures(top(up, starts, Seq::singleton(j)) == starts[j].deep_model())]
#[ensures(above(up, starts, starts[j].deep_model()))]
pub fn lemma_climb_seed<N: Id>(up: Mapping<N::DeepModelTy, Seq<N>>, starts: Seq<N>, j: Int) {
    proof_assert!(Seq::singleton(j)[0] == j);
    proof_assert!(Seq::singleton(j).len() == 1);
}

/// A climb goes on through an entry of the list of the set it is at.
#[logic]
#[requires(climbs(up, starts, c))]
#[requires(0 <= k && k < up.get(top(up, starts, c)).len())]
#[ensures(climbs(up, starts, c.snoc(k)))]
#[ensures(top(up, starts, c.snoc(k)) == up.get(top(up, starts, c))[k].deep_model())]
pub fn lemma_climb_step<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    c: Seq<Int>,
    k: Int,
) {
    proof_assert!(init(c.snoc(k)) == c);
    proof_assert!(c.snoc(k)[c.len()] == k);
    proof_assert!(c.len() >= 1);
}

/// The containers of a set above the starts are above them.
#[logic]
#[requires(above(up, starts, s))]
#[requires(0 <= k && k < up.get(s).len())]
#[ensures(above(up, starts, up.get(s)[k].deep_model()))]
pub fn lemma_above_step<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    s: N::DeepModelTy,
    k: Int,
) {
    pearlite! {
        let c = such_that(|c: Seq<Int>| climbs(up, starts, c) && top(up, starts, c) == s);
        lemma_climb_step(up, starts, c, k)
    }
}

/// `inside` holds the starts and the containers of every set it holds.
#[logic(open)]
pub fn up_closed<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    inside: Mapping<N::DeepModelTy, bool>,
) -> bool {
    pearlite! {
        (forall<j: Int> 0 <= j && j < starts.len() ==> inside.get(starts[j].deep_model()))
        && (forall<x: N::DeepModelTy, k: Int> inside.get(x) && 0 <= k && k < up.get(x).len()
            ==> inside.get(up.get(x)[k].deep_model()))
    }
}

/// A climb ends inside a closed set.
#[logic]
#[requires(up_closed(up, starts, inside))]
#[requires(climbs(up, starts, c))]
#[ensures(inside.get(top(up, starts, c)))]
#[variant(c.len())]
pub fn lemma_climb_closed<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    inside: Mapping<N::DeepModelTy, bool>,
    c: Seq<Int>,
) {
    pearlite! {
        if c.len() > 1 {
            lemma_climb_closed(up, starts, inside, init(c))
        }
    }
}

/// A closed set holds every set above the starts.
#[logic]
#[requires(up_closed(up, starts, inside))]
#[ensures(forall<s: N::DeepModelTy> above(up, starts, s) ==> inside.get(s))]
pub fn lemma_above_closed<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    inside: Mapping<N::DeepModelTy, bool>,
) {
    proof_assert!(forall<c: Seq<Int>> climbs(up, starts, c) ==> {
        lemma_climb_closed(up, starts, inside, c);
        inside.get(top(up, starts, c))
    });
}

/// The first `m` entries of a climb are a climb, and each further entry is
/// a position in the list of the set the climb is at.
#[logic]
#[requires(climbs(up, starts, c))]
#[requires(1 <= m && m <= c.len())]
#[ensures(climbs(up, starts, c.subsequence(0, m)))]
#[ensures(0 <= c[0] && c[0] < starts.len())]
#[ensures(m < c.len() ==> 0 <= c[m]
    && c[m] < up.get(top(up, starts, c.subsequence(0, m))).len())]
#[variant(c.len())]
pub fn lemma_climb_cut<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    c: Seq<Int>,
    m: Int,
) {
    pearlite! {
        if m == c.len() {
            proof_assert!(c.subsequence(0, m) == c);
            if c.len() > 1 {
                lemma_climb_cut(up, starts, init(c), 1)
            }
        } else {
            proof_assert!(init(c).subsequence(0, m) == c.subsequence(0, m));
            lemma_climb_cut(up, starts, init(c), m);
            if m == c.len() - 1 {
                proof_assert!(c.subsequence(0, m) == init(c))
            }
        }
    }
}

/// The meta puts the set in the group `g`.
#[logic(open)]
pub fn in_group<J: Id>(meta: Option<SetMeta<J>>, g: J::DeepModelTy) -> bool {
    pearlite! {
        match meta {
            Some(meta) => meta.group.deep_model() == g,
            None => false,
        }
    }
}

/// In the group `g` and not lazy.
#[logic(open)]
pub fn in_strict<J: Id>(meta: Option<SetMeta<J>>, g: J::DeepModelTy) -> bool {
    pearlite! {
        match meta {
            Some(meta) => meta.group.deep_model() == g && !meta.lazy,
            None => false,
        }
    }
}

/// `kept` lists, each once, the sets at or above `starts` that are in the
/// group `g`.
#[logic(open)]
pub fn kept_ok<N: Id, J: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    known: Mapping<N::DeepModelTy, Option<SetMeta<J>>>,
    starts: Seq<N>,
    g: J::DeepModelTy,
    kept: Seq<N>,
) -> bool {
    pearlite! {
        distinct(kept)
        && (forall<s: N::DeepModelTy> has(kept, s)
            == (above(up, starts, s) && in_group(known.get(s), g)))
    }
}

/// `strict` lists, each once, the sets at or above `starts` that are in
/// the group `g` and not lazy.
#[logic(open)]
pub fn strict_ok<N: Id, J: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    known: Mapping<N::DeepModelTy, Option<SetMeta<J>>>,
    starts: Seq<N>,
    g: J::DeepModelTy,
    strict: Seq<N>,
) -> bool {
    pearlite! {
        distinct(strict)
        && (forall<s: N::DeepModelTy> has(strict, s)
            == (above(up, starts, s) && in_strict(known.get(s), g)))
    }
}

/// No set is at or above an empty list of starts.
#[logic]
#[requires(starts.len() == 0)]
#[ensures(forall<c: Seq<Int>> !climbs(up, starts, c))]
#[ensures(forall<s: N::DeepModelTy> !above(up, starts, s))]
pub fn lemma_no_start<N: Id>(up: Mapping<N::DeepModelTy, Seq<N>>, starts: Seq<N>) {
    proof_assert!(forall<c: Seq<Int>> climbs(up, starts, c) ==> {
        lemma_climb_cut(up, starts, c, 1);
        false
    });
}

/// The head of a sequence, or an element of its tail.
#[logic]
#[requires(s.len() > 0)]
#[ensures(forall<m: N::DeepModelTy> has(s, m)
    == (m == s[0].deep_model() || has(s.subsequence(1, s.len()), m)))]
pub fn lemma_has_tail<N: Id>(s: Seq<N>) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() - 1
        ==> s.subsequence(1, s.len())[k] == s[k + 1]);
    proof_assert!(forall<k: Int> 1 <= k && k < s.len()
        ==> s.subsequence(1, s.len())[k - 1] == s[k]);
}

/// Some set is reached from `starts` along two climbs.
#[logic(open)]
pub fn twice<N: Id>(up: Mapping<N::DeepModelTy, Seq<N>>, starts: Seq<N>) -> bool {
    pearlite! {
        exists<c1: Seq<Int>, c2: Seq<Int>> c1 != c2
            && climbs(up, starts, c1) && climbs(up, starts, c2)
            && top(up, starts, c1) == top(up, starts, c2)
    }
}

/// `p` is the beginning of `c`, or all of it.
#[logic(open)]
pub fn prefix(p: Seq<Int>, c: Seq<Int>) -> bool {
    pearlite! {
        p.len() <= c.len() && (forall<i: Int> 0 <= i && i < p.len() ==> p[i] == c[i])
    }
}

/// Some route is the beginning of `c`.
#[logic(open)]
pub fn covered(routes: Seq<Seq<Int>>, c: Seq<Int>) -> bool {
    pearlite! { exists<k: Int> 0 <= k && k < routes.len() && prefix(routes[k], c) }
}

/// Route `k` is the beginning of `c`.
#[logic]
#[requires(0 <= k && k < routes.len())]
#[requires(prefix(routes[k], c))]
#[ensures(covered(routes, c))]
pub fn lemma_covered_at(routes: Seq<Seq<Int>>, k: Int, c: Seq<Int>) {}

/// A sequence begins with its first entry.
#[logic]
#[requires(c.len() >= 1)]
#[ensures(prefix(Seq::singleton(c[0]), c))]
pub fn lemma_prefix_single(c: Seq<Int>) {
    proof_assert!(Seq::singleton(c[0]).len() == 1);
    proof_assert!(Seq::singleton(c[0])[0] == c[0]);
}

/// A longer sequence that begins with `p` begins with `p` and its next
/// entry.
#[logic]
#[requires(prefix(p, c))]
#[requires(p.len() < c.len())]
#[ensures(prefix(p.snoc(c[p.len()]), c))]
#[ensures(c.subsequence(0, p.len()) == p)]
pub fn lemma_prefix_next(p: Seq<Int>, c: Seq<Int>) {
    proof_assert!(forall<i: Int> 0 <= i && i < p.len() ==> p.snoc(c[p.len()])[i] == p[i]);
    proof_assert!(p.snoc(c[p.len()])[p.len()] == c[p.len()]);
    proof_assert!(p.snoc(c[p.len()]).len() == p.len() + 1);
    proof_assert!(forall<i: Int> 0 <= i && i < p.len() ==> c.subsequence(0, p.len())[i] == p[i]);
}

/// A sequence that begins with `p` and is no longer is `p`.
#[logic]
#[requires(prefix(p, c))]
#[requires(p.len() == c.len())]
#[ensures(p == c)]
pub fn lemma_prefix_whole(p: Seq<Int>, c: Seq<Int>) {
    proof_assert!(p.ext_eq(c));
}

/// A climb that begins with the climb `p` and is longer takes, next, an
/// entry of the list of the set `p` ends at.
#[logic]
#[requires(climbs(up, starts, c))]
#[requires(prefix(p, c))]
#[requires(1 <= p.len() && p.len() < c.len())]
#[ensures(0 <= c[p.len()] && c[p.len()] < up.get(top(up, starts, p)).len())]
pub fn lemma_climb_next<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    c: Seq<Int>,
    p: Seq<Int>,
) {
    lemma_prefix_next(p, c);
    lemma_climb_cut(up, starts, c, p.len());
}

/// Each route is a climb that ends at the set waiting at the same place in
/// the queue.
#[logic(open)]
pub fn tracked<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    queue: Seq<N>,
    routes: Seq<Seq<Int>>,
) -> bool {
    pearlite! {
        routes.len() == queue.len()
        && (forall<k: Int> 0 <= k && k < routes.len()
            ==> climbs(up, starts, routes[k])
                && top(up, starts, routes[k]) == queue[k].deep_model())
    }
}

/// Every climb either ends at a reached set and is the climb recorded for
/// it, or begins with a route.
#[logic(open)]
pub fn complete<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    reached: FSet<N::DeepModelTy>,
    via: Mapping<N::DeepModelTy, Seq<Int>>,
    routes: Seq<Seq<Int>>,
) -> bool {
    pearlite! {
        forall<c: Seq<Int>> climbs(up, starts, c)
            ==> (reached.contains(&top(up, starts, c)) && via.get(top(up, starts, c)) == c)
                || covered(routes, c)
    }
}

/// No route is the beginning of a recorded climb or of another route.
#[logic(open)]
pub fn apart<T>(reached: FSet<T>, via: Mapping<T, Seq<Int>>, routes: Seq<Seq<Int>>) -> bool {
    pearlite! {
        (forall<k: Int, s: T> 0 <= k && k < routes.len() && reached.contains(&s)
            ==> !prefix(routes[k], via.get(s)))
        && (forall<j: Int, k: Int> 0 <= j && j < routes.len() && 0 <= k && k < routes.len()
            && j != k ==> !prefix(routes[j], routes[k]))
    }
}

/// The routes after the first one is taken off and the climbs through each
/// of `n` entries are put behind the others.
#[logic(open)]
pub fn advanced(routes: Seq<Seq<Int>>, routes2: Seq<Seq<Int>>, n: Int) -> bool {
    pearlite! {
        routes.len() > 0
        && 0 <= n
        && routes2.len() == routes.len() - 1 + n
        && (forall<k: Int> 0 <= k && k < routes.len() - 1 ==> routes2[k] == routes[k + 1])
        && (forall<k: Int> routes.len() - 1 <= k && k < routes2.len()
            ==> routes2[k] == routes[0].snoc(k - (routes.len() - 1)))
    }
}

/// The climbs that stay at each of `n` starts.
#[logic(open)]
pub fn firsts(n: Int) -> Seq<Seq<Int>> {
    pearlite! { Seq::create(n, |k: Int| Seq::singleton(k)) }
}

/// A climb begins with the route of its start.
#[logic]
#[requires(climbs(up, starts, c))]
#[ensures(result)]
#[ensures(covered(firsts(starts.len()), c))]
pub fn lemma_start_covered<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    c: Seq<Int>,
) -> bool {
    pearlite! {
        lemma_climb_cut(up, starts, c, 1);
        lemma_prefix_single(c);
        proof_assert!(firsts(starts.len())[c[0]] == Seq::singleton(c[0]));
        lemma_covered_at(firsts(starts.len()), c[0], c);
        true
    }
}

/// Before the walk, every climb begins with the route of its start.
#[logic]
#[ensures(result)]
#[ensures(tracked(up, starts, starts, firsts(starts.len())))]
#[ensures(complete(up, starts, FSet::empty(), via, firsts(starts.len())))]
#[ensures(apart(FSet::<N::DeepModelTy>::empty(), via, firsts(starts.len())))]
pub fn lemma_start<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    via: Mapping<N::DeepModelTy, Seq<Int>>,
) -> bool {
    pearlite! {
        let routes = firsts(starts.len());
        proof_assert!(routes.len() == starts.len());
        proof_assert!(forall<k: Int> 0 <= k && k < routes.len()
            ==> routes[k] == Seq::singleton(k) && routes[k].len() == 1 && routes[k][0] == k);
        proof_assert!(forall<k: Int> 0 <= k && k < routes.len() ==> {
            lemma_climb_seed(up, starts, k);
            climbs(up, starts, routes[k]) && top(up, starts, routes[k]) == starts[k].deep_model()
        });
        proof_assert!(forall<c: Seq<Int>> climbs(up, starts, c)
            ==> lemma_start_covered(up, starts, c) && covered(routes, c));
        proof_assert!(forall<j: Int, k: Int> 0 <= j && j < routes.len() && 0 <= k
            && k < routes.len() && j != k ==> !prefix(routes[j], routes[k]));
        true
    }
}

/// A climb that began with the first route is that route or begins with
/// one of the routes put behind the others; a climb that began with another
/// route still does.
#[logic]
#[requires(advanced(routes, routes2, up.get(top(up, starts, routes[0])).len()))]
#[requires(climbs(up, starts, routes[0]))]
#[requires(climbs(up, starts, c))]
#[requires(covered(routes, c))]
#[ensures(c == routes[0] || covered(routes2, c))]
pub fn lemma_advance_one<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    routes: Seq<Seq<Int>>,
    routes2: Seq<Seq<Int>>,
    c: Seq<Int>,
) {
    pearlite! {
        let first = routes[0];
        let old = routes.len() - 1;
        let k = such_that(|k: Int| 0 <= k && k < routes.len() && prefix(routes[k], c));
        if k >= 1 {
            proof_assert!(routes2[k - 1] == routes[k]);
            lemma_covered_at(routes2, k - 1, c)
        } else if c.len() == first.len() {
            lemma_prefix_whole(first, c)
        } else {
            lemma_climb_cut(up, starts, c, 1);
            proof_assert!(first.len() >= 1);
            lemma_climb_next(up, starts, c, first);
            lemma_prefix_next(first, c);
            proof_assert!(routes2[old + c[first.len()]] == first.snoc(c[first.len()]));
            lemma_covered_at(routes2, old + c[first.len()], c)
        }
    }
}

/// One step of the walk, at a set not reached before: its climb is
/// recorded, and the climbs through its containers wait in its place.
#[logic]
#[requires(advanced(routes, routes2, up.get(top(up, starts, routes[0])).len()))]
#[requires(climbs(up, starts, routes[0]))]
#[requires(!reached.contains(&top(up, starts, routes[0])))]
#[requires(complete(up, starts, reached, via, routes))]
#[requires(apart(reached, via, routes))]
#[ensures(result)]
#[ensures(complete(up, starts, reached.add(top(up, starts, routes[0])),
    via.set(top(up, starts, routes[0]), routes[0]), routes2))]
#[ensures(apart(reached.add(top(up, starts, routes[0])),
    via.set(top(up, starts, routes[0]), routes[0]), routes2))]
pub fn lemma_advance<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    reached: FSet<N::DeepModelTy>,
    via: Mapping<N::DeepModelTy, Seq<Int>>,
    routes: Seq<Seq<Int>>,
    routes2: Seq<Seq<Int>>,
) -> bool {
    pearlite! {
        let first = routes[0];
        let s = top(up, starts, first);
        let n = up.get(s).len();
        let reached2 = reached.add(s);
        let via2 = via.set(s, first);
        let old = routes.len() - 1;
        proof_assert!(forall<k: Int> 0 <= k && k < n
            ==> routes2[old + k] == first.snoc(k) && routes2[old + k].len() == first.len() + 1
                && routes2[old + k][first.len()] == k
                && (forall<i: Int> 0 <= i && i < first.len() ==> routes2[old + k][i] == first[i]));
        proof_assert!(forall<c: Seq<Int>> climbs(up, starts, c) && covered(routes, c) ==> {
            lemma_advance_one(up, starts, routes, routes2, c);
            (top(up, starts, c) == s && c == first) || covered(routes2, c)
        });
        proof_assert!(complete(up, starts, reached2, via2, routes2));
        // The new routes are longer than the first one, which no other
        // route and no recorded climb began with or was the beginning of.
        proof_assert!(forall<k: Int> 0 <= k && k < old
            ==> routes2[k] == routes[k + 1]
                && !prefix(routes2[k], first) && !prefix(first, routes2[k]));
        proof_assert!(forall<k: Int, t: N::DeepModelTy> 0 <= k && k < n && reached.contains(&t)
            ==> !prefix(first, via.get(t)) && !prefix(routes2[old + k], via.get(t)));
        proof_assert!(forall<k: Int> 0 <= k && k < n ==> !prefix(routes2[old + k], first));
        proof_assert!(forall<k: Int, t: N::DeepModelTy> 0 <= k && k < routes2.len()
            && reached2.contains(&t) ==> !prefix(routes2[k], via2.get(t)));
        proof_assert!(forall<j: Int, k: Int> 0 <= j && j < old && 0 <= k && k < n
            ==> !prefix(routes2[j], routes2[old + k]) && !prefix(routes2[old + k], routes2[j]));
        proof_assert!(forall<j: Int, k: Int> 0 <= j && j < n && 0 <= k && k < n && j != k
            ==> !prefix(routes2[old + j], routes2[old + k]));
        proof_assert!(forall<j: Int, k: Int> 0 <= j && j < routes2.len() && 0 <= k
            && k < routes2.len() && j != k ==> !prefix(routes2[j], routes2[k]));
        true
    }
}

/// When no route is left, every climb is the one recorded for its set: no
/// two climbs end at the same set.
#[logic]
#[requires(complete(up, starts, reached, via, Seq::empty()))]
#[ensures(!twice(up, starts))]
#[ensures(forall<c: Seq<Int>> climbs(up, starts, c) ==> reached.contains(&top(up, starts, c)))]
pub fn lemma_walked<N: Id>(
    up: Mapping<N::DeepModelTy, Seq<N>>,
    starts: Seq<N>,
    reached: FSet<N::DeepModelTy>,
    via: Mapping<N::DeepModelTy, Seq<Int>>,
) {
    proof_assert!(forall<c: Seq<Int>> !covered(Seq::empty(), c));
}

/// Some element of `s` is the pair of the set `n` and the key `key`.
#[logic(open)]
pub fn pair_in<N: Id, K: Id>(s: Seq<(N, K)>, n: N::DeepModelTy, key: K::DeepModelTy) -> bool {
    pearlite! {
        exists<j: Int> 0 <= j && j < s.len()
            && s[j].0.deep_model() == n && s[j].1.deep_model() == key
    }
}

/// Among the first `upto` entries `(accounts[i], keys[i])`, one has the key
/// `key` and an account with `n` in its list.
#[logic(open)]
pub fn locked<N: Id, A: Id, K: Id>(
    strict: FMap<A::DeepModelTy, Vec<N>>,
    accounts: Seq<A>,
    keys: Seq<K>,
    upto: Int,
    n: N::DeepModelTy,
    key: K::DeepModelTy,
) -> bool {
    pearlite! {
        exists<i: Int> 0 <= i && i < upto && i < accounts.len() && i < keys.len()
            && keys[i].deep_model() == key
            && has(list_at(strict, accounts[i].deep_model()), n)
    }
}

/// The pairs of an appended list are the old ones and the new one.
#[logic]
#[ensures(forall<n: N::DeepModelTy, key: K::DeepModelTy> pair_in(s.snoc(x), n, key)
    == (pair_in(s, n, key) || (x.0.deep_model() == n && x.1.deep_model() == key)))]
pub fn lemma_pair_in_snoc<N: Id, K: Id>(s: Seq<(N, K)>, x: (N, K)) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() ==> s.snoc(x)[k] == s[k]);
    proof_assert!(s.snoc(x)[s.len()] == x);
}

/// A sorted sequence whose neighbours differ increases strictly.
#[logic]
#[requires(s.sorted())]
#[requires(forall<k: Int> 0 <= k && k + 1 < s.len() ==> s[k] != s[k + 1])]
#[requires(0 <= i && i < j && j < s.len())]
#[ensures(s[i] < s[j])]
#[variant(j - i)]
pub fn lemma_sorted_strict<T: OrdLogic>(s: Seq<T>, i: Int, j: Int) {
    pearlite! {
        if i + 1 < j {
            lemma_sorted_strict(s, i + 1, j)
        }
    }
}

/// The elements of an appended list are the old ones and the new one.
#[logic]
#[ensures(forall<m: N::DeepModelTy> has(s.snoc(x), m) == (has(s, m) || m == x.deep_model()))]
pub fn lemma_has_snoc_iff<N: Id>(s: Seq<N>, x: N) {
    lemma_has_snoc(s, x);
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() ==> s.snoc(x)[k] == s[k]);
    proof_assert!(s.snoc(x)[s.len()] == x);
}
