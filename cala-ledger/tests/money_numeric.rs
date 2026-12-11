//! `cala-units`'s Postgres `NUMERIC` codec against a real database: the
//! exponent survives a round trip, and Postgres aligns scales itself.

mod helpers;

use cala_units::SignedDecimal;

fn value(text: &str) -> SignedDecimal {
    text.parse().unwrap()
}

fn parts(v: SignedDecimal) -> (bool, u128, i8) {
    (v.is_negative(), v.unscaled(), v.scale())
}

#[tokio::test]
async fn numeric_round_trip_keeps_units_and_exponent() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let cases = [
        "0",
        "7",
        "-7",
        "1.50",
        "-0.05",
        "0.00",
        "12.34567890",
        "0.00000001",
        "1.00000000000",
        "123456789.12345678901",
        "0.00000000000000000000000000000000000001",
        "-3.40282366920938463463374607431768211455",
        "340282366920938463463374607431768211455",
    ];
    for text in cases {
        let sent = value(text);
        let back: SignedDecimal = sqlx::query_scalar("SELECT $1::numeric")
            .bind(sent)
            .fetch_one(&pool)
            .await?;
        assert_eq!(parts(back), parts(sent), "{text}");
        assert_eq!(back.to_string(), text);
    }
    Ok(())
}

#[tokio::test]
async fn numeric_addition_is_exact_at_the_finer_exponent() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let sum: SignedDecimal = sqlx::query_scalar("SELECT $1::numeric + $2::numeric")
        .bind(value("1.23456789"))
        .bind(value("0.00000000001"))
        .fetch_one(&pool)
        .await?;
    assert_eq!(sum.to_string(), "1.23456789001");
    assert_eq!(sum.scale(), 11);
    Ok(())
}

#[tokio::test]
async fn numeric_sum_over_mixed_exponents() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let values = vec![
        value("1"),
        value("0.5"),
        value("-0.00000001"),
        value("2.000"),
    ];
    let sum: SignedDecimal = sqlx::query_scalar("SELECT SUM(x) FROM unnest($1::numeric[]) AS x")
        .bind(&values)
        .fetch_one(&pool)
        .await?;
    assert_eq!(sum.to_string(), "3.49999999");
    assert_eq!(sum.scale(), 8);
    Ok(())
}

#[tokio::test]
async fn coalesce_keeps_the_exponent() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let sum: SignedDecimal = sqlx::query_scalar("SELECT COALESCE(NULL::numeric, 0) + $1::numeric")
        .bind(value("1.500"))
        .fetch_one(&pool)
        .await?;
    assert_eq!(parts(sum), (false, 1500, 3));
    Ok(())
}

#[tokio::test]
async fn numeric_array_round_trip() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let values = vec![
        value("1.50"),
        value("-0.001"),
        value("0"),
        value("12345678"),
    ];
    let back: Vec<SignedDecimal> = sqlx::query_scalar("SELECT $1::numeric[]")
        .bind(&values)
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        back.into_iter().map(parts).collect::<Vec<_>>(),
        values.into_iter().map(parts).collect::<Vec<_>>()
    );
    Ok(())
}

/// The types are declared by OID, so sqlx never looks them up by name. A
/// lookup happens between parsing and binding an array argument and drops
/// an unnamed prepared statement (see the next test).
#[test]
fn numeric_is_declared_by_oid() {
    use cala_units::{currencies::Usd, FixedPoint, Money, SubUnitScale};
    use sqlx::postgres::{types::Oid, PgHasArrayType, Postgres};
    use sqlx::Type;

    let numeric = Some(Oid(1700));
    assert_eq!(
        <SignedDecimal as Type<Postgres>>::type_info().oid(),
        numeric
    );
    assert_eq!(
        <cala_units::Decimal as Type<Postgres>>::type_info().oid(),
        numeric
    );
    assert_eq!(
        <Money<Usd, FixedPoint<SubUnitScale<10>>> as Type<Postgres>>::type_info().oid(),
        numeric
    );
    assert_eq!(
        <SignedDecimal as PgHasArrayType>::array_type_info().oid(),
        Some(Oid(1231))
    );
}

/// On a fresh connection (empty type cache), inside a transaction, a
/// non-persistent statement (the unnamed prepared statement es-entity uses
/// under a sampled trace) binds a decimal array. With `numeric` declared by
/// name, sqlx looked the element type up between Parse and Bind, which
/// dropped the unnamed statement: "unnamed prepared statement does not
/// exist" (SQLSTATE 26000).
#[tokio::test]
async fn numeric_array_binds_in_a_transaction_without_persistence() -> anyhow::Result<()> {
    use sqlx::Connection as _;

    let mut conn = sqlx::PgConnection::connect(&std::env::var("PG_CON")?).await?;
    let mut tx = conn.begin().await?;
    let values = vec![value("1.5"), value("2")];
    let back: Vec<SignedDecimal> = sqlx::query_scalar("SELECT $1::numeric[]")
        .bind(&values)
        .persistent(false)
        .fetch_one(&mut *tx)
        .await?;
    assert_eq!(
        back.into_iter().map(parts).collect::<Vec<_>>(),
        values.into_iter().map(parts).collect::<Vec<_>>()
    );
    tx.rollback().await?;
    conn.close().await?;
    Ok(())
}

#[tokio::test]
async fn unsigned_decimal_rejects_negative_numeric() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let result: Result<cala_units::Decimal, _> = sqlx::query_scalar("SELECT '-1.5'::numeric")
        .fetch_one(&pool)
        .await;
    assert!(result.is_err());
    let result: Result<SignedDecimal, _> = sqlx::query_scalar("SELECT 'NaN'::numeric")
        .fetch_one(&pool)
        .await;
    assert!(result.is_err());
    Ok(())
}
