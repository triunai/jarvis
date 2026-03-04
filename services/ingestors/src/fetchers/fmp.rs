use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

// -- FMP API response types ---------------------------------------------------

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FmpIncomeStatement {
    pub date: String,
    pub symbol: String,
    pub period: String,
    pub revenue: Option<f64>,
    pub cost_of_revenue: Option<f64>,
    pub gross_profit: Option<f64>,
    pub operating_income: Option<f64>,
    pub net_income: Option<f64>,
    pub ebitda: Option<f64>,
    pub interest_expense: Option<f64>,
    pub weighted_average_shs_out: Option<f64>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FmpBalanceSheet {
    pub date: String,
    pub symbol: String,
    pub period: String,
    pub total_assets: Option<f64>,
    pub total_current_assets: Option<f64>,
    pub total_liabilities: Option<f64>,
    pub total_current_liabilities: Option<f64>,
    pub total_stockholders_equity: Option<f64>,
    #[serde(default)]
    pub total_debt: Option<f64>,
    #[serde(default)]
    pub net_debt: Option<f64>,
    pub cash_and_cash_equivalents: Option<f64>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FmpCashFlow {
    pub date: String,
    pub symbol: String,
    pub period: String,
    pub free_cash_flow: Option<f64>,
    pub common_dividends_paid: Option<f64>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FmpProfile {
    pub symbol: String,
    pub price: Option<f64>,
    pub market_cap: Option<f64>,
    pub company_name: Option<String>,
}

// -- Merged typed record ------------------------------------------------------

#[derive(Debug, Clone)]
pub struct MergedFinancials {
    pub ticker: String,
    pub period_type: String,
    pub period_date: NaiveDate,
    pub revenue: Option<f64>,
    pub cogs: Option<f64>,
    pub gross_profit: Option<f64>,
    pub operating_income: Option<f64>,
    pub net_income: Option<f64>,
    pub ebitda: Option<f64>,
    pub interest_expense: Option<f64>,
    pub total_assets: Option<f64>,
    pub current_assets: Option<f64>,
    pub total_liabilities: Option<f64>,
    pub current_liabilities: Option<f64>,
    pub total_equity: Option<f64>,
    pub total_debt: Option<f64>,
    pub net_debt: Option<f64>,
    pub cash: Option<f64>,
    pub fcf: Option<f64>,
    pub dividends_paid: Option<f64>,
    pub shares_outstanding: Option<f64>,
    pub market_cap: Option<f64>,
    pub enterprise_value: Option<f64>,
    pub stock_price: Option<f64>,
}

pub fn parse_fmp_date(date_str: &str) -> Result<NaiveDate, chrono::ParseError> {
    NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
}

pub fn map_period_type(fmp_period: &str) -> &'static str {
    match fmp_period {
        "FY" => "annual",
        _ => "quarterly",
    }
}

pub fn merge_statements(
    income: &FmpIncomeStatement,
    balance: &FmpBalanceSheet,
    cashflow: &FmpCashFlow,
    profile: Option<&FmpProfile>,
) -> Result<MergedFinancials, chrono::ParseError> {
    let period_date = parse_fmp_date(&income.date)?;

    Ok(MergedFinancials {
        ticker: income.symbol.clone(),
        period_type: map_period_type(&income.period).to_string(),
        period_date,
        revenue: income.revenue,
        cogs: income.cost_of_revenue,
        gross_profit: income.gross_profit,
        operating_income: income.operating_income,
        net_income: income.net_income,
        ebitda: income.ebitda,
        interest_expense: income.interest_expense,
        total_assets: balance.total_assets,
        current_assets: balance.total_current_assets,
        total_liabilities: balance.total_liabilities,
        current_liabilities: balance.total_current_liabilities,
        total_equity: balance.total_stockholders_equity,
        total_debt: balance.total_debt,
        net_debt: balance.net_debt,
        cash: balance.cash_and_cash_equivalents,
        fcf: cashflow.free_cash_flow,
        dividends_paid: cashflow.common_dividends_paid,
        shares_outstanding: income.weighted_average_shs_out,
        market_cap: profile.and_then(|p| p.market_cap),
        enterprise_value: None,
        stock_price: profile.and_then(|p| p.price),
    })
}

// -- FMP HTTP Client ----------------------------------------------------------

const FMP_BASE: &str = "https://financialmodelingprep.com/stable";

pub struct FmpClient {
    http: reqwest::Client,
    api_key: String,
}

impl FmpClient {
    pub fn new(api_key: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            api_key,
        }
    }

    pub async fn income_statements(
        &self,
        ticker: &str,
        period: &str,
    ) -> Result<Vec<FmpIncomeStatement>, reqwest::Error> {
        let url = format!(
            "{}/income-statement?symbol={}&period={}&apikey={}",
            FMP_BASE, ticker, period, self.api_key
        );
        self.http.get(&url).send().await?.json().await
    }

    pub async fn balance_sheets(
        &self,
        ticker: &str,
        period: &str,
    ) -> Result<Vec<FmpBalanceSheet>, reqwest::Error> {
        let url = format!(
            "{}/balance-sheet-statement?symbol={}&period={}&apikey={}",
            FMP_BASE, ticker, period, self.api_key
        );
        self.http.get(&url).send().await?.json().await
    }

    pub async fn cash_flows(
        &self,
        ticker: &str,
        period: &str,
    ) -> Result<Vec<FmpCashFlow>, reqwest::Error> {
        let url = format!(
            "{}/cash-flow-statement?symbol={}&period={}&apikey={}",
            FMP_BASE, ticker, period, self.api_key
        );
        self.http.get(&url).send().await?.json().await
    }

    pub async fn profile(
        &self,
        ticker: &str,
    ) -> Result<Vec<FmpProfile>, reqwest::Error> {
        let url = format!(
            "{}/profile?symbol={}&apikey={}",
            FMP_BASE, ticker, self.api_key
        );
        self.http.get(&url).send().await?.json().await
    }
}

// -- Tests --------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_fmp_income_statement() {
        let json = r#"{
            "date": "2024-12-31",
            "symbol": "CVX",
            "period": "FY",
            "revenue": 196913000000,
            "costOfRevenue": 159740000000,
            "grossProfit": 37173000000,
            "operatingIncome": 24279000000,
            "netIncome": 17661000000,
            "ebitda": 38706000000,
            "interestExpense": 824000000,
            "weightedAverageShsOut": 1843000000
        }"#;

        let stmt: FmpIncomeStatement = serde_json::from_str(json).unwrap();
        assert_eq!(stmt.symbol, "CVX");
        assert_eq!(stmt.revenue, Some(196_913_000_000.0));
        assert_eq!(stmt.net_income, Some(17_661_000_000.0));
    }

    #[test]
    fn test_parse_fmp_balance_sheet() {
        let json = r#"{
            "date": "2024-12-31",
            "symbol": "CVX",
            "period": "FY",
            "totalAssets": 256938000000,
            "totalCurrentAssets": 28504000000,
            "totalLiabilities": 107065000000,
            "totalCurrentLiabilities": 33728000000,
            "totalStockholdersEquity": 149873000000,
            "totalDebt": 29023000000,
            "netDebt": 20234000000,
            "cashAndCashEquivalents": 8789000000
        }"#;

        let bs: FmpBalanceSheet = serde_json::from_str(json).unwrap();
        assert_eq!(bs.symbol, "CVX");
        assert_eq!(bs.total_assets, Some(256_938_000_000.0));
        assert_eq!(bs.total_stockholders_equity, Some(149_873_000_000.0));
    }

    #[test]
    fn test_parse_fmp_date() {
        let date = parse_fmp_date("2024-12-31").unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2024, 12, 31).unwrap());
    }

    #[test]
    fn test_map_period_type() {
        assert_eq!(map_period_type("FY"), "annual");
        assert_eq!(map_period_type("Q1"), "quarterly");
    }

    #[test]
    fn test_merge_statements() {
        let income = FmpIncomeStatement {
            date: "2024-12-31".to_string(),
            symbol: "CVX".to_string(),
            period: "FY".to_string(),
            revenue: Some(196_913_000_000.0),
            cost_of_revenue: Some(159_740_000_000.0),
            gross_profit: Some(37_173_000_000.0),
            operating_income: Some(24_279_000_000.0),
            net_income: Some(17_661_000_000.0),
            ebitda: Some(38_706_000_000.0),
            interest_expense: Some(824_000_000.0),
            weighted_average_shs_out: Some(1_843_000_000.0),
        };
        let balance = FmpBalanceSheet {
            date: "2024-12-31".to_string(),
            symbol: "CVX".to_string(),
            period: "FY".to_string(),
            total_assets: Some(256_938_000_000.0),
            total_current_assets: Some(28_504_000_000.0),
            total_liabilities: Some(107_065_000_000.0),
            total_current_liabilities: Some(33_728_000_000.0),
            total_stockholders_equity: Some(149_873_000_000.0),
            total_debt: Some(29_023_000_000.0),
            net_debt: Some(20_234_000_000.0),
            cash_and_cash_equivalents: Some(8_789_000_000.0),
        };
        let cashflow = FmpCashFlow {
            date: "2024-12-31".to_string(),
            symbol: "CVX".to_string(),
            period: "FY".to_string(),
            free_cash_flow: Some(15_231_000_000.0),
            common_dividends_paid: Some(-11_200_000_000.0),
        };
        let profile = FmpProfile {
            symbol: "CVX".to_string(),
            price: Some(157.42),
            market_cap: Some(290_123_000_000.0),
            company_name: Some("Chevron Corporation".to_string()),
        };

        let merged = merge_statements(&income, &balance, &cashflow, Some(&profile)).unwrap();

        assert_eq!(merged.ticker, "CVX");
        assert_eq!(merged.period_type, "annual");
        assert_eq!(merged.revenue, Some(196_913_000_000.0));
        assert_eq!(merged.fcf, Some(15_231_000_000.0));
        assert_eq!(merged.stock_price, Some(157.42));
        assert_eq!(merged.market_cap, Some(290_123_000_000.0));
    }
}
