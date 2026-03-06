use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct DcfInput {
    pub ticker: String,
    pub base_fcf: f64,
    pub growth_rate: f64,        // e.g. 0.05 for 5%
    pub discount_rate: f64,      // e.g. 0.10 for 10%
    pub terminal_growth: f64,    // e.g. 0.025 for 2.5%
    pub projection_years: u32,
    pub shares_outstanding: f64,
    pub net_debt: f64,
    pub current_price: f64,
    pub financial_period_date: String,  // "2024-12-31"
    pub financial_period_type: String,  // "annual"
}

#[derive(Debug, Clone, Serialize)]
pub struct DcfOutput {
    pub ticker: String,
    pub projected_fcf: Vec<f64>,
    pub discounted_fcf: Vec<f64>,
    pub terminal_value: f64,
    pub discounted_terminal_value: f64,
    pub enterprise_value: f64,
    pub equity_value: f64,
    pub intrinsic_value_per_share: f64,
    pub margin_of_safety: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DcfError {
    pub reason: String,
}

impl std::fmt::Display for DcfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DCF validation error: {}", self.reason)
    }
}

impl std::error::Error for DcfError {}

/// Run a deterministic DCF valuation.
///
/// Method:
/// - Projects FCF for `projection_years` years using compound growth from base_fcf
/// - Discounts each projected FCF back to present value
/// - Computes terminal value using Gordon Growth Model:
///   terminal_fcf * (1 + terminal_growth) / (discount_rate - terminal_growth)
/// - Enterprise value = sum of discounted FCFs + discounted terminal value
/// - Equity value = enterprise value - net debt
/// - Intrinsic value per share = equity value / shares outstanding
/// - Margin of safety = (intrinsic - current_price) / intrinsic
pub fn run_dcf(input: &DcfInput) -> Result<DcfOutput, DcfError> {
    // Validation
    if input.base_fcf <= 0.0 {
        return Err(DcfError {
            reason: format!(
                "Base FCF must be positive, got {}. Negative-FCF DCF models are out of scope in Phase 1.",
                input.base_fcf
            ),
        });
    }

    if input.shares_outstanding <= 0.0 {
        return Err(DcfError {
            reason: format!(
                "Shares outstanding must be positive, got {}",
                input.shares_outstanding
            ),
        });
    }

    if input.discount_rate <= input.terminal_growth {
        return Err(DcfError {
            reason: format!(
                "Discount rate ({}) must be greater than terminal growth ({})",
                input.discount_rate, input.terminal_growth
            ),
        });
    }

    if input.projection_years < 1 {
        return Err(DcfError {
            reason: format!(
                "Projection years must be at least 1, got {}",
                input.projection_years
            ),
        });
    }

    // Project FCF
    let mut projected_fcf = Vec::with_capacity(input.projection_years as usize);
    let mut discounted_fcf = Vec::with_capacity(input.projection_years as usize);

    for year in 1..=input.projection_years {
        let fcf = input.base_fcf * (1.0 + input.growth_rate).powi(year as i32);
        let discount_factor = (1.0 + input.discount_rate).powi(year as i32);
        let pv = fcf / discount_factor;

        projected_fcf.push(fcf);
        discounted_fcf.push(pv);
    }

    // Terminal value (Gordon Growth Model)
    let terminal_fcf = projected_fcf.last().copied().unwrap_or(input.base_fcf);
    let terminal_value =
        terminal_fcf * (1.0 + input.terminal_growth) / (input.discount_rate - input.terminal_growth);

    let discount_factor_terminal =
        (1.0 + input.discount_rate).powi(input.projection_years as i32);
    let discounted_terminal_value = terminal_value / discount_factor_terminal;

    // Enterprise value
    let sum_discounted_fcf: f64 = discounted_fcf.iter().sum();
    let enterprise_value = sum_discounted_fcf + discounted_terminal_value;

    // Equity value
    let equity_value = enterprise_value - input.net_debt;

    // Intrinsic value per share
    let intrinsic_value_per_share = equity_value / input.shares_outstanding;

    // Margin of safety
    let margin_of_safety = if intrinsic_value_per_share != 0.0 {
        (intrinsic_value_per_share - input.current_price) / intrinsic_value_per_share
    } else {
        0.0
    };

    Ok(DcfOutput {
        ticker: input.ticker.clone(),
        projected_fcf,
        discounted_fcf,
        terminal_value,
        discounted_terminal_value,
        enterprise_value,
        equity_value,
        intrinsic_value_per_share,
        margin_of_safety,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cvx_input() -> DcfInput {
        DcfInput {
            ticker: "CVX".to_string(),
            base_fcf: 15_231_000_000.0,
            growth_rate: 0.05,
            discount_rate: 0.10,
            terminal_growth: 0.025,
            projection_years: 10,
            shares_outstanding: 1_843_000_000.0,
            net_debt: 20_234_000_000.0,
            current_price: 157.42,
            financial_period_date: "2024-12-31".to_string(),
            financial_period_type: "annual".to_string(),
        }
    }

    #[test]
    fn test_nominal_dcf_produces_sane_values() {
        let result = run_dcf(&cvx_input()).unwrap();

        // Enterprise value should be in hundreds of billions
        assert!(result.enterprise_value > 100_000_000_000.0, "EV too low: {}", result.enterprise_value);
        assert!(result.enterprise_value < 1_000_000_000_000.0, "EV too high: {}", result.enterprise_value);

        // Intrinsic value per share should be positive and reasonable
        assert!(result.intrinsic_value_per_share > 50.0, "IV too low: {}", result.intrinsic_value_per_share);
        assert!(result.intrinsic_value_per_share < 500.0, "IV too high: {}", result.intrinsic_value_per_share);

        // Projected FCF should have 10 entries
        assert_eq!(result.projected_fcf.len(), 10);
        assert_eq!(result.discounted_fcf.len(), 10);

        // Each projected FCF should be larger than the previous (positive growth)
        for i in 1..result.projected_fcf.len() {
            assert!(result.projected_fcf[i] > result.projected_fcf[i - 1]);
        }

        // Discounted FCFs should be less than projected FCFs
        for (proj, disc) in result.projected_fcf.iter().zip(result.discounted_fcf.iter()) {
            assert!(disc < proj);
        }

        // Terminal value should be positive
        assert!(result.terminal_value > 0.0);
        assert!(result.discounted_terminal_value > 0.0);
        assert!(result.discounted_terminal_value < result.terminal_value);
    }

    #[test]
    fn test_zero_shares_fails() {
        let mut input = cvx_input();
        input.shares_outstanding = 0.0;
        let err = run_dcf(&input).unwrap_err();
        assert!(err.reason.contains("Shares outstanding"));
    }

    #[test]
    fn test_negative_fcf_fails() {
        let mut input = cvx_input();
        input.base_fcf = -5_000_000_000.0;
        let err = run_dcf(&input).unwrap_err();
        assert!(err.reason.contains("Base FCF must be positive"));
    }

    #[test]
    fn test_discount_lte_terminal_growth_fails() {
        let mut input = cvx_input();
        input.discount_rate = 0.025;
        input.terminal_growth = 0.025;
        let err = run_dcf(&input).unwrap_err();
        assert!(err.reason.contains("greater than terminal growth"));

        input.discount_rate = 0.02;
        let err = run_dcf(&input).unwrap_err();
        assert!(err.reason.contains("greater than terminal growth"));
    }

    #[test]
    fn test_zero_projection_years_fails() {
        let mut input = cvx_input();
        input.projection_years = 0;
        let err = run_dcf(&input).unwrap_err();
        assert!(err.reason.contains("at least 1"));
    }

    #[test]
    fn test_margin_of_safety_positive_when_undervalued() {
        let mut input = cvx_input();
        input.current_price = 50.0; // Way below intrinsic
        let result = run_dcf(&input).unwrap();
        assert!(result.margin_of_safety > 0.0, "MoS should be positive when undervalued");
    }

    #[test]
    fn test_margin_of_safety_negative_when_overvalued() {
        let mut input = cvx_input();
        input.current_price = 500.0; // Way above intrinsic
        let result = run_dcf(&input).unwrap();
        assert!(result.margin_of_safety < 0.0, "MoS should be negative when overvalued");
    }

    #[test]
    fn test_single_year_projection() {
        let mut input = cvx_input();
        input.projection_years = 1;
        let result = run_dcf(&input).unwrap();
        assert_eq!(result.projected_fcf.len(), 1);
        assert_eq!(result.discounted_fcf.len(), 1);
        assert!(result.enterprise_value > 0.0);
    }
}
