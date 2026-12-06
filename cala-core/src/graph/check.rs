//! The membership check: no cycle, no duplicate path, bounded depth.

// `Vec::new` and `push` have Creusot contracts; the `vec!` macro's expansion
// is avoided.
#![allow(clippy::vec_init_then_push)]

use std::collections::{HashMap, HashSet, VecDeque};

use super::{AccountEdge, Id, MembershipRejection, SetEdge};

#[cfg(creusot)]
use super::spec::*;
#[cfg(creusot)]
use creusot_std::{
    invariant::Invariant,
    logic::{Int, Mapping, Seq},
    macros::*,
    model::DeepModel,
    snapshot::Snapshot,
};

/// The set edges of one check, listed under their containers.
struct Dag<N: Id> {
    /// container -> its direct members, one entry per edge.
    children: HashMap<N, Vec<N>>,
    /// Every node once, in the order the nodes were first seen. The
    /// traversal starts from this list, so its result does not depend on
    /// the order a hash map happens to iterate in.
    nodes: Vec<N>,
    /// The edges the lists were built from.
    #[cfg(creusot)]
    edges: Snapshot<Seq<SetEdge<N>>>,
    /// The edge behind each entry of each list.
    #[cfg(creusot)]
    slots: Snapshot<Mapping<(N::DeepModelTy, Int), Int>>,
    /// The entry of each edge in the list of its container.
    #[cfg(creusot)]
    places: Snapshot<Mapping<Int, Int>>,
}

#[cfg(creusot)]
impl<N: Id> Invariant for Dag<N> {
    #[logic]
    fn invariant(self) -> bool {
        pearlite! { slotted(self.children@, *self.edges, *self.slots, *self.places) }
    }
}

/// The outcome of Kahn's algorithm.
struct Traversal<N: Id> {
    /// The nodes that were reached, each once, containers before members.
    order: Vec<N>,
    /// The greatest depth recorded: the length, in edges, of the longest
    /// path found.
    max_depth: usize,
    /// Every node was reached. Otherwise the graph has a cycle.
    complete: bool,
    /// The depth recorded for each node.
    #[cfg(creusot)]
    rank: Snapshot<Mapping<N::DeepModelTy, Int>>,
}

/// Makes `node` a key of `counts`, listing it in `nodes` when it is new, and
/// adds `by` to its count.
#[cfg_attr(creusot, requires(tracks((*nodes)@, (*counts)@)))]
#[cfg_attr(creusot, ensures(tracks((^nodes)@, (^counts)@)))]
#[cfg_attr(creusot, ensures(forall<k: N::DeepModelTy> k != node.deep_model()
    ==> (^counts)@.lookup(k) == (*counts)@.lookup(k)))]
#[cfg_attr(creusot, ensures(match (*counts)@.lookup(node.deep_model()) {
    None => (^counts)@.lookup(node.deep_model()) == Some(by),
    Some(count) => match (^counts)@.lookup(node.deep_model()) {
        Some(new) => count@ + by@ <= usize::MAX@ ==> new@ == count@ + by@,
        None => false,
    },
}))]
fn count<N: Id>(counts: &mut HashMap<N, usize>, nodes: &mut Vec<N>, node: N, by: usize) {
    #[cfg(creusot)]
    let counts0 = snapshot!(counts@);
    match counts.get_mut(&node) {
        Some(count) => {
            // A count is at most the number of edges; the caller shows that
            // fits.
            *count = count.saturating_add(by);
            proof_assert!({
                lemma_tracks_update(nodes@, *counts0, node.deep_model(), *count);
                true
            });
        }
        None => {
            counts.insert(node, by);
            proof_assert!({
                lemma_tracks_push(nodes@, *counts0, node, by);
                true
            });
            nodes.push(node);
        }
    }
}

/// Appends `member` to the members of `container`.
#[cfg_attr(creusot, ensures(forall<w: N::DeepModelTy> w != container.deep_model()
    ==> (^children)@.lookup(w) == (*children)@.lookup(w)))]
#[cfg_attr(creusot, ensures(listed((^children)@, container.deep_model())
    == listed((*children)@, container.deep_model()).snoc(member)))]
fn push_child<N: Id>(children: &mut HashMap<N, Vec<N>>, container: N, member: N) {
    match children.get_mut(&container) {
        Some(members) => {
            members.push(member);
        }
        None => {
            let mut members = Vec::new();
            members.push(member);
            children.insert(container, members);
        }
    }
}

/// The graph under construction, with a count for every node: the number
/// of edges that end at it.
struct Builder<N: Id> {
    children: HashMap<N, Vec<N>>,
    indegree: HashMap<N, usize>,
    nodes: Vec<N>,
    #[cfg(creusot)]
    edges: Snapshot<Seq<SetEdge<N>>>,
    #[cfg(creusot)]
    slots: Snapshot<Mapping<(N::DeepModelTy, Int), Int>>,
    #[cfg(creusot)]
    places: Snapshot<Mapping<Int, Int>>,
}

#[cfg(creusot)]
impl<N: Id> Builder<N> {
    /// The lists are the edges, the nodes are the keys of the counts, and
    /// the counts are exact.
    #[logic]
    fn wf(self) -> bool {
        pearlite! {
            slotted(self.children@, *self.edges, *self.slots, *self.places)
            && tracks(self.nodes@, self.indegree@)
            && nodes_cover(self.indegree@, *self.edges)
            && exact(self.indegree@, *self.edges, none_done())
        }
    }
}

impl<N: Id> Builder<N> {
    #[cfg_attr(creusot, ensures(result.wf()))]
    #[cfg_attr(creusot, ensures(*result.edges == Seq::empty()))]
    fn new() -> Self {
        Self {
            children: HashMap::new(),
            indegree: HashMap::new(),
            nodes: Vec::new(),
            #[cfg(creusot)]
            edges: snapshot!(Seq::empty()),
            #[cfg(creusot)]
            slots: snapshot!(|_s: (N::DeepModelTy, Int)| 0),
            #[cfg(creusot)]
            places: snapshot!(|_i: Int| 0),
        }
    }

    #[cfg_attr(creusot, requires(self.wf()))]
    #[cfg_attr(creusot, requires(self.edges.len() < usize::MAX@))]
    #[cfg_attr(creusot, ensures((^self).wf()))]
    #[cfg_attr(creusot, ensures(*(^self).edges == self.edges.snoc(edge)))]
    fn add_edge(&mut self, edge: SetEdge<N>) {
        #[cfg(creusot)]
        let old = snapshot!(*self);
        proof_assert!({
            lemma_pending_bounds(
                *old.edges,
                none_done(),
                edge.member.deep_model(),
                old.edges.len(),
            );
            lemma_pending_snoc(*old.edges, edge, none_done());
            true
        });
        // A node that is not a key has no edge into it.
        proof_assert!(forall<m: N::DeepModelTy> old.indegree@.lookup(m) == None ==> {
            lemma_pending_none(*old.edges, none_done(), m, old.edges.len());
            pending(*old.edges, none_done(), m, old.edges.len()) == 0
        });
        push_child(&mut self.children, edge.container, edge.member);
        count(&mut self.indegree, &mut self.nodes, edge.member, 1);
        count(&mut self.indegree, &mut self.nodes, edge.container, 0);
        #[cfg(creusot)]
        {
            self.slots = snapshot!(old.slots.set(
                (
                    edge.container.deep_model(),
                    listed(old.children@, edge.container.deep_model()).len()
                ),
                old.edges.len()
            ));
            self.places = snapshot!(old.places.set(
                old.edges.len(),
                listed(old.children@, edge.container.deep_model()).len()
            ));
            self.edges = snapshot!(old.edges.snoc(edge));
        }
        proof_assert!(forall<i: Int> 0 <= i && i < old.edges.len() ==> self.edges[i] == old.edges[i]);
        proof_assert!(self.edges[old.edges.len()] == edge);
        proof_assert!(forall<k: Int> 0 <= k && k < listed(old.children@, edge.container.deep_model()).len()
            ==> listed(self.children@, edge.container.deep_model())[k]
                == listed(old.children@, edge.container.deep_model())[k]);
        proof_assert!(forall<w: N::DeepModelTy> w != edge.container.deep_model()
            ==> listed(self.children@, w) == listed(old.children@, w));
        proof_assert!(listed(self.children@, edge.container.deep_model())
            [listed(old.children@, edge.container.deep_model()).len()] == edge.member);
        proof_assert!(listed(self.children@, edge.container.deep_model()).len()
            == listed(old.children@, edge.container.deep_model()).len() + 1);
        // An old entry keeps its edge; the new entry has the new edge.
        proof_assert!(forall<w: N::DeepModelTy, k: Int> 0 <= k && k < listed(old.children@, w).len()
            ==> self.slots.get((w, k)) == old.slots.get((w, k))
                && self.slots.get((w, k)) < old.edges.len());
        proof_assert!(self.slots.get((
            edge.container.deep_model(),
            listed(old.children@, edge.container.deep_model()).len()
        )) == old.edges.len());
        proof_assert!(forall<w: N::DeepModelTy, k: Int> 0 <= k && k < listed(self.children@, w).len()
            ==> 0 <= self.slots.get((w, k)) && self.slots.get((w, k)) < self.edges.len()
                && src(*self.edges, self.slots.get((w, k))) == w
                && dst(*self.edges, self.slots.get((w, k)))
                    == listed(self.children@, w)[k].deep_model());
        proof_assert!(forall<w: N::DeepModelTy, j: Int, k: Int>
            0 <= j && j < k && k < listed(self.children@, w).len()
            ==> self.slots.get((w, j)) < self.slots.get((w, k)));
        proof_assert!(forall<w: N::DeepModelTy>
            listed(old.children@, w).len() <= listed(self.children@, w).len());
        proof_assert!(forall<i: Int> 0 <= i && i < old.edges.len()
            ==> self.places.get(i) == old.places.get(i)
                && 0 <= old.places.get(i)
                && old.places.get(i) < listed(old.children@, src(*old.edges, i)).len()
                && old.slots.get((src(*old.edges, i), old.places.get(i))) == i);
        proof_assert!(forall<i: Int> 0 <= i && i < self.edges.len()
            ==> 0 <= self.places.get(i)
                && self.places.get(i) < listed(self.children@, src(*self.edges, i)).len()
                && self.slots.get((src(*self.edges, i), self.places.get(i))) == i);
        proof_assert!(slotted(self.children@, *self.edges, *self.slots, *self.places));
        proof_assert!(nodes_cover(self.indegree@, *self.edges));
        proof_assert!(exact(self.indegree@, *self.edges, none_done()));
    }

