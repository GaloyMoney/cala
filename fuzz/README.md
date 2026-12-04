# Fuzz testing for cala

Coverage-guided fuzzing with [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(libFuzzer). Targets the pure, in-memory attack surface of the library:
CEL expression compilation/evaluation and serde (de)serialization of the
core types that come from API input and the DB.

## Targets

| Target             | What it exercises |
| ------------------ | ----------------- |
| `cel_compile`      | `CelExpression::try_from` on arbitrary strings — the upstream `cel` ANTLR parser, cala's dedicated big-stack compile thread and the compilation cache. |
| `cel_evaluate`     | Compile + evaluate against a production-like context (tx-template `params`, velocity `entry`/`time`, layer/direction constants), plus all `TryFrom<CelResult>` coercions (`bool`, `String`, `Decimal`, `Uuid`, dates, `serde_json::Value`, `Currency`, `Layer`, `DebitOrCredit`). Hits the `date`/`uuid`/`decimal.*`/`format` builtins. |
| `core_types_json`  | `serde_json` round-trips of every core `*Values`/snapshot type (`AccountValues`, `AccountSetValues`, `JournalValues`, `TransactionValues`, `EntryValues`, `BalanceSnapshot`, `EffectiveBalanceSnapshot`, `VelocityControlValues`, `VelocityLimitValues`, `TxTemplateValues`, `ParamDefinition`, `OutboxEventPayload`, `Layer`) and the hand-rolled `Currency` string parser. CEL fields use `#[serde(try_from = "String")]`, so this also drives compilation through the serde path. |
| `param_coerce`     | Builds structurally-arbitrary `CelValue`s from the fuzz input by hand (scalars, nested maps/lists, and lossy-UTF8 strings) and runs `ParamDataType::coerce_value` for all eight types — exercises the `String`→`Uuid`/`Decimal`/`Date` parsers with adversarial values. |
| `balance_math`     | Builds `AccountBalance`s from arbitrary layer totals (incl. decimals near the 128-bit limit) and deserializes `BalanceSnapshot`, then drives the kernel's `BalanceTotals` (`cumulative_dr`/`cumulative_cr`/`try_diff`) and `NetBalances` (`net`/`settled`/`pending`/`encumbrance`/`available`/`exceeds`) through the snapshot and through `AccountBalance::balances`. Validates that overflow is a rejection when a balance is built, never a panic when it is read. |
| `velocity_enforce` | Drives the pure velocity-enforcement logic end to end — `needs_enforcement` → `window_for_enforcement` → `enforce` — against a fuzzed control, entry, balance snapshot, transaction and account. This is where financial limits are actually compared, so it spans CEL evaluation, decimal arithmetic and time-window logic. The input is five JSON documents concatenated with a `0xFF` separator. |
| `effective_balance` | Drives `EffectiveBalanceData::re_calculate_snapshots`/`into_snapshots` — recomputing date-partitioned balances from a fuzzed mix of entries and prior snapshots (input: four JSON docs joined by `0xFF`). Exercises the sort/comparison + decimal-rollup invariants. |
| `ec_rollup_batch` | Drives `EcRollupBatch` (push_tx/push_entry/missing_entry_ids/into_rollup_txns) — the pure accumulator behind the streaming EC-balance rollup. Input: two JSON docs (txns, entries) joined by `0xFF`. |
| `primitives_parse` | `DebitOrCredit`/`Currency` `FromStr` plus serde round-trips of the balance pagination cursors. |

## Running

The nix devshell provides `cargo-fuzz`; only outside it do you need
`cargo install cargo-fuzz`. On macOS / stable Rust use `-s none` (the default
AddressSanitizer build requires a nightly toolchain):

```sh
# fuzz (Ctrl-C to stop). Easiest via the shared runner (handles all targets
# in parallel, SQLX_OFFLINE, etc.):
make fuzz

# or one target at a time:
cargo fuzz run -s none cel_compile
cargo fuzz run -s none core_types_json
# ...
```

`balance_math`, `velocity_enforce`, `effective_balance` and `ec_rollup_batch`
depend on `cala-ledger`, which compiles without a database via the committed
SQLx offline cache but needs `SQLX_OFFLINE=true` in the environment:

```sh
SQLX_OFFLINE=true cargo fuzz run -s none balance_math
SQLX_OFFLINE=true cargo fuzz run -s none velocity_enforce
SQLX_OFFLINE=true cargo fuzz run -s none effective_balance
SQLX_OFFLINE=true cargo fuzz run -s none ec_rollup_batch
```

## Corpus & seeds

`fuzz/corpus/` (the working corpus the fuzzer grows) is **gitignored**; the
Concourse `fuzz` job restores the latest `corpus-v*.tgz` from
`gs://$BUCKET/cala-artifacts/fuzz-corpus/` before each run and stores the
evolved corpus back, so it accumulates across runs.

`fuzz/seeds/<target>/` is **committed** — a curated bootstrap set (one input
per file) that travels with the code. The shared `ci/vendor/tasks/fuzz.sh`
auto-merges it into `fuzz/corpus/<target>/` before every run (additive over the
restored GCS corpus; libFuzzer de-duplicates), so coverage re-bootstraps even
if the stored corpus is pruned and seed changes take effect immediately. This
is important for the structured multi-document targets (`velocity_enforce` =
5 JSON docs, `effective_balance` = 4, `ec_rollup_batch` = 2, joined by `0xFF`),
which gain coverage very slowly from scratch.

Crash artifacts land in `fuzz/artifacts/<target>/`. Reproduce one with:

```sh
cargo fuzz run -s none <target> fuzz/artifacts/<target>/<artifact>
```

For long runs, fork mode keeps going past known crashers (see below) and
uses all cores:

```sh
cargo fuzz run -s none cel_compile -- \
  -fork=8 -ignore_crashes=1 -ignore_ooms=1 -ignore_timeouts=1
```

## Notes

- `overflow-checks` are intentionally off in the fuzz profile, matching
  production release builds (see the comment in `Cargo.toml`).
  `debug-assertions` stay on so assertion-style bugs still fire.
- The `velocity_enforce`, `effective_balance` and `ec_rollup_batch` targets
  call harnesses that live **inside** `cala-ledger` (`cala_ledger::fuzz`, under
  the non-default `fuzz` feature) so they can drive `pub(crate)` logic. The
  fuzz crate enables that feature; **no internal types are made `pub`** — the
  harness entry points are `#[doc(hidden)]` functions that don't exist in a
  default (production) build.

## Bugs found

1. **`cel` parser panic: depth-counter underflow** (fixed upstream in
   `cel` 0.14.2; also defended in cala — `compile_program` converts
   compile-thread panics into parse errors; regression test:
   `parser_panic_surfaces_as_error`).
2. **`cel` parser exponential memory blowup during `Program::compile`**
   (fixed upstream in `cel` 0.14.3 — error-recovery limit; regression
   tests: `error_recovery_oom.rs`).
3. **Panic in `timestamp.format(...)` builtin** (fixed). Invalid chrono
   format specifiers (e.g. `now.format('%Q')`) made `DelayedFormat`'s
   `Display` impl return `fmt::Error` and `.to_string()` panic. Now an
   `ExecutionError` (regression test:
   `invalid_format_on_timestamp_is_error_not_panic`).
4. **Panic coercing bytes to JSON** (fixed). `TryFrom<CelResult> for
   serde_json::Value` ended in `unimplemented!()` for `CelValue::Bytes`
   (e.g. `{'a': b'x'}`). Now a typed `UnsupportedBytes` rejection (regression test:
   `bytes_to_json_is_error_not_panic`).
5. **`BalanceSnapshot` arithmetic overflow panic** (fixed).
   `BalanceSnapshot::available` → `BalanceAmount::rollup` panicked with
   "balance overflow" when layer balances summed past the 128-bit limit of
   `cala_money::SignedDecimal` (previously `rust_decimal`'s `Add` panicked
   past `Decimal::MAX`, ~7.9e28). `BalanceSnapshot` now holds a
   `cala-ledger-kernel` `BalanceTotals`, whose invariant, proved with
   Creusot, says every value an accessor derives fits. Totals that break it
   are rejected where totals are built or changed (`BalanceTotals::try_new`,
   deserialising, `try_apply`, `try_add`, `try_diff`) with an
   `Overflow` rejection, and every read is total (`balance_math` covers it).
6. **`EffectiveBalanceData` index-out-of-bounds panic** (found + fixed).
   `re_calculate_snapshots` indexed `self.updates[0]` to seed the first
   snapshot, panicking when called with no updates and no prior snapshot.
   Added an empty-input early return (regression covered by the
   `effective_balance` target). The deeper `.expect()`/`unreachable!()`
   invariants in the same function remain to be probed by continued fuzzing.
