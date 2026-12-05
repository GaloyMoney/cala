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
struct Dag<N> {
    /// container -> its direct members, one entry per edge.
    children: HashMap<N, Vec<N>>,
    /// Every node once, in the order the nodes were first seen. The
    /// traversal starts from this list, so its result does not depend on
    /// the order a hash map happens to iterate in.
    nodes: Vec<N>,
    /// The edges the lists were built from.
    #[cfg(creusot)]
    edges: Snapshot<Seq<SetEdge<N>>>,
}

#[cfg(creusot)]
impl<N: Id> Invariant for Dag<N> {
    #[logic]
    fn invariant(self) -> bool {
        pearlite! { children_cover(self.children@, *self.edges) }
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
#[cfg_attr(creusot, ensures(forall<k: N::DeepModelTy> (*counts)@.lookup(k) != None
    ==> (^counts)@.lookup(k) != None))]
#[cfg_attr(creusot, ensures((^counts)@.lookup(node.deep_model()) != None))]
fn count<N: Id>(counts: &mut HashMap<N, usize>, nodes: &mut Vec<N>, node: N, by: usize) {
    #[cfg(creusot)]
    let counts0 = snapshot!(counts@);
    match counts.get_mut(&node) {
        Some(count) => {
            // A count is at most the number of edges, the length of a slice.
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
#[cfg_attr(creusot, ensures(match (^children)@.lookup(container.deep_model()) {
    Some(new) => match (*children)@.lookup(container.deep_model()) {
        Some(old) => new@ == old@.snoc(member),
        None => new@ == Seq::singleton(member),
    },
    None => false,
}))]
// Every member listed before is still listed, and so is the new one.
#[cfg_attr(creusot, ensures(forall<w: N::DeepModelTy, m: N::DeepModelTy>
    match (*children)@.lookup(w) {
        Some(old) => has(old@, m) ==> match (^children)@.lookup(w) {
            Some(new) => has(new@, m),
            None => false,
        },
        None => true,
    }))]
#[cfg_attr(creusot, ensures(match (^children)@.lookup(container.deep_model()) {
    Some(new) => has(new@, member.deep_model()),
    None => false,
}))]
fn push_child<N: Id>(children: &mut HashMap<N, Vec<N>>, container: N, member: N) {
    match children.get_mut(&container) {
        Some(members) => {
            #[cfg(creusot)]
            let old = snapshot!(members@);
            members.push(member);
            proof_assert!({
                lemma_has_snoc(*old, member);
                true
            });
        }
        None => {
            let mut members = Vec::new();
            members.push(member);
            proof_assert!({
                lemma_has_snoc(Seq::<N>::empty(), member);
                true
            });
            children.insert(container, members);
        }
    }
}

/// Lists `edges` under their containers and makes their ends nodes.
#[cfg_attr(creusot, requires(tracks((*nodes)@, (*indegree)@)))]
#[cfg_attr(creusot, ensures(tracks((^nodes)@, (^indegree)@)))]
#[cfg_attr(creusot, ensures(forall<e0: Seq<SetEdge<N>>>
    children_cover((*children)@, e0) && nodes_cover((*indegree)@, e0)
    ==> children_cover((^children)@, e0.concat(edges@))
        && nodes_cover((^indegree)@, e0.concat(edges@))))]
fn add_edges<N: Id>(
    children: &mut HashMap<N, Vec<N>>,
    indegree: &mut HashMap<N, usize>,
    nodes: &mut Vec<N>,
    edges: &[SetEdge<N>],
) {
    #[cfg(creusot)]
    let children0 = snapshot!(*children);
    #[cfg(creusot)]
    let indegree0 = snapshot!(*indegree);
    let mut i: usize = 0;
    #[cfg_attr(creusot, invariant(i@ <= edges@.len()))]
    #[cfg_attr(creusot, invariant(tracks(nodes@, indegree@)))]
    #[cfg_attr(creusot, invariant(forall<e0: Seq<SetEdge<N>>>
        children_cover(children0@, e0) && nodes_cover(indegree0@, e0)
        ==> children_cover(children@, e0.concat(edges@.subsequence(0, i@)))
            && nodes_cover(indegree@, e0.concat(edges@.subsequence(0, i@)))))]
    #[cfg_attr(creusot, variant(edges@.len() - i@))]
    while i < edges.len() {
        let Some(edge) = edges.get(i) else {
            break;
        };
        push_child(children, edge.container, edge.member);
        count(indegree, nodes, edge.member, 1);
        count(indegree, nodes, edge.container, 0);
        proof_assert!(forall<e0: Seq<SetEdge<N>>>
            e0.concat(edges@.subsequence(0, i@ + 1))
                == e0.concat(edges@.subsequence(0, i@)).snoc(*edge));
        i = i.saturating_add(1);
    }
    proof_assert!(edges@.subsequence(0, i@) == edges@);
}

