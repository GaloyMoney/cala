//! The stored set graph, indexed for walking up and down.

// `Vec::new` and `push` have Creusot contracts; the `vec!` macro's expansion
// is avoided.
#![allow(clippy::vec_init_then_push)]

use std::collections::{HashMap, HashSet};

use super::{Id, SetEdge};

#[cfg(creusot)]
use super::{set_spec::*, spec::*};
#[cfg(creusot)]
use creusot_std::{
    invariant::Invariant,
    logic::{FSet, Int, Mapping, Seq},
    macros::*,
    model::DeepModel,
};

/// What the walks need to know of a set.
#[derive(Clone, Copy, Debug)]
pub struct SetMeta<J> {
    /// The group the set belongs to: its journal.
    pub group: J,
    /// A lazy set is left out of the strict ancestors: it is eventually
    /// consistent, and the posting path does not lock it.
    pub lazy: bool,
}

/// One row of the stored graph: a set, and one set it is a direct member of.
/// A set with several parents has one row for each; a root has one row with
/// no parent.
#[derive(Clone, Copy, Debug)]
pub struct SetNode<N, J> {
    pub id: N,
    pub meta: SetMeta<J>,
    pub parent: Option<N>,
}

/// The sets known at one moment, with their set-to-set edges indexed both
/// ways. Built only by [`SetGraph::from_nodes`].
#[derive(Debug)]
pub struct SetGraph<N, J> {
    /// member -> its direct containers. A root has no entry.
    parents: HashMap<N, Vec<N>>,
    /// container -> its direct members. A leaf has no entry.
    children: HashMap<N, Vec<N>>,
    /// Every known set.
    meta: HashMap<N, SetMeta<J>>,
}

/// The two indexes hold the same edges.
#[cfg(creusot)]
impl<N: Id, J> Invariant for SetGraph<N, J> {
    #[logic]
    fn invariant(self) -> bool {
        pearlite! { mirrored(self.parents@, self.children@) }
    }
}

#[cfg(creusot)]
impl<N: Id, J> SetGraph<N, J> {
    /// The list `parents` returns for the set `n`.
    #[logic]
    pub fn parents_of(self, n: N::DeepModelTy) -> Seq<N> {
        pearlite! { list_at(self.parents@, n) }
    }

    /// The list `children` returns for the set `n`.
    #[logic]
    pub fn children_of(self, n: N::DeepModelTy) -> Seq<N> {
        pearlite! { list_at(self.children@, n) }
    }

    /// What `meta` returns for the set `n`.
    #[logic]
    pub fn meta_of(self, n: N::DeepModelTy) -> Option<SetMeta<J>> {
        pearlite! { self.meta@.lookup(n) }
    }

    /// The number of known sets.
    #[logic]
    pub fn size(self) -> Int {
        pearlite! { self.meta@.len() }
    }

    /// The edges: `(c, m)` when `c` is listed among the parents of `m`.
    #[logic]
    pub fn edges(self) -> Mapping<(N::DeepModelTy, N::DeepModelTy), bool> {
        pearlite! {
            |e: (N::DeepModelTy, N::DeepModelTy)| has(list_at(self.parents@, e.1), e.0)
        }
    }
}

/// Appends `value` to the list of `key`.
#[cfg_attr(creusot, ensures(forall<w: N::DeepModelTy> w != key.deep_model()
    ==> (^lists)@.lookup(w) == (*lists)@.lookup(w)))]
#[cfg_attr(creusot, ensures(list_at((^lists)@, key.deep_model())
    == list_at((*lists)@, key.deep_model()).snoc(value)))]
fn push_to<N: Id>(lists: &mut HashMap<N, Vec<N>>, key: N, value: N) {
    match lists.get_mut(&key) {
        Some(list) => list.push(value),
        None => {
            let mut list = Vec::new();
            list.push(value);
            lists.insert(key, list);
        }
    }
}

