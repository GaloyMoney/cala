//! `cala-units`'s other Postgres adapters against a real database: money at a
//! static scale in a `BIGINT`, a currency code as text, and money with a
//! runtime currency as `JSONB`.

mod helpers;

use cala_units::{
    aliases::SignedAnyMinorUnits,
    currencies::{Btc, Usd},
    AnyCurrency, CurrencyCode, CurrencyInfo, DecimalAt, Money, NonZero, Quantity, Signed,
};

fn milli_sats(negative: bool, units: u128) -> Money<Btc, DecimalAt<11, Signed>> {
    Quantity::new(DecimalAt::<11, Signed>::from_parts(negative, units), Btc)
}

#[tokio::test]
async fn bigint_round_trip_for_unit_amounts() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    for units in [0u128, 1, 150, i64::MAX as u128] {
        let sent = Money::<Usd>::from_minor(units);
        let back: Money<Usd> = sqlx::query_scalar("SELECT $1::bigint")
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
        let sent = milli_sats(negative, units);
        let back: Money<Btc, DecimalAt<11, Signed>> = sqlx::query_scalar("SELECT $1::bigint")
            .bind(sent)
            .fetch_one(&pool)
            .await?;
        assert_eq!(back, sent);
    }
    let one = Money::<Usd>::from_minor(1).non_zero().expect("not zero");
    let back: NonZero<Money<Usd>> = sqlx::query_scalar("SELECT $1::bigint")
        .bind(one)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back.get().number().unscaled(), 1);
    Ok(())
}

#[tokio::test]
async fn bigint_arithmetic_and_arrays() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let sum: Money<Usd> = sqlx::query_scalar("SELECT $1::bigint + $2::bigint")
        .bind(Money::<Usd>::from_minor(150))
        .bind(Money::<Usd>::from_minor(25))
        .fetch_one(&pool)
        .await?;
    assert_eq!(sum.number().unscaled(), 175);

    let amounts = vec![
        Money::<Usd>::from_minor(1),
        Money::<Usd>::from_minor(2),
        Money::<Usd>::from_minor(3),
    ];
    let total: Money<Usd> =
        sqlx::query_scalar("SELECT SUM(x)::bigint FROM unnest($1::bigint[]) AS x")
            .bind(&amounts)
            .fetch_one(&pool)
            .await?;
    assert_eq!(total.number().unscaled(), 6);
    let back: Vec<Money<Usd>> = sqlx::query_scalar("SELECT $1::bigint[]")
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
    let too_large = Money::<Usd>::from_minor(i64::MAX as u128 + 1);
    let written = sqlx::query_scalar::<_, i64>("SELECT $1::bigint")
        .bind(too_large)
        .fetch_one(&pool)
        .await;
    assert!(written.is_err());
    // A negative value is not unsigned money.
    let negative = sqlx::query_scalar::<_, Money<Usd>>("SELECT (-1)::bigint")
        .fetch_one(&pool)
        .await;
    assert!(negative.is_err());
    // Zero is not a non-zero value.
    let zero = sqlx::query_scalar::<_, NonZero<Money<Usd>>>("SELECT 0::bigint")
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
    let sent: Money<AnyCurrency, DecimalAt<2>> =
        Quantity::new(DecimalAt::<2>::from_unscaled(150), CurrencyCode::USD);
    let back: Money<AnyCurrency, DecimalAt<2>> = sqlx::query_scalar("SELECT $1::jsonb")
        .bind(sent)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back, sent);
    let number: String = sqlx::query_scalar("SELECT $1::jsonb ->> 'number'")
        .bind(sent)
        .fetch_one(&pool)
        .await?;
    assert_eq!(number, "1.50");
    let currency: String = sqlx::query_scalar("SELECT $1::jsonb ->> 'unit'")
        .bind(sent)
        .fetch_one(&pool)
        .await?;
    assert_eq!(currency, "USD");

    let signed: Money<AnyCurrency, DecimalAt<8, Signed>> = Quantity::new(
        DecimalAt::<8, Signed>::from_parts(true, 7),
        CurrencyCode::BTC,
    );
    let back: Money<AnyCurrency, DecimalAt<8, Signed>> = sqlx::query_scalar("SELECT $1::jsonb")
        .bind(signed)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back, signed);

    // Minor units of a runtime currency are stored as the decimal number,
    // which casts to `numeric`, next to the unit. What is known of the
    // currency is not repeated in the value.
    let minor = Money::<AnyCurrency>::of_minor(CurrencyCode::USD, 150);
    let cents: i64 = sqlx::query_scalar("SELECT (($1::jsonb ->> 'number')::numeric * 100)::bigint")
        .bind(minor)
        .fetch_one(&pool)
        .await?;
    assert_eq!(cents, 150);
    let has_currency: bool = sqlx::query_scalar("SELECT $1::jsonb ? 'currency'")
        .bind(minor)
        .fetch_one(&pool)
        .await?;
    assert!(!has_currency);
    let back: Money<AnyCurrency> = sqlx::query_scalar("SELECT $1::jsonb")
        .bind(minor)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back, minor);
    // A value stored with the `currency` block money used to carry still
    // reads.
    let old: Money<AnyCurrency> = sqlx::query_scalar(
        r#"SELECT '{"number": "1.50", "unit": "USD", "currency":
            {"code": "USD", "minor_units_per_major": 100, "is_iso": true}}'::jsonb"#,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(old, minor);
    let signed_minor = -SignedAnyMinorUnits::of_minor(CurrencyCode::BTC, 5);
    let back: SignedAnyMinorUnits = sqlx::query_scalar("SELECT $1::jsonb")
        .bind(signed_minor)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back, signed_minor);
    // A stored value with more places than the currency has is refused.
    let refused: Result<Money<AnyCurrency>, _> =
        sqlx::query_scalar(r#"SELECT '{"number": "1.505", "unit": "USD"}'::jsonb"#)
            .fetch_one(&pool)
            .await;
    assert!(refused.is_err());

    // A floating runtime amount has the same form.
    let floating: Money<AnyCurrency, cala_units::Decimal> =
        Quantity::new("1.50".parse()?, CurrencyCode::USD);
    let value: String = sqlx::query_scalar("SELECT $1::jsonb ->> 'number'")
        .bind(floating)
        .fetch_one(&pool)
        .await?;
    assert_eq!(value, "1.50");
    Ok(())
}

#[tokio::test]
async fn a_standalone_currency_is_jsonb() -> anyhow::Result<()> {
    let pool = helpers::init_pool().await?;
    let usd = CurrencyInfo::from(CurrencyCode::USD);
    let back: CurrencyInfo = sqlx::query_scalar("SELECT $1::jsonb")
        .bind(usd)
        .fetch_one(&pool)
        .await?;
    assert_eq!(back, usd);
    let is_iso: bool = sqlx::query_scalar("SELECT ($1::jsonb ->> 'is_iso')::boolean")
        .bind(usd)
        .fetch_one(&pool)
        .await?;
    assert!(is_iso);
    let code: String = sqlx::query_scalar("SELECT $1::jsonb ->> 'code'")
        .bind(usd)
        .fetch_one(&pool)
        .await?;
    assert_eq!(code, "USD");
    let refused: Result<CurrencyInfo, _> = sqlx::query_scalar(
        r#"SELECT '{"code": "USD", "minor_units_per_major": 100, "is_iso": false}'::jsonb"#,
    )
    .fetch_one(&pool)
    .await;
    assert!(refused.is_err());
    Ok(())
}
