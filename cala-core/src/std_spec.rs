//! Assumed contracts for `std::collections::{HashMap, HashSet}`.
//!
//! creusot-std 0.15.0 gives these types a logical view (a finite map or set
//! over the keys' deep models) and specifies iteration, but not creation,
//! lookup or insertion. The contracts below state that the operations act on
//! that view as the finite map or set operation of the same name.
//!
//! **These are assumptions about the standard library; they are not proved.**
//! They are the only ones this crate adds, and are listed in
//! `VERIFICATION.md`. Each mirrors the contract creusot-std gives the same
//! operation on its own `FMap` and `FSet`.

use std::{
    alloc::Allocator,
    borrow::Borrow,
    collections::{HashMap, HashSet},
    hash::{BuildHasher, Hash, RandomState},
};

use creusot_std::{
    logic::{FSet, Int, Mapping, OrdLogic},
    macros::*,
    model::DeepModel,
};

extern_spec! {
    impl<K: DeepModel, V> HashMap<K, V, RandomState> {
        #[ensures(result@.len() == 0)]
        #[ensures(forall<k: K::DeepModelTy> result@.lookup(k) == None)]
        fn new() -> Self;
    }

    impl<K: Eq + Hash + DeepModel, V, S: BuildHasher, A: Allocator> HashMap<K, V, S, A> {
        #[ensures((^self)@ == self@.add(k.deep_model(), v))]
        #[ensures(result == self@.lookup(k.deep_model()))]
        fn insert(&mut self, k: K, v: V) -> Option<V>;

        #[ensures(match result {
            None => self@.lookup(k.deep_model()) == None,
            Some(v) => self@.lookup(k.deep_model()) == Some(*v),
        })]
        fn get<'a, Q>(&'a self, k: &Q) -> Option<&'a V>
        where
            K: Borrow<Q>,
            Q: ?Sized + Hash + Eq + DeepModel<DeepModelTy = K::DeepModelTy>;

        #[ensures(match result {
            None => self@.lookup(k.deep_model()) == None && (^self)@ == self@,
            Some(v) => self@.lookup(k.deep_model()) == Some(*v)
                && (^self)@ == self@.add(k.deep_model(), ^v),
        })]
        fn get_mut<'a, Q>(&'a mut self, k: &Q) -> Option<&'a mut V>
        where
            K: Borrow<Q>,
            Q: ?Sized + Hash + Eq + DeepModel<DeepModelTy = K::DeepModelTy>;
    }

    impl<K: DeepModel, V, S, A: Allocator> HashMap<K, V, S, A> {
        #[ensures(result@ == self@.len())]
        fn len(&self) -> usize;
    }

    impl<T> [T] {
        // The result holds the same elements, in the order of their models.
        #[ensures((^self)@.permutation_of(self@))]
        #[ensures((^self).deep_model().sorted())]
        fn sort_unstable(&mut self)
        where
            T: Ord + DeepModel,
            T::DeepModelTy: OrdLogic;
    }

    impl<T: PartialEq + DeepModel, A: Allocator> Vec<T, A> {
        // No two neighbours of the result are equal; the result is a
        // subsequence of the input; every element of the input equals one
        // of the result.
        #[ensures(forall<i: Int> 0 <= i && i + 1 < (^self)@.len()
            ==> (^self)@[i].deep_model() != (^self)@[i + 1].deep_model())]
        #[ensures(exists<at: Mapping<Int, Int>>
            (forall<i: Int> 0 <= i && i < (^self)@.len()
                ==> 0 <= at.get(i) && at.get(i) < self@.len() && (^self)@[i] == self@[at.get(i)])
            && (forall<i: Int, j: Int> 0 <= i && i < j && j < (^self)@.len()
                ==> at.get(i) < at.get(j)))]
        #[ensures(forall<i: Int> 0 <= i && i < self@.len()
            ==> exists<j: Int> 0 <= j && j < (^self)@.len()
                && (^self)@[j].deep_model() == self@[i].deep_model())]
        fn dedup(&mut self);
    }

    impl<T: DeepModel> HashSet<T, RandomState> {
        #[ensures(result@ == FSet::empty())]
        fn new() -> Self;
    }

    impl<T: Eq + Hash + DeepModel, S: BuildHasher, A: Allocator> HashSet<T, S, A> {
        #[ensures((^self)@ == self@.add(value.deep_model()))]
        #[ensures(result == !self@.contains(&value.deep_model()))]
        fn insert(&mut self, value: T) -> bool;
    }
}