    #[cfg_attr(creusot, requires(self.wf()))]
    #[cfg_attr(creusot, requires(self.edges.len() + edges@.len() <= usize::MAX@))]
    #[cfg_attr(creusot, ensures((^self).wf()))]
    #[cfg_attr(creusot, ensures(*(^self).edges == self.edges.concat(edges@)))]
    fn add_edges(&mut self, edges: &[SetEdge<N>]) {
        #[cfg(creusot)]
        let old = snapshot!(*self);
        let mut i: usize = 0;
        #[cfg_attr(creusot, invariant(i@ <= edges@.len()))]
        #[cfg_attr(creusot, invariant(self.wf()))]
        #[cfg_attr(creusot, invariant(*self.edges == old.edges.concat(edges@.subsequence(0, i@))))]
        #[cfg_attr(creusot, variant(edges@.len() - i@))]
        while i < edges.len() {
            let Some(edge) = edges.get(i) else {
                break;
            };
            proof_assert!(old.edges.concat(edges@.subsequence(0, i@ + 1))
                == old.edges.concat(edges@.subsequence(0, i@)).snoc(*edge));
            self.add_edge(*edge);
            i = i.saturating_add(1);
        }
        proof_assert!(edges@.subsequence(0, i@) == edges@);
    }

    /// Makes `node` a node, with no edge.
    #[cfg_attr(creusot, requires(self.wf()))]
    #[cfg_attr(creusot, ensures((^self).wf()))]
    #[cfg_attr(creusot, ensures((^self).edges == self.edges))]
    fn add_node(&mut self, node: N) {
        proof_assert!(forall<m: N::DeepModelTy> self.indegree@.lookup(m) == None ==> {
            lemma_pending_none(*self.edges, none_done(), m, self.edges.len());
            pending(*self.edges, none_done(), m, self.edges.len()) == 0
        });
        count(&mut self.indegree, &mut self.nodes, node, 0);
    }
}

impl<N: Id> Dag<N> {
    /// The graph of the `existing` and `proposed` edges, and a count for
    /// every node: the ends of the edges and the sets that hold `accounts`.
    #[cfg_attr(creusot, requires(existing@.len() + proposed@.len() <= usize::MAX@))]
    #[cfg_attr(creusot, ensures(*result.0.edges == existing@.concat(proposed@)))]
    #[cfg_attr(creusot, ensures(nodes_cover(result.1@, existing@.concat(proposed@))))]
    #[cfg_attr(creusot, ensures(tracks(result.0.nodes@, result.1@)))]
    #[cfg_attr(creusot, ensures(exact(result.1@, existing@.concat(proposed@), none_done())))]
    fn build<A>(
        existing: &[SetEdge<N>],
        proposed: &[SetEdge<N>],
        accounts: &[AccountEdge<N, A>],
    ) -> (Self, HashMap<N, usize>) {
        let mut builder = Builder::new();
        builder.add_edges(existing);
        proof_assert!(Seq::<SetEdge<N>>::empty().concat(existing@) == existing@);
        builder.add_edges(proposed);
        let mut i: usize = 0;
        #[cfg_attr(creusot, invariant(builder.wf()))]
        #[cfg_attr(creusot, invariant(*builder.edges == existing@.concat(proposed@)))]
        #[cfg_attr(creusot, variant(accounts@.len() - i@))]
        while i < accounts.len() {
            let Some(account) = accounts.get(i) else {
                break;
            };
            builder.add_node(account.container);
            i = i.saturating_add(1);
        }
        let dag = Self {
            children: builder.children,
            nodes: builder.nodes,
            #[cfg(creusot)]
            edges: builder.edges,
            #[cfg(creusot)]
            slots: builder.slots,
            #[cfg(creusot)]
            places: builder.places,
        };
        (dag, builder.indegree)
    }

