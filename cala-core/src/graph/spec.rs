//! Specifications and lemmas for the graph proofs. This module exists only
//! under `cfg(creusot)`; nothing here is executable. See `VERIFICATION.md`.
//!
//! The edges are a sequence, and a path is a sequence of indices into it, so
//! the same edge listed twice gives two paths. Nodes are compared by their
//! logical models throughout.

use creusot_std::{
    logic::{FMap, FSet, Int, Mapping, Seq, such_that, try_such_that},
    macros::*,
};

use super::{AccountEdge, Id, SetEdge};

/// The model of the container of edge `i`.
#[logic(open, inline)]
pub fn src<N: Id>(e: Seq<SetEdge<N>>, i: Int) -> N::DeepModelTy {
    pearlite! { e[i].container.deep_model() }
}

/// The model of the member of edge `i`.
#[logic(open, inline)]
pub fn dst<N: Id>(e: Seq<SetEdge<N>>, i: Int) -> N::DeepModelTy {
    pearlite! { e[i].member.deep_model() }
}

/// `p` is a path in `e` from the set `a` down to the set `b`: a non-empty
/// sequence of edge indices, each edge's member being the next one's
/// container.
#[logic(open)]
pub fn path<N: Id>(e: Seq<SetEdge<N>>, p: Seq<Int>, a: N::DeepModelTy, b: N::DeepModelTy) -> bool {
    pearlite! {
        p.len() >= 1
        && (forall<k: Int> 0 <= k && k < p.len() ==> 0 <= p[k] && p[k] < e.len())
        && src(e, p[0]) == a
        && dst(e, p[p.len() - 1]) == b
        && (forall<k: Int> 0 <= k && k + 1 < p.len() ==> dst(e, p[k]) == src(e, p[k + 1]))
    }
}

/// No set contains itself, directly or through other sets.
#[logic(open)]
pub fn acyclic<N: Id>(e: Seq<SetEdge<N>>) -> bool {
    pearlite! { forall<p: Seq<Int>, a: N::DeepModelTy> !path(e, p, a, a) }
}

/// No path has more than `depth` edges.
#[logic(open)]
pub fn depth_at_most<N: Id>(e: Seq<SetEdge<N>>, depth: Int) -> bool {
    pearlite! {
        forall<p: Seq<Int>, a: N::DeepModelTy, b: N::DeepModelTy> path(e, p, a, b) ==> p.len() <= depth
    }
}

/// `rank` grows by at least one along every edge.
#[logic(open)]
pub fn ranked<N: Id>(e: Seq<SetEdge<N>>, rank: Mapping<N::DeepModelTy, Int>) -> bool {
    pearlite! {
        forall<i: Int> 0 <= i && i < e.len() ==> rank.get(src(e, i)) + 1 <= rank.get(dst(e, i))
    }
}

/// Along a path, a rank grows by at least the length of the path.
#[logic]
#[requires(ranked(e, rank))]
#[requires(path(e, p, a, b))]
#[ensures(rank.get(a) + p.len() <= rank.get(b))]
#[variant(p.len())]
pub fn lemma_path_rank<N: Id>(
    e: Seq<SetEdge<N>>,
    rank: Mapping<N::DeepModelTy, Int>,
    p: Seq<Int>,
    a: N::DeepModelTy,
    b: N::DeepModelTy,
) {
    pearlite! {
        if p.len() > 1 {
            let init = p.subsequence(0, p.len() - 1);
            proof_assert!(path(e, init, a, src(e, p[p.len() - 1])));
            lemma_path_rank(e, rank, init, a, src(e, p[p.len() - 1]))
        }
    }
}

/// A graph with a rank has no cycle.
#[logic]
#[requires(ranked(e, rank))]
#[ensures(acyclic(e))]
pub fn lemma_ranked_acyclic<N: Id>(e: Seq<SetEdge<N>>, rank: Mapping<N::DeepModelTy, Int>) {
    pearlite! {
        let _ = lemma_path_rank::<N>;
    }
}

/// A graph with a rank between 0 and `depth` has no path longer than `depth`.
#[logic]
#[requires(ranked(e, rank))]
#[requires(forall<m: N::DeepModelTy> 0 <= rank.get(m) && rank.get(m) <= depth)]
#[ensures(depth_at_most(e, depth))]
pub fn lemma_ranked_depth<N: Id>(
    e: Seq<SetEdge<N>>,
    rank: Mapping<N::DeepModelTy, Int>,
    depth: Int,
) {
    pearlite! {
        let _ = lemma_path_rank::<N>;
    }
}

/// Some element of `s` has the model `m`.
#[logic(open)]
pub fn has<N: Id>(s: Seq<N>, m: N::DeepModelTy) -> bool {
    pearlite! { exists<k: Int> 0 <= k && k < s.len() && s[k].deep_model() == m }
}

/// No two elements of `s` have the same model.
#[logic(open)]
pub fn distinct<N: Id>(s: Seq<N>) -> bool {
    pearlite! {
        forall<j: Int, k: Int> 0 <= j && j < k && k < s.len() ==> s[j].deep_model() != s[k].deep_model()
    }
}

/// Distinct keys of a map, as many as the map has, are all its keys.
#[logic]
#[requires(distinct(s))]
#[requires(forall<k: Int> 0 <= k && k < s.len() ==> m.lookup(s[k].deep_model()) != None)]
#[requires(s.len() == m.len())]
#[ensures(forall<x: N::DeepModelTy> m.lookup(x) != None ==> has(s, x))]
#[variant(s.len())]
pub fn lemma_distinct_keys_cover<N: Id, V>(m: FMap<N::DeepModelTy, V>, s: Seq<N>) {
    pearlite! {
        if s.len() > 0 {
            let last = s[s.len() - 1].deep_model();
            let init = s.subsequence(0, s.len() - 1);
            lemma_distinct_keys_cover(m.remove(last), init);
            proof_assert!(forall<x: N::DeepModelTy> has(init, x) ==> has(s, x));
            proof_assert!(forall<x: N::DeepModelTy> x != last && m.lookup(x) != None
                ==> m.remove(last).lookup(x) != None)
        } else {
            proof_assert!(m.is_empty_logic())
        }
    }
}

/// Both ends of every edge of `e` are keys of `nodes`.
#[logic(open)]
pub fn nodes_cover<N: Id, V>(nodes: FMap<N::DeepModelTy, V>, e: Seq<SetEdge<N>>) -> bool {
    pearlite! {
        forall<i: Int> 0 <= i && i < e.len()
            ==> nodes.lookup(src(e, i)) != None && nodes.lookup(dst(e, i)) != None
    }
}

/// The depth recorded for `m`, 0 when there is none.
#[logic(open)]
pub fn depth_of<K>(depths: FMap<K, usize>, m: K) -> Int {
    pearlite! {
        match depths.lookup(m) {
            Some(depth) => depth@,
            None => 0,
        }
    }
}

