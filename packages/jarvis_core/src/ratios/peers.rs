/// Compute percentile rank of `value` within `all_values` (including value itself).
/// Returns a number from 0 to 100.
/// For ratios where lower is better (like P/E, D/E), the caller can invert if desired,
/// but Phase 1 uses raw percentile (higher = higher ratio among peers).
pub fn percentile_rank(value: f64, all_values: &[f64]) -> f64 {
    if all_values.is_empty() {
        return 0.0;
    }
    let below = all_values.iter().filter(|&&v| v < value).count();
    (below as f64 / all_values.len() as f64) * 100.0
}

/// Given a target ticker's ratios and a vec of peer ratios, compute percentile for each ratio.
/// Returns a JSON object like {"pe": 65, "pb": 40, ...}
pub fn compute_sector_percentiles(
    target: &super::calculator::RatioOutput,
    peer_ratios: &[super::calculator::RatioOutput],
) -> serde_json::Value {
    let mut percentiles = serde_json::Map::new();

    // Helper: collect non-None values for a ratio across all peers + target
    macro_rules! calc_percentile {
        ($field:ident) => {
            if let Some(target_val) = target.$field {
                let mut all_vals: Vec<f64> = peer_ratios
                    .iter()
                    .filter_map(|r| r.$field)
                    .collect();
                all_vals.push(target_val);
                let pct = percentile_rank(target_val, &all_vals);
                percentiles.insert(
                    stringify!($field).to_string(),
                    serde_json::Value::Number(
                        serde_json::Number::from(pct.round() as i64),
                    ),
                );
            }
        };
    }

    calc_percentile!(pe);
    calc_percentile!(pb);
    calc_percentile!(ev_ebitda);
    calc_percentile!(de);
    calc_percentile!(current_ratio);
    calc_percentile!(roe);
    calc_percentile!(roa);
    calc_percentile!(fcf_yield);
    calc_percentile!(dividend_yield);
    calc_percentile!(interest_coverage);

    serde_json::Value::Object(percentiles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_percentile_rank_middle() {
        let values = vec![10.0, 20.0, 30.0, 40.0, 50.0];
        let pct = percentile_rank(30.0, &values);
        assert!((pct - 40.0).abs() < 1.0); // 2 below out of 5 = 40%
    }

    #[test]
    fn test_percentile_rank_highest() {
        let values = vec![10.0, 20.0, 30.0, 40.0, 50.0];
        let pct = percentile_rank(50.0, &values);
        assert!((pct - 80.0).abs() < 1.0); // 4 below out of 5 = 80%
    }

    #[test]
    fn test_percentile_rank_lowest() {
        let values = vec![10.0, 20.0, 30.0];
        let pct = percentile_rank(10.0, &values);
        assert!((pct - 0.0).abs() < 1.0); // 0 below out of 3 = 0%
    }

    #[test]
    fn test_percentile_rank_empty() {
        let pct = percentile_rank(10.0, &[]);
        assert_eq!(pct, 0.0);
    }

    #[test]
    fn test_compute_sector_percentiles() {
        use super::super::calculator::RatioOutput;

        let target = RatioOutput {
            ticker: "CVX".to_string(),
            pe: Some(16.0),
            pb: Some(2.0),
            ev_ebitda: Some(8.0),
            de: Some(0.2),
            current_ratio: Some(0.85),
            roe: Some(0.12),
            roa: Some(0.07),
            fcf_yield: Some(0.05),
            dividend_yield: Some(0.04),
            interest_coverage: Some(29.0),
            sector_percentile: None,
        };

        let peer1 = RatioOutput {
            ticker: "XOM".to_string(),
            pe: Some(12.0),
            pb: Some(1.8),
            ev_ebitda: Some(6.0),
            de: Some(0.15),
            current_ratio: Some(1.1),
            roe: Some(0.15),
            roa: Some(0.08),
            fcf_yield: Some(0.06),
            dividend_yield: Some(0.03),
            interest_coverage: Some(35.0),
            sector_percentile: None,
        };

        let peer2 = RatioOutput {
            ticker: "COP".to_string(),
            pe: Some(20.0),
            pb: Some(2.5),
            ev_ebitda: Some(10.0),
            de: Some(0.3),
            current_ratio: Some(0.7),
            roe: Some(0.10),
            roa: Some(0.05),
            fcf_yield: Some(0.04),
            dividend_yield: Some(0.05),
            interest_coverage: Some(20.0),
            sector_percentile: None,
        };

        let peers = vec![peer1, peer2];
        let result = compute_sector_percentiles(&target, &peers);

        // CVX P/E = 16, peers = [12, 20]. All values = [12, 20, 16].
        // Below 16: [12] => 1/3 * 100 = 33.33 => rounds to 33
        let pe_pct = result.get("pe").unwrap().as_i64().unwrap();
        assert_eq!(pe_pct, 33);
    }
}