    /// Kahn's algorithm. `remaining` holds, for every node, the number of
    /// edges that end at it.
    ///
    /// A node is reached when every edge into it has been followed, so its
    /// depth is final then, and every edge leads to a strictly greater
    /// depth. When the algorithm stops short of a node, every node it did
    /// not reach has an edge from another such node: a cycle.
    #[cfg_attr(creusot, requires(nodes_cover(remaining@, *self.edges)))]
    #[cfg_attr(creusot, requires(tracks(self.nodes@, remaining@)))]
    #[cfg_attr(creusot, requires(exact(remaining@, *self.edges, none_done())))]
    #[cfg_attr(creusot, ensures(result.complete ==> ranked(*self.edges, *result.rank)))]
    #[cfg_attr(creusot, ensures(forall<m: N::DeepModelTy>
        0 <= result.rank.get(m) && result.rank.get(m) <= result.max_depth@))]
    #[cfg_attr(creusot, ensures(result.complete ==> is_depth(*self.edges, result.max_depth@)))]
    #[cfg_attr(creusot, ensures(!result.complete ==> !acyclic(*self.edges)))]
    #[cfg_attr(creusot, ensures(result.complete ==> topological(*self.edges, result.order@)))]
    #[cfg_attr(creusot, ensures(result.complete ==> distinct(result.order@)))]
    #[cfg_attr(creusot, ensures(result.complete ==> forall<m: N::DeepModelTy>
        remaining@.lookup(m) != None ==> has(result.order@, m)))]
    fn traverse(&self, mut remaining: HashMap<N, usize>) -> Traversal<N> {
        #[cfg(creusot)]
        let e = snapshot!(*self.edges);
        #[cfg(creusot)]
        let initial = snapshot!(remaining@);
        let node_count = self.nodes.len();
        let mut queue: VecDeque<N> = VecDeque::new();
        let mut j: usize = 0;
        #[cfg_attr(creusot, invariant(j@ <= self.nodes@.len()))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < queue@.len()
            ==> remaining@.lookup(queue@[k].deep_model()) == Some(0usize)))]
        #[cfg_attr(creusot, invariant(distinct(queue@)))]
        // The queue holds nodes seen so far, and the list has each node once.
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> has(queue@, m)
            ==> exists<p: Int> 0 <= p && p < j@ && self.nodes@[p].deep_model() == m))]
        #[cfg_attr(creusot, invariant(forall<p: Int> 0 <= p && p < j@
            && remaining@.lookup(self.nodes@[p].deep_model()) == Some(0usize)
            ==> has(queue@, self.nodes@[p].deep_model())))]
        #[cfg_attr(creusot, variant(self.nodes@.len() - j@))]
        while j < self.nodes.len() {
            let Some(node) = self.nodes.get(j) else {
                break;
            };
            let is_root = match remaining.get(node) {
                Some(degree) => *degree == 0,
                None => false,
            };
            if is_root {
                #[cfg(creusot)]
                let queue0 = snapshot!(queue@);
                proof_assert!(!has(*queue0, node.deep_model()));
                queue.push_back(*node);
                proof_assert!({
                    lemma_distinct_snoc(*queue0, *node);
                    lemma_has_snoc_inv(*queue0, *node);
                    lemma_has_snoc(*queue0, *node);
                    true
                });
            }
            j = j.saturating_add(1);
        }
        proof_assert!({
            lemma_distinct_keys_cover(remaining@, self.nodes@);
            forall<m: N::DeepModelTy> remaining@.lookup(m) == Some(0usize) ==> has(queue@, m)
        });
        let mut order: Vec<N> = Vec::new();
        let mut depths: HashMap<N, usize> = HashMap::new();
        let mut max_depth: usize = 0;
        // The edges that were followed.
        #[cfg(creusot)]
        let mut done = snapshot!(none_done());
        // A path as long as each depth, and one as long as the greatest.
        #[cfg(creusot)]
        let mut longest = snapshot!(|_m: N::DeepModelTy| Seq::<Int>::empty());
        #[cfg(creusot)]
        let mut deepest = snapshot!(Seq::<Int>::empty());

        #[cfg_attr(creusot, invariant(remaining@.len() == node_count@))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy>
            (remaining@.lookup(m) != None) == (initial.lookup(m) != None)))]
        #[cfg_attr(creusot, invariant(nodes_cover(remaining@, *e)))]
        #[cfg_attr(creusot, invariant(exact(remaining@, *e, *done)))]
        #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < e.len()
            ==> done.get(i) == has(order@, src(*e, i))))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < queue@.len()
            ==> remaining@.lookup(queue@[k].deep_model()) == Some(0usize)))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < order@.len()
            ==> remaining@.lookup(order@[k].deep_model()) == Some(0usize)))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy>
            remaining@.lookup(m) == Some(0usize) ==> has(queue@, m) || has(order@, m)))]
        #[cfg_attr(creusot, invariant(distinct(order@)))]
        #[cfg_attr(creusot, invariant(distinct(queue@)))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> !(has(order@, m) && has(queue@, m))))]
        #[cfg_attr(creusot, invariant(topological(*e, order@)))]
        #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < e.len()
            && has(order@, src(*e, i))
            ==> depth_of(depths@, src(*e, i)) + 1 <= depth_of(depths@, dst(*e, i))))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> depth_of(depths@, m) <= max_depth@))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> depth_of(depths@, m) <= order@.len()))]
        // Every depth is the length of a path that ends at the node.
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> depth_of(depths@, m) > 0
            ==> path_to(*e, longest.get(m), m) && longest.get(m).len() == depth_of(depths@, m)))]
        #[cfg_attr(creusot, invariant(max_depth@ == 0
            || (path_to(*e, *deepest, dst(*e, deepest[deepest.len() - 1]))
                && deepest.len() == max_depth@)))]
        // Every turn adds a node to the order, which lists nodes once.
        #[cfg_attr(creusot, variant(node_count@ - order@.len()))]
        // Not `while let`: the proof names the queue as it is before the pop.
        #[allow(clippy::while_let_loop)]
        loop {
            #[cfg(creusot)]
            let queue0 = snapshot!(queue@);
            let Some(node) = queue.pop_front() else {
                break;
            };
            proof_assert!({
                lemma_distinct_keys_missing(remaining@, order@);
                order@.len() <= node_count@
            });
            proof_assert!({
                lemma_distinct_tail(*queue0);
                true
            });
            proof_assert!(has(*queue0, node.deep_model()));
            // Its count is zero: every edge into it was followed, from a
            // node that is in the order.
            proof_assert!({
                lemma_pending_zero(*e, *done, node.deep_model(), e.len());
                forall<i: Int> 0 <= i && i < e.len() && dst(*e, i) == node.deep_model()
                    ==> has(order@, src(*e, i))
            });
            #[cfg(creusot)]
            let order0 = snapshot!(order@);
            order.push(node);
            proof_assert!({
                lemma_has_snoc(*order0, node);
                lemma_has_snoc_inv(*order0, node);
                lemma_distinct_snoc(*order0, node);
                true
            });
            proof_assert!(forall<m: N::DeepModelTy>
                has(order@, m) == (has(*order0, m) || m == node.deep_model()));
            proof_assert!(forall<k: Int> 0 <= k && k < order0.len() ==> order@[k] == order0[k]);
            proof_assert!(order@[order0.len()] == node);
            proof_assert!(order@ == order0.snoc(node));
            proof_assert!({
                lemma_topological_snoc(*e, *order0, node);
                topological(*e, order@)
            });
            let node_depth = match depths.get(&node) {
                Some(depth) => *depth,
                None => 0,
            };
            // A depth is at most the number of nodes reached before.
            let child_depth = node_depth.saturating_add(1);
            proof_assert!(child_depth@ == node_depth@ + 1);
            if let Some(members) = self.children.get(&node) {
                proof_assert!(listed(self.children@, node.deep_model()) == members@);
                proof_assert!(slotted(self.children@, *e, *self.slots, *self.places));
                let mut k: usize = 0;
                #[cfg_attr(creusot, invariant(k@ <= members@.len()))]
                #[cfg_attr(creusot, invariant(remaining@.len() == node_count@))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy>
                    (remaining@.lookup(m) != None) == (initial.lookup(m) != None)))]
                #[cfg_attr(creusot, invariant(nodes_cover(remaining@, *e)))]
                #[cfg_attr(creusot, invariant(exact(remaining@, *e, *done)))]
                #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < e.len()
                    ==> done.get(i) == (has(*order0, src(*e, i))
                        || (src(*e, i) == node.deep_model() && self.places.get(i) < k@))))]
                #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < queue@.len()
                    ==> remaining@.lookup(queue@[k].deep_model()) == Some(0usize)))]
                #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < order@.len()
                    ==> remaining@.lookup(order@[k].deep_model()) == Some(0usize)))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy>
                    remaining@.lookup(m) == Some(0usize) ==> has(queue@, m) || has(order@, m)))]
                #[cfg_attr(creusot, invariant(distinct(queue@)))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy>
                    !(has(order@, m) && has(queue@, m))))]
                #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < e.len()
                    && has(*order0, src(*e, i))
                    ==> depth_of(depths@, src(*e, i)) + 1 <= depth_of(depths@, dst(*e, i))))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy>
                    depth_of(depths@, m) <= max_depth@))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy>
                    depth_of(depths@, m) <= order@.len()))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> depth_of(depths@, m) > 0
                    ==> path_to(*e, longest.get(m), m)
                        && longest.get(m).len() == depth_of(depths@, m)))]
                #[cfg_attr(creusot, invariant(max_depth@ == 0
                    || (path_to(*e, *deepest, dst(*e, deepest[deepest.len() - 1]))
                        && deepest.len() == max_depth@)))]
                #[cfg_attr(creusot, invariant(depth_of(depths@, node.deep_model()) == node_depth@))]
                #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < k@
                    ==> child_depth@ <= depth_of(depths@, members@[j].deep_model())))]
                #[cfg_attr(creusot, variant(members@.len() - k@))]
                while k < members.len() {
                    let Some(member) = members.get(k) else {
                        break;
                    };
                    // The edge of this entry. It was not followed before.
                    #[cfg(creusot)]
                    let i = snapshot!(self.slots.get((node.deep_model(), k@)));
                    proof_assert!(
                        0 <= *i
                            && *i < e.len()
                            && src(*e, *i) == node.deep_model()
                            && dst(*e, *i) == member.deep_model()
                    );
                    proof_assert!(!has(*order0, node.deep_model()));
                    proof_assert!(self.places.get(*i) == k@);
                    proof_assert!(!done.get(*i));
                    proof_assert!({
                        lemma_pending_positive(*e, *done, *i, member.deep_model(), e.len());
                        pending(*e, *done, member.deep_model(), e.len()) >= 1
                    });
                    #[cfg(creusot)]
                    let done0 = snapshot!(*done);
                    let Some(degree) = remaining.get_mut(member) else {
                        // Proved unreachable: both ends of an edge are nodes.
                        proof_assert!(false);
                        break;
                    };
                    *degree = degree.saturating_sub(1);
                    let now_zero = *degree == 0;
                    #[cfg(creusot)]
                    {
                        done = snapshot!(done0.set(*i, true));
                    }
                    proof_assert!({
                        lemma_pending_mark_all(*e, *done0, *i, e.len());
                        exact(remaining@, *e, *done)
                    });
                    proof_assert!(!has(order@, member.deep_model()));
                    proof_assert!(!has(queue@, member.deep_model()));
                    // The longest path found to the node, and then this edge.
                    #[cfg(creusot)]
                    let through = snapshot!(extended(
                        longest.get(node.deep_model()),
                        node_depth@ == 0,
                        *i
                    ));
                    proof_assert!(node_depth@ > 0
                        ==> path_to(*e, longest.get(node.deep_model()), src(*e, *i)));
                    proof_assert!({
                        lemma_extended(*e, longest.get(node.deep_model()), node_depth@ == 0, *i);
                        path_to(*e, *through, member.deep_model())
                            && through.len() == child_depth@
                            && through[through.len() - 1] == *i
                    });
                    #[cfg(creusot)]
                    let depths0 = snapshot!(depths@);
                    #[cfg(creusot)]
                    {
                        longest = snapshot!(
                            if depth_of(*depths0, member.deep_model()) < child_depth@ {
                                longest.set(member.deep_model(), *through)
                            } else {
                                *longest
                            }
                        );
                    }
                    match depths.get_mut(member) {
                        Some(depth) => {
                            if *depth < child_depth {
                                *depth = child_depth;
                            }
                        }
                        None => {
                            depths.insert(*member, child_depth);
                        }
                    }
                    proof_assert!(forall<m: N::DeepModelTy> m != member.deep_model()
                        ==> depth_of(depths@, m) == depth_of(*depths0, m));
                    proof_assert!(depth_of(depths@, member.deep_model())
                    == if depth_of(*depths0, member.deep_model()) < child_depth@ {
                        child_depth@
                    } else {
                        depth_of(*depths0, member.deep_model())
                    });
                    proof_assert!(forall<m: N::DeepModelTy> depth_of(depths@, m) > 0
                        ==> path_to(*e, longest.get(m), m)
                            && longest.get(m).len() == depth_of(depths@, m));
                    if max_depth < child_depth {
                        max_depth = child_depth;
                        #[cfg(creusot)]
                        {
                            deepest = snapshot!(*through);
                        }
                    }
                    if now_zero {
                        #[cfg(creusot)]
                        let queue1 = snapshot!(queue@);
                        queue.push_back(*member);
                        proof_assert!({
                            lemma_distinct_snoc(*queue1, *member);
                            lemma_has_snoc_inv(*queue1, *member);
                            lemma_has_snoc(*queue1, *member);
                            true
                        });
                    }
                    k = k.saturating_add(1);
                }
                proof_assert!(forall<i: Int> 0 <= i && i < e.len()
                    && src(*e, i) == node.deep_model()
                    ==> 0 <= self.places.get(i) && self.places.get(i) < members@.len()
                        && dst(*e, i) == members@[self.places.get(i)].deep_model());
            } else {
                // No list: the node has no edge.
                proof_assert!(listed(self.children@, node.deep_model()).len() == 0);
                proof_assert!(forall<i: Int> 0 <= i && i < e.len()
                    ==> src(*e, i) != node.deep_model());
            }
        }
        let complete = order.len() == node_count;
        proof_assert!(complete ==> {
            lemma_distinct_keys_cover(remaining@, order@);
            forall<x: N::DeepModelTy> remaining@.lookup(x) != None ==> has(order@, x)
        });
        proof_assert!(complete ==> forall<i: Int> 0 <= i && i < e.len()
            ==> has(order@, src(*e, i)));
        proof_assert!(complete
            ==> ranked(*e, |m: N::DeepModelTy| depth_of(depths@, m)));
        proof_assert!(complete ==> {
            lemma_ranked_depth::<N>(*e, |m: N::DeepModelTy| depth_of(depths@, m), max_depth@);
            depth_at_most(*e, max_depth@)
        });
        proof_assert!(max_depth@ == 0
            || (path(*e, *deepest, src(*e, deepest[0]), dst(*e, deepest[deepest.len() - 1]))
                && deepest.len() == max_depth@));
        proof_assert!(complete ==> is_depth(*e, max_depth@));
        proof_assert!(!complete ==> {
            lemma_distinct_keys_missing(remaining@, order@);
            exists<x: N::DeepModelTy> remaining@.lookup(x) != None && !has(order@, x)
        });
        proof_assert!(!complete ==> {
            lemma_kahn_stuck(*e, remaining@, *done, order@);
            !acyclic(*e)
        });
        Traversal {
            order,
            max_depth,
            complete,
            #[cfg(creusot)]
            rank: snapshot!(|m: N::DeepModelTy| depth_of(depths@, m)),
        }
    }
}