impl<N: Id, J: Id> SetGraph<N, J> {
    /// The graph with no sets.
    #[cfg_attr(creusot, ensures(forall<n: N::DeepModelTy>
        result.parents_of(n) == Seq::empty()
        && result.children_of(n) == Seq::empty()
        && result.meta_of(n) == None))]
    pub fn empty() -> Self {
        Self {
            parents: HashMap::new(),
            children: HashMap::new(),
            meta: HashMap::new(),
        }
    }

    /// The graph of the rows: the parents of a set are the parents its rows
    /// name, in row order; its children are the sets whose rows name it;
    /// its meta is that of its last row.
    #[cfg_attr(creusot, ensures(forall<n: N::DeepModelTy>
        result.parents_of(n) == containers_of(nodes@, n)
        && result.children_of(n) == members_of(nodes@, n)
        && result.meta_of(n) == meta_in(nodes@, n)))]
    pub fn from_nodes(nodes: &[SetNode<N, J>]) -> Self {
        let mut parents: HashMap<N, Vec<N>> = HashMap::new();
        let mut children: HashMap<N, Vec<N>> = HashMap::new();
        let mut meta: HashMap<N, SetMeta<J>> = HashMap::new();
        let mut i: usize = 0;
        #[cfg_attr(creusot, invariant(i@ <= nodes@.len()))]
        #[cfg_attr(creusot, invariant(forall<n: N::DeepModelTy>
            list_at(parents@, n) == containers_of(nodes@.subsequence(0, i@), n)))]
        #[cfg_attr(creusot, invariant(forall<n: N::DeepModelTy>
            list_at(children@, n) == members_of(nodes@.subsequence(0, i@), n)))]
        #[cfg_attr(creusot, invariant(forall<n: N::DeepModelTy>
            meta@.lookup(n) == meta_in(nodes@.subsequence(0, i@), n)))]
        #[cfg_attr(creusot, variant(nodes@.len() - i@))]
        while let Some(node) = nodes.get(i) {
            proof_assert!({
                lemma_rows_snoc(nodes@.subsequence(0, i@), *node);
                true
            });
            proof_assert!(nodes@.subsequence(0, i@ + 1) == nodes@.subsequence(0, i@).snoc(*node));
            meta.insert(node.id, node.meta);
            if let Some(parent) = node.parent {
                push_to(&mut parents, node.id, parent);
                push_to(&mut children, parent, node.id);
            }
            i = i.saturating_add(1);
        }
        proof_assert!(nodes@.subsequence(0, i@) == nodes@);
        proof_assert!(forall<c: N::DeepModelTy, m: N::DeepModelTy> {
            lemma_mirror(nodes@, c, m);
            has(list_at(parents@, m), c) == has(list_at(children@, c), m)
        });
        Self {
            parents,
            children,
            meta,
        }
    }

    /// The number of known sets.
    #[cfg_attr(creusot, ensures(result@ == self.size()))]
    pub fn len(&self) -> usize {
        self.meta.len()
    }

    #[cfg_attr(creusot, ensures(result == (self.size() == 0)))]
    pub fn is_empty(&self) -> bool {
        self.meta.len() == 0
    }

    /// `None` for a set the graph does not know.
    #[cfg_attr(creusot, ensures(match result {
        Some(meta) => self.meta_of(set.deep_model()) == Some(*meta),
        None => self.meta_of(set.deep_model()) == None,
    }))]
    pub fn meta(&self, set: &N) -> Option<&SetMeta<J>> {
        self.meta.get(set)
    }

    /// The direct containers of `set`; empty for a root or an unknown set.
    #[cfg_attr(creusot, ensures(result@ == self.parents_of(set.deep_model())))]
    pub fn parents(&self, set: &N) -> &[N] {
        match self.parents.get(set) {
            Some(parents) => parents,
            None => &[],
        }
    }

    /// The direct members of `set`; empty for a leaf or an unknown set.
    #[cfg_attr(creusot, ensures(result@ == self.children_of(set.deep_model())))]
    pub fn children(&self, set: &N) -> &[N] {
        match self.children.get(set) {
            Some(children) => children,
            None => &[],
        }
    }

    /// The stored edges of every component that an endpoint of a seed
    /// belongs to, each once.
    ///
    /// Every set waiting to be visited is in such a component. When none is
    /// left, the visited sets hold the ends of every seed and both ends of
    /// every edge they hold one end of, so they are those components; and
    /// every edge at a visited set was taken.
    #[cfg_attr(creusot, ensures(distinct_edges(result@)))]
    #[cfg_attr(creusot, ensures(forall<c: N::DeepModelTy, m: N::DeepModelTy>
        has_edge(result@, c, m) == (self.edges().get((c, m))
            && (touched(self.edges(), seeds@, c) || touched(self.edges(), seeds@, m)))))]
    pub fn edges_connected_to(&self, seeds: &[SetEdge<N>]) -> Vec<SetEdge<N>> {
        #[cfg(creusot)]
        let rel = snapshot!(self.edges());
        // Every set the walk can visit: the ends of the seeds and the sets
        // that have a list.
        #[cfg(creusot)]
        let universe = snapshot!(seed_ends(seeds@, seeds@.len())
            .union(self.parents@.keys())
            .union(self.children@.keys()));
        let mut pending: Vec<N> = Vec::new();
        let mut s: usize = 0;
        #[cfg_attr(creusot, invariant(s@ <= seeds@.len()))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> has(pending@, m)
            ==> universe.contains(&m)))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < pending@.len()
            ==> touched(*rel, seeds@, pending@[k].deep_model())))]
        #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < s@
            ==> has(pending@, seeds@[j].container.deep_model())
                && has(pending@, seeds@[j].member.deep_model())))]
        #[cfg_attr(creusot, variant(seeds@.len() - s@))]
        while let Some(seed) = seeds.get(s) {
            proof_assert!({
                lemma_touched_seed(*rel, seeds@, s@);
                true
            });
            proof_assert!({
                lemma_seed_ends(seeds@, seeds@.len(), s@);
                universe.contains(&seed.container.deep_model())
                    && universe.contains(&seed.member.deep_model())
            });
            proof_assert!({
                lemma_has_snoc(pending@, seed.container);
                lemma_has_snoc_inv(pending@, seed.container);
                true
            });
            pending.push(seed.container);
            proof_assert!({
                lemma_has_snoc(pending@, seed.member);
                lemma_has_snoc_inv(pending@, seed.member);
                true
            });
            pending.push(seed.member);
            s = s.saturating_add(1);
        }
        let mut visited: HashSet<N> = HashSet::new();
        let mut found: HashSet<(N, N)> = HashSet::new();
        let mut edges: Vec<SetEdge<N>> = Vec::new();
        // An edge is listed at both of its ends. It is taken at the end
        // visited first: when the other end was visited before, that visit
        // took it. `found` then only has to catch an edge listed twice at
        // one end, and a self-loop.
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < pending@.len()
            ==> touched(*rel, seeds@, pending@[k].deep_model())))]
        #[cfg_attr(creusot, invariant(forall<n: N::DeepModelTy> visited@.contains(&n)
            ==> touched(*rel, seeds@, n)))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < edges@.len()
            ==> rel.get((edges@[k].container.deep_model(), edges@[k].member.deep_model()))
                && touched(*rel, seeds@, edges@[k].container.deep_model())
                && touched(*rel, seeds@, edges@[k].member.deep_model())))]
        #[cfg_attr(creusot, invariant(forall<c: N::DeepModelTy, m: N::DeepModelTy>
            found@.contains(&(c, m)) == has_edge(edges@, c, m)))]
        #[cfg_attr(creusot, invariant(distinct_edges(edges@)))]
        #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < seeds@.len()
            ==> (visited@.contains(&seeds@[j].container.deep_model())
                    || has(pending@, seeds@[j].container.deep_model()))
                && (visited@.contains(&seeds@[j].member.deep_model())
                    || has(pending@, seeds@[j].member.deep_model()))))]
        #[cfg_attr(creusot, invariant(forall<x: N::DeepModelTy, y: N::DeepModelTy>
            visited@.contains(&x) && joined(*rel, x, y)
            ==> visited@.contains(&y) || has(pending@, y)))]
        #[cfg_attr(creusot, invariant(forall<x: N::DeepModelTy, y: N::DeepModelTy>
            visited@.contains(&x)
            ==> (rel.get((x, y)) ==> has_edge(edges@, x, y))
                && (rel.get((y, x)) ==> has_edge(edges@, y, x))))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> has(pending@, m)
            ==> universe.contains(&m)))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> visited@.contains(&m)
            ==> universe.contains(&m)))]
        // A turn visits a new set, or only takes one off the stack.
        #[cfg_attr(creusot, variant((universe.len() - visited@.len(), pending@.len())))]
        // Not `while let`: the proof names the stack as it is before the pop.
        #[allow(clippy::while_let_loop)]
        loop {
            #[cfg(creusot)]
            let pending0 = snapshot!(pending@);
            let Some(set) = pending.pop() else {
                break;
            };
            proof_assert!({
                lemma_has_init(*pending0);
                lemma_subset_len(visited@, *universe);
                true
            });
            proof_assert!(set == pending0[pending0.len() - 1]);
            if !visited.insert(set) {
                continue;
            }
            proof_assert!(mirrored(self.parents@, self.children@));
            let parents = self.parents(&set);
            let mut i: usize = 0;
            #[cfg_attr(creusot, invariant(i@ <= parents@.len()))]
            #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < pending@.len()
                ==> touched(*rel, seeds@, pending@[k].deep_model())))]
            #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < edges@.len()
                ==> rel.get((edges@[k].container.deep_model(), edges@[k].member.deep_model()))
                    && touched(*rel, seeds@, edges@[k].container.deep_model())
                    && touched(*rel, seeds@, edges@[k].member.deep_model())))]
            #[cfg_attr(creusot, invariant(forall<c: N::DeepModelTy, m: N::DeepModelTy>
                found@.contains(&(c, m)) == has_edge(edges@, c, m)))]
            #[cfg_attr(creusot, invariant(distinct_edges(edges@)))]
            #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < seeds@.len()
                ==> (visited@.contains(&seeds@[j].container.deep_model())
                        || has(pending@, seeds@[j].container.deep_model()))
                    && (visited@.contains(&seeds@[j].member.deep_model())
                        || has(pending@, seeds@[j].member.deep_model()))))]
            #[cfg_attr(creusot, invariant(forall<x: N::DeepModelTy, y: N::DeepModelTy>
                visited@.contains(&x) && x != set.deep_model() && joined(*rel, x, y)
                ==> visited@.contains(&y) || has(pending@, y)))]
            #[cfg_attr(creusot, invariant(forall<x: N::DeepModelTy, y: N::DeepModelTy>
                visited@.contains(&x) && x != set.deep_model()
                ==> (rel.get((x, y)) ==> has_edge(edges@, x, y))
                    && (rel.get((y, x)) ==> has_edge(edges@, y, x))))]
            #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < i@
                ==> has_edge(edges@, parents@[k].deep_model(), set.deep_model())
                    && (visited@.contains(&parents@[k].deep_model())
                        || has(pending@, parents@[k].deep_model()))))]
            #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> has(pending@, m)
                ==> universe.contains(&m)))]
            #[cfg_attr(creusot, variant(parents@.len() - i@))]
            while let Some(parent) = parents.get(i) {
                proof_assert!(rel.get((parent.deep_model(), set.deep_model())));
                // A parent has a list of children: `set` is in it.
                proof_assert!(has(list_at(self.children@, parent.deep_model()), set.deep_model())
                    && self.children@.lookup(parent.deep_model()) != None
                    && universe.contains(&parent.deep_model()));
                proof_assert!({
                    lemma_touched_step(*rel, seeds@, set.deep_model(), parent.deep_model());
                    touched(*rel, seeds@, parent.deep_model())
                });
                if *parent == set || !visited.contains(parent) {
                    let edge = SetEdge {
                        container: *parent,
                        member: set,
                    };
                    proof_assert!({
                        lemma_has_edge_snoc(edges@, edge);
                        true
                    });
                    if found.insert((*parent, set)) {
                        proof_assert!({
                            lemma_distinct_edges_snoc(edges@, edge);
                            true
                        });
                        edges.push(edge);
                    }
                    proof_assert!({
                        lemma_has_snoc(pending@, *parent);
                        lemma_has_snoc_inv(pending@, *parent);
                        true
                    });
                    pending.push(*parent);
                }
                i = i.saturating_add(1);
            }
            let children = self.children(&set);
            let mut i: usize = 0;
            #[cfg_attr(creusot, invariant(i@ <= children@.len()))]
            #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < pending@.len()
                ==> touched(*rel, seeds@, pending@[k].deep_model())))]
            #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < edges@.len()
                ==> rel.get((edges@[k].container.deep_model(), edges@[k].member.deep_model()))
                    && touched(*rel, seeds@, edges@[k].container.deep_model())
                    && touched(*rel, seeds@, edges@[k].member.deep_model())))]
            #[cfg_attr(creusot, invariant(forall<c: N::DeepModelTy, m: N::DeepModelTy>
                found@.contains(&(c, m)) == has_edge(edges@, c, m)))]
            #[cfg_attr(creusot, invariant(distinct_edges(edges@)))]
            #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < seeds@.len()
                ==> (visited@.contains(&seeds@[j].container.deep_model())
                        || has(pending@, seeds@[j].container.deep_model()))
                    && (visited@.contains(&seeds@[j].member.deep_model())
                        || has(pending@, seeds@[j].member.deep_model()))))]
            #[cfg_attr(creusot, invariant(forall<x: N::DeepModelTy, y: N::DeepModelTy>
                visited@.contains(&x) && x != set.deep_model() && joined(*rel, x, y)
                ==> visited@.contains(&y) || has(pending@, y)))]
            #[cfg_attr(creusot, invariant(forall<x: N::DeepModelTy, y: N::DeepModelTy>
                visited@.contains(&x) && x != set.deep_model()
                ==> (rel.get((x, y)) ==> has_edge(edges@, x, y))
                    && (rel.get((y, x)) ==> has_edge(edges@, y, x))))]
            #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < parents@.len()
                ==> has_edge(edges@, parents@[k].deep_model(), set.deep_model())
                    && (visited@.contains(&parents@[k].deep_model())
                        || has(pending@, parents@[k].deep_model()))))]
            #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < i@
                ==> has_edge(edges@, set.deep_model(), children@[k].deep_model())
                    && (visited@.contains(&children@[k].deep_model())
                        || has(pending@, children@[k].deep_model()))))]
            #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> has(pending@, m)
                ==> universe.contains(&m)))]
            #[cfg_attr(creusot, variant(children@.len() - i@))]
            while let Some(member) = children.get(i) {
                proof_assert!(has(list_at(self.children@, set.deep_model()), member.deep_model()));
                proof_assert!(rel.get((set.deep_model(), member.deep_model())));
                // A member has a list of parents: `set` is in it.
                proof_assert!(self.parents@.lookup(member.deep_model()) != None
                    && universe.contains(&member.deep_model()));
                proof_assert!({
                    lemma_touched_step(*rel, seeds@, set.deep_model(), member.deep_model());
                    touched(*rel, seeds@, member.deep_model())
                });
                if *member == set || !visited.contains(member) {
                    let edge = SetEdge {
                        container: set,
                        member: *member,
                    };
                    proof_assert!({
                        lemma_has_edge_snoc(edges@, edge);
                        true
                    });
                    if found.insert((set, *member)) {
                        proof_assert!({
                            lemma_distinct_edges_snoc(edges@, edge);
                            true
                        });
                        edges.push(edge);
                    }
                    proof_assert!({
                        lemma_has_snoc(pending@, *member);
                        lemma_has_snoc_inv(pending@, *member);
                        true
                    });
                    pending.push(*member);
                }
                i = i.saturating_add(1);
            }
            // Every edge at `set` is in one of its two lists.
            proof_assert!(forall<y: N::DeepModelTy> rel.get((y, set.deep_model()))
                ==> has_edge(edges@, y, set.deep_model())
                    && (visited@.contains(&y) || has(pending@, y)));
            proof_assert!(forall<y: N::DeepModelTy> rel.get((set.deep_model(), y))
                ==> has(list_at(self.children@, set.deep_model()), y));
            proof_assert!(forall<y: N::DeepModelTy> rel.get((set.deep_model(), y))
                ==> has_edge(edges@, set.deep_model(), y)
                    && (visited@.contains(&y) || has(pending@, y)));
        }
        proof_assert!(pending@.len() == 0);
        #[cfg(creusot)]
        let inside = snapshot!(|n: N::DeepModelTy| visited@.contains(&n));
        proof_assert!(closed(*rel, *inside));
        proof_assert!({
            lemma_touched_closed(*rel, seeds@, *inside);
            forall<n: N::DeepModelTy> touched(*rel, seeds@, n) ==> visited@.contains(&n)
        });
        edges
    }
}