impl<N: Id> Dag<N> {
    /// The graph of the `existing` and `proposed` edges, and a count for
    /// every node: the ends of the edges and the sets that hold `accounts`.
    #[cfg_attr(creusot, ensures(*result.0.edges == existing@.concat(proposed@)))]
    #[cfg_attr(creusot, ensures(nodes_cover(result.1@, existing@.concat(proposed@))))]
    #[cfg_attr(creusot, ensures(tracks(result.0.nodes@, result.1@)))]
    fn build<A>(
        existing: &[SetEdge<N>],
        proposed: &[SetEdge<N>],
        accounts: &[AccountEdge<N, A>],
    ) -> (Self, HashMap<N, usize>) {
        let mut children: HashMap<N, Vec<N>> = HashMap::new();
        let mut indegree: HashMap<N, usize> = HashMap::new();
        let mut nodes: Vec<N> = Vec::new();
        proof_assert!(children_cover(children@, Seq::<SetEdge<N>>::empty()));
        proof_assert!(nodes_cover(indegree@, Seq::<SetEdge<N>>::empty()));
        proof_assert!(tracks(nodes@, indegree@));
        add_edges(&mut children, &mut indegree, &mut nodes, existing);
        proof_assert!(Seq::<SetEdge<N>>::empty().concat(existing@) == existing@);
        add_edges(&mut children, &mut indegree, &mut nodes, proposed);
        let mut i: usize = 0;
        #[cfg_attr(creusot, invariant(nodes_cover(indegree@, existing@.concat(proposed@))))]
        #[cfg_attr(creusot, invariant(tracks(nodes@, indegree@)))]
        #[cfg_attr(creusot, variant(accounts@.len() - i@))]
        while i < accounts.len() {
            let Some(account) = accounts.get(i) else {
                break;
            };
            count(&mut indegree, &mut nodes, account.container, 0);
            i = i.saturating_add(1);
        }
        let dag = Self {
            children,
            nodes,
            #[cfg(creusot)]
            edges: snapshot!(existing@.concat(proposed@)),
        };
        (dag, indegree)
    }

