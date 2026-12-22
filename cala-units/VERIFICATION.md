# Verification of `cala-units`

`cala-units` carries contracts for the [Creusot](https://github.com/creusot-rs/creusot)
verifier (v0.16.0). They prove the arithmetic correct for **all inputs**: every
result is exact, or a rejection says exactly when and why it is not. This file
is the guide to what is proved, what is trusted, and how to run it. It follows
the conventions of `errlanes/VERIFICATION.md` (errlanes 0.24.5).

Nothing here affects a normal build. `cfg(creusot)` is set only by
`cargo creusot`; without it every contract attribute disappears and
`creusot-std` (LGPL-2.1-or-later) is not compiled or linked.

## The layers

The crate is built bottom-up (handoff `handoff-cala-units-v2-number-unit-money-layers.md`):

1. **Numbers** with no unit: [`Rational<S>`] (a fraction of two `u128`) and
   [`FixedPoint<Sc, S>`] (a whole count of `10^-scale`, the scale in the type,
   `AtScale<N>`, or on the instance, `AnyScale`). The sign `S` is `Unsigned` or
   `Signed`, a type parameter.
2. **Quantities**, `Quantity<U, N>`: a number with a unit. Each operation checks
   or computes the unit and delegates to the number.
3. **Money**, `Money<C, N> = Quantity<C, N>` with `C: Currency`; rates are
   `Quantity<Per<Q, B>, Rational>`.

## The specification model

Every fixed-point value has a logic function `value38`: its value multiplied by
`10^38`, which is always a whole number. A value is stored as units at the
exponent `max(0, scale)` (`units_log`, `exponent_log`), so
`value38 = ±units * 10^(38 - exponent)`. A negative scale stores whole units
that are a multiple of `10^-scale` (the type invariant). Every contract that
relates two fixed-point values, of the same or different scales, is an equality
or inequality of `value38`; equality and order are proved to agree with it, so
`1.0 == 1`.

An exact value is `snum / den` (`snum_log`, `den_log`); contracts relate exact
values by cross-multiplication. A rounding from an exact value to a scale is
stated by `rounded_to`: the rounded count is `round_div` of the scaled
numerator, and the value times `10^scale` equals the rounded count plus the
remainder, exactly.

The integer core (`raw.rs`) is stated over `pow10_spec(k) = 10^k`, `ceil_div`,
`round_half`, `round_div` and the 256-bit value `wide(high, low)` (`spec.rs`).

## Proved and assumed

**No contract is assumed.** Every item that carries a contract is proved, and
every `#[trusted]` item carries none. `tests/creusot_trust.rs` enforces this in
the normal test suite.

Trusted items, all without contracts:

| Item | Why |
|---|---|
| `FixedPoint::ZERO`, `FixedPoint::ONE`, `FixedPoint::ONE_HUNDRED`, `AtScale::STATIC`, the compile-time checks `AtScale::VALID` and `NonNegativeScale::VALID` | Creusot cannot expose a constant built from private fields or a `const fn`. Each constant has a contract-carrying function that proofs use instead (`zero()`, `scale()`). |
| `SubUnitScale::FITS_EVERY_CURRENCY` (the compile-time check that a sub-unit offset used for every currency is at most 12) | As `AtScale::VALID`. `SubUnitScale::of_minor_scale` is total and proved for a minor scale in `0..=26`: its contract is conditional on `X <= 12`, which the build-time check guarantees and the proofs cannot see (the pattern of `NumericUnit::per_one`). |
| `PerOne::VALID` (the compile-time check that a numeric unit is not zero per one) and `NumericUnit::PER_ONE` | As `AtScale::VALID`: a constant Creusot cannot expose. Proofs use `NumericUnit::per_one()` instead, proved to return `per_one_log()`, which is at least 1 (it clamps a zero that `VALID` already refuses at build time). |
| `FixedPoint::parse_literal`, `FixedPoint::literal_or_zero` (the `const fn`s behind `dec!` and `sdec!`) and `literal::parse_literal` | String content has no specification. A unit test compares the literal parser with `text::parse_decimal` on valid and invalid inputs. |
| `CurrencyCode`: `as_str`, `kind`, the table lookup behind `FromStr` and `TryFrom`, `Display`, `Debug` | They match on or return string literals. Tests cover every code in the table. `minor_scale` and equality of `CurrencyCode` are proved (equality against the `u8` discriminant). |
| `Display` and `FromStr` for `FixedPoint`, `text::parse_floating` | Formatting and `str` handling have no Creusot specification. The byte parser they call (`text::parse_decimal`) is **not** trusted: it is proved (T1). |
| `format.rs` and `format_table.rs` | Text and data only. Unit tests pin the expected reference strings. |

Translated without a contract of their own. Creusot still checks each for
panics and overflow; nothing about them is assumed. The list is the
generated `verif/cala_units_rlib/` tree (one `.coma` file per function),
filtered to the files whose function states no postcondition; it includes
what the macros generate (`int.rs`, `define_currency!`, the `Calc` and `ops`
macros, `calc_error_from!`, the `errlanes` derives), and every other
macro-generated function carries a contract.

| Item | Why there is no contract |
|---|---|
| `From<…Code> for &'static str`, 27 impls from the `errlanes::Rejection` derive: the stable code of each rejection | String content has no specification, as for `CurrencyCode::as_str`. The strings are the `code = …` literals in `error.rs`. |
| Derived `Clone` (61 impls, on `Copy` types), `Debug` (92) and `Eq` (16 `assert_fields_are_eq`), and `Default` on the zero-sized markers `AtScale`, `Signed` and `Unsigned` | Derive output. `Debug` writes text and a zero-sized marker has one value. |
| `Debug` for `Rounding` | The nightly compiler generates a string table that Creusot cannot verify. For proof builds, `text.rs` writes each variant name explicitly. |
| `raw::POWERS_OF_TEN` | Data. `raw::pow10` reads it and is proved to return `10^k`, which checks every entry. |
| The logic functions `gcd_log`, `pow10_spec`, `pow2`, `total_weight`, `sum_units`, `digits_value` and `days_before_month_log` | Definitions. The only goal is that they terminate (`variant`). |

The remaining files without a postcondition of their own (341 `__refines`)
are not functions: each checks that a trait impl's contract implies the
trait's.

Not part of the Creusot run (behind cargo features or `cfg(test)`):
`serde_impls.rs`, `serde_calc.rs` (`serde`), `graphql.rs` (`graphql`),
`schema.rs`, `schema_calc.rs` (`json-schema`), `pg/numeric.rs`, `pg/units.rs` (`sqlx`), `pg/json.rs` (`sqlx`
with `serde`), and `std_traits.rs` (`cfg(not(creusot))`), which holds only what
has no specification:

| Item | Why it is outside |
|---|---|
| `Hash` impls | A `Hasher` has no specification. Each impl hashes exactly the parts a proved `hash_parts` returns, and equal values give equal parts (E1). |
| `Display` for `Rational`, `Quantity`, `NonZero` | Formatting has no specification. |
| `PartialEq`, `Eq`, `PartialOrd` and `Hash` for `Quantity` | Creusot states `==` as equality of a `DeepModel` and `partial_cmp` through `PartialOrdLogic` on it. A quantity compares units with `Unit::same_unit`, which for the open `Unit` trait is any relation: a model would need a new law on the public trait (`same_log` is equality of a unit model), a model on every unit type, and a partial-order model type for `None` across units. The impls call proved functions (`same_unit`, the number's `==` and `partial_cmp`). |

`pg/units.rs` (`BIGINT`) is sqlx glue only: the count conversions it calls
are in `pg/bigint.rs`, which is always compiled and proved (P1).
`pg/numeric.rs` (`NUMERIC`) is not proved:

| Item | Why it is not proved |
|---|---|
| `pg::try_encode`, `pg::decode`, `pg::decode_binary` (units and exponent to and from base-10000 digit groups, weight and display scale) | The code is built on iterator chains and slice and integer methods that Creusot 0.15 has no specification for (`take_while`, `zip`, `rev`, `u128::pow`, `split_first_chunk`, `as_chunks`, `from_be_bytes`). A round-trip proof would mean rewriting the functions as index loops and stating a base-10000 digit theory for `raw::narrow`, the padding of the lowest group and the weight, which is out of proportion to the unit tests that pin the layout and round-trip the edge values (`u128::MAX` at scales 0, 37 and 38, `10^38`, zero at a scale). `decode` alone, against the value the groups denote, is the most tractable next step. |

## What is proved

"Proved" means Creusot proves the contract for all inputs; certificates are in
`why3find.proofs/`: 1668 files for `cala-units` (1894 with `cala-core`'s 226).
`FixedPoint::fits_scale` is the account scale ceiling check, with two guarantees:
`result ==` (the scale is not finer than the target, or the stored units are a
multiple of `10^(exponent - scale)`), and a value that fits is a whole count of
`10^-scale` (`mag38 % 10^(38 - scale) == 0`, through the facts `representable`
and `divisible_above` in `spec.rs`).

| Id | Property | Status |
|---|---|---|
| R1 | `raw`: `pow10`, `checked_add`, `checked_sub`, `widen`, `narrow`, `mul_wide`, `div_wide`, `mul_div`, `cmp_scaled`, `cmp_products`, `strip_zeros` | proved |
| R5 | `raw::gcd` computes `gcd_log` (Euclid in logic); `raw::lowest_terms` divides both by it and the result is in lowest terms (`gcd_log == 1`), keeps the value, and is unchanged for a fraction already in lowest terms. The number theory (`gcd` divides both, is homogeneous, is symmetric, and every common divisor divides it, `lemma_gcd_greatest`) is proved in `spec.rs` with no trusted step. A value has exactly one fraction in lowest terms (`lemma_lowest_terms_unique`: two lowest-terms fractions with equal cross products have the same numerator and denominator), proved from homogeneity alone | proved |
| R2 | `raw::round_rest`: rounding `(q·d + r)/d` returns the rounded quotient and a remainder with `q·d + r == n·d ± rest` | proved |
| R3 | `raw::cross_up`, `raw::cross_down`: `wide(high, low)·10^k / d` and `wide / (d·10^k)` rounded, on 256-bit intermediates, with the remainder; `None` **exactly** when the rounded quotient does not fit (or `d·10^k` does not, for `cross_down`) | proved |
| R4 | `raw::narrow_round`: `units / 10^k` rounded for `k` up to 76 | proved |
| N1 | `FixedPoint` type invariant (scale in `-38..=38`, stored exponent `max(0, scale)`, negative-scale units a multiple of `10^-scale`, unsigned never negative, zero never negative) after every operation | proved |
| N2 | `FixedPoint::checked_add`, typed by the right-hand side (`Addend`): with a decimal (core `add_decimal`; any sign, any scales that `Join`, the result at the finer scale, `Join::join` proved to give `max` of the two scales) `Overflow` exactly when `add_overflows`; with a `Rational`, the exact sum. `checked_sub` likewise (`Subtrahend`). The public contracts are the cores' contracts, stated through `sum_log` / `difference_log` | proved |
| N14 | Operations on pure numbers that take any pure number (`Number`, whose `to_rational` is the exact value `is_value_log`): `Rational::checked_mul`, `Rational` and `FixedPoint` `checked_div`; `Rational` `checked_add`, `checked_sub`, `signed_sub`, `saturating_sub`. Each composes a proved core (`mul_core`, `div_core`, `add_core`, `sub_core`, `sub_signed_core`) on the operands' exact values | proved |
| N3 | Unsigned `checked_sub` (`Negative`, `Overflow`), `signed_sub`, `saturating_sub`; signed `checked_sub` (all over `Join`, as N2), `neg` (the crate-private core of the unary `-` operator), `abs`, `sign_and_magnitude`, `try_unsigned`, `From<unsigned>` | proved |
| N4 | `cmp_value`, `min_value`, `max_value` (crate-private cores of the std traits), `PartialEq`, `Ord` agree with `value38` | proved |
| E1 | Equality, order and hash by value. `Rational`: the model is the real `snum / den` (`frac`, `Real`); `==` is true exactly when the cross products are equal (and is structural: `lemma_equal_values_equal_parts`, from R5's uniqueness), `Ord` and `PartialOrd` are `cmp_exact` and agree with the real order (`lemma_frac_cmp`); so `a == b` exactly when `a.cmp(&b) == Equal`. `Share` the same, through its exact value. `Remainder<T>`: the real fraction of one unit and the scale. `AnnualRate`: the percentage's `value38` and the day count. `NonZero<Q>`: the value's model. `hash_parts`: a fixed-point value's normal form (`normal_parts`; one per value, `lemma_hash_parts_unique` from `lemma_normal_unique`), an exact value's or a share's sign, numerator and denominator. `Neg`, `TryFrom` (signed to unsigned) and `Default` for the numbers and quantities carry the contracts of the functions they call | proved |
| N5 | `round` and `round_with_remainder` to any scale (core `rescale_parts`): exact when finer; rounded when coarser with `value == rounded + remainder` exactly, remainder at the source scale; `Overflow` exactly when `rescale_overflows` | proved |
| N6 | `rescale::<T>()`, `rescale_to(scale)` (core `rescale_in`): `Inexact` exactly when a non-zero digit would be dropped, `Overflow` exactly when the value does not fit | proved |
| N7 | `normalize`, `to_decimal`, integer `From` impls; `TryFrom<FixedPoint>` for every integer type (N15; exact; the value on success, `Inexact` exactly when there is a fractional part, `Overflow` exactly when the whole value does not fit the type, `Integer::fits_log`), with their crate-private cores `whole_magnitude` and `magnitude_floating` | proved |
| N8 | `Rational` invariant: den ≠ 0, **lowest terms** (`gcd(num, den) == 1`, zero is `0/1`), zero never negative, unsigned never negative, after every constructor and operation. `checked_mul` and `checked_div` cancel across before they multiply, `checked_add` and `checked_sub` (both signs) work over the least common multiple; each result has the mathematical value, and `Overflow` holds exactly when a cancelled product does not fit (`mul_overflows`, `sum_overflows`). That the cancelled product of two lowest-terms fractions is itself in lowest terms (so "overflows exactly when the reduced result does not fit") is tested, not proved: the result is reduced once more instead. `inverse`, `cmp_exact`. `From<integer>` (N15: the unsigned integers for either sign, every integer for `Signed`): the whole number, `snum == n` and `den == 1`. | proved |
| N15 | Integers (`int.rs`): every std integer type through one widening path, `Integer::sign_magnitude` (sign and `u128` magnitude, exactly) and `Integer::from_sign_magnitude` (the value on `Some`; for a signed type `MAX` bounds the magnitude, so `MIN` is not reached). Proved cores, each per-type impl a one-line call: `int_rational` (`snum == n`, `den == 1`; an unsigned rational only from `n >= 0`), the `Number` impls (arithmetic takes one integer type per sign: `u64` for `Unsigned` only, `i64` for `Signed` only), `int_fixed` (`From<integer>` for `FixedPoint<AnyScale, _>`, `value38 == n·10^38`), `int_fixed_at` (`TryFrom<integer>` for `FixedPoint<AtScale<N>, _>` through `rescale_in`: the value on success, `Inexact` only at a negative scale), `mul_signed_int` (a signed decimal times an integer, used for `i64`: units times the magnitude, `value38` times the integer, `Overflow` exactly when the units do not fit), `whole_fixed` and `whole_rational` (`TryFrom<FixedPoint>` and `TryFrom<Rational>` for every integer type; the value on success, `Inexact` exactly for a non-whole rational). The `u64` / `i64` `Addend`, `Subtrahend`, `Divisor` and `Multiplier` impls compose these with the rational cores. There is no equality or order between a number and a primitive integer | proved |
| N13 | Directed rounding: `Ceiling` and `Floor` round the magnitude up or down by the sign (`signed_rounding`), in every crossing and rescale; on an unsigned value they equal `AwayFromZero` and `TowardZero` | proved |
| N9 | Crossings (amendment 2: one `round`, the target from the type): `Rational::round::<T>`, `round_with_remainder::<T>`, `round_to(scale)`, `round_with(spec)`, the exact `rescale::<T>`, `rescale_to(scale)`, and the `FixedPoint` forms: `rounded_to` (or `rescaled_magnitude`) on success, `Overflow` exactly when `round_overflows` (`rescale_overflows`). The value-only forms state the remainder exists | proved |
| N10 | No operation rounds as a side effect: the fused multiply-and-round forms are removed. The cancelled product of `Rational::checked_mul` is in lowest terms, so the 256-bit intermediate of the former fused form adds nothing to it | — |
| N11 | `From<FixedPoint> for Rational`; `FixedPoint::checked_div`; `FixedPoint::count` and `FixedPoint::signed_unscaled` (the count of `10^-scale`, `unscaled_log`; signed, `Overflow` exactly above `i128::MAX`) | proved |
| N16 | The run-time constructors `FixedPoint::try_new` (`Decimal`, `SignedDecimal`) and `SignedDecimal::try_from_parts`: on success the count of `10^-scale`, the scale and the sign given (no negative zero); `ScaleOutOfRange` exactly when the scale is outside `-38..=38`, `Overflow` exactly when it is negative and the whole units, `count * 10^-scale`, do not fit. `From<RescaleRejection> for SubUnitScaleRescaleRejection` maps variant to variant | proved |
| N12 | `Remainder::try_into_rational`: the remainder in whole units; `Overflow` exactly when the scaled denominator or numerator does not fit | proved |
| Q1 | `Quantity` operations on fixed-point and exact numbers: the number's contract plus "unit mismatch exactly when the units differ" and the unit of the result. `try_lt`, `try_le`, `try_gt`, `try_ge` are `try_cmp` read as a comparison | proved |
| Q2 | `Unit` for `Percent`, `BasisPoints`, `Per`, every currency and every unit from `define_unit!`, with its natural scale and its `Numeric` marker (there is no "no unit" unit). `StaticUnit::instance` returns `instance_log` for every static unit and currency. `NumericUnit::per_one` returns `per_one_log`, at least 1. Numeric conversions are exact: `try_into_ratio` to a pure `Rational`, `try_with_unit::<V>` from a `Rational` or a `FixedPoint` (`value * V::per_one`) and from another numeric unit in one step (`value * V::per_one / U::per_one`), the result's unit `V::instance_log()`; each `Overflow` exactly when `mul_overflows` for that factor. Into a ratio and back (`per_one_round_trip`), and into another unit and back (`unit_round_trip`), return the value | proved |
| Q7 | Division dispatched on the divisor's unit (`DividedBy`, behind `Divisor for Quantity`): by a quantity of a numeric unit `V`, any unit `U` is kept and the quotient is `a * V::per_one / b` (`DivisionByZero` exactly when `b` is zero); by a quantity of a unit that is not numeric, the old same-unit division (a pure `Rational`, `UnitMismatch` when a runtime unit differs); by a rate `Per<Q, B>`, an amount of `Q` becomes `a / rate` of `B` (`UnitMismatch` exactly when the rate's quote is not the amount's unit, `DivisionByZero` exactly for a zero rate). The rate's number is a `Rational` or a `FixedPoint`: the decimal form is the rational form on the exact value of the rate (`is_value_log`), zero exactly when the decimal is. The same for an amount times a rate (`QuantityTimes`), which `*` and `Calc::mul` use | proved |
| Q8 | A numeric quantity as the operand of a pure number (`PureValue`, whose `try_value` is the exact value `pure_value_log`, or `Overflow` exactly when `value_overflows_log`): `Rational` `checked_add`, `checked_sub`, `signed_sub`, `saturating_sub`, `checked_div`, `FixedPoint::checked_div`, and the `Multiplier`, `Addend` and `Subtrahend` impls for a numeric `Quantity` (times a `Rational` or a `FixedPoint`, added to or subtracted from a `FixedPoint`). Each contract is the `Number` contract, widened by `value_overflows_log() \|\|` on the error side, which is false for every `Number`, so no existing contract is weakened | proved |
| Q3 | Quantity crossings: `round::<T>`, `round_with_remainder::<T>`, `rescale::<T>` for any `T: ScaleFor<U>` (the result's scale is the one the unit resolves, `resolves_log`: for `UnitScale` the unit's natural scale), `round_to`, `round_with`. There are no separate natural-scale forms: the natural scale is a target of `round` and `rescale` | proved |
| Q4 | Multiply and divide: `checked_mul` typed by its `Multiplier` (`product_log`), on pure numbers and on quantities (unit kept). With a `Rational` or `Share` on either side: the exact values `is_value_log` exist and the product has the value, `Overflow` exactly when `mul_overflows` for them. A decimal times an integer (`FixedPoint::mul_int`): the same type, `value38` and stored units multiplied, `Overflow` exactly when the units times the integer exceed `u128::MAX`. A decimal times a decimal (`FixedPoint::mul_floating`): a `FixedPoint<AnyScale, S>` whose scale is the sum of the scales and whose count is the product of the counts, with the product's sign; `ScaleOutOfRange` exactly when the sum is outside `-38..=38`, `Overflow` exactly when (the sum in range) the count times `10^max(0, -scale)` exceeds `u128::MAX`. `checked_div` typed by its `Divisor` (`quotient_log`): a quantity of the same unit gives a pure `Rational`. `rate_per`. `Share: TryFrom<Rational>` for both signs (range kept; `Negative` and `AboveWhole` exactly) | proved |
| Q6 | `Calc<T, E>`: every named carrier method (`mul`, `div`, `add`, `sub`, `neg`, `round`, `round_to`, `rescale`, `rescale_to`, `convert`, `inverse`, `signed_sub`, `saturating_sub`, `rate_per`, `with_unit`, `ratio`, `value_at`, `value_to`, `and_then`) is the plain method lifted (`lifted`); `convert`, `signed_sub`, `saturating_sub` and `rate_per` take a carrier argument as the operators do, and `round_natural` is `round` at the unit's natural scale: an error held on the left is the result's error; then one held by a carrier right-hand side; otherwise the result is the plain `checked_*` (or same-named) method's outcome, a rejection converted by `E::from`. Each `CalcMul`/`CalcDiv`/`CalcAdd`/`CalcSub`/`CalcNeg` impl carries the plain method's contract. `calc` starts with `Ok(self)`, `done` returns what is held. `CalcError: From` every arithmetic rejection, variant to variant. The operator impls (`*`, `/`, `+`, `-`, unary `-`) are one-line calls whose contract is the named method's (`Calc::mul.postcondition(..)`); an operator on a plain value (`Rational`, `FixedPoint`, `Quantity`) is the named method on `value.calc()` and states the same contract with the left side `Ok(self)`. An integer on the left (`u64`, `i64`) is the named method on the integer's `Rational` (`From`), as a carrier. A quantity times a rate and a pure number divided by a rate dispatch on the right-hand unit's `Numeric` marker (`QuantityTimes`, `NumberOver`), as division does (`DividedBy`); the rate impls state the exact product or quotient, the unit taken from the rate, and `UnitMismatch` exactly when the rate does not apply to the amount's unit. `CalcRound` into a numeric unit from a pure number is `try_with_unit` then `round`. `Rounding::round` (through `RoundOperand::round_operand`) and `RoundingSpec::round` are the plain `round` and `round_to` lifted: an error the operand holds is the result, otherwise the outcome of `CalcRound::calc_round` / `CalcRoundTo::calc_round_to`, which carry the plain methods' contracts, with a rejection converted by `CalcError::from` | proved |
| Q5 | `SubUnitScale<X>`: resolution is natural + `X`, or `ScaleOutOfRange` exactly when that exceeds 38; `Join` rows proved to give the finer scale | proved |
| M1 | `Currency` for `CurrencyCode` and every `StaticCurrency`: code, minor scale (in `0..=26`, the table row of the code), natural scale marker, `from_code`, `max_supply` | proved |
| M2 | `Money::of_minor` (total; no fallback branch), `from_minor`, `from_u64`, `zero_of`, `zero`, `exceeds_max_supply`; each minor-unit constructor puts the number at the currency's natural scale | proved |
| M3 | Rates: `convert` (exact; one-directional `Overflow`), `inverse` | proved |
| M8 | `UnitScale`: every operation that makes a `Quantity<_, FixedPoint<UnitScale, _>>` (`of_minor`, `zero_of`, `to_any`, `try_into_currency`, `round` and `rescale` to `UnitScale`) states that the number's scale is the unit's natural scale; add and subtract keep it (equal units, equal scales). `to_any` keeps the value; `to_any` then `try_into_currency` into the same currency returns the same count and code (`any_round_trip`) | proved |
| M4 | `Share`: construction, `complement`, `TryFrom<Rational>`, `TryFrom` a numeric quantity (`ShareValueRejection`: its value, through `TryFrom<Rational>`), `split_share` (unsigned and signed; parts add back exactly) | proved |
| M9 | The value of a numeric quantity as a decimal: `value_at::<P>` and `value_to` (`value_at_log`), for a decimal or a rational count. `Ok` is the count over `PER_ONE` at the scale, exactly (`rounded_exactly`); `Overflow` exactly when that division overflows or the value overflows at the scale; `Inexact` exactly when the value does not overflow at the scale and has no exact form there. The `Calc` methods of the same names are these lifted | proved |
| M5 | `allocate`: the parts add up exactly and each is at least its share rounded down. `Leftover::Spread`: each part is the difference of the running shares (`running_share`), so its share rounded down or up. `Leftover::ToLast`: each part is its share rounded down, except the part of the last weight that is not zero (`is_last_weight`) | proved |
| M6 | `NonZero` | proved |
| M7 | Interest: `AnnualRate::from_percent`, `AnnualRate::from_rate` for any numeric unit (on success the stored percent times `PER_ONE` equals the given value times 100; its error side is stated as `true`, with `Inexact`, `Overflow` and `ScaleOutOfRange` described in prose only). `Day` (`calendar.rs`): a type invariant, the day of the year is at least 1 and at most the days in its year (`year_length_log`, from the Gregorian leap rule `leap_year_log` over `year % 4`, `% 100`, `% 400`); `Day::new` (`InvalidDay` exactly when the day of the year is zero or above the days in the year) and `Day::from_ymd` (`InvalidDay` exactly when the month is outside `1..=12` or the day is outside the month, `month_length_log`; on `Ok` the day of the year is `days_before_month_log`, the lengths of the months before it added up, plus the day, which checks the table in the code). No public function takes the length of a year: `YearLength` and `DayCount::days_in_year` (`year_days(day_count, year)`: `ActualActualIsda` takes the year length, the other two ignore it) are private to the crate, and a year length is only ever made from a year (`YearLength::of_year`, `Day::year_length`, `Day::next_year_length`, each stated against `year_length_log`). `AnnualRate::factor` and `simple_interest` take a first `Day` and a number of days: `PeriodTooLong` exactly when the day count is `ActualActualIsda` and the days are above 366 (`period_too_long_log`); on `Ok` the value is exact, `units / scale * (n1 / y1 + n2 / y2)` (`factor_num_log` over `factor_den_log`), with `n1` the days counted in the calendar year of the first day (`days_in_first_year_log`: under `ActualActualIsda` those up to 31 December, under a fixed day count all of them), `n2` the rest, and `y1`, `y2` the divisors of that year and the next (`divisor_log`: 365, 360, or the days in the year); `factor` returns `Overflow` only for a period that runs into the next year (the sum of the two years' fractions through `Rational::add_core`), and `simple_interest`'s `Overflow` side is one-directional. `InterestAccrual<C, Sc>` for every `Sc: AccrualScale` (`AtScale`, `SubUnitScale`, `AnyScale`), proved once, generically: the three constructors (`zero`, `zero_in`; the sub-unit one through `SubUnitScale::of_minor_scale`), `accrue` (below), `checked_add` (the contract of `Quantity::checked_add` on the totals), `amount`, `is_zero`, `to_minor` (the contract of `Quantity::round` to the currency's natural scale) and `posting_delta` (on `Ok`, the rounded total of `to_minor` and what was posted: `None` when they are equal, `Accrue(d)` with `rounded == posted + d`, `Reverse(d)` with `posted == rounded + d`, `d` never zero; the error side is `true`). `accrue`: `UnitMismatch` exactly when the balance is of another currency, `ScaleTooCoarse` exactly when the currencies agree and the total's scale is below the currency's minor scale, `PeriodTooLong` exactly when neither holds, the day count is `ActualActualIsda` and the days are above 366, `Overflow` only when none of the three (one-directional); on `Ok` the total keeps its scale marker and grows by `n1 * d1 + n2 * d2`, with `n1` and `n2` as for `factor`, `d1` the exact one-day interest over the divisor of the first day's year rounded to the total's scale (`rounded_day_log`, through `rounded_to`), and `d2`, stated only when `n2 > 0`, the same over the divisor of the next year. So a period that runs past 31 December is two runs, each with its own rounded day (the crate-private `add_run`). `AccrualScale::same_scale_same_marker`, a law each of the three impls proves (two markers of one scale with the same scale are equal), is what lets the generic proof say that a sum keeps the marker of its operands | proved |
| P1 | The Postgres `BIGINT` form (`pg/bigint.rs`, used by `pg/units.rs`): `unscaled_to_bigint` (the count; `Overflow` exactly above `i64::MAX`), `signed_unscaled_to_bigint` (`-units` or `units`; `Overflow` exactly when the magnitude is above `i64::MAX`, so `i64::MIN` is never written), `bigint_to_unscaled` (`Negative` exactly below zero), `bigint_to_signed_unscaled` (sign and magnitude). Round trips: a count written reads back (`unscaled_round_trip`, `signed_unscaled_round_trip`, zero unsigned), and a `BIGINT` read writes back unchanged for all but `i64::MIN` (`bigint_round_trip`) | proved |
| T1 | `text::parse_decimal`, the byte parser behind `FromStr` and the Postgres text form, against `spells(s, units, exponent)` in `text.rs` (an optional `-`, then digits, or digits, `.` and `exponent` digits, worth `units`; `digits_value` reads digits most significant first). `Ok` gives the sign (`-` present), an exponent of at most 38 and the units the text spells. `InvalidDecimal` exactly when the text spells no value in range: every reading has units above `u128::MAX` or more than 38 places, or there is none. `push_digit`: `units * 10 + digit`, `None` exactly for a non-digit or an overflow | proved |
| A1 | Each operation returns only the rejections its return type names, and each named rejection exactly when its condition holds | proved, except where a contract is marked one-directional (see below). Exact: the integer accessors (`Integer::from_sign_magnitude` fails exactly when `!fits_log`; `whole_fixed`, `whole_rational`, `whole_magnitude`, `int_fixed_at` and their `TryFrom` impls name each rejection's condition), the generic `round::<T>`, `round_with_remainder::<T>` and (decimal) `rescale::<T>` on quantities (the unit does not resolve `T`, `ScaleFor::resolvable_log`, or the rounding to the resolved scale overflows or drops a digit), the decimal quantity `rescale_to`, and the error sides of `Rational::signed_sub` / `saturating_sub` and of the signed `Rational` subtrahend (`sum_overflows` of the operands) |

One-directional `Overflow` sides that remain, with the reason:

| Item | Why |
|---|---|
| `mul_decimal`, `mul_exact_by`, `div_decimal`, `simple_interest`, `convert`, `InterestAccrual::accrue` | Each multiplies through `Rational::mul_core`, which overflows exactly when the cross-cancelled product does not fit (`mul_overflows`). That this is the same as "the result in lowest terms does not fit" needs the cancelled product of two lowest-terms fractions to be in lowest terms (N8), which is Euclid's lemma (coprimality is multiplicative) and is not proved. Restating these sides as "the cancelled product overflows" would also re-open `div_decimal` and the one-year core of `simple_interest` (`simple_interest_in`), the two proofs that are already at the prover's time limit. |
| `rescale::<T>` and `rescale_to` on an exact (`Rational`) quantity | `Rational::rescale_in` states `Inexact` only as "rounding toward zero does not overflow", not "the remainder is non-zero", so there is no exact condition to lift. Stating it needs the remainder of `cross_unscaled` toward zero against `n·10^t mod d`. |

`Rational::mul_core`'s own lowest-terms result (N8) is still tested, not proved, for the same reason (Euclid).

### Notes on the proofs

- **Negative scales.** A value at scale `s < 0` is stored at exponent 0, as
  whole units that are a multiple of `10^-s`. So every value is at most
  `u128::MAX` whole units, and the conversion to `Rational` is lossless.
- **Remainders.** A crossing from `Rational` returns its remainder as a fraction
  of one unit of the target scale (`Remainder<T>`), which always fits; a
  rescale of a fixed-point value returns it at the source scale.
- **Minor scale of a static currency.** `define_currency!` takes the minor
  scale as a literal, so its natural scale is `AtScale<literal>` and the proofs
  see the number; a build-time check compares it with the table row.
- **The `UnitScale` pairing** is carried by contracts, not by a type invariant
  on `Quantity`: a `Quantity` invariant that depends on the number type would
  need a bound on `Quantity`'s number parameter. `Quantity::new` takes only a
  `Rational` or a decimal at an `OpenScale` (a bound that cannot be named or
  implemented outside the crate), and
  no `UnitScale` marker is handed out, so a `UnitScale` number reaches a unit
  only through the operations listed in M8.
- **Facts by name.** A lemma's conclusion holds inside the assertion block that
  calls it; facts needed later are stated in the same block, or come from a
  `#[logic]` function returning `true` with the fact as its postcondition
  (`rescale_split`, `rest_multiple`).
- **Proof-only functions** (`raw::add_sub_round_trip`,
  `raw::widen_narrow_round_trip`, `raw::split_conserves`, and the earlier
  `div_up`, `div_down`, `mul_down_wide`, `narrow_exact`, which no program path
  calls any more) are compiled only under `cfg(creusot)` and in tests.
- **Prover configuration.** `why3find.json` uses Alt-Ergo, Z3, CVC5 and CVC4.

## errlanes

`cala-units` uses the released errlanes (0.24.5), the same copy the rest of the
workspace reaches through `es-entity`. Keep the `errlanes` and `es-entity`
versions in `Cargo.toml` in step.

## Running it

```sh
make creusot-prove    # search for proofs, updating why3find.proofs/
make creusot-replay   # check the committed proofs only
nix build .#cala-units-creusot -L   # what CI runs (.github/workflows/creusot.yml)
```

`cargo creusot` rewrites `Cargo.lock`; run `git checkout Cargo.lock` before
committing. To see the open goals of a failing function:

```sh
nix develop .#creusot -c cargo creusot --why3find-arg=-X
```

why3find caches prover results under `.why3find/`. On a heavily loaded machine
a calibration or a goal can time out and that result is then reused. If a run
fails on goals that proved before, delete `.why3find/<prover>@/` (never
`why3find.proofs/`) and run again.

## Limits

- The proofs rest on Creusot, Why3 and the SMT solvers being sound, and on
  Creusot's own specifications of the standard library.
- Trusted code (the table above) is not checked for panics or overflow.
- `Cargo.lock` lists `creusot-std` and `creusot-std-proc` because a lockfile
  covers every target; they are never compiled outside `cargo creusot`.
