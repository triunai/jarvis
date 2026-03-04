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
}

/// Output: computed ratios for Phase 0 (P/E, P/B, FCF yield)
#[derive(Debug, Clone, Serialize)]
pub struct RatioOutput {
    pub ticker: String,
    pub pe: Option<f64>,
    pub pb: Option<f64>,
    pub fcf_yield: Option<f64>,
}

/// Compute Phase 0 ratios from the most recent annual financials.
///
/// Rules:
/// - P/E = stock_price / EPS, where EPS = net_income / shares_outstanding.
///   Only valid when EPS > 0 (no P/E for loss-making companies).
/// - P/B = market_cap / total_equity. Only valid when equity > 0.
/// - FCF Yield = FCF / market_cap. Only valid when market_cap > 0.
pub fn compute_basic_ratios(input: &FinancialsInput) -> RatioOutput {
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

    let fcf_yield = match (input.fcf, input.market_cap) {
        (Some(fcf), Some(mc)) if mc > 0.0 => Some(fcf / mc),
        _ => None,
    };

    RatioOutput {
        ticker: input.ticker.clone(),
        pe,
        pb,
        fcf_yield,
    }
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
        }
    }

    #[test]
    fn test_pe_ratio() {
        let ratios = compute_basic_ratios(&sample_input());
        let pe = ratios.pe.unwrap();
        // EPS = 17.661B / 1.843B ≈ 9.58
        // P/E = 157.42 / 9.58 ≈ 16.43
        assert!((pe - 16.43).abs() < 0.1, "P/E was {pe}");
    }

    #[test]
    fn test_pb_ratio() {
        let ratios = compute_basic_ratios(&sample_input());
        let pb = ratios.pb.unwrap();
        // P/B = 290.123B / 149.873B ≈ 1.94
        assert!((pb - 1.94).abs() < 0.1, "P/B was {pb}");
    }

    #[test]
    fn test_fcf_yield() {
        let ratios = compute_basic_ratios(&sample_input());
        let fcf_yield = ratios.fcf_yield.unwrap();
        // FCF Yield = 15.231B / 290.123B ≈ 0.0525
        assert!((fcf_yield - 0.0525).abs() < 0.005, "FCF Yield was {fcf_yield}");
    }

    #[test]
    fn test_negative_earnings_no_pe() {
        let mut input = sample_input();
        input.net_income = Some(-5_000_000_000.0); // loss-making
        let ratios = compute_basic_ratios(&input);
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
        };
        let ratios = compute_basic_ratios(&input);
        assert!(ratios.pe.is_none());
        assert!(ratios.pb.is_none());
        assert!(ratios.fcf_yield.is_none());
    }

    #[test]
    fn test_zero_equity_no_pb() {
        let mut input = sample_input();
        input.total_equity = Some(0.0);
        let ratios = compute_basic_ratios(&input);
        assert!(ratios.pb.is_none(), "P/B should be None when equity is zero");
    }
}
