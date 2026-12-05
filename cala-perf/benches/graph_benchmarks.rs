//! The pure account-set graph functions, production beside the oracle.
//!
//! Needs no database. Every benchmark runs the same generated input through
//! `production` (what the ledger runs) and `oracle` (the implementation as it
//! was before the formally proved one, kept as a test oracle), so one run
//! shows old against new on the same machine:
//!
//! ```text
//! SQLX_OFFLINE=true cargo bench -p cala-perf --bench graph_benchmarks
//! ```
//!
//! Inputs are forests of balanced binary trees, generated from a fixed seed.

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};

use std::hint::black_box;

use cala_ledger::fuzz::account_set_graph::{
    ConnectedEdgesCase, DuplicatePathsCase, ExpandCase, ValidateCase,
};

const SEED: u64 = 0x00CA_1A00_6EAF;

fn validate(c: &mut Criterion) {
    let mut group = c.benchmark_group("graph/validate");
    for stored_edges in [1_000, 10_000] {
        for proposed_edges in [1, 100] {
            let case = ValidateCase::forest(stored_edges, proposed_edges, SEED);
            assert_eq!(case.stored_edges(), stored_edges);
            assert!(case.production() && case.oracle(), "the accept path");
            let input = format!("stored={stored_edges}/proposed={proposed_edges}");
            group.bench_with_input(BenchmarkId::new("production", &input), &case, |b, case| {
                b.iter(|| black_box(case).production())
            });
            group.bench_with_input(BenchmarkId::new("oracle", &input), &case, |b, case| {
                b.iter(|| black_box(case).oracle())
            });
        }
    }
    group.finish();
}

fn expand(c: &mut Criterion) {
    let cases: Vec<(String, ExpandCase)> = [4, 16]
        .into_iter()
        .flat_map(|depth| {
            [1, 10, 100].into_iter().map(move |seed_accounts| {
                let case = ExpandCase::forest(depth, seed_accounts, SEED);
                assert_eq!(case.seed_accounts(), seed_accounts);
                assert_eq!(case.production_expand_mappings(), seed_accounts);
                assert_eq!(case.oracle_expand_mappings(), seed_accounts);
                assert_eq!(case.production_expand(), case.oracle_expand());
                (format!("depth={depth}/seeds={seed_accounts}"), case)
            })
        })
        .collect();

    let mut group = c.benchmark_group("graph/expand_mappings");
    for (input, case) in &cases {
        group.bench_with_input(BenchmarkId::new("production", input), case, |b, case| {
            b.iter(|| black_box(case).production_expand_mappings())
        });
        group.bench_with_input(BenchmarkId::new("oracle", input), case, |b, case| {
            b.iter(|| black_box(case).oracle_expand_mappings())
        });
    }
    group.finish();

    let mut group = c.benchmark_group("graph/expand");
    for (input, case) in &cases {
        group.bench_with_input(BenchmarkId::new("production", input), case, |b, case| {
            b.iter(|| black_box(case).production_expand())
        });
        group.bench_with_input(BenchmarkId::new("oracle", input), case, |b, case| {
            b.iter(|| black_box(case).oracle_expand())
        });
    }
    group.finish();
}

fn duplicate_paths(c: &mut Criterion) {
    let mut group = c.benchmark_group("graph/has_duplicate_account_membership_paths");
    for memberships in [1, 100] {
        let case = DuplicatePathsCase::forest(memberships, SEED);
        assert_eq!(case.memberships(), memberships);
        assert_eq!(case.production(), Some(false), "the full walk");
        assert_eq!(case.oracle(), Some(false), "the full walk");
        let input = format!("memberships={memberships}");
        group.bench_with_input(BenchmarkId::new("production", &input), &case, |b, case| {
            b.iter(|| black_box(case).production())
        });
        group.bench_with_input(BenchmarkId::new("oracle", &input), &case, |b, case| {
            b.iter(|| black_box(case).oracle())
        });
    }
    group.finish();
}

fn edges_connected_to(c: &mut Criterion) {
    let mut group = c.benchmark_group("graph/edges_connected_to");
    for stored_edges in [1_000, 10_000] {
        let case = ConnectedEdgesCase::forest(stored_edges, SEED);
        assert_eq!(case.production(), stored_edges, "the whole forest");
        assert_eq!(case.oracle(), stored_edges, "the whole forest");
        let input = format!("stored={stored_edges}");
        group.bench_with_input(BenchmarkId::new("production", &input), &case, |b, case| {
            b.iter(|| black_box(case).production())
        });
        group.bench_with_input(BenchmarkId::new("oracle", &input), &case, |b, case| {
            b.iter(|| black_box(case).oracle())
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    validate,
    expand,
    duplicate_paths,
    edges_connected_to
);
criterion_main!(benches);