impl<N: Id> Dag<N> {
    /// Whether `to` is `from` itself or is reachable from it along the edges.
    ///
    /// Every node waiting to be visited is `from` or has a path from it.
    /// When none is left, the visited nodes are closed under the edges,
    /// hold `from` and do not hold `to`.
    #[cfg_attr(creusot, ensures(result == (from.deep_model() == to.deep_model()
        || exists<p: Seq<Int>> path(*self.edges, p, from.deep_model(), to.deep_model()))))]
    fn reaches(&self, from: N, to: N) -> bool {
        #[cfg(creusot)]
        let e = snapshot!(*self.edges);
        // Every node the search can visit: `from` and the members of the
        // edges.
        #[cfg(creusot)]
        let universe = snapshot!(targets(*e, e.len()).add(from.deep_model()));
        let mut pending = Vec::new();
        pending.push(from);
        let mut visited: HashSet<N> = HashSet::new();
        // A path from `from` to each node that was found.
        #[cfg(creusot)]
        let mut via = snapshot!(|_m: N::DeepModelTy| Seq::<Int>::empty());
        proof_assert!(pending@[0] == from);
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < pending@.len()
            ==> pending@[k].deep_model() == from.deep_model()
                || path(*e, via.get(pending@[k].deep_model()), from.deep_model(),
                    pending@[k].deep_model())))]
        #[cfg_attr(creusot, invariant(!visited@.contains(&to.deep_model())))]
        #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < e.len()
            && visited@.contains(&src(*e, i))
            ==> visited@.contains(&dst(*e, i)) || has(pending@, dst(*e, i))))]
        #[cfg_attr(creusot, invariant(visited@.contains(&from.deep_model())
            || has(pending@, from.deep_model())))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> has(pending@, m)
            ==> universe.contains(&m)))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> visited@.contains(&m)
            ==> universe.contains(&m)))]
        // A turn visits a new node, or only takes one off the stack.
        #[cfg_attr(creusot, variant((universe.len() - visited@.len(), pending@.len())))]
        // Not `while let`: the proof names the stack as it is before the pop.
        #[allow(clippy::while_let_loop)]
        loop {
            #[cfg(creusot)]
            let pending0 = snapshot!(pending@);
            let Some(current) = pending.pop() else {
                break;
            };
            proof_assert!({
                lemma_has_init(*pending0);
                lemma_subset_len(visited@, *universe);
                true
            });
            proof_assert!(current == pending0[pending0.len() - 1]);
            if current == to {
                proof_assert!(from.deep_model() != to.deep_model()
                    ==> path(*e, via.get(to.deep_model()), from.deep_model(), to.deep_model()));
                return true;
            }
            if !visited.insert(current) {
                continue;
            }
            if let Some(members) = self.children.get(&current) {
                proof_assert!(listed(self.children@, current.deep_model()) == members@);
                proof_assert!(slotted(self.children@, *e, *self.slots, *self.places));
                let mut k: usize = 0;
                #[cfg_attr(creusot, invariant(k@ <= members@.len()))]
                #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < pending@.len()
                    ==> pending@[k].deep_model() == from.deep_model()
                        || path(*e, via.get(pending@[k].deep_model()), from.deep_model(),
                            pending@[k].deep_model())))]
                #[cfg_attr(creusot, invariant(current.deep_model() == from.deep_model()
                    || path(*e, via.get(current.deep_model()), from.deep_model(),
                        current.deep_model())))]
                #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < e.len()
                    && visited@.contains(&src(*e, i))
                    && (src(*e, i) != current.deep_model() || self.places.get(i) < k@)
                    ==> visited@.contains(&dst(*e, i)) || has(pending@, dst(*e, i))))]
                #[cfg_attr(creusot, invariant(visited@.contains(&from.deep_model())
                    || has(pending@, from.deep_model())))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> has(pending@, m)
                    ==> universe.contains(&m)))]
                #[cfg_attr(creusot, variant(members@.len() - k@))]
                while k < members.len() {
                    let Some(member) = members.get(k) else {
                        break;
                    };
                    #[cfg(creusot)]
                    let i = snapshot!(self.slots.get((current.deep_model(), k@)));
                    proof_assert!({
                        lemma_targets(*e, e.len(), *i);
                        universe.contains(&member.deep_model())
                    });
                    proof_assert!(
                        0 <= *i
                            && *i < e.len()
                            && src(*e, *i) == current.deep_model()
                            && dst(*e, *i) == member.deep_model()
                    );
                    proof_assert!(self.places.get(*i) == k@);
                    #[cfg(creusot)]
                    let via0 = snapshot!(*via);
                    #[cfg(creusot)]
                    let found = snapshot!(extended(
                        via0.get(current.deep_model()),
                        current.deep_model() == from.deep_model(),
                        *i
                    ));
                    proof_assert!({
                        lemma_extended_from(
                            *e,
                            via0.get(current.deep_model()),
                            current.deep_model() == from.deep_model(),
                            *i,
                            from.deep_model(),
                        );
                        path(*e, *found, from.deep_model(), member.deep_model())
                    });
                    // A self-loop keeps the path to the node it is at.
                    #[cfg(creusot)]
                    {
                        via = snapshot!(if member.deep_model() == current.deep_model() {
                            *via0
                        } else {
                            via0.set(member.deep_model(), *found)
                        });
                    }
                    #[cfg(creusot)]
                    let pending1 = snapshot!(pending@);
                    pending.push(*member);
                    proof_assert!({
                        lemma_has_snoc(*pending1, *member);
                        lemma_has_snoc_inv(*pending1, *member);
                        true
                    });
                    proof_assert!(forall<k: Int> 0 <= k && k < pending1.len()
                        ==> pending@[k] == pending1[k]);
                    proof_assert!(pending@[pending1.len()] == *member);
                    k = k.saturating_add(1);
                }
                proof_assert!(forall<i: Int> 0 <= i && i < e.len()
                    && src(*e, i) == current.deep_model()
                    ==> self.places.get(i) < members@.len());
            } else {
                // No list: the node has no edge.
                proof_assert!(listed(self.children@, current.deep_model()).len() == 0);
                proof_assert!(forall<i: Int> 0 <= i && i < e.len()
                    ==> src(*e, i) != current.deep_model());
            }
        }
        #[cfg(creusot)]
        let inside = snapshot!(|x: N::DeepModelTy| visited@.contains(&x));
        proof_assert!(pending@.len() == 0);
        proof_assert!(forall<m: N::DeepModelTy> !has(pending@, m));
        proof_assert!(forall<x: N::DeepModelTy> inside.get(x) == visited@.contains(&x));
        proof_assert!(forall<i: Int> 0 <= i && i < e.len() && inside.get(src(*e, i))
            ==> inside.get(dst(*e, i)));
        proof_assert!(inside.get(from.deep_model()) && !inside.get(to.deep_model()));
        proof_assert!({
            lemma_closed_unreachable(*e, *inside, from.deep_model(), to.deep_model());
            forall<p: Seq<Int>> !path(*e, p, from.deep_model(), to.deep_model())
        });
        false
    }
}

