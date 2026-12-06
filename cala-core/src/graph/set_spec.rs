//! Specifications and lemmas for the stored set graph and the walks over
//! it. This module exists only under `cfg(creusot)`; nothing here is
//! executable. See `VERIFICATION.md`.

use creusot_std::{
    logic::{FMap, FSet, Int, Mapping, Seq, such_that},
    macros::*,
};

use super::{
    Id, SetEdge, SetMeta, SetNode,
    spec::{has, lemma_has_snoc, lemma_has_snoc_inv},
};

/// The list under `key`, empty when `key` is not a key.
#[logic(open)]
pub fn list_at<K, N>(lists: FMap<K, Vec<N>>, key: K) -> Seq<N> {
    pearlite! {
        match lists.lookup(key) {
            Some(list) => list@,
            None => Seq::empty(),
        }
    }
}

/// The rows before the last.
#[logic(open, inline)]
pub fn init<T>(s: Seq<T>) -> Seq<T> {
    pearlite! { s.subsequence(0, s.len() - 1) }
}

/// The parents named by the rows of the set `n`, in row order.
#[logic(open)]
#[variant(rows.len())]
pub fn containers_of<N: Id, J>(rows: Seq<SetNode<N, J>>, n: N::DeepModelTy) -> Seq<N> {
    pearlite! {
        if rows.len() <= 0 {
            Seq::empty()
        } else {
            let row = rows[rows.len() - 1];
            match row.parent {
                Some(parent) => if row.id.deep_model() == n {
                    containers_of(init(rows), n).snoc(parent)
                } else {
                    containers_of(init(rows), n)
                },
                None => containers_of(init(rows), n),
            }
        }
    }
}

/// The sets whose rows name `n` as their parent, in row order.
#[logic(open)]
#[variant(rows.len())]
pub fn members_of<N: Id, J>(rows: Seq<SetNode<N, J>>, n: N::DeepModelTy) -> Seq<N> {
    pearlite! {
        if rows.len() <= 0 {
            Seq::empty()
        } else {
            let row = rows[rows.len() - 1];
            match row.parent {
                Some(parent) => if parent.deep_model() == n {
                    members_of(init(rows), n).snoc(row.id)
                } else {
                    members_of(init(rows), n)
                },
                None => members_of(init(rows), n),
            }
        }
    }
}

/// The meta of the last row of the set `n`; `None` when it has no row.
#[logic(open)]
#[variant(rows.len())]
pub fn meta_in<N: Id, J>(rows: Seq<SetNode<N, J>>, n: N::DeepModelTy) -> Option<SetMeta<J>> {
    pearlite! {
        if rows.len() <= 0 {
            None
        } else {
            let row = rows[rows.len() - 1];
            if row.id.deep_model() == n {
                Some(row.meta)
            } else {
                meta_in(init(rows), n)
            }
        }
    }
}

/// What one more row adds to each list.
#[logic]
#[ensures(forall<n: N::DeepModelTy> containers_of(rows.snoc(row), n) == match row.parent {
    Some(parent) => if row.id.deep_model() == n {
        containers_of(rows, n).snoc(parent)
    } else {
        containers_of(rows, n)
    },
    None => containers_of(rows, n),
})]
#[ensures(forall<n: N::DeepModelTy> members_of(rows.snoc(row), n) == match row.parent {
    Some(parent) => if parent.deep_model() == n {
        members_of(rows, n).snoc(row.id)
    } else {
        members_of(rows, n)
    },
    None => members_of(rows, n),
})]
#[ensures(forall<n: N::DeepModelTy> meta_in(rows.snoc(row), n)
    == if row.id.deep_model() == n { Some(row.meta) } else { meta_in(rows, n) })]
pub fn lemma_rows_snoc<N: Id, J>(rows: Seq<SetNode<N, J>>, row: SetNode<N, J>) {
    proof_assert!(init(rows.snoc(row)) == rows);
    proof_assert!(rows.snoc(row)[rows.len()] == row);
}

/// A set is listed under a parent exactly when the parent is listed above
/// the set.
#[logic]
#[ensures(has(containers_of(rows, m), c) == has(members_of(rows, c), m))]
#[variant(rows.len())]
pub fn lemma_mirror<N: Id, J>(rows: Seq<SetNode<N, J>>, c: N::DeepModelTy, m: N::DeepModelTy) {
    pearlite! {
        if rows.len() > 0 {
            let row = rows[rows.len() - 1];
            lemma_mirror(init(rows), c, m);
            match row.parent {
                Some(parent) => {
                    lemma_has_snoc(containers_of(init(rows), m), parent);
                    lemma_has_snoc_inv(containers_of(init(rows), m), parent);
                    lemma_has_snoc(members_of(init(rows), c), row.id);
                    lemma_has_snoc_inv(members_of(init(rows), c), row.id)
                }
                None => (),
            }
        }
    }
}

