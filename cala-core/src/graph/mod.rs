//! The rules of the account-set membership graph.
//!
//! Sets contain sets and accounts. The set-to-set edges must form a forest
//! of bounded depth in which no set, and no account, is contained in another
//! set along two different paths.
//!
//! The module knows nothing of UUIDs, journals or the ledger's rejection
//! types: a node is any [`Id`].

mod check;
mod expand;
/// Logic functions and lemmas for the walks up from an account. Exists only
/// under `cfg(creusot)`.
#[cfg(creusot)]
pub mod expand_spec;
mod set_graph;
/// Logic functions and lemmas for the stored graph and the walks over it.
/// Exists only under `cfg(creusot)`.
#[cfg(creusot)]
pub mod set_spec;
/// Logic functions and lemmas of the contracts. Exists only under
/// `cfg(creusot)`.
#[cfg(creusot)]
pub mod spec;

use std::hash::Hash;

pub use check::check_set_memberships;
pub use expand::{Expansion, expand_ancestors, has_duplicate_account_paths, lock_pairs};
pub use set_graph::{GraphView, SetGraph, SetMeta, SetNode};

/// A node identifier: a set or an account.
///
/// Under Creusot an identifier also has a logical model, and its `==` and
/// hash agree with that model (creusot-std's contract of `PartialEq`).
#[cfg(not(creusot))]
pub trait Id: Copy + Eq + Hash {}
#[cfg(not(creusot))]
impl<T: Copy + Eq + Hash> Id for T {}

#[cfg(creusot)]
pub trait Id: Copy + Eq + Hash + creusot_std::model::DeepModel {}
#[cfg(creusot)]
impl<T: Copy + Eq + Hash + creusot_std::model::DeepModel> Id for T {}

/// An identifier with a total order. Under Creusot its `Ord` agrees with the
/// order of its logical model (creusot-std's contract of `Ord`).
#[cfg(not(creusot))]
pub trait OrdId: Id + Ord {}
#[cfg(not(creusot))]
impl<T: Id + Ord> OrdId for T {}

#[cfg(creusot)]
pub trait OrdId:
    Id + Ord + creusot_std::model::DeepModel<DeepModelTy: creusot_std::logic::OrdLogic>
{
}
#[cfg(creusot)]
impl<T: Id + Ord + creusot_std::model::DeepModel<DeepModelTy: creusot_std::logic::OrdLogic>> OrdId
    for T
{
}

/// `member` is a direct member of `container`; both are sets.
#[derive(Clone, Copy, Debug)]
pub struct SetEdge<N> {
    pub container: N,
    pub member: N,
}

/// `account` is a direct member of the set `container`.
#[derive(Clone, Copy, Debug)]
pub struct AccountEdge<N, A> {
    pub container: N,
    pub account: A,
}

/// Why a batch of proposed set memberships is not allowed.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq))]
pub enum MembershipRejection {
    /// `proposed[proposed]` closes a cycle.
    Cycle { proposed: usize },
    /// A set or an account would be contained in a set along two paths.
    DuplicatePath,
    /// With `proposed[proposed]` the graph becomes deeper than allowed;
    /// `depth` is its depth with the proposed edges up to and including
    /// that one.
    DepthExceeded { proposed: usize, depth: usize },
    /// The graph has a cycle that no proposed edge is on.
    StoredCycle,
    /// The existing edges alone are deeper than allowed.
    StoredDepthExceeded { depth: usize },
}

#[cfg(test)]
mod tests;