/// For every set, the sets above it, in a graph with no cycle and no two
/// paths between the same sets.
struct Ancestors<N: Id> {
    /// set -> every set it is in, directly or through other sets, each
    /// once. A set that is in no other has no entry.
    lists: HashMap<N, Vec<N>>,
    #[cfg(creusot)]
    edges: Snapshot<Seq<SetEdge<N>>>,
}

#[cfg(creusot)]
impl<N: Id> Invariant for Ancestors<N> {
    #[logic]
    fn invariant(self) -> bool {
        pearlite! {
            acyclic(*self.edges)
            && unique_paths(*self.edges)
            && (forall<m: N::DeepModelTy> distinct(listed(self.lists@, m)))
            && (forall<a: N::DeepModelTy, m: N::DeepModelTy> has(listed(self.lists@, m), a)
                == exists<p: Seq<Int>> path(*self.edges, p, a, m))
        }
    }
}

/// The sets listed above `node`, and `node`.
#[cfg_attr(creusot, ensures(result@ == listed(lists@, node.deep_model()).snoc(node)))]
fn with_ancestors<N: Id>(lists: &HashMap<N, Vec<N>>, node: N) -> Vec<N> {
    let mut all = Vec::new();
    if let Some(list) = lists.get(&node) {
        let mut r: usize = 0;
        #[cfg_attr(creusot, invariant(r@ <= list@.len()))]
        #[cfg_attr(creusot, invariant(all@ == list@.subsequence(0, r@)))]
        #[cfg_attr(creusot, variant(list@.len() - r@))]
        while r < list.len() {
            let Some(ancestor) = list.get(r) else {
                break;
            };
            proof_assert!(list@.subsequence(0, r@ + 1) == list@.subsequence(0, r@).snoc(*ancestor));
            all.push(*ancestor);
            r = r.saturating_add(1);
        }
        proof_assert!(list@.subsequence(0, r@) == list@);
    }
    all.push(node);
    all
}

/// A copy of `sets`.
#[cfg_attr(creusot, ensures(result@ == sets@))]
#[cfg_attr(creusot, check(terminates))]
fn copy_of<N: Id>(sets: &[N]) -> Vec<N> {
    let mut copy = Vec::with_capacity(sets.len());
    let mut r: usize = 0;
    #[cfg_attr(creusot, invariant(r@ <= sets@.len()))]
    #[cfg_attr(creusot, invariant(copy@ == sets@.subsequence(0, r@)))]
    #[cfg_attr(creusot, variant(sets@.len() - r@))]
    while r < sets.len() {
        let Some(set) = sets.get(r) else {
            break;
        };
        proof_assert!(sets@.subsequence(0, r@ + 1) == sets@.subsequence(0, r@).snoc(*set));
        copy.push(*set);
        r = r.saturating_add(1);
    }
    proof_assert!(sets@.subsequence(0, r@) == sets@);
    copy
}

/// The sets of `list`, for lookup.
#[cfg_attr(creusot, ensures(forall<a: N::DeepModelTy> result@.contains(&a) == has(list@, a)))]
fn set_of<N: Id>(list: &[N]) -> HashSet<N> {
    let mut set = HashSet::new();
    let mut r: usize = 0;
    #[cfg_attr(creusot, invariant(r@ <= list@.len()))]
    #[cfg_attr(creusot, invariant(forall<a: N::DeepModelTy>
        set@.contains(&a) == has(list@.subsequence(0, r@), a)))]
    #[cfg_attr(creusot, variant(list@.len() - r@))]
    while r < list.len() {
        let Some(member) = list.get(r) else {
            break;
        };
        proof_assert!(list@.subsequence(0, r@ + 1) == list@.subsequence(0, r@).snoc(*member));
        proof_assert!({
            lemma_has_snoc(list@.subsequence(0, r@), *member);
            lemma_has_snoc_inv(list@.subsequence(0, r@), *member);
            true
        });
        set.insert(*member);
        r = r.saturating_add(1);
    }
    proof_assert!(list@.subsequence(0, r@) == list@);
    set
}

/// Appends the sets of `above` to `below`, whose sets `seen` holds. False
/// when one of them is in `below` already.
#[cfg_attr(creusot, requires(forall<a: N::DeepModelTy>
    (*seen)@.contains(&a) == has((*below)@, a)))]
#[cfg_attr(creusot, ensures(result ==> (^below)@ == (*below)@.concat(above@)))]
#[cfg_attr(creusot, ensures(result ==> forall<a: N::DeepModelTy>
    (^seen)@.contains(&a) == has((^below)@, a)))]
#[cfg_attr(creusot, ensures(result ==> forall<a: N::DeepModelTy>
    has(above@, a) ==> !has((*below)@, a)))]
#[cfg_attr(creusot, ensures(!result ==> !distinct(above@)
    || exists<r: Int> 0 <= r && r < above@.len() && has((*below)@, above@[r].deep_model())))]
fn append_new<N: Id>(seen: &mut HashSet<N>, below: &mut Vec<N>, above: &[N]) -> bool {
    #[cfg(creusot)]
    let below0 = snapshot!(below@);
    let mut r: usize = 0;
    #[cfg_attr(creusot, invariant(r@ <= above@.len()))]
    #[cfg_attr(creusot, invariant(below@ == below0.concat(above@.subsequence(0, r@))))]
    #[cfg_attr(creusot, invariant(forall<a: N::DeepModelTy> seen@.contains(&a)
        == (has(*below0, a) || has(above@.subsequence(0, r@), a))))]
    #[cfg_attr(creusot, invariant(forall<q: Int> 0 <= q && q < r@
        ==> !has(*below0, above@[q].deep_model())))]
    #[cfg_attr(creusot, invariant(distinct(above@.subsequence(0, r@))))]
    #[cfg_attr(creusot, variant(above@.len() - r@))]
    while r < above.len() {
        let Some(ancestor) = above.get(r) else {
            break;
        };
        proof_assert!(above@.subsequence(0, r@ + 1) == above@.subsequence(0, r@).snoc(*ancestor));
        proof_assert!(forall<q: Int> 0 <= q && q < r@ ==> above@.subsequence(0, r@)[q] == above@[q]);
        proof_assert!({
            lemma_has_snoc(above@.subsequence(0, r@), *ancestor);
            lemma_has_snoc_inv(above@.subsequence(0, r@), *ancestor);
            true
        });
        if !seen.insert(*ancestor) {
            return false;
        }
        proof_assert!({
            lemma_distinct_snoc(above@.subsequence(0, r@), *ancestor);
            distinct(above@.subsequence(0, r@ + 1))
        });
        proof_assert!(below0.concat(above@.subsequence(0, r@ + 1))
            == below0.concat(above@.subsequence(0, r@)).snoc(*ancestor));
        below.push(*ancestor);
        r = r.saturating_add(1);
    }
    proof_assert!(above@.subsequence(0, r@) == above@);
    proof_assert!({
        lemma_has_concat(*below0, above@);
        forall<a: N::DeepModelTy> seen@.contains(&a) == has(below@, a)
    });
    true
}