/// Appending to a sequence keeps its elements and adds the new one.
#[logic]
#[ensures(forall<m: N::DeepModelTy> has(s, m) ==> has(s.snoc(x), m))]
#[ensures(has(s.snoc(x), x.deep_model()))]
pub fn lemma_has_snoc<N: Id>(s: Seq<N>, x: N) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() ==> s.snoc(x)[k] == s[k]);
    proof_assert!(s.snoc(x)[s.len()] == x);
}

/// The elements of an appended sequence are the old ones and the new one.
#[logic]
#[ensures(forall<m: N::DeepModelTy> has(s.snoc(x), m) ==> has(s, m) || m == x.deep_model())]
pub fn lemma_has_snoc_inv<N: Id>(s: Seq<N>, x: N) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() ==> s.snoc(x)[k] == s[k]);
    proof_assert!(s.snoc(x)[s.len()] == x);
}

/// Appending an element that is not there keeps a sequence distinct.
#[logic]
#[requires(distinct(s))]
#[requires(!has(s, x.deep_model()))]
#[ensures(distinct(s.snoc(x)))]
pub fn lemma_distinct_snoc<N: Id>(s: Seq<N>, x: N) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() ==> s.snoc(x)[k] == s[k]);
    proof_assert!(s.snoc(x)[s.len()] == x);
}

/// The tail of a distinct sequence is distinct, lacks the head, and holds
/// nothing new.
#[logic]
#[requires(distinct(s))]
#[requires(s.len() > 0)]
#[ensures(distinct(s.subsequence(1, s.len())))]
#[ensures(!has(s.subsequence(1, s.len()), s[0].deep_model()))]
#[ensures(forall<m: N::DeepModelTy> has(s.subsequence(1, s.len()), m) ==> has(s, m))]
pub fn lemma_distinct_tail<N: Id>(s: Seq<N>) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() - 1
        ==> s.subsequence(1, s.len())[k] == s[k + 1]);
}

/// `nodes` lists keys of `counts`, each once, and as many as it has.
#[logic(open)]
pub fn tracks<N: Id, V>(nodes: Seq<N>, counts: FMap<N::DeepModelTy, V>) -> bool {
    pearlite! {
        distinct(nodes)
        && nodes.len() == counts.len()
        && (forall<k: Int> 0 <= k && k < nodes.len() ==> counts.lookup(nodes[k].deep_model()) != None)
    }
}

/// A new key, appended to the list.
#[logic]
#[requires(tracks(nodes, counts))]
#[requires(counts.lookup(node.deep_model()) == None)]
#[ensures(tracks(nodes.snoc(node), counts.add(node.deep_model(), value)))]
pub fn lemma_tracks_push<N: Id, V>(
    nodes: Seq<N>,
    counts: FMap<N::DeepModelTy, V>,
    node: N,
    value: V,
) {
    proof_assert!(forall<k: Int> 0 <= k && k < nodes.len() ==> nodes.snoc(node)[k] == nodes[k]);
    proof_assert!(nodes.snoc(node)[nodes.len()] == node);
    proof_assert!(!has(nodes, node.deep_model()));
    lemma_distinct_snoc(nodes, node);
}

/// A new value for a key that is there.
#[logic]
#[requires(tracks(nodes, counts))]
#[requires(counts.lookup(key) != None)]
#[ensures(tracks(nodes, counts.add(key, value)))]
pub fn lemma_tracks_update<N: Id, V>(
    nodes: Seq<N>,
    counts: FMap<N::DeepModelTy, V>,
    key: N::DeepModelTy,
    value: V,
) {
}

/// The members listed under `w`, none when `w` is not a key.
#[logic(open)]
pub fn listed<N: Id>(children: FMap<N::DeepModelTy, Vec<N>>, w: N::DeepModelTy) -> Seq<N> {
    pearlite! {
        match children.lookup(w) {
            Some(members) => members@,
            None => Seq::empty(),
        }
    }
}

/// The lists of `children` are the edges of `e`, one entry per edge:
/// `slots` names the edge of each entry, in increasing order within a list,
/// and `places` names the entry of each edge.
#[logic(open)]
pub fn slotted<N: Id>(
    children: FMap<N::DeepModelTy, Vec<N>>,
    e: Seq<SetEdge<N>>,
    slots: Mapping<(N::DeepModelTy, Int), Int>,
    places: Mapping<Int, Int>,
) -> bool {
    pearlite! {
        (forall<w: N::DeepModelTy, k: Int> 0 <= k && k < listed(children, w).len()
            ==> 0 <= slots.get((w, k)) && slots.get((w, k)) < e.len()
                && src(e, slots.get((w, k))) == w
                && dst(e, slots.get((w, k))) == listed(children, w)[k].deep_model())
        && (forall<w: N::DeepModelTy, j: Int, k: Int>
            0 <= j && j < k && k < listed(children, w).len()
            ==> slots.get((w, j)) < slots.get((w, k)))
        && (forall<i: Int> 0 <= i && i < e.len()
            ==> 0 <= places.get(i) && places.get(i) < listed(children, src(e, i)).len()
                && slots.get((src(e, i), places.get(i))) == i)
    }
}

/// `p` is a path that ends at `b`.
#[logic(open)]
pub fn path_to<N: Id>(e: Seq<SetEdge<N>>, p: Seq<Int>, b: N::DeepModelTy) -> bool {
    pearlite! { path(e, p, src(e, p[0]), b) }
}

/// The path `p` to the container of edge `i`, or no path when `first`,
/// followed by edge `i`.
#[logic(open)]
pub fn extended(p: Seq<Int>, first: bool, i: Int) -> Seq<Int> {
    pearlite! {
        if first { Seq::singleton(i) } else { p.snoc(i) }
    }
}

/// `extended` is a path to the member of the edge, one longer.
#[logic]
#[requires(0 <= i && i < e.len())]
#[requires(!first ==> path_to(e, p, src(e, i)))]
#[ensures(path_to(e, extended(p, first, i), dst(e, i)))]
#[ensures(extended(p, first, i).len() == if first { 1 } else { p.len() + 1 })]
#[ensures(extended(p, first, i)[extended(p, first, i).len() - 1] == i)]
pub fn lemma_extended<N: Id>(e: Seq<SetEdge<N>>, p: Seq<Int>, first: bool, i: Int) {
    proof_assert!(forall<k: Int> 0 <= k && k < p.len() ==> p.snoc(i)[k] == p[k]);
    proof_assert!(p.snoc(i)[p.len()] == i);
    proof_assert!(Seq::singleton(i)[0] == i);
}

/// The mapping that marks no edge.
#[logic(open)]
pub fn none_done() -> Mapping<Int, bool> {
    pearlite! { |_i: Int| false }
}

