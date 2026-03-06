use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Strait boundary definitions
// ---------------------------------------------------------------------------

/// A rectangular bounding box for a strait.
#[derive(Debug, Clone)]
pub struct StraitBounds {
    pub name: &'static str,
    pub lat_min: f64,
    pub lat_max: f64,
    pub lng_min: f64,
    pub lng_max: f64,
}

pub const STRAIT_HORMUZ: StraitBounds = StraitBounds {
    name: "hormuz",
    lat_min: 26.0,
    lat_max: 27.5,
    lng_min: 56.0,
    lng_max: 57.0,
};

pub const STRAIT_MALACCA: StraitBounds = StraitBounds {
    name: "malacca",
    lat_min: 1.0,
    lat_max: 2.5,
    lng_min: 103.0,
    lng_max: 104.5,
};

pub const STRAIT_SUEZ: StraitBounds = StraitBounds {
    name: "suez",
    lat_min: 29.8,
    lat_max: 31.3,
    lng_min: 32.2,
    lng_max: 33.0,
};

pub const STRAIT_BAB_EL_MANDEB: StraitBounds = StraitBounds {
    name: "bab_el_mandeb",
    lat_min: 12.0,
    lat_max: 13.0,
    lng_min: 43.0,
    lng_max: 44.0,
};

const ALL_STRAITS: &[&StraitBounds] = &[
    &STRAIT_HORMUZ,
    &STRAIT_MALACCA,
    &STRAIT_SUEZ,
    &STRAIT_BAB_EL_MANDEB,
];

fn get_strait_bounds(strait: &str) -> Option<&'static StraitBounds> {
    ALL_STRAITS
        .iter()
        .find(|s| s.name == strait)
        .copied()
}

// ---------------------------------------------------------------------------
// Vessel position type
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VesselPosition {
    pub vessel_id: String,
    pub vessel_name: Option<String>,
    pub vessel_type: Option<String>,
    pub lat: f64,
    pub lng: f64,
    pub speed: Option<f64>,
    pub heading: Option<f64>,
    pub reported_at: chrono::DateTime<chrono::Utc>,
}

// ---------------------------------------------------------------------------
// Transit detection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct Transit {
    pub vessel_id: String,
    pub vessel_name: Option<String>,
    pub vessel_type: Option<String>,
    pub entered_at: chrono::DateTime<chrono::Utc>,
    pub exited_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Check if a coordinate falls within a strait's bounding box.
pub fn is_in_strait(lat: f64, lng: f64, strait: &str) -> bool {
    match get_strait_bounds(strait) {
        Some(bounds) => {
            lat >= bounds.lat_min
                && lat <= bounds.lat_max
                && lng >= bounds.lng_min
                && lng <= bounds.lng_max
        }
        None => false,
    }
}