/// `parents` and `children` list the same edges: `c` is above `m` exactly
/// when `m` is under `c`.
#[logic(open)]
pub fn mirrored<N: Id>(
    parents: FMap<N::DeepModelTy, Vec<N>>,
    children: FMap<N::DeepModelTy, Vec<N>>,
) -> bool {
    pearlite! {
        forall<c: N::DeepModelTy, m: N::DeepModelTy>
            has(list_at(parents, m), c) == has(list_at(children, c), m)
    }
}

/// `x` and `y` are the two ends of an edge.
#[logic(open, inline)]
pub fn joined<T>(edge: Mapping<(T, T), bool>, x: T, y: T) -> bool {
    pearlite! { edge.get((x, y)) || edge.get((y, x)) }
}

/// `w` is a walk: a non-empty sequence of nodes, each joined to the next by
/// an edge taken in either direction.
#[logic(open)]
pub fn walk<T>(edge: Mapping<(T, T), bool>, w: Seq<T>) -> bool {
    pearlite! {
        w.len() >= 1
        && (forall<k: Int> 0 <= k && k + 1 < w.len() ==> joined(edge, w[k], w[k + 1]))
    }
}

/// `a` and `b` are in the same component: a walk leads from one to the
/// other. Every node is linked to itself.
#[logic(open)]
pub fn linked<T>(edge: Mapping<(T, T), bool>, a: T, b: T) -> bool {
    pearlite! { exists<w: Seq<T>> walk(edge, w) && w[0] == a && w[w.len() - 1] == b }
}

/// `n` is in the component of an end of a seed.
#[logic(open)]
pub fn touched<N: Id>(
    edge: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    seeds: Seq<SetEdge<N>>,
    n: N::DeepModelTy,
) -> bool {
    pearlite! {
        exists<s: Int> 0 <= s && s < seeds.len()
            && (linked(edge, seeds[s].container.deep_model(), n)
                || linked(edge, seeds[s].member.deep_model(), n))
    }
}

#[logic]
#[ensures(linked(edge, a, a))]
pub fn lemma_linked_refl<T>(edge: Mapping<(T, T), bool>, a: T) {
    proof_assert!(Seq::singleton(a)[0] == a);
    proof_assert!(walk(edge, Seq::singleton(a)));
}

/// A walk goes on along one more edge.
#[logic]
#[requires(linked(edge, a, b))]
#[requires(joined(edge, b, c))]
#[ensures(linked(edge, a, c))]
pub fn lemma_linked_step<T>(edge: Mapping<(T, T), bool>, a: T, b: T, c: T) {
    pearlite! {
        let w = such_that(|w: Seq<T>| walk(edge, w) && w[0] == a && w[w.len() - 1] == b);
        proof_assert!(forall<k: Int> 0 <= k && k < w.len() ==> w.snoc(c)[k] == w[k]);
        proof_assert!(w.snoc(c)[w.len()] == c);
        proof_assert!(walk(edge, w.snoc(c)))
    }
}

/// Both ends of a seed are touched.
#[logic]
#[requires(0 <= s && s < seeds.len())]
#[ensures(touched(edge, seeds, seeds[s].container.deep_model()))]
#[ensures(touched(edge, seeds, seeds[s].member.deep_model()))]
pub fn lemma_touched_seed<N: Id>(
    edge: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    seeds: Seq<SetEdge<N>>,
    s: Int,
) {
    lemma_linked_refl(edge, seeds[s].container.deep_model());
    lemma_linked_refl(edge, seeds[s].member.deep_model());
}

/// The other end of an edge at a touched node is touched.
#[logic]
#[requires(touched(edge, seeds, b))]
#[requires(joined(edge, b, c))]
#[ensures(touched(edge, seeds, c))]
pub fn lemma_touched_step<N: Id>(
    edge: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    seeds: Seq<SetEdge<N>>,
    b: N::DeepModelTy,
    c: N::DeepModelTy,
) {
    pearlite! {
        let s = such_that(|s: Int| 0 <= s && s < seeds.len()
            && (linked(edge, seeds[s].container.deep_model(), b)
                || linked(edge, seeds[s].member.deep_model(), b)));
        if linked(edge, seeds[s].container.deep_model(), b) {
            lemma_linked_step(edge, seeds[s].container.deep_model(), b, c)
        } else {
            lemma_linked_step(edge, seeds[s].member.deep_model(), b, c)
        }
    }
}

/// `inside` holds both ends of every edge it holds one end of.
#[logic(open)]
pub fn closed<T>(edge: Mapping<(T, T), bool>, inside: Mapping<T, bool>) -> bool {
    pearlite! {
        forall<x: T, y: T> inside.get(x) && joined(edge, x, y) ==> inside.get(y)
    }
}