/// The number of edges among the first `n` that end at `m` and are not
/// marked by `done`.
#[logic(open)]
#[variant(n)]
pub fn pending<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    m: N::DeepModelTy,
    n: Int,
) -> Int {
    pearlite! {
        if n <= 0 {
            0
        } else {
            pending(e, done, m, n - 1)
                + if dst(e, n - 1) == m && !done.get(n - 1) { 1 } else { 0 }
        }
    }
}

/// Every count of `counts` is the number of unmarked edges into its node.
#[logic(open)]
pub fn exact<N: Id>(
    counts: FMap<N::DeepModelTy, usize>,
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
) -> bool {
    pearlite! {
        forall<m: N::DeepModelTy> match counts.lookup(m) {
            Some(count) => count@ == pending(e, done, m, e.len()),
            None => true,
        }
    }
}

#[logic]
#[requires(0 <= n)]
#[ensures(0 <= pending(e, done, m, n) && pending(e, done, m, n) <= n)]
#[variant(n)]
pub fn lemma_pending_bounds<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    m: N::DeepModelTy,
    n: Int,
) {
    pearlite! {
        if n > 0 {
            lemma_pending_bounds(e, done, m, n - 1)
        }
    }
}

/// A count depends only on the edges and marks it ranges over.
#[logic]
#[requires(forall<i: Int> 0 <= i && i < n ==> e[i] == e2[i] && done.get(i) == done2.get(i))]
#[ensures(pending(e, done, m, n) == pending(e2, done2, m, n))]
#[variant(n)]
pub fn lemma_pending_frame<N: Id>(
    e: Seq<SetEdge<N>>,
    e2: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    done2: Mapping<Int, bool>,
    m: N::DeepModelTy,
    n: Int,
) {
    pearlite! {
        if n > 0 {
            lemma_pending_frame(e, e2, done, done2, m, n - 1)
        }
    }
}

/// Appending an edge adds one to the count of its member and to no other.
#[logic]
#[ensures(forall<m: N::DeepModelTy> pending(e.snoc(x), done, m, e.len() + 1)
    == pending(e, done, m, e.len()) + if x.member.deep_model() == m && !done.get(e.len()) { 1 } else { 0 })]
pub fn lemma_pending_snoc<N: Id>(e: Seq<SetEdge<N>>, x: SetEdge<N>, done: Mapping<Int, bool>) {
    pearlite! {
        proof_assert!(forall<i: Int> 0 <= i && i < e.len() ==> e.snoc(x)[i] == e[i]);
        proof_assert!(e.snoc(x)[e.len()] == x);
        proof_assert!(forall<m: N::DeepModelTy> {
            lemma_pending_frame(e.snoc(x), e, done, done, m, e.len());
            pending(e.snoc(x), done, m, e.len()) == pending(e, done, m, e.len())
        })
    }
}

/// Marking an unmarked edge takes one from the count of its member.
#[logic]
#[requires(!done.get(i))]
#[ensures(pending(e, done.set(i, true), m, n)
    == pending(e, done, m, n) - if 0 <= i && i < n && dst(e, i) == m { 1 } else { 0 })]
#[variant(n)]
pub fn lemma_pending_mark<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    i: Int,
    m: N::DeepModelTy,
    n: Int,
) {
    pearlite! {
        if n > 0 {
            lemma_pending_mark(e, done, i, m, n - 1)
        }
    }
}

/// `lemma_pending_mark` for every node at once.
#[logic]
#[requires(!done.get(i))]
#[ensures(forall<m: N::DeepModelTy> pending(e, done.set(i, true), m, n)
    == pending(e, done, m, n) - if 0 <= i && i < n && dst(e, i) == m { 1 } else { 0 })]
pub fn lemma_pending_mark_all<N: Id>(e: Seq<SetEdge<N>>, done: Mapping<Int, bool>, i: Int, n: Int) {
    pearlite! {
        proof_assert!(forall<m: N::DeepModelTy> {
            lemma_pending_mark(e, done, i, m, n);
            pending(e, done.set(i, true), m, n)
                == pending(e, done, m, n) - if 0 <= i && i < n && dst(e, i) == m { 1 } else { 0 }
        })
    }
}

/// A positive count has an unmarked edge behind it.
#[logic]
#[requires(pending(e, done, m, n) > 0)]
#[ensures(exists<i: Int> 0 <= i && i < n && dst(e, i) == m && !done.get(i))]
#[variant(n)]
pub fn lemma_pending_witness<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    m: N::DeepModelTy,
    n: Int,
) {
    pearlite! {
        if n > 0 && !(dst(e, n - 1) == m && !done.get(n - 1)) {
            lemma_pending_witness(e, done, m, n - 1)
        }
    }
}

/// An unmarked edge makes the count of its member positive.
#[logic]
#[requires(0 <= i && i < n && dst(e, i) == m && !done.get(i))]
#[ensures(pending(e, done, m, n) >= 1)]
#[variant(n)]
pub fn lemma_pending_positive<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    i: Int,
    m: N::DeepModelTy,
    n: Int,
) {
    pearlite! {
        if i < n - 1 {
            lemma_pending_positive(e, done, i, m, n - 1)
        } else {
            lemma_pending_bounds(e, done, m, n - 1)
        }
    }
}

/// A count of zero: every edge into the node is marked.
#[logic]
#[requires(0 <= n)]
#[requires(pending(e, done, m, n) == 0)]
#[ensures(forall<i: Int> 0 <= i && i < n && dst(e, i) == m ==> done.get(i))]
#[variant(n)]
pub fn lemma_pending_zero<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    m: N::DeepModelTy,
    n: Int,
) {
    pearlite! {
        if n > 0 {
            lemma_pending_bounds(e, done, m, n - 1);
            lemma_pending_zero(e, done, m, n - 1)
        }
    }
}

/// No unmarked edge into a node: its count is zero.
#[logic]
#[requires(forall<i: Int> 0 <= i && i < n ==> !(dst(e, i) == m && !done.get(i)))]
#[ensures(pending(e, done, m, n) == 0)]
#[variant(n)]
pub fn lemma_pending_none<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    m: N::DeepModelTy,
    n: Int,
) {
    pearlite! {
        if n > 0 {
            lemma_pending_none(e, done, m, n - 1)
        }
    }
}

/// In `order`, the container of every edge comes before its member.
#[logic(open)]
pub fn topological<N: Id>(e: Seq<SetEdge<N>>, order: Seq<N>) -> bool {
    pearlite! {
        forall<i: Int, b: Int> 0 <= i && i < e.len() && 0 <= b && b < order.len()
            && order[b].deep_model() == dst(e, i)
            ==> exists<a: Int> 0 <= a && a < b && order[a].deep_model() == src(e, i)
    }
}