    /// Kahn's algorithm. `remaining` holds, for every node, the number of
    /// edges that end at it.
    ///
    /// An edge is followed only to a member that has not been reached, so a
    /// node's depth is final once it is reached, and every edge followed
    /// leads to a strictly greater depth.
    #[cfg_attr(creusot, requires(nodes_cover(remaining@, *self.edges)))]
    #[cfg_attr(creusot, requires(tracks(self.nodes@, remaining@)))]
    #[cfg_attr(creusot, ensures(result.complete ==> ranked(*self.edges, *result.rank)))]
    #[cfg_attr(creusot, ensures(forall<m: N::DeepModelTy>
        0 <= result.rank.get(m) && result.rank.get(m) <= result.max_depth@))]
    fn traverse(&self, mut remaining: HashMap<N, usize>) -> Traversal<N> {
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
                    true
                });
            }
            j = j.saturating_add(1);
        }
        let mut order: Vec<N> = Vec::new();
        let mut depths: HashMap<N, usize> = HashMap::new();
        let mut max_depth: usize = 0;

        #[cfg_attr(creusot, invariant(remaining@.len() == node_count@))]
        #[cfg_attr(creusot, invariant(nodes_cover(remaining@, *self.edges)))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < queue@.len()
            ==> remaining@.lookup(queue@[k].deep_model()) == Some(0usize)))]
        #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < order@.len()
            ==> remaining@.lookup(order@[k].deep_model()) == Some(0usize)))]
        #[cfg_attr(creusot, invariant(distinct(order@)))]
        #[cfg_attr(creusot, invariant(distinct(queue@)))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> !(has(order@, m) && has(queue@, m))))]
        #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < (*self.edges).len()
            && has(order@, src(*self.edges, i))
            ==> depth_of(depths@, src(*self.edges, i)) + 1 <= depth_of(depths@, dst(*self.edges, i))))]
        #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy> depth_of(depths@, m) <= max_depth@))]
        // Not `while let`: the proof names the queue as it is before the pop.
        #[allow(clippy::while_let_loop)]
        loop {
            #[cfg(creusot)]
            let queue0 = snapshot!(queue@);
            let Some(node) = queue.pop_front() else {
                break;
            };
            proof_assert!({
                lemma_distinct_tail(*queue0);
                true
            });
            proof_assert!(has(*queue0, node.deep_model()));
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
            let node_depth = match depths.get(&node) {
                Some(depth) => *depth,
                None => 0,
            };
            let Some(child_depth) = node_depth.checked_add(1) else {
                return Traversal {
                    order,
                    max_depth,
                    complete: false,
                    #[cfg(creusot)]
                    rank: snapshot!(|m: N::DeepModelTy| depth_of(depths@, m)),
                };
            };
            if let Some(members) = self.children.get(&node) {
                let mut k: usize = 0;
                #[cfg_attr(creusot, invariant(k@ <= members@.len()))]
                #[cfg_attr(creusot, invariant(remaining@.len() == node_count@))]
                #[cfg_attr(creusot, invariant(nodes_cover(remaining@, *self.edges)))]
                #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < queue@.len()
                    ==> remaining@.lookup(queue@[k].deep_model()) == Some(0usize)))]
                #[cfg_attr(creusot, invariant(forall<k: Int> 0 <= k && k < order@.len()
                    ==> remaining@.lookup(order@[k].deep_model()) == Some(0usize)))]
                #[cfg_attr(creusot, invariant(distinct(queue@)))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy>
                    !(has(order@, m) && has(queue@, m))))]
                #[cfg_attr(creusot, invariant(forall<i: Int> 0 <= i && i < (*self.edges).len()
                    && has(*order0, src(*self.edges, i))
                    ==> depth_of(depths@, src(*self.edges, i)) + 1
                        <= depth_of(depths@, dst(*self.edges, i))))]
                #[cfg_attr(creusot, invariant(forall<m: N::DeepModelTy>
                    depth_of(depths@, m) <= max_depth@))]
                #[cfg_attr(creusot, invariant(depth_of(depths@, node.deep_model()) == node_depth@))]
                #[cfg_attr(creusot, invariant(forall<j: Int> 0 <= j && j < k@
                    ==> child_depth@ <= depth_of(depths@, members@[j].deep_model())))]
                #[cfg_attr(creusot, variant(members@.len() - k@))]
                while k < members.len() {
                    let Some(member) = members.get(k) else {
                        break;
                    };
                    // A member that was already reached: the counts are not
                    // those of the edges. Proved unreachable at level 3.
                    let reached = match remaining.get_mut(member) {
                        Some(degree) => {
                            if *degree == 0 {
                                None
                            } else {
                                *degree = degree.saturating_sub(1);
                                Some(*degree == 0)
                            }
                        }
                        None => None,
                    };
                    let Some(now_zero) = reached else {
                        return Traversal {
                            order,
                            max_depth,
                            complete: false,
                            #[cfg(creusot)]
                            rank: snapshot!(|m: N::DeepModelTy| depth_of(depths@, m)),
                        };
                    };
                    proof_assert!(!has(order@, member.deep_model()));
                    proof_assert!(!has(queue@, member.deep_model()));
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
                    if max_depth < child_depth {
                        max_depth = child_depth;
                    }
                    if now_zero {
                        #[cfg(creusot)]
                        let queue1 = snapshot!(queue@);
                        queue.push_back(*member);
                        proof_assert!({
                            lemma_distinct_snoc(*queue1, *member);
                            lemma_has_snoc_inv(*queue1, *member);
                            true
                        });
                    }
                    k = k.saturating_add(1);
                }
                proof_assert!(forall<i: Int> 0 <= i && i < (*self.edges).len()
                    && src(*self.edges, i) == node.deep_model()
                    ==> has(members@, dst(*self.edges, i)));
            }
        }
        let complete = order.len() == node_count;
        proof_assert!(complete ==> {
            lemma_distinct_keys_cover(remaining@, order@);
            forall<x: N::DeepModelTy> remaining@.lookup(x) != None ==> has(order@, x)
        });
        proof_assert!(complete ==> forall<i: Int> 0 <= i && i < (*self.edges).len()
            ==> has(order@, src(*self.edges, i)));
        proof_assert!(complete
            ==> ranked(*self.edges, |m: N::DeepModelTy| depth_of(depths@, m)));
        Traversal {
            order,
            max_depth,
            complete,
            #[cfg(creusot)]
            rank: snapshot!(|m: N::DeepModelTy| depth_of(depths@, m)),
        }
    }
}

/// Whether `to` is reachable from `from` along one or more edges, or is
/// `from` itself.
fn has_path<N: Id>(children: &HashMap<N, Vec<N>>, from: N, to: N) -> bool {
    let mut pending = Vec::new();
    pending.push(from);
    let mut visited: HashSet<N> = HashSet::new();
    while let Some(current) = pending.pop() {
        if current == to {
            return true;
        }
        if !visited.insert(current) {
            continue;
        }
        let Some(members) = children.get(&current) else {
            continue;
        };
        for member in members {
            pending.push(*member);
        }
    }
    false
}