impl<N: Id> Dag<N> {
    /// The sets above every set, or `None` when two paths lead from one set
    /// to another. `order` is a topological order of the nodes.
    ///
    /// The edges are taken container by container in that order. When an
    /// edge is taken, every path to its container is recorded already, so
    /// the paths that end with the edge are those, each extended by it, and
    /// the edge alone. A set recorded twice above another has two paths.
    #[cfg_attr(creusot, requires(acyclic(*self.edges)))]
    #[cfg_attr(creusot, requires(distinct(order@)))]
    #[cfg_attr(creusot, requires(topological(*self.edges, order@)))]
    #[cfg_attr(creusot, requires(forall<i: Int> 0 <= i && i < self.edges.len()
        ==> has(order@, src(*self.edges, i)) && has(order@, dst(*self.edges, i))))]
    #[cfg_attr(creusot, ensures(match result {
        Some(ancestors) => *ancestors.edges == *self.edges,
        None => !unique_paths(*self.edges),
    }))]
    fn ancestors(&self, order: &[N]) -> Option<Ancestors<N>> {
        #[cfg(creusot)]
        let e = snapshot!(*self.edges);
        proof_assert!({
            lemma_positions(order@);
            lemma_topological_positions(*e, order@);
            true
        });
        proof_assert!(slotted(self.children@, *e, *self.slots, *self.places));
        let mut lists: HashMap<N, Vec<N>> = HashMap::new();
        // The sets of a list, kept for a set with more than one container:
        // a set with one container gets a copy of that container's list,
        // which has each set once already.
        let mut seen: HashMap<N, HashSet<N>> = HashMap::new();
        // The edges taken, and the path behind each pair (a set above, a
        // set) of `lists`.
        #[cfg(creusot)]
        let mut done = snapshot!(none_done());
        #[cfg(creusot)]
        let mut paths = snapshot!(|_x: (N::DeepModelTy, N::DeepModelTy)| Seq::<Int>::empty());
        let mut t: usize = 0;
        #[cfg_attr(creusot, invariant(t@ <= order@.len()))]
        #[cfg_attr(creusot, invariant(recorded(*e, *done, pairs_of(lists@), *paths)))]
        #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < e.len()
            ==> done.get(i) == (position(order@, src(*e, i)) < t@)))]
        #[cfg_attr(creusot, invariant(forall<a: N::DeepModelTy, m: N::DeepModelTy>
            pairs_of(lists@).get((a, m)) == has(listed(lists@, m), a)))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> distinct(listed(lists@, m))))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> match seen@.lookup(m) {
            Some(set) => lists@.lookup(m) != None
                && forall<a: N::DeepModelTy> set@.contains(&a) == has(listed(lists@, m), a),
            None => true,
        }))]
        #[cfg_attr(creusot, variant(order@.len() - t@))]
        while t < order.len() {
            let Some(node) = order.get(t) else {
                break;
            };
            proof_assert!(position(order@, node.deep_model()) == t@);
            if let Some(members) = self.children.get(node) {
                proof_assert!(listed(self.children@, node.deep_model()) == members@);
                let all = with_ancestors(&lists, *node);
                proof_assert!({
                    lemma_has_snoc(listed(lists@, node.deep_model()), *node);
                    lemma_has_snoc_inv(listed(lists@, node.deep_model()), *node);
                    forall<a: N::DeepModelTy> has(all@, a)
                        == (pairs_of(lists@).get((a, node.deep_model())) || a == node.deep_model())
                });
                // A set is not above itself: that would be a cycle.
                proof_assert!(!pairs_of(lists@).get((node.deep_model(), node.deep_model())));
                proof_assert!({
                    lemma_distinct_snoc(listed(lists@, node.deep_model()), *node);
                    distinct(all@)
                });
                // Every edge into the node comes from an earlier node.
                proof_assert!(forall<j: Int> 0 <= j && j < e.len() && dst(*e, j) == node.deep_model()
                    ==> done.get(j));
                let mut k: usize = 0;
                #[cfg_attr(creusot, invariant(k@ <= members@.len()))]
                #[cfg_attr(creusot, invariant(recorded(*e, *done, pairs_of(lists@), *paths)))]
                #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < e.len()
                    ==> done.get(i) == (position(order@, src(*e, i)) < t@
                        || (src(*e, i) == node.deep_model() && self.places.get(i) < k@))))]
                #[cfg_attr(creusot, invariant(forall<a: N::DeepModelTy, m: N::DeepModelTy>
                    pairs_of(lists@).get((a, m)) == has(listed(lists@, m), a)))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> distinct(listed(lists@, m))))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> match seen@.lookup(m) {
                    Some(set) => lists@.lookup(m) != None
                        && forall<a: N::DeepModelTy>
                            set@.contains(&a) == has(listed(lists@, m), a),
                    None => true,
                }))]
                #[cfg_attr(creusot, invariant(forall<a: N::DeepModelTy> has(all@, a)
                    == (pairs_of(lists@).get((a, node.deep_model())) || a == node.deep_model())))]
                #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < e.len()
                    && dst(*e, j) == node.deep_model() ==> done.get(j)))]
                #[cfg_attr(creusot, variant(members@.len() - k@))]
                while k < members.len() {
                    let Some(member) = members.get(k) else {
                        break;
                    };
                    #[cfg(creusot)]
                    let i = snapshot!(self.slots.get((node.deep_model(), k@)));
                    proof_assert!(
                        0 <= *i
                            && *i < e.len()
                            && src(*e, *i) == node.deep_model()
                            && dst(*e, *i) == member.deep_model()
                    );
                    proof_assert!(self.places.get(*i) == k@);
                    proof_assert!(!done.get(*i));
                    // Not a self-loop: that would be a cycle.
                    proof_assert!(Seq::singleton(*i)[0] == *i);
                    proof_assert!(path(
                        *e,
                        Seq::singleton(*i),
                        node.deep_model(),
                        member.deep_model()
                    ));
                    proof_assert!(member.deep_model() != node.deep_model());
                    #[cfg(creusot)]
                    let pairs0 = snapshot!(pairs_of(lists@));
                    #[cfg(creusot)]
                    let paths0 = snapshot!(*paths);
                    #[cfg(creusot)]
                    let done0 = snapshot!(*done);
                    #[cfg(creusot)]
                    let lists0 = snapshot!(lists@);
                    let fresh = match lists.get_mut(member) {
                        Some(below) => {
                            proof_assert!(listed(*lists0, member.deep_model()) == below@);
                            // `get` has a Creusot contract; `contains_key`
                            // has none.
                            #[allow(clippy::unnecessary_get_then_check)]
                            let unseen = seen.get(member).is_none();
                            if unseen {
                                let set = set_of(below);
                                seen.insert(*member, set);
                            }
                            match seen.get_mut(member) {
                                Some(set) => append_new(set, below, &all),
                                None => {
                                    // Proved unreachable: the set is there.
                                    proof_assert!(false);
                                    false
                                }
                            }
                        }
                        // The first edge into the member: nothing is above
                        // it yet.
                        None => {
                            proof_assert!(listed(*lists0, member.deep_model()).len() == 0);
                            proof_assert!(Seq::<N>::empty().concat(all@) == all@);
                            lists.insert(*member, copy_of(&all));
                            true
                        }
                    };
                    if !fresh {
                        proof_assert!(exists<r: Int> 0 <= r && r < all@.len()
                            && has(listed(*lists0, member.deep_model()), all@[r].deep_model()));
                        proof_assert!(exists<r: Int> 0 <= r && r < all@.len()
                            && pairs0.get((all@[r].deep_model(), member.deep_model())));
                        proof_assert!(forall<r: Int> 0 <= r && r < all@.len()
                        && pairs0.get((all@[r].deep_model(), member.deep_model()))
                        ==> {
                            lemma_recorded_clash(
                                *e, *done0, *pairs0, *paths0, *i, all@[r].deep_model());
                            !unique_paths(*e)
                        });
                        return None;
                    }
                    proof_assert!(listed(lists@, member.deep_model())
                        == listed(*lists0, member.deep_model()).concat(all@));
                    proof_assert!(forall<m: N::DeepModelTy> m != member.deep_model()
                        ==> listed(lists@, m) == listed(*lists0, m));
                    #[cfg(creusot)]
                    {
                        paths = snapshot!(|x: (N::DeepModelTy, N::DeepModelTy)|
                        if x.1 == member.deep_model() && has(all@, x.0) {
                            extended(
                                paths0.get((x.0, node.deep_model())),
                                x.0 == node.deep_model(),
                                *i,
                            )
                        } else {
                            paths0.get(x)
                        });
                        done = snapshot!(done0.set(*i, true));
                    }
                    proof_assert!(forall<a: N::DeepModelTy> has(all@, a)
                        ==> !pairs0.get((a, member.deep_model())));
                    proof_assert!(forall<x: (N::DeepModelTy, N::DeepModelTy)> paths.get(x)
                    == if x.1 == dst(*e, *i) && has(all@, x.0) {
                        extended(paths0.get((x.0, src(*e, *i))), x.0 == src(*e, *i), *i)
                    } else {
                        paths0.get(x)
                    });
                    proof_assert!(forall<x: (N::DeepModelTy, N::DeepModelTy)> pairs_of(lists@).get(x)
                        == (pairs0.get(x) || (x.1 == dst(*e, *i) && has(all@, x.0))));
                    proof_assert!(forall<a: N::DeepModelTy> has(all@, a)
                        == (pairs0.get((a, src(*e, *i))) || a == src(*e, *i)));
                    proof_assert!(forall<j: Int> 0 <= j && j < e.len()
                        && dst(*e, j) == src(*e, *i) ==> done0.get(j));
                    proof_assert!(recorded(*e, *done0, *pairs0, *paths0) && acyclic(*e));
                    proof_assert!(step_ready(
                        *e, *done0, *pairs0, *paths0, pairs_of(lists@), *paths, all@, *i));
                    proof_assert!(lemma_recorded_step(
                        *e, *done0, *pairs0, *paths0, pairs_of(lists@), *paths, all@, *i));
                    proof_assert!(recorded(*e, *done, pairs_of(lists@), *paths));
                    proof_assert!({
                        lemma_has_concat(listed(*lists0, member.deep_model()), all@);
                        forall<a: N::DeepModelTy>
                            pairs_of(lists@).get((a, member.deep_model()))
                            == has(listed(lists@, member.deep_model()), a)
                    });
                    proof_assert!({
                        lemma_distinct_concat(listed(*lists0, member.deep_model()), all@);
                        distinct(listed(lists@, member.deep_model()))
                    });
                    k = k.saturating_add(1);
                }
                proof_assert!(forall<i: Int> 0 <= i && i < e.len()
                    && src(*e, i) == node.deep_model()
                    ==> self.places.get(i) < members@.len());
            } else {
                // No list: the node has no edge.
                proof_assert!(listed(self.children@, node.deep_model()).len() == 0);
                proof_assert!(forall<i: Int> 0 <= i && i < e.len()
                    ==> src(*e, i) != node.deep_model());
            }
            proof_assert!(forall<i: Int> 0 <= i && i < e.len()
                ==> done.get(i) == (position(order@, src(*e, i)) < t@ + 1));
            t = t.saturating_add(1);
        }
        proof_assert!(forall<i: Int> 0 <= i && i < e.len() ==> done.get(i));
        proof_assert!({
            lemma_recorded_all(*e, *done, pairs_of(lists@), *paths);
            unique_paths(*e)
        });
        Some(Ancestors {
            lists,
            #[cfg(creusot)]
            edges: e,
        })
    }
}