/// The elements of a sequence without its last, and the last, are those of
/// the sequence.
#[logic]
#[requires(s.len() > 0)]
#[ensures(forall<m: N::DeepModelTy> has(s, m)
    ==> has(s.subsequence(0, s.len() - 1), m) || m == s[s.len() - 1].deep_model())]
#[ensures(forall<m: N::DeepModelTy> has(s.subsequence(0, s.len() - 1), m) ==> has(s, m))]
pub fn lemma_has_init<N: Id>(s: Seq<N>) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() - 1
        ==> s.subsequence(0, s.len() - 1)[k] == s[k]);
}

/// `extended` from a known start: a path from `a` to the member of edge `i`.
#[logic]
#[requires(0 <= i && i < e.len())]
#[requires(first ==> src(e, i) == a)]
#[requires(!first ==> path(e, p, a, src(e, i)))]
#[ensures(path(e, extended(p, first, i), a, dst(e, i)))]
#[ensures(extended(p, first, i)[extended(p, first, i).len() - 1] == i)]
pub fn lemma_extended_from<N: Id>(
    e: Seq<SetEdge<N>>,
    p: Seq<Int>,
    first: bool,
    i: Int,
    a: N::DeepModelTy,
) {
    proof_assert!(forall<k: Int> 0 <= k && k < p.len() ==> p.snoc(i)[k] == p[k]);
    proof_assert!(p.snoc(i)[p.len()] == i);
    proof_assert!(Seq::singleton(i)[0] == i);
}

/// A path that starts inside a set of nodes closed under the edges ends
/// inside it.
#[logic]
#[requires(forall<i: Int> 0 <= i && i < e.len() && inside.get(src(e, i)) ==> inside.get(dst(e, i)))]
#[requires(inside.get(a))]
#[requires(path(e, p, a, b))]
#[ensures(inside.get(b))]
#[variant(p.len())]
pub fn lemma_closed_path<N: Id>(
    e: Seq<SetEdge<N>>,
    inside: Mapping<N::DeepModelTy, bool>,
    p: Seq<Int>,
    a: N::DeepModelTy,
    b: N::DeepModelTy,
) {
    pearlite! {
        if p.len() > 1 {
            let init = p.subsequence(0, p.len() - 1);
            proof_assert!(path(e, init, a, src(e, p[p.len() - 1])));
            lemma_closed_path(e, inside, init, a, src(e, p[p.len() - 1]))
        }
    }
}

/// No path leads out of a set of nodes closed under the edges.
#[logic]
#[requires(forall<i: Int> 0 <= i && i < e.len() && inside.get(src(e, i)) ==> inside.get(dst(e, i)))]
#[requires(inside.get(a))]
#[requires(!inside.get(b))]
#[ensures(forall<p: Seq<Int>> !path(e, p, a, b))]
pub fn lemma_closed_unreachable<N: Id>(
    e: Seq<SetEdge<N>>,
    inside: Mapping<N::DeepModelTy, bool>,
    a: N::DeepModelTy,
    b: N::DeepModelTy,
) {
    proof_assert!(forall<p: Seq<Int>> path(e, p, a, b) ==> {
        lemma_closed_path(e, inside, p, a, b);
        false
    });
}

/// A node whose containers are all in the order may be appended to it.
#[logic]
#[requires(topological(e, order))]
#[requires(forall<i: Int> 0 <= i && i < e.len() && dst(e, i) == x.deep_model()
    ==> has(order, src(e, i)))]
#[ensures(topological(e, order.snoc(x)))]
pub fn lemma_topological_snoc<N: Id>(e: Seq<SetEdge<N>>, order: Seq<N>, x: N) {
    proof_assert!(forall<k: Int> 0 <= k && k < order.len() ==> order.snoc(x)[k] == order[k]);
    proof_assert!(order.snoc(x)[order.len()] == x);
    proof_assert!(forall<i: Int, b: Int> 0 <= i && i < e.len() && 0 <= b && b < order.len()
        && order[b].deep_model() == dst(e, i)
        ==> exists<a: Int> 0 <= a && a < b && order.snoc(x)[a].deep_model() == src(e, i));
    proof_assert!(forall<i: Int> 0 <= i && i < e.len() && dst(e, i) == x.deep_model()
        ==> exists<a: Int> 0 <= a && a < order.len()
            && order.snoc(x)[a].deep_model() == src(e, i));
}

/// `depth` is the length of the longest path of `e`, 0 when it has none.
#[logic(open)]
pub fn is_depth<N: Id>(e: Seq<SetEdge<N>>, depth: Int) -> bool {
    pearlite! {
        depth_at_most(e, depth)
        && (depth == 0 || exists<p: Seq<Int>, a: N::DeepModelTy, b: N::DeepModelTy>
            path(e, p, a, b) && p.len() == depth)
    }
}

/// A path followed by an edge that starts where it ends.
#[logic]
#[requires(path(e, p, a, src(e, i)))]
#[requires(0 <= i && i < e.len())]
#[ensures(path(e, p.snoc(i), a, dst(e, i)))]
#[ensures(p.snoc(i).len() == p.len() + 1)]
pub fn lemma_path_snoc<N: Id>(e: Seq<SetEdge<N>>, p: Seq<Int>, a: N::DeepModelTy, i: Int) {
    proof_assert!(forall<k: Int> 0 <= k && k < p.len() ==> p.snoc(i)[k] == p[k]);
    proof_assert!(p.snoc(i)[p.len()] == i);
}

/// More values than there are numbers below `n`: two are equal.
#[logic]
#[requires(0 <= n)]
#[requires(forall<k: Int> 0 <= k && k < s.len() ==> 0 <= s[k] && s[k] < n)]
#[requires(s.len() > n)]
#[ensures(exists<j: Int, k: Int> 0 <= j && j < k && k < s.len() && s[j] == s[k])]
#[variant(n)]
pub fn lemma_pigeonhole(s: Seq<Int>, n: Int) {
    pearlite! {
        if n > 0 {
            if exists<j: Int> 0 <= j && j < s.len() && s[j] == n - 1 {
                let j = such_that(|j: Int| 0 <= j && j < s.len() && s[j] == n - 1);
                if !(exists<k: Int> 0 <= k && k < s.len() && k != j && s[k] == n - 1) {
                    // Move the last value into the place of the only `n - 1`.
                    let last = s.len() - 1;
                    let t = s.set(j, s[last]).subsequence(0, last);
                    proof_assert!(forall<k: Int> 0 <= k && k < last
                        ==> t[k] == if k == j { s[last] } else { s[k] });
                    lemma_pigeonhole(t, n - 1);
                    proof_assert!(exists<x: Int, y: Int> 0 <= x && x < y && y < last && t[x] == t[y]);
                    proof_assert!(exists<x: Int, y: Int> 0 <= x && x < s.len() && 0 <= y && y < s.len()
                        && x != y && s[x] == s[y])
                }
            } else {
                lemma_pigeonhole(s, n - 1)
            }
        }
    }
}

