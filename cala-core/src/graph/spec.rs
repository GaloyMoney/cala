//! Specifications and lemmas for the graph proofs. This module exists only
//! under `cfg(creusot)`; nothing here is executable. See `VERIFICATION.md`.
//!
//! The edges are a sequence, and a path is a sequence of indices into it, so
//! the same edge listed twice gives two paths. Nodes are compared by their
//! logical models throughout.

use creusot_std::{
    logic::{FMap, Int, Mapping, Seq},
    macros::*,
};

use super::{Id, SetEdge};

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

/// Every edge of `e` is listed under its container.
#[logic(open)]
pub fn children_cover<N: Id>(children: FMap<N::DeepModelTy, Vec<N>>, e: Seq<SetEdge<N>>) -> bool {
    pearlite! {
        forall<i: Int> 0 <= i && i < e.len() ==> match children.lookup(src(e, i)) {
            Some(members) => has(members@, dst(e, i)),
            None => false,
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
