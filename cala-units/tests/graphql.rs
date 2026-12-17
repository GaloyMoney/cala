//! The GraphQL form of money and declared units (feature `graphql`).
#![cfg(feature = "graphql")]

use async_graphql::{
    EmptyMutation, EmptySubscription, Object, ScalarType, Schema, TypeName, Value, Variables,
};
use cala_units::graphql::{Money, MoneyInput};
use cala_units::{
    AnyCurrency, CurrencyCode, CurrencyInfo, DecimalAt, FixedPoint, Money as Minor, Quantity,
    Rounding, Signed, SignedDecimal, SubUnitScale,
    currencies::{Btc, Jpy, Usd, Usdc},
    define_unit,
};
use serde_json::json;

define_unit! {
    /// Loan-to-value, in percent.
    pub struct LtvPercent;
    name = "ltv_percent";
    per_one = 100;
    scale = 12;
}
define_unit! { pub struct Days; name = "days"; scale = 0; }

type Ltv = Quantity<LtvPercent>;
type SignedLtv = Quantity<LtvPercent, DecimalAt<12, Signed>>;
type DaysCount = Quantity<Days>;

fn json_value(v: serde_json::Value) -> Value {
    Value::from_json(v).unwrap()
}

fn text(v: &str) -> Value {
    Value::String(v.to_owned())
}

struct Query;

#[Object]
impl Query {
    async fn rows(&self) -> Vec<Money> {
        let pool_cost: Quantity<AnyCurrency, FixedPoint<SubUnitScale<10>>> =
            Minor::<AnyCurrency>::of_minor(CurrencyCode::USD, 10_989)
                .rescale()
                .unwrap();
        let half = Minor::<AnyCurrency>::of_minor(CurrencyCode::Eur, 5_000)
            .checked_div(Minor::<AnyCurrency>::of_minor(CurrencyCode::Eur, 10_000))
            .unwrap();
        let sub_unit: Quantity<AnyCurrency, FixedPoint<SubUnitScale<10>>> = pool_cost
            .checked_mul(half)
            .unwrap()
            .round(Rounding::TowardZero)
            .unwrap();
        vec![
            Minor::<Usd>::from_minor(250_000).into(),
            Minor::<Btc>::from_minor(1).into(),
            (-Minor::<AnyCurrency, FixedPoint<_, Signed>>::of_minor(CurrencyCode::USD, 5)).into(),
            Minor::<Usd>::from_minor(u64::MAX.into()).into(),
            sub_unit.into(),
            Minor::<AnyCurrency>::of_minor(CurrencyCode::Eur, 123_456).into(),
            Minor::<Jpy>::from_minor(1_500).into(),
            Minor::<Usdc>::from_minor(15_000_000).into(),
        ]
    }

    /// A currency standing alone, next to `Money`, which holds one too.
    async fn currency(&self) -> CurrencyInfo {
        CurrencyCode::Eur.into()
    }

    async fn echo_money(&self, input: MoneyInput) -> Money {
        let money: Quantity<AnyCurrency, FixedPoint<cala_units::UnitScale, Signed>> =
            input.try_into().unwrap();
        money.into()
    }

    async fn ltv(&self, value: Ltv) -> Ltv {
        value
    }

    async fn signed_ltv(&self, value: SignedLtv) -> SignedLtv {
        value
    }

    async fn days(&self, value: DaysCount) -> DaysCount {
        value
    }

    async fn decimal(&self, value: SignedDecimal) -> SignedDecimal {
        value
    }

    async fn code(&self, value: CurrencyCode) -> CurrencyCode {
        value
    }
}

fn schema() -> Schema<Query, EmptyMutation, EmptySubscription> {
    Schema::build(Query, EmptyMutation, EmptySubscription).finish()
}

fn run(query: &str) -> async_graphql::Response {
    futures::executor::block_on(schema().execute(query))
}

fn run_with(query: &str, variables: serde_json::Value) -> async_graphql::Response {
    let request = async_graphql::Request::new(query).variables(Variables::from_json(variables));
    futures::executor::block_on(schema().execute(request))
}

