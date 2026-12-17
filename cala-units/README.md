# cala-units

Exact numbers, quantities with units, and money, with arithmetic that never
rounds unless asked to and is proved correct for all inputs with the
[Creusot](https://github.com/creusot-rs/creusot) verifier.

The crate is three layers, each the one below plus one thing:

```text
number      Rational | FixedPoint<Scale, Sign>  no unit
quantity    Quantity<Unit, Number>              a number with a unit
money       Money<Currency, Number>             a quantity whose unit is a currency
```

## Numbers

```rust
// A fraction in lowest terms.
pub struct Rational<S: Sign = Unsigned> { /* num / den */ }

// An unscaled integer at a power-of-ten scale: unscaled * 10^-scale.
pub struct FixedPoint<Sc: Scale, S: Sign = Unsigned> { /* unscaled, scale */ }

pub type Decimal = FixedPoint<AnyScale, Unsigned>;                       // scale on the value
pub type SignedDecimal = FixedPoint<AnyScale, Signed>;                   // scale on the value
pub type DecimalAt<const N: i8, S = Unsigned> = FixedPoint<AtScale<N>, S>; // scale in the type
```

Two more scales follow a unit: `UnitScale` is the natural scale of a unit known
at run time, and `SubUnitScale<X>` is a unit's natural scale plus `X` places.

```rust
let a: DecimalAt<2> = DecimalAt::<2>::from_unscaled(150); // 1.50; a.unscaled() is 150
let b: Decimal = "1.501".parse()?;                     // scale 3, from the text
let c: Decimal = dec!(12.5);                           // checked at compile time
let d: SignedDecimal = sdec!(-0.25);
let third: Rational = Rational::try_new(1, 3)?;
let seven: Rational = Rational::from(7u64);      // an integer is a rational
let minus: Rational<Signed> = Rational::from(-7); // a bare literal infers Rational<Signed>
```

A pure number (`Number`) is anything with an exact rational value and no
unit: a `Rational`, a `FixedPoint`, a `Share` or an integer. A signed number is
negated with unary `-`, and taken apart with `sign_and_magnitude()`.

`Share` is a `Rational` known to lie between 0 and 1
(`Share::try_from(ratio)?`). That bound is what lets `split_share` divide an
amount into a part and a rest without a failure case.

## Quantities

```rust
pub struct Quantity<U: Unit, N = FixedPoint<<U as Unit>::NaturalScale>> { /* number, unit */ }
```

`Unit` is an open trait. Provided are `Percent`, `BasisPoints`, the compound
`Per<N, D>`, and the currencies. A unit declares its natural scale, which is
what a quantity uses when no number is named. There is no unit for "no unit":
a number without one is a pure number.

```rust
let rate = dec!(12.5).of(Percent);               // Quantity<Percent, Decimal>
let part = Rational::try_new(1, 3)?.of(Percent); // Quantity<Percent, Rational>
```

## Money

Money and rates are aliases, not new types:

```rust
pub type Money<C: Currency, N = FixedPoint<<C as Unit>::NaturalScale>> = Quantity<C, N>;
pub type Rate<Quote: Unit, Base: Unit, N = Rational> = Quantity<Per<Quote, Base>, N>;
```

A currency is fixed by its type (`currencies::Usd`) or carried at run time
(`AnyCurrency`); code generic over `C: Currency` serves both. `AnyCurrency` is
`CurrencyCode`: the code is the unit.

| Written | Meaning |
|---|---|
| `Money<Usd>` | unsigned cents |
| `Money<Usd, DecimalAt<2, Signed>>` | a signed delta in cents |
| `Money<Usd, FixedPoint<SubUnitScale<10>>>` | cents plus ten places |
| `Money<Usd, Decimal>` | scale known at run time |
| `Money<Usd, Rational>` | an unrounded intermediate |
| `Money<AnyCurrency>` | minor units of a currency known at run time |

`cala_units::aliases` names the common ones, so that

```text
UsdCents = Money<Usd> = Quantity<Usd, DecimalAt<2>> = Quantity<Usd, FixedPoint<AtScale<2>, Unsigned>>
```

```rust
let a = Money::<Usd>::from_minor(150);                           // $1.50
let b = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 150);  // currency at run time
```

## Arithmetic

Arithmetic is exact, and the result type follows the operands. Every
operation is a named method that returns a `Result` (`checked_add`,
`checked_sub`, `checked_mul`, `checked_div`), and the operators `*`, `/`, `+`
and `-` run the same methods as a calculation, whose errors are handled once
at the end (see [Chaining with `Calc`](#chaining-with-calc)):

| Operation | Result |
|---|---|
| decimal `+` / `-` decimal | a decimal at the finer scale |
| decimal `*` integer | the same decimal type |
| decimal `*` decimal | `Decimal` (or `SignedDecimal`), at the sum of the two scales |
| anything with a `Rational` or a `Share` | `Rational` |
| any division | `Rational` |
| amount `*` rate (so much `D` per its unit) | an amount in `D`, `Rational` |
| amount `/` rate (so much of its unit per `B`) | an amount in `B`, `Rational` |
| number `/` rate | the reciprocal rate |

The same holds for quantities, which keep their unit, except that a rate
changes it. The rate on the right of an amount may hold a `Rational` or a
decimal (`Rate<Usd, Btc, DecimalAt<2>>`, `Rate<Usd, Btc, Decimal>`), with the
same result. Dividing two quantities of the same unit gives a pure `Rational`.
A unit known only at run time (`AnyCurrency`) is checked against the rate at
run time: `UnitMismatch`.

An integer on the left starts a calculation too: `1 - target`, `1 / rate`,
`1 + spread`, `2 * x`.

Arithmetic takes one integer type per sign: `u64` on an unsigned value, `i64`
on a signed one. So a bare literal works on both (`amount.checked_mul(3)?`,
`amount / 3`). A negative literal needs a signed value: switch an
unsigned amount with `.to_signed()` first
(`amount.to_signed().checked_mul(-3)?`). Another width is converted explicitly,
with `u64::from(n)` or `i64::from(n)`; `Rational::from(n)` takes every integer
type. A quantity is multiplied and divided by an integer, but takes no bare
integer in `+` / `-`: the units must match. A number has no `==` or `<` with a
primitive integer: compare numbers.

Quantities whose unit is in the type (`Money<Usd>`, `Quantity<Percent>`) are
ordered by the std traits: `<`, `min`, `max`, `clamp`, sorting. A unit known
only at run time can differ, so those compare with `try_cmp`, `try_min`,
`try_max`, `try_lt`, `try_le`, `try_gt` and `try_ge`, which return `Err` on a
mismatch.

```rust
let amount = Money::<Usd>::from_minor(1_000);

let tripled: Money<Usd> = amount.checked_mul(3)?;                  // 3_000 cents
let scaled: Money<Usd, Decimal> = amount.checked_mul(dec!(1.5))?;  // 15.000, scale 3
let ratio: Rational = amount.checked_div(tripled)?;                // 1/3

// The same with operators: each expression is a calculation, and `done()`
// gives its `Result`.
let tripled: Money<Usd> = (amount * 3).done()?;
let scaled: Money<Usd, Decimal> = (amount * dec!(1.5)).done()?;
let ratio: Rational = (amount / tripled).done()?;
let total: Money<Usd, Rational> = (amount * ratio + tripled).done()?;
```

A value leaves a calculation through one explicit step: `round` (lossy) or
`rescale` (exact, or an error). Both read the target from the type.

```rust
let exact: Money<Usd, Rational> = amount.checked_div(3)?;
let instalment: Money<Usd> = exact.round(Rounding::TowardZero)?;   // 333 cents

// With operators the rounding is written first, and gives the `Result`.
let instalment: Money<Usd> = Rounding::TowardZero.round(amount / 3)?;

let fine: Money<Usd, DecimalAt<6>> = amount.rescale()?;            // a count of 10_000_000
let back: Money<Usd> = fine.rescale()?;                            // exact, or Err
```

Going finer with `rescale` can only fail on overflow. `round` fails only when
the rounded value does not fit the target. The target can be a static scale,
the unit's natural scale (as above) or a sub-unit scale. The first three
`Rounding` modes round the magnitude (`TowardZero`, `AwayFromZero`,
`HalfAwayFromZero`); `Ceiling` and `Floor` round toward positive and negative
infinity.

Units are checked: static units that differ do not compile, and runtime
currencies that differ are an `Err`.

A conversion that can fail is named `try_` (or is a std `TryFrom`, as
`u64::try_from(decimal)`); a `to_` conversion never fails.

## Conversions

There is no implicit conversion between units. Converting is a multiplication
by a rate, or a division by it, exact until rounded:

```rust
// One bitcoin is 50,000 dollars.
let spot: Rate<Usd, Btc> = Rational::try_new(50_000, 1)?.of(Per(Usd, Btc));

let one_btc = Money::<Btc>::from_minor(100_000_000);
let cents: Money<Usd> = Rounding::TowardZero.round(one_btc * spot)?;            // 5_000_000
let sats: Money<Btc> =
    Rounding::TowardZero.round(Money::<Usd>::from_minor(100_000) / spot)?;      // 2_000_000

// The same by name.
let cents: Money<Usd> = one_btc.convert(spot)?.round(Rounding::TowardZero)?;

// A stored rate is a decimal, and converts as it is.
let stored: Rate<Usd, Btc, DecimalAt<2>> = Quantity::new(dec!(50_000.25, scale = 2), Per(Usd, Btc));
let cents: Money<Usd> = Rounding::TowardZero.round(one_btc * stored)?;          // 5_000_025

// A rate from two amounts.
let implied: Rate<Usd, Btc> = cents.rate_per(one_btc)?;
```

`inverse`, and a division by a rate, fail only for a zero rate.

`/` between two amounts is always the ratio of two amounts of one unit, a pure
number. A rate between two units is `rate_per`, so the two never look alike,
whether the currency is fixed by the type, a type parameter, or chosen at run
time:

```rust
// How many times: both amounts in one currency (a mismatch at run time
// for a runtime currency).
let ltv = (outstanding / (collateral * spot)).with_unit::<Percent>().done()?;

// A price: the collateral price at which the loan-to-value is `limit`.
let trigger: Rate<Usd, Btc> = (outstanding.calc().rate_per(collateral) / limit).done()?;
```

## Numeric units

A numeric unit is a fixed count per one: `Percent` is 100 per one,
`BasisPoints` 10 000. Its quantity is a pure number written in that unit, so
it mixes with plain numbers; every other unit (a currency, a `Per` rate, a
count like days) does not. Declare one with `define_unit!`:

```rust
cala_units::define_unit! {
    /// A loan-to-value ratio, in percent, written to 12 places.
    pub struct LtvPercent;
    name = "ltv_percent";
    per_one = 100;
    scale = 12;
}
```

`name` is its stored form. `per_one` makes it numeric; without it the unit
is a plain unit (`Days`). `scale` is required: `scale = <places>;` is its
natural scale, `scale = any;` gives it none (a floating decimal).

| Expression | Result |
|---|---|
| `amount.checked_mul(fee_rate)` | `Money<Usd, Rational>`: 2 % of the amount |
| `amount.checked_div(fee_rate)` | money: a numeric divisor never cancels |
| `ltv.checked_div(limit)` (both numeric) | `Quantity<LtvPercent, Rational>`: keeps the left unit |
| `thirty_days.checked_div(ten_days)` | `Rational`: other units cancel |
| `Rational::from(1u64).checked_add(spread)` | `Rational`: a number takes the value of a numeric quantity |
| `ratio.try_with_unit::<LtvPercent>()` | a ratio written in a numeric unit |
| `ltv.try_into_ratio()` | the pure ratio |
| `ltv.value_at::<2>()` | the value as a decimal: `80 %` is `0.80` |
| `Share::try_from(fee_rate)` | a share in `0..=1` |

`number()` of a numeric quantity is the count of the unit: `25` for `25 %`.
Its value, `0.25`, is `value_at::<P>()`, a decimal with `P` places, or
`value_to(scale)` for a scale known at run time. Both are exact: a value with
no exact form at that scale is rejected, never rounded.

A quantity never takes a bare number in `+` or `-` (`spread.checked_add(1)`
does not compile), money is never multiplied by money, and a currency never
converts into a ratio.

A constant in any unit whose value is in the type is written with `qty!`,
checked when the program is built: `qty!(5, Percent)`, `qty!(80, LtvPercent)`
(at the unit's natural scale), `qty!(5, Percent, scale = 4)`. `dec!` and
`sdec!` take the same `scale = N` and then give a decimal with the scale in
the type: `const ONE: DecimalAt<18> = dec!(1, scale = 18);`. Without a scale
they give a `Decimal` at the places written (`dec!(0.050000)` has scale 6). A
literal with more places than the scale does not build.

```rust
const fn reserve_rate(category: Category) -> Quantity<Percent> {
    match category {
        Category::Standard => qty!(1, Percent),
        Category::Doubtful => qty!(50, Percent),
    }
}
```

Numeric units convert into each other and to and from a pure ratio, and
static and runtime currencies convert into each other:

```rust
let eighty = Rational::try_new(80, 1)?.of(Percent);
let bp = eighty.try_with_unit::<BasisPoints>()?;                   // 8000 bp
let ratio: Rational = eighty.try_into_ratio()?;                    // 4/5 (number() is 80)
let value: DecimalAt<2> = eighty.value_at::<2>()?;                 // 0.80
let again = ratio.try_with_unit::<Percent>()?;                     // 80 %

let any: Money<AnyCurrency> = Money::<Usd>::from_minor(150).to_any();
let typed: Money<Usd> = any.try_into_currency()?;                  // Err if not USD
```

## Chaining with `Calc`

```rust
pub struct Calc<T, E = CalcError>(/* a value, or the first error */);
```

A `Calc` is a calculation in progress. An operator on a plain value starts
one, every step passes an error through and otherwise runs the plain method,
and `done()` gives the `Result`. The same calculation, with `?` at each step
and as one expression:

```rust
let amount: Money<Usd> = Money::<Usd>::from_minor(1_000);
let rate: Rational = Rational::try_new(3, 200)?;
let surcharge: Money<Usd> = Money::<Usd>::from_minor(25);

let scaled: Money<Usd, Rational> = amount.checked_mul(rate)?;
let third: Money<Usd, Rational> = scaled.checked_div(3)?;
let with_surcharge: Money<Usd, Rational> = third.checked_add(surcharge)?;
let fee: Money<Usd> = with_surcharge.round(Rounding::TowardZero)?;

let fee: Money<Usd> = Rounding::TowardZero.round(amount * rate / 3 + surcharge)?;

// A negative literal needs a signed amount.
let refund: Money<Usd, DecimalAt<2, Signed>> = (amount.to_signed() * -3).done()?;
```

`amount * rate` is a `Calc`, not an amount, so the failure cannot be skipped:
`let x: Money<Usd> = amount * 3;` does not compile. `value.calc()` starts a
calculation by hand, for a chain that begins with a method
(`rate.calc().ratio()`).

The types follow the same rules as the plain methods:

- an integer multiple keeps the type: `(cents * 3 + fee).done()?`
  is cents, with no rounding step;
- a decimal times a decimal is a `Decimal` (or `SignedDecimal`);
- anything with a `Rational` or a `Share` is a `Rational`;
- a quantity divided by one of the same unit is a pure `Rational`.

A calculation usually ends in one rounding, so the rounding is written first:
`Rounding::round` rounds to the scale of the type the result is bound to and
gives the `Result`, and `RoundingSpec::round` does the same for a scale known
at run time. Both take a calculation or a plain value. Both sides of an
operator can be calculations:

```rust
let blend: Money<Usd> = Rounding::TowardZero.round(a * x + b * y)?;

// Round the interest to cents, then add the principal: still cents.
let owed: Money<Usd> =
    (Rounding::TowardZero.round::<Money<Usd>>(principal * rate)? + principal).done()?;

let spec = RoundingSpec::try_new(4, Rounding::HalfAwayFromZero)?;
let interest: Money<Usd, Decimal> = spec.round(principal * rate)?;
```

Rounding is also a step on the carrier, for a method chain that goes on:
`(principal.calc() * rate).round::<AtScale<2>>(Rounding::TowardZero)` is
still a `Calc`. `round_natural(rounding)` rounds to the unit's own scale
where nothing downstream names it. Methods that take a second value
(`saturating_sub`, `signed_sub`, `convert`, `rate_per`) take a calculation as
well, so two roundings can meet in one expression:

```rust
// max(0, floor(outstanding / price / (1 - target))
//          - ceil(collateral * target / (1 - target)))
let repay: Money<Btc> = ((outstanding / price / (1 - target))
    .round_natural(Rounding::TowardZero)
    .saturating_sub((collateral * target / (1 - target)).round_natural(Rounding::AwayFromZero)))
.done()?;
```

A pure ratio rounds straight into a numeric unit:
`let rate: Quantity<EffectivePercent> = Rounding::TowardZero.round(annual.calc().ratio() + fee * 12 / months)?;`.
An application's own wrapper type takes part in a calculation by
implementing `Operand`.

Errors collect in `CalcError`, the union of the crate's failures, which every
rejection converts into.

The carrier's methods (`mul`, `div`, `add`, `sub`, `neg`, `round`, `rescale`,
`convert`, ...) are proved to be the plain operations lifted: an error is
passed through unchanged, and a value gets exactly what the plain method
returns. The operators `*`, `/`, `+`, `-` are one-line calls of those methods
with the same contract, on a carrier or on a plain value, and `Rounding::round`
and `RoundingSpec::round` are the plain `round` and `round_to` lifted the same
way.

## Stored forms

With the `serde` feature (and `sqlx` for a `JSONB` column):

| Layer | Type | JSON |
|---|---|---|
| number | `Decimal`, `DecimalAt<2>` | `"1.50"` |
| quantity | `Quantity<Percent, Decimal>` | `{"number": "12.5", "unit": "percent"}` |
| money | `Money<Usd>`, `Money<AnyCurrency>` | `{"number": "1.50", "unit": "USD"}` |
| rate | `Rate<Usd, Btc, DecimalAt<2>>` | `{"number": "65000.00", "unit": {"quote": "USD", "base": "BTC"}}` |
| | `CurrencyCode` (= `AnyCurrency`) | `"USD"` |
| | `CurrencyInfo` (a currency standing alone) | `{"code": "USD", "minor_units_per_major": 100, "is_iso": true}` |

Each layer adds to the one below, and a key means the same thing wherever it
appears: a quantity, money included, is its `number` and its `unit`. A
currency fixed by its type and one carried at run time have the same form.

A number is always its decimal text, which casts to `numeric` in SQL. A
fixed scale writes every place it has, so `Money<AnyCurrency, DecimalAt<6>>`
writes `"1.500000"` and a sub-unit amount is one with more places than its
currency. On read, a number at a fixed scale takes a string only: fewer
places are widened, and digits the scale cannot hold are rejected, never
rounded. A quantity has exactly the keys `number` and `unit`; any other key is
rejected. A unit that is not a currency is written as
its name.

## GraphQL

With the `graphql` feature (which turns on `serde`; `async-graphql` 8):

| GraphQL | Rust | Text |
|---|---|---|
| `scalar Decimal` | `SignedDecimal` only | `"1234.56"` |
| `scalar CurrencyCode` | `CurrencyCode` | `"USD"` |
| `type Money { number, currency, formatted, isZero, isNegative }` | `cala_units::graphql::Money`, from any stored quantity of a currency | `number` in major units, exact: `"2500.00"`; `formatted`, for a person and following the currency, not the viewer: `$2,500.00`, and `formatted(rounding: WHOLE, negative: PARENTHESES)` gives `($2,500)`; `rounding` is `EXACT`, `WHOLE` or `THOUSAND` (half away from zero, no padded places: `$12,000`), `negative` is `MINUS` or `PARENTHESES`; `isZero`, `isNegative` from the exact number |
| `type Currency { code, decimalPlaces, isIso, symbol, symbolFirst }` | `CurrencyInfo` | `code`: `"USD"`; `decimalPlaces`: `2`; `isIso`: on the ISO 4217 list, which is not the same as fiat; `symbol`: `"$"` (the code, where the currency has none, written after the amount with a space: `15.000000 USDC`); `symbolFirst`: whether it goes before the amount |
| `input MoneyInput { number, currency }` | `cala_units::graphql::MoneyInput`, `TryFrom` into a quantity of a currency | |
| `scalar LtvPercent` | `Quantity<LtvPercent>` for a unit declared `name = "ltv_percent"; scale = 12;` | `"80.000000000000"` |
| `scalar SignedLtvPercent` | `Quantity<LtvPercent, DecimalAt<12, Signed>>` | `"-1.500000000000"` |

A number is read from a string or an integer, never a float, by the same rules
as the JSON form. One GraphQL name is one Rust type: a unit scalar exists only
for a quantity at its unit's declared scale, and its name is the unit's `name`
in `PascalCase`, so `name` must be unique within a schema. `Money` and
`MoneyInput` are not re-exported at the crate root.

## Also included

- `split_share` and `allocate`: divide an amount with no unit lost.
  `allocate` divides among weights, and `Leftover` says where the units go
  that rounding down leaves over. Equal parts are equal weights:

  ```rust
  let cents = Money::<Usd>::from_minor(100);
  cents.allocate(&[1; 6], Leftover::ToLast)?; // 16, 16, 16, 16, 16, 20
  cents.allocate(&[1; 6], Leftover::Spread)?; // 16, 17, 17, 16, 17, 17
  cents.allocate(&[1, 2], Leftover::ToLast)?; // 33, 67
  ```
- `AnnualRate`, `DayCount`, `Day` and `InterestAccrual`: exact simple interest
  under a day count; an accrual that rounds each day's interest at a scale the
  caller chooses (`AtScale<N>`, a scale relative to the minor unit
  `SubUnitScale<X>`, or a floating `AnyScale`) and adds it to a total; and that
  total rounded to minor units and compared with what was posted. The rounding
  mode is always an argument:

  ```rust
  let rate = AnnualRate::from_percent(Quantity::new(dec!(12), Percent), DayCount::Actual365Fixed)?;
  let balance = Money::<Usd>::from_minor(100_000); // 1,000.00
  let rounding = Rounding::HalfAwayFromZero;

  // Six places for dollars: the minor scale plus four. Thirty days from
  // 1 June 2027.
  let first_day = Day::from_ymd(2027, 6, 1)?;
  let accrual = InterestAccrual::<Usd, SubUnitScale<4>>::zero(Usd)
      .accrue(balance, rate, first_day, 30, rounding)?;
  accrual.amount().number().to_string(); // "9.863010"
  accrual.to_minor(rounding)?;           // 9.86

  // What is still to be posted against what was posted before.
  accrual.posting_delta(Money::<Usd>::from_minor(900), rounding)?;
  // Accrue(0.86)
  ```

  The day count says what one day earns of the annual rate: 1/360
  (`Actual360`), 1/365 (`Actual365Fixed`), or 1/365 and 1/366 in a leap year
  (`ActualActualIsda`). The days of a computation are a first `Day` and a
  number of days, and the length of each calendar year follows from the `Day`:
  no function takes it from the caller, so a leap year cannot be passed off as
  a common one. A `Day` is a year and a day of it (`Day::new(2028, 60)`) or a
  year, a month and a day (`Day::from_ymd(2028, 2, 29)`), and one that does
  not exist is rejected. Under `ActualActualIsda` a period that runs past
  31 December is split at 1 January, and one call covers at most 366 days;
  under the two fixed day counts the date changes nothing.
- Features `serde`, `sqlx`, `json-schema` and `graphql`.
