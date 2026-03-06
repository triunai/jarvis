use serde::Serialize;

/// Input: one period of typed financials (read from DB)
#[derive(Debug, Clone)]
pub struct FinancialsInput {
    pub ticker: String,
    pub net_income: Option<f64>,
    pub shares_outstanding: Option<f64>,
    pub stock_price: Option<f64>,
    pub market_cap: Option<f64>,
    pub total_equity: Option<f64>,
    pub fcf: Option<f64>,
    // Phase 1 additions:
    pub total_debt: Option<f64>,
    pub cash: Option<f64>,
    pub current_assets: Option<f64>,
    pub current_liabilities: Option<f64>,
    pub total_assets: Option<f64>,
    pub operating_income: Option<f64>,
    pub ebitda: Option<f64>,
    pub interest_expense: Option<f64>,
    pub dividends_paid: Option<f64>,
}

/// Output: computed ratios (Phase 1 — 10 ratios + optional peer percentiles)
#[derive(Debug, Clone, Serialize)]
pub struct RatioOutput {
    pub ticker: String,
    pub pe: Option<f64>,
    pub pb: Option<f64>,
    pub ev_ebitda: Option<f64>,
    pub de: Option<f64>,
    pub current_ratio: Option<f64>,
    pub roe: Option<f64>,
    pub roa: Option<f64>,
    pub fcf_yield: Option<f64>,
    pub dividend_yield: Option<f64>,
    pub interest_coverage: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sector_percentile: Option<serde_json::Value>,
}

/// Compute all 10 ratios from the most recent annual financials.
///
/// Rules (all denominators must be > 0, return None otherwise):
/// - P/E = stock_price / EPS, where EPS = net_income / shares_outstanding. None when EPS <= 0.
/// - P/B = market_cap / total_equity. None when total_equity <= 0.
/// - EV/EBITDA = (market_cap + total_debt - cash) / ebitda. None when ebitda <= 0.
///   Uses 0.0 for missing total_debt/cash.
/// - D/E = total_debt / total_equity. None when total_equity <= 0.
/// - Current Ratio = current_assets / current_liabilities. None when current_liabilities <= 0.
/// - ROE = net_income / total_equity. None when total_equity <= 0.
/// - ROA = net_income / total_assets. None when total_assets <= 0.
/// - FCF Yield = fcf / market_cap. None when market_cap <= 0.
/// - Dividend Yield = abs(dividends_paid) / market_cap. None when market_cap <= 0.
/// - Interest Coverage = operating_income / interest_expense. None when interest_expense <= 0.
pub fn compute_ratios(input: &FinancialsInput) -> RatioOutput {
    let eps = match (input.net_income, input.shares_outstanding) {
        (Some(ni), Some(so)) if so > 0.0 => Some(ni / so),
        _ => None,
    };

    let pe = match (eps, input.stock_price) {
        (Some(eps), Some(price)) if eps > 0.0 => Some(price / eps),
        _ => None,
    };

    let pb = match (input.market_cap, input.total_equity) {
        (Some(mc), Some(eq)) if eq > 0.0 => Some(mc / eq),
        _ => None,
    };

    let ev_ebitda = match (input.market_cap, input.ebitda) {
        (Some(mc), Some(ebitda)) if ebitda > 0.0 => {
            let total_debt = input.total_debt.unwrap_or(0.0);
            let cash = input.cash.unwrap_or(0.0);
            let ev = mc + total_debt - cash;
            Some(ev / ebitda)
        }
        _ => None,
    };

    let de = match (input.total_debt, input.total_equity) {
        (Some(debt), Some(eq)) if eq > 0.0 => Some(debt / eq),
        _ => None,
    };

    let current_ratio = match (input.current_assets, input.current_liabilities) {
        (Some(ca), Some(cl)) if cl > 0.0 => Some(ca / cl),
        _ => None,
    };

    let roe = match (input.net_income, input.total_equity) {
        (Some(ni), Some(eq)) if eq > 0.0 => Some(ni / eq),
        _ => None,
    };

    let roa = match (input.net_income, input.total_assets) {
        (Some(ni), Some(ta)) if ta > 0.0 => Some(ni / ta),
        _ => None,
    };

    let fcf_yield = match (input.fcf, input.market_cap) {
        (Some(fcf), Some(mc)) if mc > 0.0 => Some(fcf / mc),
        _ => None,
    };

    let dividend_yield = match (input.dividends_paid, input.market_cap) {
        (Some(div), Some(mc)) if mc > 0.0 => Some(div.abs() / mc),
        _ => None,
    };

    let interest_coverage = match (input.operating_income, input.interest_expense) {
        (Some(oi), Some(ie)) if ie > 0.0 => Some(oi / ie),
        _ => None,
    };

    RatioOutput {
        ticker: input.ticker.clone(),
        pe,
        pb,
        ev_ebitda,
        de,
        current_ratio,
        roe,
        roa,
        fcf_yield,
        dividend_yield,
        interest_coverage,
        sector_percentile: None,
    }
}