/// A stored graph and, over it, the sets created since it was read.
#[derive(Clone, Copy, Debug)]
pub struct GraphView<'a, N, J> {
    pub base: &'a SetGraph<N, J>,
    pub overlay: Option<&'a SetGraph<N, J>>,
}

#[cfg(creusot)]
impl<'a, N: Id, J> GraphView<'a, N, J> {
    /// The list `parents` returns for each set: that of the base graph when
    /// it has one, else that of the overlay.
    #[logic]
    pub fn ups(self) -> Mapping<N::DeepModelTy, Seq<N>> {
        pearlite! {
            |n: N::DeepModelTy| match self.base.parents@.lookup(n) {
                Some(list) => list@,
                None => match self.overlay {
                    Some(overlay) => list_at(overlay.parents@, n),
                    None => Seq::empty(),
                },
            }
        }
    }

    /// A finite set that holds every set `meta` knows. The walks measure
    /// their progress by the known sets they have not visited yet.
    #[logic]
    #[ensures(forall<n: N::DeepModelTy> self.metas().get(n) != None ==> result.contains(&n))]
    pub fn known_sets(self) -> FSet<N::DeepModelTy> {
        pearlite! {
            match self.overlay {
                Some(overlay) => self.base.meta@.keys().union(overlay.meta@.keys()),
                None => self.base.meta@.keys(),
            }
        }
    }

