//! `cala-money`'s other Postgres adapters against a real database: unit
//! amounts in a `BIGINT`, a currency code as text, and an amount with a
//! runtime currency as `JSONB`.

mod helpers;

use cala_money::{
    currencies::{Btc, Usd},
    Amount, AnyCurrency, CurrencyCode, NonZeroAmount, SignedAmount,
};

#[tokio::test]
async fn bigint_round_trip_for_unit_amounts() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    for units in [0u128, 1, 150, i64::MAX as u128] {
        let sent = Amount::<Usd>::from_units(units);
        let back: Amount<Usd> = sqlx::query_scalar("SELECT $1::bigint")
            .bind(sent)
            .fetch_one(&pool)
            .await?;
        assert_eq!(back, sent);
    }
    for (negative, units) in [
        (false, 0u128),
        (true, 7),
        (false, 7),
        (true, i64::MAX as u128),
    ] {
        let sent = SignedAmount::<Btc, 3>::new(negative, units);
        let back: SignedAmount<Btc, 3> = sqlx::query_scalar("SELECT $1::bigint")
            .bind(sent)
            .fetch_one(&pool)
            .await?;
        assert_eq!(back, sent);
    }
    let one = Amount::<Usd>::from_units(1).non_zero().expect("not zero");
    let back: NonZeroAmount<Usd> = sqlx::query_scalar("SELECT $1::bigint")
        .bind(one)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back.get().units(), 1);
    Ok(())
}

#[tokio::test]
async fn bigint_arithmetic_and_arrays() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let sum: Amount<Usd> = sqlx::query_scalar("SELECT $1::bigint + $2::bigint")
        .bind(Amount::<Usd>::from_units(150))
        .bind(Amount::<Usd>::from_units(25))
        .fetch_one(&pool)
        .await?;
    assert_eq!(sum.units(), 175);

    let amounts = vec![
        Amount::<Usd>::from_units(1),
        Amount::<Usd>::from_units(2),
        Amount::<Usd>::from_units(3),
    ];
    let total: Amount<Usd> =
        sqlx::query_scalar("SELECT SUM(x)::bigint FROM unnest($1::bigint[]) AS x")
            .bind(&amounts)
            .fetch_one(&pool)
            .await?;
    assert_eq!(total.units(), 6);
    let back: Vec<Amount<Usd>> = sqlx::query_scalar("SELECT $1::bigint[]")
        .bind(&amounts)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back, amounts);
    Ok(())
}

#[tokio::test]
async fn bigint_rejects_what_does_not_fit() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    // Above the column's range: an error when writing, never a wrapped value.
    let too_large = Amount::<Usd>::from_units(i64::MAX as u128 + 1);
    let written = sqlx::query_scalar::<_, i64>("SELECT $1::bigint")
        .bind(too_large)
        .fetch_one(&pool)
        .await;
    assert!(written.is_err());
    // A negative value is not an unsigned amount.
    let negative = sqlx::query_scalar::<_, Amount<Usd>>("SELECT (-1)::bigint")
        .fetch_one(&pool)
        .await;
    assert!(negative.is_err());
    // Zero is not a non-zero amount.
    let zero = sqlx::query_scalar::<_, NonZeroAmount<Usd>>("SELECT 0::bigint")
        .fetch_one(&pool)
        .await;
    assert!(zero.is_err());
    Ok(())
}

#[tokio::test]
async fn currency_code_is_text() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    for code in [CurrencyCode::USD, CurrencyCode::BTC, CurrencyCode::Usdc] {
        let back: CurrencyCode = sqlx::query_scalar("SELECT $1::text")
            .bind(code)
            .fetch_one(&pool)
            .await?;
        assert_eq!(back, code);
        let back: CurrencyCode = sqlx::query_scalar("SELECT $1::varchar")
            .bind(code)
            .fetch_one(&pool)
            .await?;
        assert_eq!(back, code);
    }
    let text: String = sqlx::query_scalar("SELECT $1::text")
        .bind(CurrencyCode::USD)
        .fetch_one(&pool)
        .await?;
    assert_eq!(text, "USD");

    let codes = vec![CurrencyCode::USD, CurrencyCode::BTC];
    let back: Vec<CurrencyCode> = sqlx::query_scalar("SELECT $1::text[]")
        .bind(&codes)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back, codes);

    let unknown = sqlx::query_scalar::<_, CurrencyCode>("SELECT 'usd'::text")
        .fetch_one(&pool)
        .await;
    assert!(unknown.is_err());
    Ok(())
}

#[tokio::test]
async fn a_runtime_amount_is_jsonb() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let sent = Amount::<AnyCurrency>::of(CurrencyCode::USD, 150);
    let back: Amount<AnyCurrency> = sqlx::query_scalar("SELECT $1::jsonb")
        .bind(sent)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back, sent);
    let units: i64 = sqlx::query_scalar("SELECT ($1::jsonb ->> 'units')::bigint")
        .bind(sent)
        .fetch_one(&pool)
        .await?;
    assert_eq!(units, 150);
    let currency: String = sqlx::query_scalar("SELECT $1::jsonb ->> 'currency'")
        .bind(sent)
        .fetch_one(&pool)
        .await?;
    assert_eq!(currency, "USD");

    let signed = SignedAmount::<AnyCurrency>::of(CurrencyCode::BTC, true, 7);
    let back: SignedAmount<AnyCurrency> = sqlx::query_scalar("SELECT $1::jsonb")
        .bind(signed)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back, signed);
    Ok(())
}