/// Deprecated: use `compute_ratios` instead.
#[deprecated(note = "Renamed to compute_ratios in Phase 1")]
pub fn compute_basic_ratios(input: &FinancialsInput) -> RatioOutput {
    compute_ratios(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_input() -> FinancialsInput {
        FinancialsInput {
            ticker: "CVX".to_string(),
            net_income: Some(17_661_000_000.0),
            shares_outstanding: Some(1_843_000_000.0),
            stock_price: Some(157.42),
            market_cap: Some(290_123_000_000.0),
            total_equity: Some(149_873_000_000.0),
            fcf: Some(15_231_000_000.0),
            // Phase 1:
            total_debt: Some(29_023_000_000.0),
            cash: Some(8_789_000_000.0),
            current_assets: Some(28_504_000_000.0),
            current_liabilities: Some(33_728_000_000.0),
            total_assets: Some(256_938_000_000.0),
            operating_income: Some(24_279_000_000.0),
            ebitda: Some(38_706_000_000.0),
            interest_expense: Some(824_000_000.0),
            dividends_paid: Some(-11_200_000_000.0),
        }
    }

    #[test]
    fn test_pe_ratio() {
        let ratios = compute_ratios(&sample_input());
        let pe = ratios.pe.unwrap();
        // EPS = 17.661B / 1.843B ~= 9.58
        // P/E = 157.42 / 9.58 ~= 16.43
        assert!((pe - 16.43).abs() < 0.1, "P/E was {pe}");
    }

    #[test]
    fn test_pb_ratio() {
        let ratios = compute_ratios(&sample_input());
        let pb = ratios.pb.unwrap();
        // P/B = 290.123B / 149.873B ~= 1.94
        assert!((pb - 1.94).abs() < 0.1, "P/B was {pb}");
    }

    #[test]
    fn test_fcf_yield() {
        let ratios = compute_ratios(&sample_input());
        let fcf_yield = ratios.fcf_yield.unwrap();
        // FCF Yield = 15.231B / 290.123B ~= 0.0525
        assert!(
            (fcf_yield - 0.0525).abs() < 0.005,
            "FCF Yield was {fcf_yield}"
        );
    }

    #[test]
    fn test_ev_ebitda() {
        let ratios = compute_ratios(&sample_input());
        let ev_ebitda = ratios.ev_ebitda.unwrap();
        // EV = 290123 + 29023 - 8789 = 310357B
        // EV/EBITDA = 310357 / 38706 ~= 8.02
        assert!(
            (ev_ebitda - 8.02).abs() < 0.1,
            "EV/EBITDA was {ev_ebitda}"
        );
    }

    #[test]
    fn test_de() {
        let ratios = compute_ratios(&sample_input());
        let de = ratios.de.unwrap();
        // D/E = 29023 / 149873 ~= 0.194
        assert!((de - 0.194).abs() < 0.01, "D/E was {de}");
    }

    #[test]
    fn test_current_ratio() {
        let ratios = compute_ratios(&sample_input());
        let cr = ratios.current_ratio.unwrap();
        // Current Ratio = 28504 / 33728 ~= 0.845
        assert!(
            (cr - 0.845).abs() < 0.01,
            "Current Ratio was {cr}"
        );
    }

    #[test]
    fn test_roe() {
        let ratios = compute_ratios(&sample_input());
        let roe = ratios.roe.unwrap();
        // ROE = 17661 / 149873 ~= 0.118
        assert!((roe - 0.118).abs() < 0.01, "ROE was {roe}");
    }

    #[test]
    fn test_roa() {
        let ratios = compute_ratios(&sample_input());
        let roa = ratios.roa.unwrap();
        // ROA = 17661 / 256938 ~= 0.069
        assert!((roa - 0.069).abs() < 0.01, "ROA was {roa}");
    }

    #[test]
    fn test_dividend_yield() {
        let ratios = compute_ratios(&sample_input());
        let dy = ratios.dividend_yield.unwrap();
        // Dividend Yield = abs(-11200) / 290123 ~= 0.0386
        assert!(
            (dy - 0.0386).abs() < 0.005,
            "Dividend Yield was {dy}"
        );
    }

    #[test]
    fn test_interest_coverage() {
        let ratios = compute_ratios(&sample_input());
        let ic = ratios.interest_coverage.unwrap();
        // Interest Coverage = 24279 / 824 ~= 29.47
        assert!(
            (ic - 29.47).abs() < 0.1,
            "Interest Coverage was {ic}"
        );
    }

    #[test]
    fn test_zero_interest_expense_no_coverage() {
        let mut input = sample_input();
        input.interest_expense = Some(0.0);
        let ratios = compute_ratios(&input);
        assert!(
            ratios.interest_coverage.is_none(),
            "Interest coverage should be None when interest_expense is zero"
        );
    }

    #[test]
    fn test_negative_interest_expense_no_coverage() {
        let mut input = sample_input();
        input.interest_expense = Some(-100.0);
        let ratios = compute_ratios(&input);
        assert!(
            ratios.interest_coverage.is_none(),
            "Interest coverage should be None when interest_expense is negative"
        );
    }

    #[test]
    fn test_negative_earnings_no_pe() {
        let mut input = sample_input();
        input.net_income = Some(-5_000_000_000.0); // loss-making
        let ratios = compute_ratios(&input);
        assert!(ratios.pe.is_none(), "P/E should be None for negative earnings");
    }

    #[test]
    fn test_missing_data_returns_none() {
        let input = FinancialsInput {
            ticker: "EMPTY".to_string(),
            net_income: None,
            shares_outstanding: None,
            stock_price: None,
            market_cap: None,
            total_equity: None,
            fcf: None,
            total_debt: None,
            cash: None,
            current_assets: None,
            current_liabilities: None,
            total_assets: None,
            operating_income: None,
            ebitda: None,
            interest_expense: None,
            dividends_paid: None,
        };
        let ratios = compute_ratios(&input);
        assert!(ratios.pe.is_none());
        assert!(ratios.pb.is_none());
        assert!(ratios.ev_ebitda.is_none());
        assert!(ratios.de.is_none());
        assert!(ratios.current_ratio.is_none());
        assert!(ratios.roe.is_none());
        assert!(ratios.roa.is_none());
        assert!(ratios.fcf_yield.is_none());
        assert!(ratios.dividend_yield.is_none());
        assert!(ratios.interest_coverage.is_none());
    }

    #[test]
    fn test_zero_equity_no_pb() {
        let mut input = sample_input();
        input.total_equity = Some(0.0);
        let ratios = compute_ratios(&input);
        assert!(ratios.pb.is_none(), "P/B should be None when equity is zero");
    }

    #[test]
    fn test_zero_equity_no_de() {
        let mut input = sample_input();
        input.total_equity = Some(0.0);
        let ratios = compute_ratios(&input);
        assert!(ratios.de.is_none(), "D/E should be None when equity is zero");
    }

    #[test]
    fn test_zero_equity_no_roe() {
        let mut input = sample_input();
        input.total_equity = Some(0.0);
        let ratios = compute_ratios(&input);
        assert!(ratios.roe.is_none(), "ROE should be None when equity is zero");
    }

    #[test]
    fn test_ev_ebitda_missing_debt_and_cash() {
        // When total_debt and cash are None, they default to 0.0
        // EV = market_cap + 0 - 0 = market_cap
        let mut input = sample_input();
        input.total_debt = None;
        input.cash = None;
        let ratios = compute_ratios(&input);
        let ev_ebitda = ratios.ev_ebitda.unwrap();
        // EV = 290123B, EBITDA = 38706B => EV/EBITDA ~= 7.50
        let expected = 290_123_000_000.0 / 38_706_000_000.0;
        assert!(
            (ev_ebitda - expected).abs() < 0.01,
            "EV/EBITDA was {ev_ebitda}, expected {expected}"
        );
    }

    #[test]
    fn test_zero_ebitda_no_ev_ebitda() {
        let mut input = sample_input();
        input.ebitda = Some(0.0);
        let ratios = compute_ratios(&input);
        assert!(
            ratios.ev_ebitda.is_none(),
            "EV/EBITDA should be None when EBITDA is zero"
        );
    }

    #[test]
    fn test_sector_percentile_default_none() {
        let ratios = compute_ratios(&sample_input());
        assert!(
            ratios.sector_percentile.is_none(),
            "sector_percentile should be None by default"
        );
    }

    #[allow(deprecated)]
    #[test]
    fn test_deprecated_alias() {
        let ratios = compute_basic_ratios(&sample_input());
        assert!(ratios.pe.is_some());
    }
}