#[test]
fn the_schema_builds_with_a_unit_and_its_signed_form() {
    let sdl = schema().sdl();
    for expected in [
        "scalar Decimal",
        "scalar CurrencyCode",
        "scalar LtvPercent",
        "scalar SignedLtvPercent",
        "scalar Days",
        "type Money {",
        "input MoneyInput {",
    ] {
        assert!(sdl.contains(expected), "missing {expected} in\n{sdl}");
    }
    assert!(sdl.contains("number: Decimal!"));
    assert!(sdl.contains("currency: Currency!"));
    assert!(
        sdl.contains(
            "formatted(rounding: MoneyRounding! = EXACT, negative: NegativeStyle! = MINUS): String!"
        ),
        "{sdl}"
    );
    assert!(sdl.contains("enum MoneyRounding {"), "{sdl}");
    assert!(sdl.contains("enum NegativeStyle {"), "{sdl}");
    assert!(sdl.contains("isZero: Boolean!"), "{sdl}");
    assert!(sdl.contains("isNegative: Boolean!"), "{sdl}");
    assert!(sdl.contains("symbol: String!"), "{sdl}");
    assert!(sdl.contains("symbolFirst: Boolean!"), "{sdl}");
    assert!(!sdl.contains("display"), "{sdl}");
    assert!(sdl.contains("type Currency {"), "{sdl}");
    assert!(sdl.contains("decimalPlaces: Int!"));
    assert!(sdl.contains("isIso: Boolean!"));
    // The input still takes a bare code.
    assert!(sdl.contains("currency: CurrencyCode!"));
}

#[test]
fn money_rows_are_number_currency_and_formatted() {
    let response = run(
        "{ rows { number currency { code decimalPlaces isIso } formatted \
         thousand: formatted(rounding: THOUSAND, negative: PARENTHESES) } }",
    );
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let row = |number, code, places, iso, formatted, thousand| {
        json!({"number": number,
               "currency": {"code": code, "decimalPlaces": places, "isIso": iso},
               "formatted": formatted,
               "thousand": thousand})
    };
    assert_eq!(
        data["rows"],
        json!([
            row("2500.00", "USD", 2, true, "$2,500.00", "$3,000"),
            row("0.00000001", "BTC", 8, false, "₿0.00000001", "₿0"),
            row("-0.05", "USD", 2, true, "-$0.05", "$0"),
            row(
                "184467440737095516.15",
                "USD",
                2,
                true,
                "$184,467,440,737,095,516.15",
                "$184,467,440,737,096,000"
            ),
            row("54.945000000000", "USD", 2, true, "$54.945000000000", "$0"),
            row("1234.56", "EUR", 2, true, "€1.234,56", "€1.000"),
            row("1500", "JPY", 0, true, "¥1,500", "¥2,000"),
            // The code is the symbol: it follows the amount, set apart by a space.
            row("15.000000", "USDC", 6, false, "15.000000 USDC", "0 USDC"),
        ])
    );
}

#[test]
fn money_rounds_signs_and_flags_through_a_query() {
    let response = run(
        "{ rows { isZero isNegative currency { symbol symbolFirst } \
         whole: formatted(rounding: WHOLE) \
         accounting: formatted(negative: PARENTHESES) \
         both: formatted(rounding: WHOLE, negative: PARENTHESES) } }",
    );
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let rows = data["rows"].as_array().unwrap();
    // The third row is -0.05 USD.
    assert_eq!(
        rows[2],
        json!({"isZero": false, "isNegative": true,
               "currency": {"symbol": "$", "symbolFirst": true},
               "whole": "$0", "accounting": "($0.05)", "both": "$0"})
    );
    assert_eq!(
        rows[0],
        json!({"isZero": false, "isNegative": false,
               "currency": {"symbol": "$", "symbolFirst": true},
               "whole": "$2,500", "accounting": "$2,500.00", "both": "$2,500"})
    );
    assert_eq!(
        rows[7],
        json!({"isZero": false, "isNegative": false,
               "currency": {"symbol": "USDC", "symbolFirst": false},
               "whole": "15 USDC", "accounting": "15.000000 USDC", "both": "15 USDC"})
    );
    // A zero with places.
    let response = run_with(
        "query($m: MoneyInput!) { echoMoney(input: $m) { isZero isNegative formatted } }",
        json!({"m": {"number": "0.00", "currency": "USD"}}),
    );
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap(),
        json!({"echoMoney": {"isZero": true, "isNegative": false, "formatted": "$0.00"}})
    );
}

