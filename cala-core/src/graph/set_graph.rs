//! The stored set graph, indexed for walking up and down.

// `Vec::new` and `push` have Creusot contracts; the `vec!` macro's expansion
// is avoided.
#![allow(clippy::vec_init_then_push)]

use std::collections::{HashMap, HashSet};

use super::{Id, SetEdge};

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

/// Appends `value` to the list of `key`.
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
    pub fn empty() -> Self {
        Self {
            parents: HashMap::new(),
            children: HashMap::new(),
            meta: HashMap::new(),
        }
    }

    pub fn from_nodes(nodes: &[SetNode<N, J>]) -> Self {
        let mut graph = Self::empty();
        for node in nodes {
            graph.meta.insert(node.id, node.meta);
            if let Some(parent) = node.parent {
                push_to(&mut graph.parents, node.id, parent);
                push_to(&mut graph.children, parent, node.id);
            }
        }
        graph
    }

    /// The number of known sets.
    pub fn len(&self) -> usize {
        self.meta.len()
    }

    pub fn is_empty(&self) -> bool {
        self.meta.len() == 0
    }

    /// `None` for a set the graph does not know.
    pub fn meta(&self, set: &N) -> Option<&SetMeta<J>> {
        self.meta.get(set)
    }

    /// The direct containers of `set`; empty for a root or an unknown set.
    pub fn parents(&self, set: &N) -> &[N] {
        match self.parents.get(set) {
            Some(parents) => parents,
            None => &[],
        }
    }

    /// The direct members of `set`; empty for a leaf or an unknown set.
    pub fn children(&self, set: &N) -> &[N] {
        match self.children.get(set) {
            Some(children) => children,
            None => &[],
        }
    }

    /// The stored edges of every component that an endpoint of a seed
    /// belongs to, each once.
    pub fn edges_connected_to(&self, seeds: &[SetEdge<N>]) -> Vec<SetEdge<N>> {
        let mut pending = Vec::new();
        for seed in seeds {
            pending.push(seed.container);
            pending.push(seed.member);
        }
        let mut visited: HashSet<N> = HashSet::new();
        let mut found: HashSet<(N, N)> = HashSet::new();
        let mut edges = Vec::new();
        // An edge is listed at both of its ends. It is taken at the end
        // visited first: when the other end was visited before, that visit
        // took it. `found` then only has to catch an edge listed twice at
        // one end, and a self-loop.
        while let Some(set) = pending.pop() {
            if !visited.insert(set) {
                continue;
            }
            for parent in self.parents(&set) {
                if *parent != set && visited.contains(parent) {
                    continue;
                }
                if found.insert((*parent, set)) {
                    edges.push(SetEdge {
                        container: *parent,
                        member: set,
                    });
                }
                pending.push(*parent);
            }
            for member in self.children(&set) {
                if *member != set && visited.contains(member) {
                    continue;
                }
                if found.insert((set, *member)) {
                    edges.push(SetEdge {
                        container: set,
                        member: *member,
                    });
                }
                pending.push(*member);
            }
        }
        edges
    }
}

/// A stored graph and, over it, the sets created since it was read.
#[derive(Clone, Copy, Debug)]
pub struct GraphView<'a, N, J> {
    pub base: &'a SetGraph<N, J>,
    pub overlay: Option<&'a SetGraph<N, J>>,
}

impl<'a, N: Id, J: Id> GraphView<'a, N, J> {
    /// The meta of `set` in the base graph, else in the overlay. `None` for
    /// a set neither knows.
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