/// A path with more edges than the graph has passes an edge twice, so the
/// graph has a cycle.
#[logic]
#[requires(path(e, p, a, b))]
#[requires(p.len() > e.len())]
#[ensures(!acyclic(e))]
pub fn lemma_long_path_cycle<N: Id>(
    e: Seq<SetEdge<N>>,
    p: Seq<Int>,
    a: N::DeepModelTy,
    b: N::DeepModelTy,
) {
    pearlite! {
        lemma_pigeonhole(p, e.len());
        let jk = such_that(|jk: (Int, Int)| 0 <= jk.0 && jk.0 < jk.1 && jk.1 < p.len() && p[jk.0] == p[jk.1]);
        let q = p.subsequence(jk.0 + 1, jk.1 + 1);
        proof_assert!(forall<k: Int> 0 <= k && k < q.len() ==> q[k] == p[jk.0 + 1 + k]);
        proof_assert!(path(e, q, dst(e, p[jk.0]), dst(e, p[jk.0])))
    }
}

/// From a node of `within`, where every node of `within` is the member of
/// an edge whose container is in `within`, a path of any length leads back.
#[logic]
#[requires(forall<x: N::DeepModelTy> within.get(x)
    ==> exists<i: Int> 0 <= i && i < e.len() && dst(e, i) == x && within.get(src(e, i)))]
#[requires(within.get(u))]
#[requires(1 <= len)]
#[ensures(exists<p: Seq<Int>, a: N::DeepModelTy> path(e, p, a, u) && p.len() == len)]
#[variant(len)]
pub fn lemma_back_path<N: Id>(
    e: Seq<SetEdge<N>>,
    within: Mapping<N::DeepModelTy, bool>,
    u: N::DeepModelTy,
    len: Int,
) {
    pearlite! {
        let i = such_that(|i: Int| 0 <= i && i < e.len() && dst(e, i) == u && within.get(src(e, i)));
        if len > 1 {
            lemma_back_path(e, within, src(e, i), len - 1);
            let pa = such_that(|pa: (Seq<Int>, N::DeepModelTy)|
                path(e, pa.0, pa.1, src(e, i)) && pa.0.len() == len - 1);
            lemma_path_snoc(e, pa.0, pa.1, i)
        } else {
            proof_assert!(path(e, Seq::singleton(i), src(e, i), u))
        }
    }
}

/// A non-empty set of nodes, each the member of an edge from the set, lies
/// on or below a cycle.
#[logic]
#[requires(forall<x: N::DeepModelTy> within.get(x)
    ==> exists<i: Int> 0 <= i && i < e.len() && dst(e, i) == x && within.get(src(e, i)))]
#[requires(within.get(u))]
#[ensures(!acyclic(e))]
pub fn lemma_no_source_cycle<N: Id>(
    e: Seq<SetEdge<N>>,
    within: Mapping<N::DeepModelTy, bool>,
    u: N::DeepModelTy,
) {
    pearlite! {
        lemma_back_path(e, within, u, e.len() + 1);
        let pa = such_that(|pa: (Seq<Int>, N::DeepModelTy)|
            path(e, pa.0, pa.1, u) && pa.0.len() == e.len() + 1);
        lemma_long_path_cycle(e, pa.0, pa.1, u)
    }
}

/// Distinct keys of a map are at most as many as the map has; when they are
/// fewer, some key is not among them.
#[logic]
#[requires(distinct(s))]
#[requires(forall<k: Int> 0 <= k && k < s.len() ==> m.lookup(s[k].deep_model()) != None)]
#[ensures(s.len() <= m.len())]
#[ensures(s.len() < m.len() ==> exists<x: N::DeepModelTy> m.lookup(x) != None && !has(s, x))]
#[variant(s.len())]
pub fn lemma_distinct_keys_missing<N: Id, V>(m: FMap<N::DeepModelTy, V>, s: Seq<N>) {
    pearlite! {
        if s.len() > 0 {
            let last = s[s.len() - 1].deep_model();
            let init = s.subsequence(0, s.len() - 1);
            lemma_distinct_keys_missing(m.remove(last), init);
            proof_assert!(forall<x: N::DeepModelTy> has(s, x) ==> has(init, x) || x == last);
            proof_assert!(forall<x: N::DeepModelTy> m.remove(last).lookup(x) != None
                ==> x != last && m.lookup(x) != None)
        } else {
            proof_assert!((forall<x: N::DeepModelTy> m.lookup(x) == None) ==> m.ext_eq(FMap::empty()))
        }
    }
}

/// Kahn's algorithm has stopped with a node not reached: the graph has a
/// cycle. Every node that was not reached still has an unmarked edge into
/// it, which comes from a node that was not reached either.
#[logic]
#[requires(nodes_cover(remaining, e))]
#[requires(exact(remaining, e, done))]
#[requires(forall<i: Int> 0 <= i && i < e.len() ==> done.get(i) == has(order, src(e, i)))]
#[requires(forall<m: N::DeepModelTy> remaining.lookup(m) == Some(0usize) ==> has(order, m))]
#[requires(exists<x: N::DeepModelTy> remaining.lookup(x) != None && !has(order, x))]
#[ensures(!acyclic(e))]
pub fn lemma_kahn_stuck<N: Id>(
    e: Seq<SetEdge<N>>,
    remaining: FMap<N::DeepModelTy, usize>,
    done: Mapping<Int, bool>,
    order: Seq<N>,
) {
    pearlite! {
        let within = |x: N::DeepModelTy| remaining.lookup(x) != None && !has(order, x);
        proof_assert!(forall<x: N::DeepModelTy> within.get(x) ==> {
            lemma_pending_witness(e, done, x, e.len());
            exists<i: Int> 0 <= i && i < e.len() && dst(e, i) == x && within.get(src(e, i))
        });
        let u = such_that(|x: N::DeepModelTy| within.get(x));
        lemma_no_source_cycle(e, within, u)
    }
}

/// Between two sets there is at most one path. Paths are sequences of
/// edge indices, so an edge listed twice gives two.
#[logic(open)]
pub fn unique_paths<N: Id>(e: Seq<SetEdge<N>>) -> bool {
    pearlite! {
        forall<p: Seq<Int>, q: Seq<Int>, a: N::DeepModelTy, b: N::DeepModelTy>
            path(e, p, a, b) && path(e, q, a, b) ==> p == q
    }
}

/// Edge `i` is a self-loop, or its member reaches its container.
#[logic(open)]
pub fn on_cycle<N: Id>(e: Seq<SetEdge<N>>, i: Int) -> bool {
    pearlite! {
        src(e, i) == dst(e, i) || exists<p: Seq<Int>> path(e, p, dst(e, i), src(e, i))
    }
}

