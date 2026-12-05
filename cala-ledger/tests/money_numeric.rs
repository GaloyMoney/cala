//! `cala-money`'s Postgres `NUMERIC` codec against a real database: the
//! exponent survives a round trip, and Postgres aligns scales itself.

mod helpers;

use cala_money::SignedDecimal;

fn value(text: &str) -> SignedDecimal {
    text.parse().unwrap()
}

fn parts(v: SignedDecimal) -> (bool, u128, u8) {
    (v.is_negative(), v.units(), v.exponent())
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
    assert_eq!(sum.exponent(), 11);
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
    assert_eq!(sum.exponent(), 8);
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

#[tokio::test]
async fn unsigned_decimal_rejects_negative_numeric() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let result: Result<cala_money::Decimal, _> = sqlx::query_scalar("SELECT '-1.5'::numeric")
        .fetch_one(&pool)
        .await;
    assert!(result.is_err());
    let result: Result<SignedDecimal, _> = sqlx::query_scalar("SELECT 'NaN'::numeric")
        .fetch_one(&pool)
        .await;
    assert!(result.is_err());
    Ok(())
}