/// The depth of the graph of `existing` and the first `take` of `proposed`.
fn prefix_depth<N: Id>(existing: &[SetEdge<N>], proposed: &[SetEdge<N>], take: usize) -> usize {
    let prefix = match proposed.get(..take) {
        Some(prefix) => prefix,
        None => proposed,
    };
    let no_accounts: &[AccountEdge<N, N>] = &[];
    let (dag, indegree) = Dag::build(existing, prefix, no_accounts);
    dag.traverse(indegree).max_depth
}

/// The first proposed edge with which the graph becomes deeper than
/// `max_depth`, given that with all of them it is. Each probe rebuilds the
/// graph of its prefix, O(E log P); this runs only for a batch that is being
/// rejected.
fn first_depth_overflow<N: Id>(
    existing: &[SetEdge<N>],
    proposed: &[SetEdge<N>],
    max_depth: usize,
) -> MembershipRejection {
    let stored = prefix_depth(existing, proposed, 0);
    if stored > max_depth {
        return MembershipRejection::StoredDepthExceeded { depth: stored };
    }
    // The least `take` in `1..=len` whose prefix is too deep: the prefix of
    // 0 is not, and the prefix of `len` is.
    let mut low: usize = 1;
    let mut high = proposed.len();
    while low < high {
        let middle = low.saturating_add(high.saturating_sub(low) / 2);
        if prefix_depth(existing, proposed, middle) > max_depth {
            high = middle;
        } else {
            low = middle.saturating_add(1);
        }
    }
    MembershipRejection::DepthExceeded {
        proposed: low.saturating_sub(1),
        depth: prefix_depth(existing, proposed, low),
    }
}

/// Checks the graph of the `existing` and `proposed` set edges, with the
/// accounts held directly by its sets.
///
/// The checks run in this order: cycle, duplicate path, depth.
#[cfg_attr(creusot, ensures(match result {
    Ok(_) => acyclic(existing@.concat(proposed@))
        && depth_at_most(existing@.concat(proposed@), max_depth@),
    Err(_) => true,
}))]
pub fn check_set_memberships<N: Id, A: Id>(
    existing: &[SetEdge<N>],
    proposed: &[SetEdge<N>],
    accounts: &[AccountEdge<N, A>],
    max_depth: usize,
) -> Result<(), MembershipRejection> {
    let (dag, indegree) = Dag::build(existing, proposed, accounts);
    let traversal = dag.traverse(indegree);

    if !traversal.complete {
        let mut index: usize = 0;
        for edge in proposed {
            if edge.container == edge.member || has_path(&dag.children, edge.member, edge.container)
            {
                return Err(MembershipRejection::Cycle { proposed: index });
            }
            index = index.saturating_add(1);
        }
        return Err(MembershipRejection::StoredCycle);
    }

    // `closure[n]` becomes `n` and every set above it. In topological order
    // the closure of a set is complete before it is handed to its members,
    // so a set arriving twice at a member has two paths down to it.
    let mut closure: HashMap<N, HashSet<N>> = HashMap::new();
    for node in &traversal.order {
        let mut above = Vec::new();
        above.push(*node);
        match closure.get_mut(node) {
            Some(own) => {
                for ancestor in own.iter() {
                    above.push(*ancestor);
                }
                own.insert(*node);
            }
            None => {
                let mut own = HashSet::new();
                own.insert(*node);
                closure.insert(*node, own);
            }
        }
        let Some(members) = dag.children.get(node) else {
            continue;
        };
        for member in members {
            match closure.get_mut(member) {
                Some(below) => {
                    for ancestor in &above {
                        if !below.insert(*ancestor) {
                            return Err(MembershipRejection::DuplicatePath);
                        }
                    }
                }
                None => {
                    let mut below = HashSet::new();
                    for ancestor in &above {
                        if !below.insert(*ancestor) {
                            return Err(MembershipRejection::DuplicatePath);
                        }
                    }
                    closure.insert(*member, below);
                }
            }
        }
    }

    // Every set an account is in, directly or through the sets above, must
    // be reached once.
    let mut contained: HashSet<(N, A)> = HashSet::new();
    for account in accounts {
        let Some(above) = closure.get(&account.container) else {
            continue;
        };
        for set in above.iter() {
            if !contained.insert((*set, account.account)) {
                return Err(MembershipRejection::DuplicatePath);
            }
        }
    }

    if traversal.max_depth > max_depth {
        return Err(first_depth_overflow(existing, proposed, max_depth));
    }
    proof_assert!({
        lemma_ranked_acyclic::<N>(existing@.concat(proposed@), *traversal.rank);
        acyclic(existing@.concat(proposed@))
    });
    proof_assert!({
        lemma_ranked_depth::<N>(existing@.concat(proposed@), *traversal.rank, max_depth@);
        depth_at_most(existing@.concat(proposed@), max_depth@)
    });
    Ok(())
}