/// `e2` is the first edges of `e`.
#[logic(open)]
pub fn prefix_of<N: Id>(e2: Seq<SetEdge<N>>, e: Seq<SetEdge<N>>) -> bool {
    pearlite! {
        e2.len() <= e.len() && forall<i: Int> 0 <= i && i < e2.len() ==> e2[i] == e[i]
    }
}

/// The paths of the first edges of a graph are paths of the graph, so the
/// first edges have no cycle and no longer path than the graph has.
#[logic]
#[requires(prefix_of(e2, e))]
#[ensures(forall<p: Seq<Int>, a: N::DeepModelTy, b: N::DeepModelTy>
    path(e2, p, a, b) ==> path(e, p, a, b))]
#[ensures(acyclic(e) ==> acyclic(e2))]
#[ensures(forall<d: Int> depth_at_most(e, d) ==> depth_at_most(e2, d))]
pub fn lemma_prefix_paths<N: Id>(e2: Seq<SetEdge<N>>, e: Seq<SetEdge<N>>) {}

/// The index of the node `m` in `order`, -1 when it is not there.
#[logic(open)]
pub fn position<N: Id>(order: Seq<N>, m: N::DeepModelTy) -> Int {
    pearlite! {
        match try_such_that(|k: Int| 0 <= k && k < order.len() && order[k].deep_model() == m) {
            Some(k) => k,
            None => -1,
        }
    }
}

#[logic]
#[requires(distinct(order))]
#[ensures(forall<k: Int> 0 <= k && k < order.len() ==> position(order, order[k].deep_model()) == k)]
#[ensures(forall<m: N::DeepModelTy> has(order, m)
    ==> 0 <= position(order, m) && position(order, m) < order.len()
        && order[position(order, m)].deep_model() == m)]
pub fn lemma_positions<N: Id>(order: Seq<N>) {}

/// In a topological order the container of an edge has a smaller index
/// than its member.
#[logic]
#[requires(distinct(order))]
#[requires(topological(e, order))]
#[ensures(forall<i: Int> 0 <= i && i < e.len() && has(order, dst(e, i))
    ==> 0 <= position(order, src(e, i)) && position(order, src(e, i)) < position(order, dst(e, i)))]
pub fn lemma_topological_positions<N: Id>(e: Seq<SetEdge<N>>, order: Seq<N>) {
    lemma_positions(order)
}

/// The last edge of a path.
#[logic(open, inline)]
pub fn last(p: Seq<Int>) -> Int {
    pearlite! { p[p.len() - 1] }
}

/// A path is its last edge, after a path to that edge's container unless
/// it is the only edge.
#[logic]
#[requires(path(e, p, a, b))]
#[ensures(0 <= last(p) && last(p) < e.len() && dst(e, last(p)) == b)]
#[ensures(p.len() == 1 ==> src(e, last(p)) == a && p == Seq::singleton(last(p)))]
#[ensures(p.len() > 1 ==> path(e, p.subsequence(0, p.len() - 1), a, src(e, last(p)))
    && p == p.subsequence(0, p.len() - 1).snoc(last(p)))]
pub fn lemma_path_last<N: Id>(
    e: Seq<SetEdge<N>>,
    p: Seq<Int>,
    a: N::DeepModelTy,
    b: N::DeepModelTy,
) {
    proof_assert!(p.len() == 1 ==> p.ext_eq(Seq::singleton(last(p))));
    proof_assert!(p.len() > 1 ==> p.ext_eq(p.subsequence(0, p.len() - 1).snoc(last(p))));
}

/// `pairs` holds (a, m) exactly when a path from `a` to `m` ends with a
/// marked edge, and then `w` holds that path, the only one.
#[logic(open)]
pub fn recorded<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    pairs: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    w: Mapping<(N::DeepModelTy, N::DeepModelTy), Seq<Int>>,
) -> bool {
    pearlite! {
        (forall<a: N::DeepModelTy, m: N::DeepModelTy> pairs.get((a, m))
            ==> path(e, w.get((a, m)), a, m) && done.get(last(w.get((a, m)))))
        && (forall<p: Seq<Int>, a: N::DeepModelTy, m: N::DeepModelTy>
            path(e, p, a, m) && done.get(last(p))
            ==> pairs.get((a, m)) && w.get((a, m)) == p)
    }
}

/// The pairs (a set above, a set) of the lists.
#[logic(open)]
pub fn pairs_of<N: Id>(
    lists: FMap<N::DeepModelTy, Vec<N>>,
) -> Mapping<(N::DeepModelTy, N::DeepModelTy), bool> {
    pearlite! { |x: (N::DeepModelTy, N::DeepModelTy)| has(listed(lists, x.1), x.0) }
}

/// The premises of `lemma_recorded_step`, as one predicate: edge `i` is
/// unmarked and every edge into its container is marked; `above` is the
/// container and the sets recorded above it, none recorded above the
/// member; `pairs2` and `w2` add them above the member, each with its
/// path extended by the edge.
#[logic(open)]
pub fn step_ready<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    pairs: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    w: Mapping<(N::DeepModelTy, N::DeepModelTy), Seq<Int>>,
    pairs2: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    w2: Mapping<(N::DeepModelTy, N::DeepModelTy), Seq<Int>>,
    above: Seq<N>,
    i: Int,
) -> bool {
    pearlite! {
        recorded(e, done, pairs, w)
        && acyclic(e)
        && 0 <= i && i < e.len() && !done.get(i)
        && (forall<j: Int> 0 <= j && j < e.len() && dst(e, j) == src(e, i) ==> done.get(j))
        && (forall<a: N::DeepModelTy> has(above, a)
            == (pairs.get((a, src(e, i))) || a == src(e, i)))
        && (forall<a: N::DeepModelTy> has(above, a) ==> !pairs.get((a, dst(e, i))))
        && (forall<x: (N::DeepModelTy, N::DeepModelTy)> pairs2.get(x)
            == (pairs.get(x) || (x.1 == dst(e, i) && has(above, x.0))))
        && (forall<x: (N::DeepModelTy, N::DeepModelTy)> w2.get(x)
            == if x.1 == dst(e, i) && has(above, x.0) {
                extended(w.get((x.0, src(e, i))), x.0 == src(e, i), i)
            } else {
                w.get(x)
            })
    }
}

