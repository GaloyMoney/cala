# Verification of `cala-money`

`cala-money` carries contracts for the [Creusot](https://github.com/creusot-rs/creusot)
verifier (v0.15.0). They prove the money arithmetic correct for **all inputs**:
every result is exact, or a rejection says exactly when and why it is not.
This file is the guide to what is proved, what is trusted, and how to run it.
It follows the conventions of `errlanes/VERIFICATION.md` (errlanes 0.24.2).

Nothing here affects a normal build. `cfg(creusot)` is set only by
`cargo creusot`; without it every contract attribute disappears and
`creusot-std` (LGPL-2.1-or-later) is not compiled or linked.

## The specification model

Every value has a logic function `value38`: its value multiplied by `10^38`,
which is always a whole number (`units * 10^(38 - exponent)`, negated for a
negative signed value). Every contract that relates two values, of the same or
different types, is an equality or inequality of `value38`. Equality and order
of `Decimal`, `SignedDecimal` and the amount types are proved to agree with it,
so `1.0 == 1`.

The integer core (`raw.rs`) is stated over `pow10_spec(k) = 10^k`,
`ceil_div`, `round_half` and `round_div` (`spec.rs`).

## Proved and assumed

**No contract is assumed.** Every item that carries a contract is proved, and
every `#[trusted]` item carries none. `tests/creusot_trust.rs` enforces this in
the normal test suite: it fails if a `#[trusted]` item, or a `#[trusted]`
module, carries an `ensures` or `requires`.

Trusted items, all without contracts:

| Item | Why |
|---|---|
| `Decimal::ZERO`, `SignedDecimal::ZERO`, `Amount::ZERO`, `Amount::EXPONENT`, `SignedAmount::ZERO`, the compile-time bounds check `Precision::VALID` | Creusot cannot expose a constant built from private fields. Each has a contract-carrying function that proofs use instead (`zero()`, `exponent()`). |
| `CurrencyCode`: `as_str`, `code`, the table lookup behind `FromStr` and `TryFrom`, `Display`, `Debug` | They match on or return string literals, which have no Creusot specification. Tests cover them instead: every code in `CurrencyCode::ALL` round-trips through its text, and empty, lower-case, padded, too-long and unknown codes are rejected. `minor_exponent` is not trusted. Equality of `CurrencyCode` is not trusted either. Its deep model is the `u8` discriminant of the enum generated from `currency_table.rs`, and `eq` compares discriminants, proved against that model. Creusot's derived `PartialEq` was tried first: it matches every pair of the 203 variants and did not verify in an hour. Distinct variants have distinct discriminants, so "deep models differ" still means "currencies differ" in every contract that mentions a currency. |
| `Display` and `FromStr` for `Decimal` / `SignedDecimal`, and the formatting helper | Formatting and `str` handling have no Creusot specification. The byte parser they call (`text::parse_decimal`) is **not** trusted: it has no contract, but Creusot checks it for panics and overflow. |
| `literal::parse_literal`, the `const fn` parser behind `dec!` and `sdec!` | String content has no specification. It is a `const fn` written with slice patterns and was not put through Creusot, so unlike `text::parse_decimal` it is not checked for panics; it has no arithmetic operator and no indexing. A unit test compares it with `text::parse_decimal` on valid and invalid inputs. Its callers check the exponent themselves, so the `Decimal` invariant does not rest on it. |
| `format.rs`: `FormatMoney` and its helpers; `format_table.rs`: the symbol, symbol position and region of each currency | Text and data only; no arithmetic. The table is generated from the currency definitions of `rusty-money` 0.5.1, so the text is what lana-bank produced with that crate; unit tests pin lana-bank's own expected strings. One difference: digits are grouped all the way, where `rusty-money` stops after three separators. |

Not part of the Creusot run at all (behind cargo features or `cfg(test)`, which
`cargo creusot` does not enable): `serde_impls.rs` and `serde_calc.rs`
(`serde`), `schema.rs` and `schema_calc.rs` (`json-schema`), `pg.rs` and
`pg_units.rs` (`sqlx`), `pg_json.rs` (`sqlx` with `serde`). They are covered
by unit tests and by database integration tests: `pg.rs` (`NUMERIC`) in
`cala-ledger/tests/money_numeric.rs`, and the `BIGINT`, currency text and
`JSONB` adapters in `cala-ledger/tests/money_units.rs`.

Also outside the run, under `cfg(not(creusot))`: `std_traits.rs` and the
derived `PartialEq`, `Eq` and `Hash` of `Rounding`, `DayCount`,
`RoundingSpec` and the currency markers. `std_traits.rs` holds `Default`,
`Hash` and `Display` for the value types, and equality, order and hash for
`Ratio`, `Share`, `Rate`, `AnyRate`, `AnnualRate` and `NonZeroAmount`. These
have no contract. The comparisons call the proved functions
(`Ratio::cmp_ratio`, `Rate::cmp_rate`), so two ratios are equal exactly when
their cross products are. `Hash` agrees with `==`: a decimal hashes its
normal form and a ratio its fraction in lowest terms (by a greatest common
divisor that is not proved; unit tests check equal values hash alike).

In a normal build, `CurrencyCode` uses the standard `PartialEq`, `Ord` and
`Hash` derives, and the currency markers derive `Clone`, `Copy`, `Debug`,
`PartialEq`, `Eq`, `PartialOrd`, `Ord` and `Hash`. Under Creusot `PartialEq`
of `CurrencyCode` is written by hand and proved; `Ord` and `Hash` do not
exist there because no proof uses them. `StaticCurrency` and `Currency`
require `Eq + Hash + Debug + Send + Sync` through `CurrencyBounds`, which
under Creusot requires nothing.

## What is proved

Status of every property in handoff section 11. "Proved" means Creusot proves
the contract for all inputs; certificates are in `why3find.proofs/`.

| Id | Property | Status |
|---|---|---|
| R1–R6 | `pow10`, `checked_add`, `checked_sub`, `widen`, `narrow`, `narrow_exact`, `mul_wide`, `div_wide`, `mul_div` (`TowardZero`, `AwayFromZero`) | proved |
| R7 | `strip_zeros` | proved |
| R8 | `cmp_scaled` | proved |
| R9 | `mul_div` with `HalfAwayFromZero`: `floor((2·v·n + d) / 2d)` | proved |
| R10 | Split conservation on `mul_div` (`split_conserves`) | proved |
| S1 | `Decimal` / `SignedDecimal` type invariants (`exponent <= 38`; zero never negative) after every operation | proved |
| S2–S4 | `Decimal` add, sub, mul | proved (mul one-directional, as specified) |
| S5 | `normalize` | proved |
| S6 | `rescale`, `rescale_exact` | proved |
| S7 | `Decimal` ordering and equality agree with `value38` | proved |
| S8–S11 | The same for `SignedDecimal`, plus `neg` | proved |
| S12 | The four laws: commutativity, `(a + b) - b == a`, `normalize` idempotent and value-preserving, `rescale_exact` round trip | proved (`law_*` functions) |
| A1 | `Amount` add and sub | proved |
| A2 | Every generated `WidenInto` impl (91 unsigned, 91 signed) | proved |
| A3 | Every generated `NarrowInto` impl (78 unsigned, 78 signed; `narrow_into`, `narrow_exact`, `split`) | proved |
| A4 | `mul_ratio` and its split conservation (`law_mul_ratio_split`) | proved |
| A5 | `SignedAmount` operations | proved |
| A6 | `DecimalAmount::try_new`, `to_exact`, `round_to` (and the signed versions) | proved |
| A7 | `DecimalAmount<C>` and `SignedDecimalAmount<C>` arithmetic for every `Currency`, static or runtime (`AnyAmount`), including "mismatch exactly when currencies differ" | proved |
| A8 | Conversions between the three levels, and between a static and a runtime currency, preserve `value38` | proved |
| A9 | Both `Currency` implementations (`CurrencyCode` and every `StaticCurrency`) meet the trait's contracts | proved |
| A10 | Each operation returns only the rejections its return type names, and each named rejection exactly when its condition holds (see "Rejection types") | proved |

### Calculations

Added for lana-bank (`handoff-cala-amendment-2.md`). `round(n / d)` below is
`round_div(n, d, rounding)`: the floor, the ceiling, or the nearest integer
with halves up, of the exact quotient. Every result is rounded once.

| Id | Function | Contract | Status |
|---|---|---|---|
| C1 | `raw::div_up(v, k, d)` | `round(v * 10^k / d)` for `k <= 76`; `None` exactly when it does not fit. For `k > 38` the division is done in two steps | proved |
| C2 | `raw::div_down(v, d, k)` | `round(v / (d * 10^k))`; never fails for `d != 0`, `k <= 38`, including when `d * 10^k` is above 128 bits | proved |
| C3 | `raw::mul_down_wide(a, b, j)` | when it returns, `round(a * b / 10^(38 + j))` | proved |
| C4 | `raw::cmp_products(a, b, c, d)` | the order of `a * b` against `c * d` on the full 256-bit products | proved |
| C5 | `Decimal::checked_div`, `SignedDecimal::checked_div` | units are `round(self * 10^exponent / other)`. `PrecisionTooFine` exactly for `exponent > 38`, `DivisionByZero` exactly for a zero divisor, `Overflow` exactly when the units do not fit | proved |
| C6 | `Decimal::mul_round`, `SignedDecimal::mul_round` | units are `round(self * other * 10^exponent)`. `Overflow` exactly when they do not fit. `PrecisionTooFine` only for `exponent > 38` or when more than 38 digits are rounded away (one-directional) | proved |
| C7 | `Decimal::mul_ratio` | units are `round(self * num * 10^exponent / den)`. `Overflow` when they do not fit, or when `num` or `den` cannot be scaled to the exponent; both conditions are stated | proved |
| C8 | `Decimal::to_integer` | `round(units / 10^exponent)`; cannot fail | proved |
| C9 | `RoundingSpec` | `exponent <= 38` (type invariant) | proved |
| C10 | `DecimalAmount`: `from_units`, `units_at`, `mul_round`, `checked_div`, `mul_ratio` | as C5 to C7 at the exponent and rounding of the spec, keeping the currency. `checked_div` cannot return `PrecisionTooFine` | proved |
| C10s | `SignedDecimal::mul_ratio`; `SignedDecimalAmount`: `mul_round`, `checked_div`, `mul_ratio` | as C6, C7 and C10 on the magnitude; the result is negative exactly when the signs call for it and the rounded magnitude is not zero | proved |
| C11 | `Ratio`, `Share` | `den != 0`; a share has `num <= den` (type invariants). `try_new`, `from_decimal`, `from_percent`, `inverse`, `complement` are exact | proved |
| C12 | `Ratio::cmp_fraction`, `cmp_amounts` | the order of `a * den` against `num * b`, with no division, rounding or overflow | proved |
| C13 | `Amount::split_share` | `part == round(self * num / den)` and `part + rest == self`, for every rounding; cannot fail | proved |
| C14 | `Amount::allocate` | one part per weight; the parts sum to `self`; part `i` is `floor(self * C(i+1) / W) - floor(self * C(i) / W)`, and is `floor(self * w / W)` or one more. `Overflow` exactly when the weights sum above 128 bits, `DivisionByZero` exactly when they sum to zero | proved |
| C15 | `Rate`: `try_new`, `from_price`, `inverse` | exact. `base_units != 0` (type invariant) | proved |
| C16 | `Rate::convert` | `round(amount * quote_units / base_units)`; `Overflow` exactly when it does not fit | proved |
| C17 | `law_rate_round_trip` | converting toward zero and back toward zero never returns more than the start | proved |
| C18 | `Rate::cmp_cover` | the order of `collateral * quote_units * limit.den` against `limit.num * base_units * debt`. `Overflow` exactly when `collateral * quote_units` or `base_units * debt` is above 128 bits | proved |
| C19 | `Rate::price` | the price as a decimal, as C5 | proved |
| C20 | `AnyRate`: `try_new`, `from_price`, `from_ratio`, `inverse`, `convert` | `try_new` is exact (`num * base == den * quote`). `convert` is C10's `mul_ratio`; `CurrencyMismatch` exactly when the amount is not in the base currency | proved |
| C21 | `AnnualRate::from_percent` | exact; `units <= u64::MAX` and `scale * 366` fits (type invariant) | proved |
| C22 | `Amount::simple_interest` | `round(principal * (units * days) / (scale * days_in_year))`; `Overflow` exactly when it does not fit | proved |
| C23 | `Amount::interest_due` | `due + posted` is the rounded interest; `Negative` exactly when the interest is below `posted` | proved |
| C24 | `law_interest_zero`, `law_interest_grows_with_days` | no days or no rate give no interest; more days never give less | proved |
| C25 | `DecimalAmount::simple_interest` | as C22 at the exponent and rounding of a spec | proved |
| C26 | `NonZeroAmount` | `units != 0` (type invariant); `new` is `None` exactly for zero | proved |

Not proved, and without contracts: the literal parser behind `dec!` and
`sdec!` (trusted, as string content cannot be specified; unit tests compare it
with `FromStr`), `format.rs` (text, no arithmetic), and the adapters
`serde_calc.rs`, `schema_calc.rs`, `pg_units.rs` and `pg_json.rs`, which are
behind cargo features like the existing ones. `DecimalAmount::from_minor_units`
and `minor_units` are proved free of panics; their contracts do not name the
minor exponent. `from_units` and `units_at`, which they call, state it in full.

### One amount type for every currency

Added after the gap analysis
(`handoff-cala-money-lana-adoption-gap-analysis.md`, section 8).
`Amount<C, SUB>` and `SignedAmount<C, SUB>` take any `C: Currency`: a static
marker, or `AnyCurrency` for a currency carried at run time. An amount now
stores its currency (a zero-sized value for a marker), and its deep model is
the pair of its units and its currency code. Functions that need the exponent
as a constant of the type (`from_units`, `exponent`, `WidenInto`,
`NarrowInto`, `Rate`, `interest_due`, `Ord`) remain for static currencies
only, with their contracts unchanged.

| Id | Function | Contract | Status |
|---|---|---|---|
| G1 | `Currency::minor_exponent` | the table row for a `CurrencyCode` (`table_exponent_log`, the table itself as a logic function), `MINOR_EXPONENT` capped at 26 for a marker; at most 26 | proved |
| G2 | `Amount::of`, `zero_of`, `currency`, `currency_instance`, `unit_exponent`, `to_decimal` | as named; `unit_exponent` is the minor exponent plus `SUB` (capped at 12) and at most 38; `to_decimal` keeps the units at that exponent | proved |
| G3 | `Amount::checked_add`, `checked_sub` | the sum or difference in the same currency. `CurrencyMismatch` exactly when the codes differ, `Overflow` or `Negative` exactly when they are equal and the result does not fit or is below zero | proved |
| G4 | `Amount::signed_diff` | `self - other` as a signed amount; cannot overflow; `CurrencyMismatch` exactly when the codes differ | proved |
| G5 | `Amount::try_cmp`; `PartialEq` | the order of the units when the codes are equal, `CurrencyMismatch` exactly when they differ; equal exactly when units and codes are equal | proved |
| G6 | `Amount::to_any`, `try_from_any`, `to_i64` | the same units with the code as a value, and back; `to_i64` is `Overflow` exactly above `i64::MAX` | proved |
| G7 | `SignedAmount`: `of`, `checked_add`, `checked_sub`, `neg`, `abs`, `magnitude`, `try_cmp`, `to_decimal`, `to_any`, `try_from_any`, `to_i64`, `PartialEq` | as G2 to G6 on the signed units; zero is never negative | proved |
| G8 | `Amount::split_share`, `SignedAmount::split_share` | as C13, keeping the currency. Signed: the magnitude of the part is rounded, both parts have the sign of the whole or are zero, and they add back to it | proved |
| G9 | `Amount::allocate`, `mul_ratio`, `simple_interest`; `NonZeroAmount` | as C14, A4, C22 and C26, for every currency; each result is in the currency of the amount | proved |
| G10 | `DecimalAmount`, `SignedDecimalAmount`: `PartialEq` | one implementation for every currency: equal exactly when the values and the codes are equal. The deep model is the pair for every currency (it was the value alone for a static one) | proved |
| G11 | `Ratio::cmp_ratio`, `checked_mul`, `checked_add`, `from_integer` | the order of the cross products; the product and the sum over the product of the denominators, exact and not reduced; `Overflow` exactly when a product or the sum does not fit | proved |
| G12 | `Rate::try_from_units`, `cmp_rate`, `checked_mul_ratio` | the order of the cross products; `quote_units * num` over `base_units * den`, `Overflow` exactly when one does not fit | proved |
| G13 | `Rate::to_any`, `AnyRate::try_into_static` | the same rate between values and between units, exact: `num = quote_units * 10^be`, `den = base_units * 10^qe`, and back. `CurrencyMismatch` exactly when a currency is not that of the type, `Overflow` exactly when a product does not fit | proved |
| G14 | `AnyRate::checked_mul_ratio`, `partial_cmp_same_pair` | as G11; `None` exactly when the base or the quote differs | proved |
| G15 | `AnyRate::convert_units` | `round(amount * num * 10^qe / (den * 10^be))` in the quote currency. `CurrencyMismatch` exactly when the amount is not in the base currency, `Overflow` exactly when `num * 10^qe`, `den * 10^be` or the result does not fit | proved |
| G16 | `InterestAccrual::new`, `add` | the numerator grows by exactly `balance * rate.units * days * 10^(exponent - rate.exponent)`. `CurrencyMismatch`, `PrecisionTooFine` (the rate has more decimal places than the accrual takes) and `Overflow` (the numerator does not fit) each exactly in its case | proved |
| G17 | `InterestAccrual::total` | `round(numerator / (10^(exponent + 2) * days_in_year))`; cannot fail | proved |
| G19 | `try_min`, `try_max` on `Amount`, `SignedAmount`, `DecimalAmount`, `SignedDecimalAmount` | one of the two values, `<=` (`>=`) both, in the currency of `self`; `CurrencyMismatch` exactly when the codes differ | proved |
| G20 | `Amount::saturating_sub`, `DecimalAmount::saturating_sub` | `self - other` when `self >= other`, zero otherwise; `CurrencyMismatch` exactly when the codes differ; never `Negative`. The decimal form keeps `checked_sub`'s `Overflow` when lining up the exponents does not fit | proved |
| G21 | `TryFrom<Ratio> for Share` | the same numerator and denominator; the rejections of `Share::try_new` | proved |
| G22 | `Ratio::to_decimal` | the units are `round(num * 10^e / den)` at the exponent `e` of the result, and for every larger exponent up to 38 the rounded units do not fit. Cannot fail. The result is not normalised | proved |
| G23 | `Ratio::reduced` | the value is unchanged (`result.num * den == num * result.den`) and neither integer grows. That the result is in lowest terms is tested, not proved: `raw::gcd` has no contract beyond a non-zero result, and `reduced` checks each division with `raw::div_exact` | proved |
| G18 | `Decimal::to_u64`, `to_u32`, `SignedDecimal::to_i64` | the value rounded to a whole number; `Overflow` exactly when it is above the maximum of the type (for `to_i64`, when the rounded magnitude is above `i64::MAX`) | proved |

`Decimal::ONE`, `TEN` and `ONE_HUNDRED`, and `SignedDecimal::ONE` and
`ONE_HUNDRED`, are constants without contracts, as `ZERO` is.

### Conversions written left to right

Added after the lana-bank migration review
(`handoff-cala-money-ergonomics-from-lana-review.md`). Each is one call over a
proved function, so a conversion needs no private helper, turbofish or sign
handling at the call site.

| Id | Function | Contract | Status |
|---|---|---|---|
| E1 | `Decimal::in_currency`, `SignedDecimal::in_currency` | as `DecimalAmount::new` / `SignedDecimalAmount::new`: the value and the currency given | proved |
| E2 | `DecimalAmount::to_minor`, `SignedDecimalAmount::to_minor` | for every currency, static or runtime: the same value (`scaled38 == value38`) in whole minor units, in the same currency. `Overflow` and `Inexact` exactly as A6's `to_exact` at the minor exponent (`amount_exponent_log::<C, 0>`); signed on the magnitude | proved |
| E3 | `DecimalAmount::to_minor_rounded`, `SignedDecimalAmount::to_minor_rounded` | as A6's `round_to` at the minor exponent, for every currency; signed rounds the magnitude, and zero is never negative | proved |
| E4 | `Amount::from_u64`, `from_u32`, `of_u64`, `of_u32` | `const fn`s; the units are the integer given (and the currency, for `of_*`) | proved |

What an accrual proves and what it leaves to the caller: each `add` is exact
and `total` rounds once, so the result is
`round(sum(balance_i * rate_i * days_i) / (100 * year))` for the periods
added. That the caller adds the right periods is not something the type can
know.

Totals: 2132 certificate files for `cala-money` (2359 with `cala-core`), equal
to the number of theories: 257 came with the calculations and 413 with the one
amount type for every currency. A clean run of the earlier 1426 (certificates, `verif/`,
`.why3find/` and `target/creusot/` deleted) took 4 min 15 s on an Apple M-series
laptop under load; with the why3find cache, a run takes about 30 s to 1 min 30 s.

### Rejection types

Each way to fail is a unit type (`Overflow`, `Negative`, `Inexact`,
`DivisionByZero`, `PrecisionTooFine`, `CurrencyMismatch`). An operation that
can fail in one way returns that type; one that can fail in several returns an
enum of exactly those cases. The return type therefore states which failures
are possible, and the contract states when each happens.

| Returns | Operations |
|---|---|
| `Overflow` | `Decimal::checked_add`; `SignedDecimal::checked_add`, `checked_sub`; `widen_into`; `round_to` |
| `Negative` | unsigned from signed (`TryFrom`) |
| `Inexact` | `narrow_exact` |
| `PrecisionTooFine` | `Decimal::new`, `SignedDecimal::new` |
| `CurrencyMismatch` | `Currency::from_code`, `try_new`, `try_into_static` |
| `SubRejection` (Negative, Overflow) | `Decimal::checked_sub` |
| `MulRejection` (PrecisionTooFine, Overflow) | `checked_mul` |
| `RescaleRejection` (PrecisionTooFine, Overflow) | `rescale` |
| `RescaleExactRejection` (PrecisionTooFine, Overflow, Inexact) | `rescale_exact` |
| `ExactRejection` (Overflow, Inexact) | `to_exact` |
| `RatioRejection` (DivisionByZero, Overflow) | `mul_ratio` |
| `AmountRejection` (CurrencyMismatch, Overflow) | `DecimalAmount::checked_add`; `SignedDecimalAmount::checked_add`, `checked_sub` |
| `AmountSubRejection` (CurrencyMismatch, Negative, Overflow) | `DecimalAmount::checked_sub` |
| `DivRejection` (DivisionByZero, PrecisionTooFine, Overflow) | `Decimal::checked_div`, `SignedDecimal::checked_div` |
| `MulRejection` (also) | `mul_round`, `Decimal::mul_ratio`, `DecimalAmount::mul_round` |
| `RatioRejection` (also) | `DecimalAmount::checked_div`, `AnyRate::try_new` |
| `Overflow` (also) | `Rate::convert`, `Rate::from_price`, `Rate::cmp_cover`, `simple_interest`, `DecimalAmount::mul_ratio` |
| `DivisionByZero` | `Ratio::try_new`, `Ratio::inverse`, `Rate::try_new`, `Rate::inverse`, `AnyRate::inverse` |
| `PrecisionTooFine` (also) | `Ratio::from_percent`, `RoundingSpec::try_new`, `DecimalAmount::from_units` |
| `ShareRejection` (DivisionByZero, AboveWhole) | `Share::try_new` |
| `PercentShareRejection` (PrecisionTooFine, AboveWhole) | `Share::from_percent` |
| `AllocateRejection` (Overflow, DivisionByZero) | `Amount::allocate` |
| `AnnualRateRejection` (PrecisionTooFine, Overflow) | `AnnualRate::from_percent` |
| `InterestDueRejection` (Overflow, Negative) | `Amount::interest_due` |
| `AmountRejection` (also) | `AnyRate::convert`, `convert_units`, `try_into_static`; `Amount::checked_add`; `SignedAmount::checked_add`, `checked_sub` |
| `UnitSubRejection` (CurrencyMismatch, Negative) | `Amount::checked_sub` |
| `AccrualRejection` (CurrencyMismatch, PrecisionTooFine, Overflow) | `InterestAccrual::add` |
| `CurrencyMismatch` (also) | `Amount::signed_diff`, `try_from_any` |
| `Overflow` (also) | `Ratio::checked_mul`, `checked_add`; `Rate::checked_mul_ratio`, `to_any`; `AnyRate::checked_mul_ratio`; `to_i64`, `to_u64`, `to_u32` |
| `PrecisionTooFine` (also) | `InterestAccrual::new` |
| `RescaleRejection` (also) | `Rate::price` |
| `RescaleExactRejection` (also) | `DecimalAmount::units_at`, `minor_units` |

Where a function calls one with a wider rejection type and a case cannot
happen there (`SignedDecimal::checked_add` subtracts the smaller magnitude
from the larger, so `Negative` is impossible), the arm still returns a value
and the function's contract is proved for it: Creusot shows the arm is
unreachable.

The derives generate the `Rejection` impls, the conversions from a case into
each enum and the lifts between enums (`#[rejection(creusot)]`); their
contracts are proved here too.

### Notes on the proofs

- **Unit exponent of an amount.** Creusot cannot see the value of
  `C::MINOR_EXPONENT` for a generic currency, and `SUB` is any `u8`, yet the
  conversions to `Decimal` need `MINOR_EXPONENT + SUB <= 38`. The unit exponent
  is therefore computed as `min(MINOR_EXPONENT, 26) + min(SUB, 12)`, provably at
  most 38. Every constructor of `Amount` and `SignedAmount` evaluates a
  compile-time assertion that `MINOR_EXPONENT <= 26` and `SUB <= 12`
  (`define_currency!` checks the first as well), so in a built program the caps
  never change an exponent.
- **Overflow conditions.** `Decimal::checked_add` and `checked_sub` widen the
  coarser operand to the finer exponent; `Overflow` is exactly "the widened
  operand or the result does not fit". A difference that would fit at the finer
  exponent but whose coarser operand does not is reported as `Overflow`, as the
  handoff's contract states.
- **Proof-only functions** (`raw::add_sub_round_trip`,
  `raw::widen_narrow_round_trip`, `raw::split_conserves`, `decimal::law_*`,
  `amount::law_mul_ratio_split`) are compiled only under `cfg(creusot)` and in
  tests.
- **Prover configuration.** `why3find.json` uses Alt-Ergo, Z3, CVC5 and CVC4
  (the spike's configuration); Alt-Ergo alone does not close the bit-vector and
  nonlinear goals. `make creusot-prove` searches with a 5 s budget per goal.

## Toolchain gates (milestone 0)

| Gate | Result |
|---|---|
| 1. A loop invariant, `variant`, `proof_assert!` and `snapshot!` written under `cfg(creusot)`-only dependencies | **Variant 1 worked**: the attributes as written (`#[cfg_attr(creusot, invariant(..))]`, `#[cfg_attr(creusot, variant(..))]` on the loop), with the enclosing function carrying `#[cfg_attr(creusot, ensures(..))]`. The `feature(stmt_expr_attributes, proc_macro_hygiene)` variant was not needed. `proof_assert!` is a local no-op macro in normal builds; a `let` that holds a `snapshot!` carries `#[cfg(creusot)]`. Making the invariant false, and making the `proof_assert!` false, each made the proof fail. Build, test, clippy `--all-features -D warnings` and `fmt --check` passed on stable. |
| 2. No Creusot in a normal build | `cargo tree -p cala-money -e all --prefix none \| grep -i creusot` prints nothing (positive control: the same tree lists `errlanes`). |
| 3. One rejection, proved | A `checked_add(u128, u128)` returning a derived rejection, with a contract naming `Overflow`, verified with `#[rejection(creusot)]` and no `#[trusted]` module. |

Gate detail: the loop's `variant` import is reported unused by rustc (the
enclosing contract consumes the attribute by name), yet the build fails without
it, so a glob import of `creusot_std::macros` is used.

## Mutation checks

A passing proof is not evidence that a contract means anything. Each mutation
below was applied, `make creusot-prove` run, the failures recorded, and the
change reverted. X1 ran alone, X2–X8 together (they touch distinct functions,
and a caller is checked against its callee's contract, not its body, so each
failure is attributable), and X9 alone.

| | Mutation | Expected to fail | Failed |
|---|---|---|---|
| X1 | `raw::checked_add` returns `a` | `checked_add` and its callers | `raw::checked_add` only. Its callers still prove: Creusot checks them against `checked_add`'s contract, not its body, so a body mutation is caught exactly at the mutated function. |
| X1b | (added) remove the contract of `raw::checked_add` | its callers | `Decimal::checked_add`, `Amount::checked_add`, `SignedAmount::checked_add`, `raw::mul_div`, `raw::add_sub_round_trip`, `law_mul_ratio_split` |
| X2 | `Decimal::checked_add` widens the finer operand instead of the coarser | `Decimal::checked_add` | `decimal::align`, the helper that does the widening for `checked_add` |
| X3 | `cmp_scaled` returns `Greater` when widening overflows for the finer operand | `cmp_scaled` | `cmp_scaled` |
| X4 | `strip_zeros` stops one iteration early (`while e > 1`) | `strip_zeros` | `strip_zeros` |
| X5 | the widen macro uses `$to - $from + 1` | every `WidenInto` impl | all 91 `WidenInto` impls for `Amount` and all 91 for `SignedAmount` |
| X6 | `to_exact` ignores the remainder (rounds toward zero instead) | `to_exact` | `DecimalAmount::to_exact` |
| X7 | `DecimalAmount::checked_add` skips the currency check (re-run on the generic type) | `DecimalAmount::checked_add` | `DecimalAmount::checked_add` |
| X8 | `SignedDecimal::checked_add` drops the sign of the second operand | `SignedDecimal::checked_add` | `SignedDecimal::checked_add` |
| X9 | `ensures(false)` on `raw::pow10`, `Decimal::normalize` and `AnyAmount::checked_sub` (now `DecimalAmount::checked_sub`) | all three | all three |

X7 and X8 were re-run after the rejection types were split, with three
mutations of the new return types (X8, X10 and X11 together, X7 alone):

| | Mutation | Failed |
|---|---|---|
| X7 | `DecimalAmount::checked_add` skips the currency check | `DecimalAmount::checked_add` |
| X8 | `SignedDecimal::checked_add` compares the first operand's sign with itself | `SignedDecimal::checked_add` |
| X10 | `Decimal::checked_sub` returns `Overflow` where it should return `Negative` | `Decimal::checked_sub` |
| X11 | `DecimalAmount::to_exact` reports an inexact value as `Overflow` | `DecimalAmount::to_exact` |

The calculations were checked the same way, with the fifteen mutations below
applied together. They touch fifteen distinct functions, and exactly those
fifteen proofs failed:

| | Mutation | Failed |
|---|---|---|
| X12 | `div_down`: the half test is `value > half` | `raw::div_down` |
| X13 | `div_up`: the second step always rounds toward zero | `raw::div_up` |
| X14 | `mul_down_wide`: rounding up ignores the low remainder | `raw::mul_down_wide` |
| X15 | `cmp_products`: the low halves are compared the wrong way round | `raw::cmp_products` |
| X16 | `checked_div`: dividend and divisor swapped in the scale-up case | `decimal::div_units` |
| X17 | `mul_round`: multiplies `a * a` | `decimal::mul_units` |
| X18 | `split_share`: always rounds the part toward zero | `Amount::split_share` |
| X19 | `Share::try_new`: rejects the whole (`num >= den`) | `Share::try_new` |
| X20 | `allocate`: a part is the running share, not its increase | `Amount::allocate` |
| X21 | `Rate::convert`: the two unit counts swapped | `Rate::convert` |
| X22 | `Rate::cmp_cover`: the debt is scaled by `quote_units` | `Rate::cmp_cover` |
| X23 | `AnyRate::convert`: checks the amount against the quote currency | `AnyRate::convert` |
| X24 | `DayCount::Actual360` has 365 days | `DayCount::days_in_year` |
| X25 | `interest_due`: ignores what was posted | `Amount::interest_due` |
| X26 | `NonZeroAmount::new`: rejects one instead of zero | `NonZeroAmount::new` |

A third batch, for the one amount type and the rate arithmetic: twelve bugs
applied together, one in each of twelve functions. Exactly these twelve
proofs failed, each at the mutated function, and nothing else.

| Id | Mutation | Failed |
|---|---|---|
| X27 | `signed_diff`: the sign test is reversed | `Amount::signed_diff` |
| X28 | `units_to_i64`: rejects `i64::MAX` itself | `amount::units_to_i64` |
| X29 | `cmp_signed_units`: two negatives compare as two positives | `amount::cmp_signed_units` |
| X30 | `Ratio::cmp_ratio`: compares `num * den` of each side | `Ratio::cmp_ratio` |
| X31 | `Ratio::checked_add`: the left product uses its own denominator | `Ratio::checked_add` |
| X32 | signed `split_share`: the part is never negative | `SignedAmount::split_share` |
| X33 | `Rate::checked_mul_ratio`: the base is multiplied by the numerator | `Rate::checked_mul_ratio` |
| X34 | `AnyRate::convert_units`: the denominator is scaled by the quote exponent | `AnyRate::convert_units` |
| X35 | `AnyRate::try_into_static`: a mismatch needs both currencies to differ | `AnyRate::try_into_static` |
| X36 | `InterestAccrual::add`: the rate is not scaled to the accrual's precision | `InterestAccrual::add` |
| X37 | `InterestAccrual::total`: always rounds toward zero | `InterestAccrual::total` |
| X38 | `Decimal::to_u32`: rejects `u32::MAX` itself | `Decimal::to_u32` |

In the X9 run one generated `WidenInto` impl also timed out; the machine's load
average was above 100 at the time, and an `ensures(false)` on a callee can only
make its callers easier to prove. The committed certificates replay in full.

## errlanes

`cala-money` uses the released errlanes (0.24.2), the same copy the rest of the
workspace reaches through `es-entity`. Its rejections therefore work directly
with `Fail`, `Lift`, `compose` and `#[rejection(delegate)]` in other crates.
Keep the `errlanes` and `es-entity` versions in `Cargo.toml` in step, or the
lockfile will hold two copies again.

## Running it

```sh
make creusot-prove    # search for proofs, updating why3find.proofs/
make creusot-replay   # check the committed proofs only
nix build .#cala-money-creusot -L   # what CI runs (.github/workflows/creusot.yml)
```

Both make targets enter `nix develop .#creusot` and run `cargo creusot` on the
packages under `[workspace.metadata.creusot] default-members` (`cala-money`).
`cargo creusot` rewrites `Cargo.lock`; run `git checkout Cargo.lock` before
committing. To see the open goals of a failing function:

```sh
nix develop .#creusot -c cargo creusot --why3find-arg=-X
```

Files at the repository root: `why3find.json` (prover configuration),
`why3find.proofs/` (certificates, committed). `verif/`, `_creusot_erasure/`,
`.why3find/` and `target/creusot/` are generated and ignored.

why3find caches prover results under `.why3find/`, including timeouts and the
prover calibration. On a heavily loaded machine a calibration or a goal can time
out and that result is then reused by every later run. If a run fails on
`can not calibrate prover` or on goals that proved before, delete
`.why3find/<prover>@/` (never `why3find.proofs/`) and run again when the
machine is quieter.

## Limits

- The proofs rest on Creusot, Why3 and the SMT solvers being sound, and on
  Creusot's own specifications of the standard library (`u128` arithmetic,
  `Option`, `Result`, `Ordering`).
- Trusted code (the table above) is not checked for panics or overflow.
- `Cargo.lock` lists `creusot-std` and `creusot-std-proc` because a lockfile
  covers every target; they are never compiled outside `cargo creusot`.
- Nothing outside `cala-money` is proved: the balance check, the snapshot fold
  and the SQL arithmetic in Postgres are not.
