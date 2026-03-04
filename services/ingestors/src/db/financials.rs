use sqlx::PgPool;
use crate::fetchers::fmp::MergedFinancials;

pub async fn upsert_raw_json(
    pool: &PgPool,
    ticker: &str,
    period_type: &str,
    period_date: chrono::NaiveDate,
    source: &str,
    payload: &serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO financials_raw_json (ticker, period_type, period_date, source, payload)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (ticker, period_type, period_date, source)
        DO UPDATE SET payload = $5, fetched_at = now()
        "#,
    )
    .bind(ticker)
    .bind(period_type)
    .bind(period_date)
    .bind(source)
    .bind(payload)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn upsert_typed(
    pool: &PgPool,
    f: &MergedFinancials,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO financials_typed (
            ticker, period_type, period_date,
            revenue, cogs, gross_profit, operating_income, net_income, ebitda, interest_expense,
            total_assets, current_assets, total_liabilities, current_liabilities, total_equity,
            total_debt, net_debt, cash,
            fcf, dividends_paid,
            shares_outstanding
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21)
        ON CONFLICT (ticker, period_type, period_date)
        DO UPDATE SET
            revenue=$4, cogs=$5, gross_profit=$6, operating_income=$7, net_income=$8,
            ebitda=$9, interest_expense=$10,
            total_assets=$11, current_assets=$12, total_liabilities=$13, current_liabilities=$14,
            total_equity=$15, total_debt=$16, net_debt=$17, cash=$18,
            fcf=$19, dividends_paid=$20,
            shares_outstanding=$21,
            updated_at=now()
        "#,
    )
    .bind(&f.ticker)
    .bind(&f.period_type)
    .bind(f.period_date)
    .bind(f.revenue)
    .bind(f.cogs)
    .bind(f.gross_profit)
    .bind(f.operating_income)
    .bind(f.net_income)
    .bind(f.ebitda)
    .bind(f.interest_expense)
    .bind(f.total_assets)
    .bind(f.current_assets)
    .bind(f.total_liabilities)
    .bind(f.current_liabilities)
    .bind(f.total_equity)
    .bind(f.total_debt)
    .bind(f.net_debt)
    .bind(f.cash)
    .bind(f.fcf)
    .bind(f.dividends_paid)
    .bind(f.shares_outstanding)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn upsert_market_snapshot(
    pool: &PgPool,
    ticker: &str,
    stock_price: Option<f64>,
    market_cap: Option<f64>,
    enterprise_value: Option<f64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO market_snapshot (ticker, stock_price, market_cap, enterprise_value)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (ticker)
        DO UPDATE SET
            stock_price = $2,
            market_cap = $3,
            enterprise_value = $4,
            fetched_at = now()
        "#,
    )
    .bind(ticker)
    .bind(stock_price)
    .bind(market_cap)
    .bind(enterprise_value)
    .execute(pool)
    .await?;
    Ok(())
}