/// Detect transits through a strait from a sequence of vessel positions.
///
/// Positions must be sorted by `reported_at` ascending.
/// A transit begins when a vessel enters the strait bounding box and ends
/// when it leaves (or remains open if it is still inside at the last position).
pub fn detect_transits(positions: &[VesselPosition], strait: &str) -> Vec<Transit> {
    if get_strait_bounds(strait).is_none() {
        return Vec::new();
    }

    // Group positions by vessel_id, preserving time order
    let mut by_vessel: std::collections::HashMap<&str, Vec<&VesselPosition>> =
        std::collections::HashMap::new();

    for pos in positions {
        by_vessel.entry(pos.vessel_id.as_str()).or_default().push(pos);
    }

    let mut transits = Vec::new();

    for (_vessel_id, vessel_positions) in &by_vessel {
        let mut inside = false;
        let mut current_transit: Option<Transit> = None;

        for pos in vessel_positions {
            let in_strait = is_in_strait(pos.lat, pos.lng, strait);

            if in_strait && !inside {
                // Entering the strait
                inside = true;
                current_transit = Some(Transit {
                    vessel_id: pos.vessel_id.clone(),
                    vessel_name: pos.vessel_name.clone(),
                    vessel_type: pos.vessel_type.clone(),
                    entered_at: pos.reported_at,
                    exited_at: None,
                });
            } else if !in_strait && inside {
                // Exiting the strait
                inside = false;
                if let Some(mut transit) = current_transit.take() {
                    transit.exited_at = Some(pos.reported_at);
                    transits.push(transit);
                }
            }
        }

        // If still inside at the end, push open transit
        if let Some(transit) = current_transit.take() {
            transits.push(transit);
        }
    }

    transits
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    // ---- is_in_strait tests ----

    #[test]
    fn test_hormuz_inside() {
        assert!(is_in_strait(26.5, 56.5, "hormuz"));
    }

    #[test]
    fn test_hormuz_at_boundaries() {
        // Corners
        assert!(is_in_strait(26.0, 56.0, "hormuz")); // min,min
        assert!(is_in_strait(27.5, 57.0, "hormuz")); // max,max
        assert!(is_in_strait(26.0, 57.0, "hormuz")); // min_lat,max_lng
        assert!(is_in_strait(27.5, 56.0, "hormuz")); // max_lat,min_lng
    }

    #[test]
    fn test_hormuz_outside() {
        assert!(!is_in_strait(25.9, 56.5, "hormuz")); // below lat
        assert!(!is_in_strait(27.6, 56.5, "hormuz")); // above lat
        assert!(!is_in_strait(26.5, 55.9, "hormuz")); // left of lng
        assert!(!is_in_strait(26.5, 57.1, "hormuz")); // right of lng
    }

    #[test]
    fn test_malacca_inside() {
        assert!(is_in_strait(1.5, 103.5, "malacca"));
    }

    #[test]
    fn test_malacca_at_boundaries() {
        assert!(is_in_strait(1.0, 103.0, "malacca"));
        assert!(is_in_strait(2.5, 104.5, "malacca"));
    }

    #[test]
    fn test_malacca_outside() {
        assert!(!is_in_strait(0.9, 103.5, "malacca"));
        assert!(!is_in_strait(2.6, 103.5, "malacca"));
        assert!(!is_in_strait(1.5, 102.9, "malacca"));
        assert!(!is_in_strait(1.5, 104.6, "malacca"));
    }

    #[test]
    fn test_suez_inside() {
        assert!(is_in_strait(30.5, 32.5, "suez"));
    }

    #[test]
    fn test_suez_at_boundaries() {
        assert!(is_in_strait(29.8, 32.2, "suez"));
        assert!(is_in_strait(31.3, 33.0, "suez"));
    }

    #[test]
    fn test_suez_outside() {
        assert!(!is_in_strait(29.7, 32.5, "suez"));
        assert!(!is_in_strait(31.4, 32.5, "suez"));
        assert!(!is_in_strait(30.5, 32.1, "suez"));
        assert!(!is_in_strait(30.5, 33.1, "suez"));
    }

    #[test]
    fn test_bab_el_mandeb_inside() {
        assert!(is_in_strait(12.5, 43.5, "bab_el_mandeb"));
    }

    #[test]
    fn test_bab_el_mandeb_at_boundaries() {
        assert!(is_in_strait(12.0, 43.0, "bab_el_mandeb"));
        assert!(is_in_strait(13.0, 44.0, "bab_el_mandeb"));
    }

    #[test]
    fn test_bab_el_mandeb_outside() {
        assert!(!is_in_strait(11.9, 43.5, "bab_el_mandeb"));
        assert!(!is_in_strait(13.1, 43.5, "bab_el_mandeb"));
        assert!(!is_in_strait(12.5, 42.9, "bab_el_mandeb"));
        assert!(!is_in_strait(12.5, 44.1, "bab_el_mandeb"));
    }

    #[test]
    fn test_unknown_strait() {
        assert!(!is_in_strait(26.5, 56.5, "unknown"));
    }

    #[test]
    fn test_strait_isolation() {
        // A point in Hormuz should not be in Malacca
        assert!(is_in_strait(26.5, 56.5, "hormuz"));
        assert!(!is_in_strait(26.5, 56.5, "malacca"));
        assert!(!is_in_strait(26.5, 56.5, "suez"));
        assert!(!is_in_strait(26.5, 56.5, "bab_el_mandeb"));
    }

    // ---- detect_transits tests ----

    fn make_pos(
        vessel_id: &str,
        lat: f64,
        lng: f64,
        hour: u32,
    ) -> VesselPosition {
        VesselPosition {
            vessel_id: vessel_id.to_string(),
            vessel_name: Some(format!("Vessel {vessel_id}")),
            vessel_type: Some("tanker".to_string()),
            lat,
            lng,
            speed: Some(12.0),
            heading: Some(90.0),
            reported_at: chrono::Utc
                .with_ymd_and_hms(2026, 3, 1, hour, 0, 0)
                .unwrap(),
        }
    }

    #[test]
    fn test_detect_single_transit() {
        let positions = vec![
            make_pos("V1", 25.0, 56.5, 0),  // outside
            make_pos("V1", 26.5, 56.5, 1),  // inside (enter)
            make_pos("V1", 27.0, 56.5, 2),  // inside
            make_pos("V1", 28.0, 56.5, 3),  // outside (exit)
        ];

        let transits = detect_transits(&positions, "hormuz");
        assert_eq!(transits.len(), 1);
        assert_eq!(transits[0].vessel_id, "V1");
        assert!(transits[0].exited_at.is_some());
    }

    #[test]
    fn test_detect_open_transit() {
        // Vessel enters but never exits
        let positions = vec![
            make_pos("V1", 25.0, 56.5, 0),  // outside
            make_pos("V1", 26.5, 56.5, 1),  // inside (enter)
            make_pos("V1", 27.0, 56.5, 2),  // inside
        ];

        let transits = detect_transits(&positions, "hormuz");
        assert_eq!(transits.len(), 1);
        assert!(transits[0].exited_at.is_none());
    }

    #[test]
    fn test_detect_no_transit() {
        let positions = vec![
            make_pos("V1", 25.0, 56.5, 0),  // outside
            make_pos("V1", 25.5, 56.5, 1),  // outside
        ];

        let transits = detect_transits(&positions, "hormuz");
        assert_eq!(transits.len(), 0);
    }

    #[test]
    fn test_detect_multiple_vessels() {
        let positions = vec![
            make_pos("V1", 25.0, 56.5, 0),
            make_pos("V2", 25.0, 56.5, 0),
            make_pos("V1", 26.5, 56.5, 1),  // V1 enters
            make_pos("V2", 26.5, 56.5, 1),  // V2 enters
            make_pos("V1", 28.0, 56.5, 2),  // V1 exits
            make_pos("V2", 28.0, 56.5, 2),  // V2 exits
        ];

        let transits = detect_transits(&positions, "hormuz");
        assert_eq!(transits.len(), 2);
    }

    #[test]
    fn test_detect_multiple_transits_same_vessel() {
        let positions = vec![
            make_pos("V1", 25.0, 56.5, 0),  // outside
            make_pos("V1", 26.5, 56.5, 1),  // enter
            make_pos("V1", 28.0, 56.5, 2),  // exit
            make_pos("V1", 26.5, 56.5, 3),  // re-enter
            make_pos("V1", 28.0, 56.5, 4),  // re-exit
        ];

        let transits = detect_transits(&positions, "hormuz");
        assert_eq!(transits.len(), 2);
    }

    #[test]
    fn test_detect_transits_unknown_strait() {
        let positions = vec![
            make_pos("V1", 26.5, 56.5, 0),
        ];

        let transits = detect_transits(&positions, "nonexistent");
        assert_eq!(transits.len(), 0);
    }

    #[test]
    fn test_detect_transits_empty_positions() {
        let transits = detect_transits(&[], "hormuz");
        assert_eq!(transits.len(), 0);
    }
}