/// Marking edge `i`, once every edge into its container is marked: the
/// sets `above` (the container and the sets recorded above it) become
/// recorded above the member, each with its path extended by the edge.
#[logic]
#[requires(step_ready(e, done, pairs, w, pairs2, w2, above, i))]
#[ensures(recorded(e, done.set(i, true), pairs2, w2))]
// The result names the call, so that a prover can find the lemma for
// arguments its conclusion does not mention.
#[ensures(result)]
pub fn lemma_recorded_step<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    pairs: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    w: Mapping<(N::DeepModelTy, N::DeepModelTy), Seq<Int>>,
    pairs2: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    w2: Mapping<(N::DeepModelTy, N::DeepModelTy), Seq<Int>>,
    above: Seq<N>,
    i: Int,
) -> bool {
    pearlite! {
        let v = src(e, i);
        let m = dst(e, i);
        proof_assert!(Seq::singleton(i)[0] == i);
        proof_assert!(path(e, Seq::singleton(i), v, m));
        proof_assert!(v != m);
        // The new pairs have a path that ends with the edge.
        proof_assert!(forall<a: N::DeepModelTy> has(above, a) ==> {
            lemma_extended_from(e, w.get((a, v)), a == v, i, a);
            path(e, w2.get((a, m)), a, m) && last(w2.get((a, m))) == i
        });
        proof_assert!(forall<a: N::DeepModelTy, m2: N::DeepModelTy> pairs.get((a, m2))
            ==> w2.get((a, m2)) == w.get((a, m2)));
        // A path that ends with the edge is one of those.
        proof_assert!(forall<p: Seq<Int>, a: N::DeepModelTy, m2: N::DeepModelTy>
            path(e, p, a, m2) && last(p) == i && p.len() > 1 ==> {
                lemma_path_last(e, p, a, m2);
                lemma_path_last(e, p.subsequence(0, p.len() - 1), a, v);
                pairs.get((a, v)) && w.get((a, v)) == p.subsequence(0, p.len() - 1)
                    && a != v
                    && pairs2.get((a, m2)) && w2.get((a, m2)) == p
            });
        proof_assert!(forall<p: Seq<Int>, a: N::DeepModelTy, m2: N::DeepModelTy>
            path(e, p, a, m2) && last(p) == i && p.len() == 1 ==> {
                lemma_path_last(e, p, a, m2);
                pairs2.get((a, m2)) && w2.get((a, m2)) == p
            });
        proof_assert!(forall<p: Seq<Int>, a: N::DeepModelTy, m2: N::DeepModelTy>
            path(e, p, a, m2) && last(p) == i ==> pairs2.get((a, m2)) && w2.get((a, m2)) == p);
        true
    }
}

/// A set already recorded above the member of an unmarked edge, and at or
/// above its container: two paths.
#[logic]
#[requires(recorded(e, done, pairs, w))]
#[requires(0 <= i && i < e.len() && !done.get(i))]
#[requires(a == src(e, i) || pairs.get((a, src(e, i))))]
#[requires(pairs.get((a, dst(e, i))))]
#[ensures(!unique_paths(e))]
pub fn lemma_recorded_clash<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    pairs: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    w: Mapping<(N::DeepModelTy, N::DeepModelTy), Seq<Int>>,
    i: Int,
    a: N::DeepModelTy,
) {
    pearlite! {
        let through = extended(w.get((a, src(e, i))), a == src(e, i), i);
        lemma_extended_from(e, w.get((a, src(e, i))), a == src(e, i), i, a);
        proof_assert!(path(e, through, a, dst(e, i)) && last(through) == i);
        proof_assert!(path(e, w.get((a, dst(e, i))), a, dst(e, i))
            && last(w.get((a, dst(e, i)))) != i)
    }
}

/// Every edge is marked: paths are unique, and the pairs are the pairs of
/// sets joined by a path.
#[logic]
#[requires(recorded(e, done, pairs, w))]
#[requires(forall<i: Int> 0 <= i && i < e.len() ==> done.get(i))]
#[ensures(unique_paths(e))]
#[ensures(forall<a: N::DeepModelTy, m: N::DeepModelTy>
    pairs.get((a, m)) == exists<p: Seq<Int>> path(e, p, a, m))]
pub fn lemma_recorded_all<N: Id>(
    e: Seq<SetEdge<N>>,
    done: Mapping<Int, bool>,
    pairs: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    w: Mapping<(N::DeepModelTy, N::DeepModelTy), Seq<Int>>,
) {
    proof_assert!(forall<p: Seq<Int>, a: N::DeepModelTy, m: N::DeepModelTy> path(e, p, a, m) ==> {
        lemma_path_last(e, p, a, m);
        pairs.get((a, m)) && w.get((a, m)) == p
    });
}

/// The elements of two sequences joined are those of either.
#[logic]
#[ensures(forall<m: N::DeepModelTy> has(s.concat(t), m) == (has(s, m) || has(t, m)))]
pub fn lemma_has_concat<N: Id>(s: Seq<N>, t: Seq<N>) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() ==> s.concat(t)[k] == s[k]);
    proof_assert!(forall<k: Int> s.len() <= k && k < s.len() + t.len()
        ==> s.concat(t)[k] == t[k - s.len()]);
    proof_assert!(forall<k: Int> 0 <= k && k < t.len() ==> s.concat(t)[s.len() + k] == t[k]);
}

/// Two distinct sequences with no common element, joined, are distinct.
#[logic]
#[requires(distinct(s))]
#[requires(distinct(t))]
#[requires(forall<m: N::DeepModelTy> !(has(s, m) && has(t, m)))]
#[ensures(distinct(s.concat(t)))]
pub fn lemma_distinct_concat<N: Id>(s: Seq<N>, t: Seq<N>) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() ==> s.concat(t)[k] == s[k]);
    proof_assert!(forall<k: Int> s.len() <= k && k < s.len() + t.len()
        ==> s.concat(t)[k] == t[k - s.len()]);
}

/// Membership `j` of `acc` puts its account in the set `s` along `p`: the
/// empty path when `s` holds the account directly, otherwise a path from
/// `s` down to the set that does.
#[logic(open)]
pub fn holds<N: Id, A: Id>(
    e: Seq<SetEdge<N>>,
    acc: Seq<AccountEdge<N, A>>,
    s: N::DeepModelTy,
    j: Int,
    p: Seq<Int>,
) -> bool {
    pearlite! {
        0 <= j && j < acc.len()
        && if p.len() == 0 {
            acc[j].container.deep_model() == s
        } else {
            path(e, p, s, acc[j].container.deep_model())
        }
    }
}

/// No account is in a set in two ways: through two memberships, or
/// through one along two paths.
#[logic(open)]
pub fn account_unique<N: Id, A: Id>(e: Seq<SetEdge<N>>, acc: Seq<AccountEdge<N, A>>) -> bool {
    pearlite! {
        forall<s: N::DeepModelTy, j1: Int, p1: Seq<Int>, j2: Int, p2: Seq<Int>>
            holds(e, acc, s, j1, p1) && holds(e, acc, s, j2, p2)
            && acc[j1].account.deep_model() == acc[j2].account.deep_model()
            ==> j1 == j2 && p1 == p2
    }
}