impl<N: Id> Ancestors<N> {
    /// Whether no account of `accounts` is in a set in two ways.
    ///
    /// Each membership claims its set and the sets above it for its
    /// account. A claim made twice is two ways into that set.
    #[cfg_attr(creusot, ensures(result == account_unique(*self.edges, accounts@)))]
    fn accounts_unique<A: Id>(&self, accounts: &[AccountEdge<N, A>]) -> bool {
        #[cfg(creusot)]
        let e = snapshot!(*self.edges);
        let mut claimed: HashSet<(N, A)> = HashSet::new();
        // The membership behind each claim.
        #[cfg(creusot)]
        let mut by = snapshot!(|_x: (N::DeepModelTy, A::DeepModelTy)| 0);
        let mut j: usize = 0;
        #[cfg_attr(creusot, invariant(j@ <= accounts@.len()))]
        #[cfg_attr(creusot, invariant(forall<s: N::DeepModelTy, x: A::DeepModelTy>
            claimed@.contains(&(s, x))
            ==> 0 <= by.get((s, x)) && by.get((s, x)) < j@
                && accounts@[by.get((s, x))].account.deep_model() == x
                && at_or_above(self.lists@, s, accounts@[by.get((s, x))].container.deep_model())))]
        #[cfg_attr(creusot, invariant(forall<q: Int, s: N::DeepModelTy> 0 <= q && q < j@
            && at_or_above(self.lists@, s, accounts@[q].container.deep_model())
            ==> claimed@.contains(&(s, accounts@[q].account.deep_model()))
                && by.get((s, accounts@[q].account.deep_model())) == q))]
        #[cfg_attr(creusot, variant(accounts@.len() - j@))]
        while j < accounts.len() {
            let Some(account) = accounts.get(j) else {
                break;
            };
            let container = account.container;
            let holder = account.account;
            if !claimed.insert((container, holder)) {
                proof_assert!({
                    lemma_two_holders(
                        *e,
                        accounts@,
                        container.deep_model(),
                        by.get((container.deep_model(), holder.deep_model())),
                        j@,
                    );
                    !account_unique(*e, accounts@)
                });
                return false;
            }
            #[cfg(creusot)]
            {
                by = snapshot!(by.set((container.deep_model(), holder.deep_model()), j@));
            }
            if let Some(list) = self.lists.get(&container) {
                proof_assert!(listed(self.lists@, container.deep_model()) == list@);
                let mut r: usize = 0;
                #[cfg_attr(creusot, invariant(r@ <= list@.len()))]
                #[cfg_attr(creusot, invariant(forall<s: N::DeepModelTy, x: A::DeepModelTy>
                    claimed@.contains(&(s, x))
                    ==> 0 <= by.get((s, x)) && by.get((s, x)) <= j@
                        && accounts@[by.get((s, x))].account.deep_model() == x
                        && at_or_above(
                            self.lists@, s, accounts@[by.get((s, x))].container.deep_model())
                        && (by.get((s, x)) == j@ ==> s == container.deep_model()
                            || has(list@.subsequence(0, r@), s))))]
                #[cfg_attr(creusot, invariant(forall<q: Int, s: N::DeepModelTy> 0 <= q && q < j@
                    && at_or_above(self.lists@, s, accounts@[q].container.deep_model())
                    ==> claimed@.contains(&(s, accounts@[q].account.deep_model()))
                        && by.get((s, accounts@[q].account.deep_model())) == q))]
                #[cfg_attr(creusot, invariant(forall<s: N::DeepModelTy>
                    s == container.deep_model() || has(list@.subsequence(0, r@), s)
                    ==> claimed@.contains(&(s, holder.deep_model()))
                        && by.get((s, holder.deep_model())) == j@))]
                #[cfg_attr(creusot, variant(list@.len() - r@))]
                while r < list.len() {
                    let Some(set) = list.get(r) else {
                        break;
                    };
                    proof_assert!(list@.subsequence(0, r@ + 1)
                        == list@.subsequence(0, r@).snoc(*set));
                    proof_assert!(forall<q: Int> 0 <= q && q < r@
                        ==> list@.subsequence(0, r@)[q] == list@[q]);
                    proof_assert!({
                        lemma_has_snoc(list@.subsequence(0, r@), *set);
                        lemma_has_snoc_inv(list@.subsequence(0, r@), *set);
                        true
                    });
                    // The set is above the container, so it is not the
                    // container, and the list has it once.
                    proof_assert!(has(list@, set.deep_model()));
                    proof_assert!(set.deep_model() != container.deep_model());
                    proof_assert!(!has(list@.subsequence(0, r@), set.deep_model()));
                    if !claimed.insert((*set, holder)) {
                        proof_assert!(by.get((set.deep_model(), holder.deep_model())) < j@);
                        proof_assert!({
                            lemma_two_holders(
                                *e,
                                accounts@,
                                set.deep_model(),
                                by.get((set.deep_model(), holder.deep_model())),
                                j@,
                            );
                            !account_unique(*e, accounts@)
                        });
                        return false;
                    }
                    #[cfg(creusot)]
                    {
                        by = snapshot!(by.set((set.deep_model(), holder.deep_model()), j@));
                    }
                    r = r.saturating_add(1);
                }
                proof_assert!(list@.subsequence(0, r@) == list@);
            } else {
                proof_assert!(listed(self.lists@, container.deep_model()).len() == 0);
            }
            j = j.saturating_add(1);
        }
        proof_assert!(j@ == accounts@.len());
        proof_assert!(acyclic(*e) && unique_paths(*e));
        proof_assert!(forall<a: N::DeepModelTy, m: N::DeepModelTy> has(listed(self.lists@, m), a)
            == exists<p: Seq<Int>> path(*e, p, a, m));
        proof_assert!(forall<q: Int, s: N::DeepModelTy> 0 <= q && q < accounts@.len()
            && at_or_above(self.lists@, s, accounts@[q].container.deep_model())
            ==> by.get((s, accounts@[q].account.deep_model())) == q);
        proof_assert!(all_claimed(*e, accounts@, self.lists@, *by));
        proof_assert!(lemma_accounts_unique(*e, accounts@, self.lists@, *by));
        proof_assert!(account_unique(*e, accounts@));
        true
    }
}

/// The depth of the graph of `existing` and the first `take` of `proposed`.
#[cfg_attr(creusot, requires(take@ <= proposed@.len()))]
#[cfg_attr(creusot, requires(existing@.len() + proposed@.len() <= usize::MAX@))]
#[cfg_attr(creusot, requires(acyclic(upto(existing@, proposed@, take@))))]
#[cfg_attr(creusot, ensures(is_depth(upto(existing@, proposed@, take@), result@)))]
fn prefix_depth<N: Id>(existing: &[SetEdge<N>], proposed: &[SetEdge<N>], take: usize) -> usize {
    let prefix = match proposed.get(..take) {
        Some(prefix) => prefix,
        None => proposed,
    };
    proof_assert!(prefix@ == proposed@.subsequence(0, take@));
    let no_accounts: &[AccountEdge<N, N>] = &[];
    let (dag, indegree) = Dag::build(existing, prefix, no_accounts);
    dag.traverse(indegree).max_depth
}

/// The first proposed edge with which the graph becomes deeper than
/// `max_depth`, given that with all of them it is. Each probe rebuilds the
/// graph of its prefix, O(E log P); this runs only for a batch that is being
/// rejected.
///
/// A graph with fewer of the proposed edges is no deeper, which is what
/// lets the search halve.
#[cfg_attr(creusot, requires(existing@.len() + proposed@.len() <= usize::MAX@))]
#[cfg_attr(creusot, requires(acyclic(existing@.concat(proposed@))))]
#[cfg_attr(creusot, requires(!depth_at_most(existing@.concat(proposed@), max_depth@)))]
#[cfg_attr(creusot, ensures(match result {
    MembershipRejection::StoredDepthExceeded { depth } =>
        is_depth(existing@, depth@) && depth@ > max_depth@,
    MembershipRejection::DepthExceeded { proposed: index, depth } =>
        index@ < proposed@.len()
        && is_depth(upto(existing@, proposed@, index@ + 1), depth@)
        && depth@ > max_depth@
        && depth_at_most(upto(existing@, proposed@, index@), max_depth@),
    _ => false,
}))]
fn first_depth_overflow<N: Id>(
    existing: &[SetEdge<N>],
    proposed: &[SetEdge<N>],
    max_depth: usize,
) -> MembershipRejection {
    // Every graph probed is the first edges of the whole one: no cycle.
    proof_assert!(forall<k: Int> 0 <= k && k <= proposed@.len() ==> {
        lemma_upto(existing@, proposed@, k, proposed@.len());
        lemma_prefix_paths(upto(existing@, proposed@, k), existing@.concat(proposed@));
        acyclic(upto(existing@, proposed@, k))
    });
    proof_assert!({
        lemma_upto(existing@, proposed@, 0, 0);
        upto(existing@, proposed@, 0) == existing@
            && upto(existing@, proposed@, proposed@.len()) == existing@.concat(proposed@)
    });
    let stored = prefix_depth(existing, proposed, 0);
    if stored > max_depth {
        return MembershipRejection::StoredDepthExceeded { depth: stored };
    }
    // The least `take` in `1..=len` whose prefix is too deep: the prefix of
    // 0 is not, and the prefix of `len` is.
    let mut low: usize = 1;
    let mut high = proposed.len();
    #[cfg_attr(creusot, invariant(1 <= low@ && low@ <= high@ && high@ <= proposed@.len()))]
    #[cfg_attr(creusot, invariant(depth_at_most(upto(existing@, proposed@, low@ - 1), max_depth@)))]
    #[cfg_attr(creusot, invariant(!depth_at_most(upto(existing@, proposed@, high@), max_depth@)))]
    #[cfg_attr(creusot, variant(high@ - low@))]
    while low < high {
        let middle = low.saturating_add(high.saturating_sub(low) / 2);
        proof_assert!(low@ <= middle@ && middle@ < high@);
        if prefix_depth(existing, proposed, middle) > max_depth {
            high = middle;
        } else {
            low = middle.saturating_add(1);
        }
    }
    let depth = prefix_depth(existing, proposed, low);
    MembershipRejection::DepthExceeded {
        proposed: low.saturating_sub(1),
        depth,
    }
}

