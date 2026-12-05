//! The membership check: no cycle, no duplicate path, bounded depth.

// `Vec::new` and `push` have Creusot contracts; the `vec!` macro's expansion
// is avoided.
#![allow(clippy::vec_init_then_push)]

use std::collections::{HashMap, HashSet, VecDeque};

use super::{AccountEdge, Id, MembershipRejection, SetEdge};

/// The existing and proposed set edges, indexed for one traversal.
///
/// The nodes are exactly the keys of `indegree`: every edge endpoint has an
/// entry, and so does every set that only holds accounts.
struct Dag<N> {
    /// container -> its direct members, one entry per edge.
    children: HashMap<N, Vec<N>>,
    /// node -> the number of edges that end at it.
    indegree: HashMap<N, usize>,
}

/// The outcome of Kahn's algorithm.
struct Traversal<N> {
    /// The nodes in topological order. Shorter than the node count exactly
    /// when the graph has a cycle.
    order: Vec<N>,
    /// The length, in edges, of the longest path found.
    max_depth: u32,
}

/// Adds `by` to the count of `node`, creating it at `by`.
fn count<N: Id>(counts: &mut HashMap<N, usize>, node: N, by: usize) {
    match counts.get_mut(&node) {
        // A count is at most the number of edges, the length of a slice.
        Some(count) => *count = count.saturating_add(by),
        None => {
            counts.insert(node, by);
        }
    }
}

/// Appends `member` to the members of `container`.
fn push_child<N: Id>(children: &mut HashMap<N, Vec<N>>, container: N, member: N) {
    match children.get_mut(&container) {
        Some(members) => members.push(member),
        None => {
            let mut members = Vec::new();
            members.push(member);
            children.insert(container, members);
        }
    }
}

impl<N: Id> Dag<N> {
    fn new() -> Self {
        Self {
            children: HashMap::new(),
            indegree: HashMap::new(),
        }
    }

    fn add_edges(&mut self, edges: &[SetEdge<N>]) {
        for edge in edges {
            push_child(&mut self.children, edge.container, edge.member);
            count(&mut self.indegree, edge.member, 1);
            count(&mut self.indegree, edge.container, 0);
        }
    }

    /// Kahn's algorithm. Consumes the indegrees.
    fn traverse(children: &HashMap<N, Vec<N>>, mut remaining: HashMap<N, usize>) -> Traversal<N> {
        let mut queue: VecDeque<N> = VecDeque::new();
        for (node, degree) in remaining.iter() {
            if *degree == 0 {
                queue.push_back(*node);
            }
        }
        let mut order = Vec::new();
        let mut depths: HashMap<N, u32> = HashMap::new();
        let mut max_depth: u32 = 0;

        while let Some(node) = queue.pop_front() {
            order.push(node);
            let node_depth = match depths.get(&node) {
                Some(depth) => *depth,
                None => 0,
            };
            // A saturated depth still exceeds every limit.
            let child_depth = node_depth.saturating_add(1);
            let Some(members) = children.get(&node) else {
                continue;
            };
            for member in members {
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
                // Every member has an indegree that counts this edge.
                let Some(degree) = remaining.get_mut(member) else {
                    continue;
                };
                if *degree == 0 {
                    continue;
                }
                *degree = degree.saturating_sub(1);
                if *degree == 0 {
                    queue.push_back(*member);
                }
            }
        }
        Traversal { order, max_depth }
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
fn prefix_depth<N: Id>(existing: &[SetEdge<N>], proposed: &[SetEdge<N>], take: usize) -> u32 {
    let prefix = match proposed.get(..take) {
        Some(prefix) => prefix,
        None => proposed,
    };
    let mut dag = Dag::new();
    dag.add_edges(existing);
    dag.add_edges(prefix);
    let Dag { children, indegree } = dag;
    Dag::traverse(&children, indegree).max_depth
}

/// The first proposed edge with which the graph becomes deeper than
/// `max_depth`, given that with all of them it is. Each probe rebuilds the
/// graph of its prefix, O(E log P); this runs only for a batch that is being
/// rejected.
fn first_depth_overflow<N: Id>(
    existing: &[SetEdge<N>],
    proposed: &[SetEdge<N>],
    max_depth: u32,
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
pub fn check_set_memberships<N: Id, A: Id>(
    existing: &[SetEdge<N>],
    proposed: &[SetEdge<N>],
    accounts: &[AccountEdge<N, A>],
    max_depth: u32,
) -> Result<(), MembershipRejection> {
    let mut dag = Dag::new();
    dag.add_edges(existing);
    dag.add_edges(proposed);
    for account in accounts {
        count(&mut dag.indegree, account.container, 0);
    }
    let Dag { children, indegree } = dag;
    let node_count = indegree.len();
    let traversal = Dag::traverse(&children, indegree);

    if traversal.order.len() != node_count {
        let mut index: usize = 0;
        for edge in proposed {
            if edge.container == edge.member || has_path(&children, edge.member, edge.container) {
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
        let Some(members) = children.get(node) else {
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
    Ok(())
}