/// `s` is `c` or is listed above it.
#[logic(open)]
pub fn at_or_above<N: Id>(
    lists: FMap<N::DeepModelTy, Vec<N>>,
    s: N::DeepModelTy,
    c: N::DeepModelTy,
) -> bool {
    pearlite! { s == c || has(listed(lists, c), s) }
}

/// Two memberships of one account, both in or below the set `s`.
#[logic]
#[requires(0 <= j1 && j1 < acc.len() && 0 <= j2 && j2 < acc.len() && j1 != j2)]
#[requires(acc[j1].account.deep_model() == acc[j2].account.deep_model())]
#[requires(s == acc[j1].container.deep_model()
    || exists<p: Seq<Int>> path(e, p, s, acc[j1].container.deep_model()))]
#[requires(s == acc[j2].container.deep_model()
    || exists<p: Seq<Int>> path(e, p, s, acc[j2].container.deep_model()))]
#[ensures(!account_unique(e, acc))]
pub fn lemma_two_holders<N: Id, A: Id>(
    e: Seq<SetEdge<N>>,
    acc: Seq<AccountEdge<N, A>>,
    s: N::DeepModelTy,
    j1: Int,
    j2: Int,
) {
    pearlite! {
        let p1 = if s == acc[j1].container.deep_model() {
            Seq::empty()
        } else {
            such_that(|p: Seq<Int>| path(e, p, s, acc[j1].container.deep_model()))
        };
        let p2 = if s == acc[j2].container.deep_model() {
            Seq::empty()
        } else {
            such_that(|p: Seq<Int>| path(e, p, s, acc[j2].container.deep_model()))
        };
        proof_assert!(holds(e, acc, s, j1, p1) && holds(e, acc, s, j2, p2))
    }
}

/// The premises of `lemma_accounts_unique`, as one predicate: the graph
/// has no cycle and unique paths, `lists` holds for every set exactly the
/// sets above it, and `by` names one membership for every set a
/// membership puts its account in.
#[logic(open)]
pub fn all_claimed<N: Id, A: Id>(
    e: Seq<SetEdge<N>>,
    acc: Seq<AccountEdge<N, A>>,
    lists: FMap<N::DeepModelTy, Vec<N>>,
    by: Mapping<(N::DeepModelTy, A::DeepModelTy), Int>,
) -> bool {
    pearlite! {
        acyclic(e)
        && unique_paths(e)
        && (forall<a: N::DeepModelTy, m: N::DeepModelTy>
            has(listed(lists, m), a) == exists<p: Seq<Int>> path(e, p, a, m))
        && (forall<j: Int, s: N::DeepModelTy> 0 <= j && j < acc.len()
            && at_or_above(lists, s, acc[j].container.deep_model())
            ==> by.get((s, acc[j].account.deep_model())) == j)
    }
}

/// Every (set, account) containment was claimed by one membership, in a
/// graph with unique paths: no account is in a set in two ways.
#[logic]
#[requires(all_claimed(e, acc, lists, by))]
#[ensures(account_unique(e, acc))]
// The result names the call, so that a prover can find the lemma for
// arguments its conclusion does not mention.
#[ensures(result)]
pub fn lemma_accounts_unique<N: Id, A: Id>(
    e: Seq<SetEdge<N>>,
    acc: Seq<AccountEdge<N, A>>,
    lists: FMap<N::DeepModelTy, Vec<N>>,
    by: Mapping<(N::DeepModelTy, A::DeepModelTy), Int>,
) -> bool {
    proof_assert!(forall<s: N::DeepModelTy, j: Int, p: Seq<Int>> holds(e, acc, s, j, p)
        ==> at_or_above(lists, s, acc[j].container.deep_model()));
    proof_assert!(forall<p: Seq<Int>, q: Seq<Int>> p.len() == 0 && q.len() == 0 ==> p.ext_eq(q));
    proof_assert!(forall<s: N::DeepModelTy, j1: Int, p1: Seq<Int>, j2: Int, p2: Seq<Int>>
        holds(e, acc, s, j1, p1) && holds(e, acc, s, j2, p2)
        && acc[j1].account.deep_model() == acc[j2].account.deep_model()
        ==> j1 == j2);
    true
}

/// The existing edges and the first `k` proposed ones.
#[logic(open)]
pub fn upto<N: Id>(
    existing: Seq<SetEdge<N>>,
    proposed: Seq<SetEdge<N>>,
    k: Int,
) -> Seq<SetEdge<N>> {
    pearlite! { existing.concat(proposed.subsequence(0, k)) }
}

/// Fewer proposed edges give the first edges of the graph with more.
#[logic]
#[requires(0 <= j && j <= k && k <= proposed.len())]
#[ensures(prefix_of(upto(existing, proposed, j), upto(existing, proposed, k)))]
#[ensures(upto(existing, proposed, proposed.len()) == existing.concat(proposed))]
#[ensures(upto(existing, proposed, 0) == existing)]
pub fn lemma_upto<N: Id>(existing: Seq<SetEdge<N>>, proposed: Seq<SetEdge<N>>, j: Int, k: Int) {
    proof_assert!(proposed.subsequence(0, proposed.len()).ext_eq(proposed));
    proof_assert!(existing.concat(proposed.subsequence(0, 0)).ext_eq(existing));
    proof_assert!(forall<i: Int> 0 <= i && i < existing.len()
        ==> upto(existing, proposed, j)[i] == existing[i] && upto(existing, proposed, k)[i] == existing[i]);
    proof_assert!(forall<i: Int> existing.len() <= i && i < existing.len() + j
        ==> upto(existing, proposed, j)[i] == proposed[i - existing.len()]
            && upto(existing, proposed, k)[i] == proposed[i - existing.len()]);
}

/// A set inside another has no more elements. The searches measure their
/// progress by the nodes of a finite set they have not visited yet.
#[logic]
#[requires(forall<x: T> s.contains(&x) ==> u.contains(&x))]
#[ensures(s.len() <= u.len())]
pub fn lemma_subset_len<T>(s: FSet<T>, u: FSet<T>) {
    proof_assert!(s.is_subset(u));
}

/// The members of the first `n` edges.
#[logic(open)]
#[variant(n)]
pub fn targets<N: Id>(e: Seq<SetEdge<N>>, n: Int) -> FSet<N::DeepModelTy> {
    pearlite! {
        if n <= 0 {
            FSet::empty()
        } else {
            targets(e, n - 1).add(dst(e, n - 1))
        }
    }
}

/// The member of each of the first `n` edges is among their members.
#[logic]
#[requires(0 <= i && i < n)]
#[ensures(targets(e, n).contains(&dst(e, i)))]
#[variant(n)]
pub fn lemma_targets<N: Id>(e: Seq<SetEdge<N>>, n: Int, i: Int) {
    pearlite! {
        if i < n - 1 {
            lemma_targets(e, n - 1, i)
        }
    }
}