    /// What `meta` returns for each set: the meta the base graph has, else
    /// the one the overlay has.
    #[logic]
    pub fn metas(self) -> Mapping<N::DeepModelTy, Option<SetMeta<J>>> {
        pearlite! {
            |n: N::DeepModelTy| match self.base.meta@.lookup(n) {
                Some(meta) => Some(meta),
                None => match self.overlay {
                    Some(overlay) => overlay.meta@.lookup(n),
                    None => None,
                },
            }
        }
    }
}

impl<'a, N: Id, J: Id> GraphView<'a, N, J> {
    /// The meta of `set` in the base graph, else in the overlay. `None` for
    /// a set neither knows.
    #[cfg_attr(creusot, ensures(match result {
        Some(meta) => self.metas().get(set.deep_model()) == Some(*meta),
        None => self.metas().get(set.deep_model()) == None,
    }))]
    pub fn meta(&self, set: &N) -> Option<&'a SetMeta<J>> {
        match self.base.meta.get(set) {
            Some(meta) => Some(meta),
            None => match self.overlay {
                Some(overlay) => overlay.meta.get(set),
                None => None,
            },
        }
    }

    /// The direct containers of `set` in the base graph, else in the
    /// overlay; empty when neither has any.
    #[cfg_attr(creusot, ensures(result@ == self.ups().get(set.deep_model())))]
    pub fn parents(&self, set: &N) -> &'a [N] {
        match self.base.parents.get(set) {
            Some(parents) => parents,
            None => match self.overlay {
                Some(overlay) => overlay.parents(set),
                None => &[],
            },
        }
    }
}