/// A walk that starts inside a closed set of nodes ends inside it.
#[logic]
#[requires(closed(edge, inside))]
#[requires(walk(edge, w))]
#[requires(inside.get(w[0]))]
#[ensures(inside.get(w[w.len() - 1]))]
#[variant(w.len())]
pub fn lemma_walk_closed<T>(edge: Mapping<(T, T), bool>, inside: Mapping<T, bool>, w: Seq<T>) {
    pearlite! {
        if w.len() > 1 {
            proof_assert!(forall<k: Int> 0 <= k && k < w.len() - 1 ==> init(w)[k] == w[k]);
            proof_assert!(walk(edge, init(w)));
            lemma_walk_closed(edge, inside, init(w));
            proof_assert!(joined(edge, w[w.len() - 2], w[w.len() - 1]))
        }
    }
}

/// A closed set of nodes that holds the ends of every seed holds every
/// touched node.
#[logic]
#[requires(closed(edge, inside))]
#[requires(forall<s: Int> 0 <= s && s < seeds.len()
    ==> inside.get(seeds[s].container.deep_model()) && inside.get(seeds[s].member.deep_model()))]
#[ensures(forall<n: N::DeepModelTy> touched(edge, seeds, n) ==> inside.get(n))]
pub fn lemma_touched_closed<N: Id>(
    edge: Mapping<(N::DeepModelTy, N::DeepModelTy), bool>,
    seeds: Seq<SetEdge<N>>,
    inside: Mapping<N::DeepModelTy, bool>,
) {
    proof_assert!(forall<w: Seq<N::DeepModelTy>> walk(edge, w) && inside.get(w[0]) ==> {
        lemma_walk_closed(edge, inside, w);
        inside.get(w[w.len() - 1])
    });
}

/// The ends of the first `n` seeds.
#[logic(open)]
#[variant(n)]
pub fn seed_ends<N: Id>(seeds: Seq<SetEdge<N>>, n: Int) -> FSet<N::DeepModelTy> {
    pearlite! {
        if n <= 0 {
            FSet::empty()
        } else {
            seed_ends(seeds, n - 1)
                .add(seeds[n - 1].container.deep_model())
                .add(seeds[n - 1].member.deep_model())
        }
    }
}

/// Both ends of each of the first `n` seeds are among their ends.
#[logic]
#[requires(0 <= s && s < n)]
#[ensures(seed_ends(seeds, n).contains(&seeds[s].container.deep_model()))]
#[ensures(seed_ends(seeds, n).contains(&seeds[s].member.deep_model()))]
#[variant(n)]
pub fn lemma_seed_ends<N: Id>(seeds: Seq<SetEdge<N>>, n: Int, s: Int) {
    pearlite! {
        if s < n - 1 {
            lemma_seed_ends(seeds, n - 1, s)
        }
    }
}

/// Some element of `s` is the edge from `c` down to `m`.
#[logic(open)]
pub fn has_edge<N: Id>(s: Seq<SetEdge<N>>, c: N::DeepModelTy, m: N::DeepModelTy) -> bool {
    pearlite! {
        exists<k: Int> 0 <= k && k < s.len()
            && s[k].container.deep_model() == c && s[k].member.deep_model() == m
    }
}

/// No two elements of `s` are the same edge.
#[logic(open)]
pub fn distinct_edges<N: Id>(s: Seq<SetEdge<N>>) -> bool {
    pearlite! {
        forall<j: Int, k: Int> 0 <= j && j < k && k < s.len()
            ==> !(s[j].container.deep_model() == s[k].container.deep_model()
                && s[j].member.deep_model() == s[k].member.deep_model())
    }
}

/// The edges of an appended sequence are the old ones and the new one.
#[logic]
#[ensures(forall<c: N::DeepModelTy, m: N::DeepModelTy> has_edge(s.snoc(x), c, m)
    == (has_edge(s, c, m) || (x.container.deep_model() == c && x.member.deep_model() == m)))]
pub fn lemma_has_edge_snoc<N: Id>(s: Seq<SetEdge<N>>, x: SetEdge<N>) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() ==> s.snoc(x)[k] == s[k]);
    proof_assert!(s.snoc(x)[s.len()] == x);
}

/// Appending an edge that is not there keeps a sequence distinct.
#[logic]
#[requires(distinct_edges(s))]
#[requires(!has_edge(s, x.container.deep_model(), x.member.deep_model()))]
#[ensures(distinct_edges(s.snoc(x)))]
pub fn lemma_distinct_edges_snoc<N: Id>(s: Seq<SetEdge<N>>, x: SetEdge<N>) {
    proof_assert!(forall<k: Int> 0 <= k && k < s.len() ==> s.snoc(x)[k] == s[k]);
    proof_assert!(s.snoc(x)[s.len()] == x);
}