#[test]
fn a_currency_stands_alone_next_to_money() {
    let response = run("{ currency { code decimalPlaces isIso } }");
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap(),
        json!({"currency": {"code": "EUR", "decimalPlaces": 2, "isIso": true}})
    );
}

#[test]
fn money_input_reads_and_rejects() {
    fn input(number: serde_json::Value, currency: &str) -> Result<MoneyInput, String> {
        <MoneyInput as async_graphql::InputType>::parse(Some(json_value(
            json!({"number": number, "currency": currency}),
        )))
        .map_err(|e| e.into_server_error(Default::default()).message)
    }
    fn usd(i: MoneyInput) -> Result<Minor<Usd>, cala_units::graphql::MoneyInputError> {
        i.try_into()
    }
    fn any(i: MoneyInput) -> Result<Minor<AnyCurrency>, cala_units::graphql::MoneyInputError> {
        i.try_into()
    }
    fn signed(
        i: MoneyInput,
    ) -> Result<
        Minor<Usd, FixedPoint<cala_units::UnitScale, Signed>>,
        cala_units::graphql::MoneyInputError,
    > {
        i.try_into()
    }

    // A string with fewer places is widened.
    assert_eq!(
        usd(input(json!("1.5"), "USD").unwrap())
            .unwrap()
            .number()
            .to_string(),
        "1.50"
    );
    assert_eq!(
        usd(input(json!(3), "USD").unwrap())
            .unwrap()
            .number()
            .to_string(),
        "3.00"
    );
    // A digit past the scale is rejected, and the field is named.
    let err = usd(input(json!("1.505"), "USD").unwrap()).unwrap_err();
    assert_eq!(err.field, "number");
    assert!(!err.to_string().contains("1.505"));
    // Another code is rejected by a static currency, used by AnyCurrency.
    let err = usd(input(json!("1"), "EUR").unwrap()).unwrap_err();
    assert_eq!(err.field, "currency");
    assert_eq!(
        any(input(json!("1"), "EUR").unwrap()).unwrap().currency(),
        CurrencyCode::Eur
    );
    // Negative: rejected unsigned, read signed.
    assert_eq!(
        usd(input(json!("-1"), "USD").unwrap()).unwrap_err().field,
        "number"
    );
    assert!(
        signed(input(json!("-1.5"), "USD").unwrap())
            .unwrap()
            .number()
            .is_negative()
    );
    // A float, or an unknown code, is not an input at all.
    assert!(input(json!(1.5), "USD").is_err());
    assert!(input(json!("1"), "ZZZ").is_err());
}

#[test]
fn decimal_input() {
    let ok = |v: Value| SignedDecimal::parse(v).map(|d| d.to_string()).ok();
    assert_eq!(ok(text("1.50")).as_deref(), Some("1.50"));
    assert_eq!(ok(json_value(json!(150))).as_deref(), Some("150"));
    assert_eq!(ok(json_value(json!(-3))).as_deref(), Some("-3"));
    assert_eq!(ok(json_value(json!(1.5))), None);
    assert_eq!(ok(Value::Boolean(true)), None);
    assert_eq!(ok(text("abc")), None);
    // The message does not echo the input.
    let err = SignedDecimal::parse(text("secret-abc")).unwrap_err();
    let message = err.into_server_error(Default::default()).message;
    assert!(
        message.contains("Decimal") && !message.contains("secret"),
        "{message}"
    );
}

#[test]
fn currency_code_input() {
    assert_eq!(CurrencyCode::parse(text("USD")).unwrap(), CurrencyCode::USD);
    assert!(CurrencyCode::parse(text("ZZZ")).is_err());
    assert!(CurrencyCode::parse(json_value(json!(1))).is_err());
    assert_eq!(CurrencyCode::USD.to_value(), text("USD"));
}