/// Checks the graph of the `existing` and `proposed` set edges, with the
/// accounts held directly by its sets.
///
/// The checks run in this order: cycle, duplicate path, depth.
///
/// Each result is returned exactly in its case; the cases exclude one
/// another. The contract holds when the edges are at most `usize::MAX` in
/// all, which they are unless the identifiers take no memory.
#[cfg_attr(creusot, ensures(existing@.len() + proposed@.len() <= usize::MAX@ ==> match result {
    Ok(_) => acyclic(existing@.concat(proposed@))
        && unique_paths(existing@.concat(proposed@))
        && account_unique(existing@.concat(proposed@), accounts@)
        && depth_at_most(existing@.concat(proposed@), max_depth@),
    // The first proposed edge that is a self-loop or whose member reaches
    // its container. Proposed edge `index` is edge `existing.len() + index`
    // of the graph.
    Err(MembershipRejection::Cycle { proposed: index }) =>
        !acyclic(existing@.concat(proposed@))
        && index@ < proposed@.len()
        && on_cycle(existing@.concat(proposed@), existing@.len() + index@)
        && (forall<x: Int> existing@.len() <= x && x < existing@.len() + index@
            ==> !on_cycle(existing@.concat(proposed@), x)),
    Err(MembershipRejection::StoredCycle) =>
        !acyclic(existing@.concat(proposed@))
        && (forall<x: Int> existing@.len() <= x && x < existing@.len() + proposed@.len()
            ==> !on_cycle(existing@.concat(proposed@), x)),
    Err(MembershipRejection::DuplicatePath) =>
        acyclic(existing@.concat(proposed@))
        && !(unique_paths(existing@.concat(proposed@))
            && account_unique(existing@.concat(proposed@), accounts@)),
    // `depth` is the depth with the proposed edges up to and including
    // the one named; with fewer, the graph is within the limit.
    Err(MembershipRejection::DepthExceeded { proposed: index, depth }) =>
        acyclic(existing@.concat(proposed@))
        && unique_paths(existing@.concat(proposed@))
        && account_unique(existing@.concat(proposed@), accounts@)
        && index@ < proposed@.len()
        && is_depth(upto(existing@, proposed@, index@ + 1), depth@)
        && depth@ > max_depth@
        && depth_at_most(upto(existing@, proposed@, index@), max_depth@),
    Err(MembershipRejection::StoredDepthExceeded { depth }) =>
        acyclic(existing@.concat(proposed@))
        && unique_paths(existing@.concat(proposed@))
        && account_unique(existing@.concat(proposed@), accounts@)
        && is_depth(existing@, depth@)
        && depth@ > max_depth@,
}))]
pub fn check_set_memberships<N: Id, A: Id>(
    existing: &[SetEdge<N>],
    proposed: &[SetEdge<N>],
    accounts: &[AccountEdge<N, A>],
    max_depth: usize,
) -> Result<(), MembershipRejection> {
    // More edges than `usize` counts. Slices of identifiers that take
    // memory cannot be that long; the contract does not cover this case.
    if existing.len().checked_add(proposed.len()).is_none() {
        return Err(MembershipRejection::StoredCycle);
    }
    #[cfg(creusot)]
    let e = snapshot!(existing@.concat(proposed@));
    let (dag, indegree) = Dag::build(existing, proposed, accounts);
    let traversal = dag.traverse(indegree);

    if !traversal.complete {
        let mut index: usize = 0;
        #[cfg_attr(creusot, invariant(index@ <= proposed@.len()))]
        #[cfg_attr(creusot, invariant(forall<x: Int>
            existing@.len() <= x && x < existing@.len() + index@ ==> !on_cycle(*e, x)))]
        #[cfg_attr(creusot, variant(proposed@.len() - index@))]
        while let Some(edge) = proposed.get(index) {
            proof_assert!(e[existing@.len() + index@] == *edge);
            proof_assert!(*dag.edges == *e);
            if dag.reaches(edge.member, edge.container) {
                proof_assert!(on_cycle(*e, existing@.len() + index@));
                return Err(MembershipRejection::Cycle { proposed: index });
            }
            proof_assert!(src(*e, existing@.len() + index@) != dst(*e, existing@.len() + index@));
            proof_assert!(forall<p: Seq<Int>> !path(
                *e,
                p,
                dst(*e, existing@.len() + index@),
                src(*e, existing@.len() + index@)
            ));
            proof_assert!(!on_cycle(*e, existing@.len() + index@));
            index = index.saturating_add(1);
        }
        return Err(MembershipRejection::StoredCycle);
    }
    proof_assert!({
        lemma_ranked_acyclic::<N>(*e, *traversal.rank);
        acyclic(*e)
    });
    proof_assert!(forall<i: Int> 0 <= i && i < e.len()
        ==> has(traversal.order@, src(*e, i)) && has(traversal.order@, dst(*e, i)));

    let Some(ancestors) = dag.ancestors(&traversal.order) else {
        return Err(MembershipRejection::DuplicatePath);
    };
    if !ancestors.accounts_unique(accounts) {
        return Err(MembershipRejection::DuplicatePath);
    }
    if traversal.max_depth > max_depth {
        return Err(first_depth_overflow(existing, proposed, max_depth));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: u32 = 1;
    const BRANCH: u32 = 2;
    const LEAF: u32 = 3;

    fn edge(container: u32, member: u32) -> SetEdge<u32> {
        SetEdge { container, member }
    }

    fn dag(edges: &[SetEdge<u32>], lone: &[u32]) -> (Dag<u32>, HashMap<u32, usize>) {
        let accounts: Vec<AccountEdge<u32, u32>> = lone
            .iter()
            .map(|container| AccountEdge {
                container: *container,
                account: 0,
            })
            .collect();
        Dag::build(edges, &[], &accounts)
    }

    #[test]
    fn dag_orders_parents_before_members() {
        let (dag, indegree) = dag(&[edge(ROOT, BRANCH), edge(BRANCH, LEAF)], &[]);
        let node_count = dag.nodes.len();

        let order = dag.traverse(indegree).order;

        let position = |id| order.iter().position(|other| *other == id).unwrap();
        assert_eq!(order.len(), node_count);
        assert!(position(ROOT) < position(BRANCH));
        assert!(position(BRANCH) < position(LEAF));
    }

    #[test]
    fn dag_counts_isolated_sets_as_nodes() {
        let (without, _) = dag(&[edge(ROOT, BRANCH)], &[]);
        assert_eq!(without.nodes.len(), 2);

        let (with, indegree) = dag(&[edge(ROOT, BRANCH)], &[LEAF]);

        assert_eq!(with.nodes.len(), 3);
        assert_eq!(with.traverse(indegree).order.len(), 3);
    }

    #[test]
    fn dag_leaves_a_cycles_nodes_out_of_the_order() {
        let (dag, indegree) = dag(&[edge(1, 2), edge(2, 3), edge(3, 1)], &[]);
        let node_count = dag.nodes.len();

        // Every node on the cycle keeps a nonzero indegree, so none is emitted.
        let traversal = dag.traverse(indegree);
        assert!(traversal.order.len() < node_count);
        assert!(!traversal.complete);
    }

    #[test]
    fn dag_measures_the_longest_path_not_the_shortest() {
        // root -> branch -> leaf is longer than the direct root -> leaf edge.
        let (dag, indegree) = dag(
            &[edge(ROOT, BRANCH), edge(BRANCH, LEAF), edge(ROOT, LEAF)],
            &[],
        );

        assert_eq!(dag.traverse(indegree).max_depth, 2);
    }

    #[test]
    fn dag_max_depth_of_an_empty_graph_is_zero() {
        let (dag, indegree) = dag(&[], &[]);
        assert_eq!(dag.traverse(indegree).max_depth, 0);
    }

    #[test]
    fn dag_finds_paths_only_downward() {
        let (dag, _) = dag(&[edge(ROOT, BRANCH), edge(BRANCH, LEAF)], &[]);

        assert!(dag.reaches(ROOT, LEAF));
        assert!(!dag.reaches(LEAF, ROOT));
    }

    #[test]
    fn dag_traversal_is_repeatable() {
        // The traversal consumes the counts it is given, not the graph.
        let (dag, indegree) = dag(&[edge(ROOT, BRANCH)], &[]);

        assert_eq!(
            dag.traverse(indegree.clone()).order,
            dag.traverse(indegree.clone()).order
        );
        assert_eq!(dag.traverse(indegree).max_depth, 1);
    }
}