#[test]
fn a_unit_scalar_is_named_from_its_unit() {
    assert_eq!(<Ltv as TypeName>::type_name(), "LtvPercent");
    assert_eq!(<SignedLtv as TypeName>::type_name(), "SignedLtvPercent");
    assert_eq!(<DaysCount as async_graphql::InputType>::type_name(), "Days");
}

#[test]
fn a_unit_scalar_writes_the_full_scale_and_reads_strictly() {
    let eighty = Ltv::parse(text("80")).unwrap();
    assert_eq!(eighty.to_value(), text("80.000000000000"));
    assert_eq!(Ltv::parse(json_value(json!(80))).unwrap(), eighty);
    assert_eq!(
        Ltv::parse(text("80.5")).unwrap().to_value(),
        text("80.500000000000")
    );
    assert!(Ltv::parse(json_value(json!(80.5))).is_err());
    assert!(Ltv::parse(text("-1")).is_err());
    assert!(Ltv::parse(text("1.0000000000001")).is_err());
    assert!(Ltv::parse(text("1.000000000000")).is_ok());

    assert_eq!(DaysCount::parse(text("30")).unwrap().to_value(), text("30"));
    assert_eq!(
        DaysCount::parse(json_value(json!(30))).unwrap().to_value(),
        text("30")
    );
    assert!(DaysCount::parse(text("30.5")).is_err());

    let signed = SignedLtv::parse(text("-1.5")).unwrap();
    assert_eq!(signed.to_value(), text("-1.500000000000"));
    // The message names the scalar and not the input.
    let message = Ltv::parse(text("secret"))
        .unwrap_err()
        .into_server_error(Default::default())
        .message;
    assert!(
        message.contains("LtvPercent") && !message.contains("secret"),
        "{message}"
    );
}

#[test]
fn values_pass_through_a_query() {
    let response = run_with(
        "query($v: LtvPercent!, $s: SignedLtvPercent!, $d: Days!) \
         { ltv(value: $v) signedLtv(value: $s) days(value: $d) }",
        json!({"v": "80", "s": "-1.5", "d": 30}),
    );
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap(),
        json!({"ltv": "80.000000000000", "signedLtv": "-1.500000000000", "days": "30"})
    );
    let response = run_with(
        "query($m: MoneyInput!) { echoMoney(input: $m) \
         { number currency { code decimalPlaces isIso } formatted } }",
        json!({"m": {"number": "-1.5", "currency": "USD"}}),
    );
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap(),
        json!({"echoMoney": {
            "number": "-1.50",
            "currency": {"code": "USD", "decimalPlaces": 2, "isIso": true},
            "formatted": "-$1.50"
        }})
    );
    // A float literal is rejected.
    assert!(!run("{ ltv(value: 80.5) }").errors.is_empty());
}

#[test]
fn zero_and_sign_flags_follow_the_exact_number() {
    for (number, zero, negative) in [
        ("0.00", true, false),
        ("-0.05", false, true),
        ("0.00000001", false, false),
    ] {
        let response = run_with(
            "query($m: MoneyInput!) { echoMoney(input: $m) { isZero isNegative } }",
            json!({"m": {"number": number, "currency": "BTC"}}),
        );
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(
            response.data.into_json().unwrap(),
            json!({"echoMoney": {"isZero": zero, "isNegative": negative}}),
            "{number}"
        );
    }
}

#[test]
fn a_currency_has_its_symbol_and_where_it_goes() {
    for (code, symbol, first) in [
        ("USD", "$", true),
        ("EUR", "€", true),
        ("BTC", "₿", true),
        ("AED", "د.إ", false),
        ("USDC", "USDC", false),
    ] {
        let info = CurrencyInfo::from(code.parse::<CurrencyCode>().unwrap());
        assert_eq!(
            (info.symbol(), info.symbol_first()),
            (symbol, first),
            "{code}"
        );
    }
}
