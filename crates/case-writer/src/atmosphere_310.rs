//! MIL-10: the hot and cold non-standard atmospheres of MIL-HDBK-310 (1997), 5.3.1.1.2 and
//! 5.3.1.2.2: the 1-percent high and low temperature values at geometric altitude, 0 to 80 km.
//!
//! The handbook gives temperature (and a density) at each tabulated altitude. Between rows the
//! temperature is linear in geometric altitude. Pressure follows from the hydrostatic equation
//! `dp/dz = -rho g(z)` with g falling with the inverse square of the distance from the Earth's
//! centre, starting from the standard sea-level pressure of 101 325 Pa (the handbook gives no
//! pressure for these days), and density from the ideal-gas law. The tabulated densities are
//! shown for comparison in the tests: they hold at the extreme temperature in the sense of the
//! handbook, so they are not exactly the hydrostatic ones.
//!
//! The handbook has no "tropical" or "polar" atmosphere in this form; only the hot and cold
//! 1-percent values are here (see the requirement notes in `docs/`).

use crate::atmosphere::{
    speed_of_sound, sutherland_viscosity, AtmosphereModel, AtmosphereState, G0, P0_PA, R_AIR,
};

/// The Earth radius the handbook's geometric altitudes are measured from, m (same as the
/// geopotential conversion of the standard atmosphere).
const EARTH_RADIUS_M: f64 = crate::atmosphere::EARTH_RADIUS_M;

/// The highest altitude of the handbook's table, m.
pub const MAX_ALTITUDE_M: f64 = 80_000.0;

/// MIL-HDBK-310 5.3.1.1.2: 1-percent high temperature, geometric altitude (km) and degC.
pub const HOT_1_PERCENT: [(f64, f64); 27] = [
    (0.0, 49.0),
    (1.0, 40.0),
    (2.0, 30.0),
    (4.0, 17.0),
    (6.0, 6.0),
    (8.0, -5.0),
    (10.0, -13.0),
    (12.0, -22.0),
    (14.0, -30.0),
    (16.0, -37.0),
    (18.0, -37.0),
    (20.0, -32.0),
    (22.0, -30.0),
    (24.0, -33.0),
    (26.0, -28.0),
    (28.0, -23.0),
    (30.0, -18.0),
    (35.0, 3.0),
    (40.0, 25.0),
    (45.0, 30.0),
    (50.0, 37.0),
    (55.0, 19.0),
    (60.0, 29.0),
    (65.0, 37.0),
    (70.0, 24.0),
    (75.0, 16.0),
    (80.0, 5.0),
];

/// MIL-HDBK-310 5.3.1.2.2: 1-percent low temperature, geometric altitude (km) and degC.
pub const COLD_1_PERCENT: [(f64, f64); 27] = [
    (0.0, -61.0),
    (1.0, -53.0),
    (2.0, -41.0),
    (4.0, -48.0),
    (6.0, -57.0),
    (8.0, -66.0),
    (10.0, -74.0),
    (12.0, -73.0),
    (14.0, -75.0),
    (16.0, -86.0),
    (18.0, -86.0),
    (20.0, -86.0),
    (22.0, -84.0),
    (24.0, -85.0),
    (26.0, -84.0),
    (28.0, -83.0),
    (30.0, -83.0),
    (35.0, -81.0),
    (40.0, -71.0),
    (45.0, -70.0),
    (50.0, -70.0),
    (55.0, -74.0),
    (60.0, -74.0),
    (65.0, -87.0),
    (70.0, -107.0),
    (75.0, -120.0),
    (80.0, -145.0),
];

fn table(model: AtmosphereModel) -> Option<&'static [(f64, f64); 27]> {
    match model {
        AtmosphereModel::Standard => None,
        AtmosphereModel::Hot => Some(&HOT_1_PERCENT),
        AtmosphereModel::Cold => Some(&COLD_1_PERCENT),
    }
}

/// The temperature of the hot or cold day at geometric altitude `z_m` (linear between rows), K.
fn temperature_k(table: &[(f64, f64); 27], z_m: f64) -> f64 {
    let z_km = z_m / 1000.0;
    let i = table
        .windows(2)
        .position(|w| z_km <= w[1].0)
        .unwrap_or(table.len() - 2);
    let ((z0, t0), (z1, t1)) = (table[i], table[i + 1]);
    273.15 + t0 + (t1 - t0) * (z_km - z0) / (z1 - z0)
}

/// The hot or cold atmosphere at geometric altitude `altitude_m`; `Err` names the range.
pub fn non_standard_atmosphere(
    model: AtmosphereModel,
    altitude_m: f64,
) -> Result<AtmosphereState, String> {
    let Some(table) = table(model) else {
        return crate::atmosphere::standard_atmosphere(altitude_m);
    };
    if !altitude_m.is_finite() || !(0.0..=MAX_ALTITUDE_M).contains(&altitude_m) {
        return Err(format!(
            "Altitude must be between 0 m and {MAX_ALTITUDE_M} m (the MIL-HDBK-310 table's \
             range). Enter an altitude in that range."
        ));
    }
    let t = temperature_k(table, altitude_m);
    // Simpson's rule on ln p, 10 m panels (an even count).
    let g = |z: f64| G0 * (EARTH_RADIUS_M / (EARTH_RADIUS_M + z)).powi(2);
    let integrand = |z: f64| g(z) / (R_AIR * temperature_k(table, z));
    let panels = ((altitude_m / 10.0).ceil() as usize).max(1) * 2;
    let h = altitude_m / panels as f64;
    let mut sum = integrand(0.0) + integrand(altitude_m);
    for k in 1..panels {
        sum += integrand(h * k as f64) * if k % 2 == 1 { 4.0 } else { 2.0 };
    }
    let p = P0_PA * (-(sum * h / 3.0)).exp();
    let rho = p / (R_AIR * t);
    let mu = sutherland_viscosity(t);
    Ok(AtmosphereState {
        model,
        altitude_m,
        temperature_k: t,
        pressure_pa: p,
        density_kg_m3: rho,
        speed_of_sound_mps: speed_of_sound(t),
        dynamic_viscosity_pa_s: mu,
        kinematic_viscosity_m2_s: mu / rho,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MIL-10: the hot atmosphere at 5 000 m. The handbook lists 4 km (17 degC) and 6 km (6
    /// degC) and no 5 km row, so the table value is their mean, 11.5 degC = 284.65 K; the
    /// calculator is within 0.5 K of it.
    #[test]
    fn test_mil_10_hot_atmosphere_at_5000_m_matches_the_table() {
        let s = non_standard_atmosphere(AtmosphereModel::Hot, 5_000.0).unwrap();
        assert!((s.temperature_k - 284.65).abs() < 0.5, "{s:?}");
        assert_eq!(s.model, AtmosphereModel::Hot);
    }

    /// Every tabulated row is reproduced exactly, hot and cold.
    #[test]
    fn test_mil_10_every_table_row_is_reproduced() {
        for (model, rows) in [
            (AtmosphereModel::Hot, &HOT_1_PERCENT),
            (AtmosphereModel::Cold, &COLD_1_PERCENT),
        ] {
            for (km, celsius) in rows {
                let s = non_standard_atmosphere(model, km * 1000.0).unwrap();
                assert!((s.temperature_k - (273.15 + celsius)).abs() < 1e-9);
            }
        }
    }

    /// The hydrostatic density at the tabulated altitudes against the handbook's own density
    /// column (kg/m^3): within 4 percent up to 6 km. The two are not the same
    /// quantity: the tabulated density is its own 1-percent value at that altitude, and higher
    /// up the two drift apart (12 percent at 10 km on the cold day, 25 percent at 20 km on the
    /// hot day), so the densities there are the hydrostatic ones for the extreme temperature, not
    /// the handbook's density column.
    #[test]
    fn test_mil_10_density_is_near_the_tabulated_density() {
        let hot = [(0.0, 1.081), (2.0, 0.919), (6.0, 0.613), (10.0, 0.397)];
        let cold = [(0.0, 1.610), (2.0, 1.132), (6.0, 0.675)];
        for (model, rows) in [
            (AtmosphereModel::Hot, &hot[..]),
            (AtmosphereModel::Cold, &cold[..]),
        ] {
            for (km, rho) in rows {
                let s = non_standard_atmosphere(model, km * 1000.0).unwrap();
                let error = 100.0 * (s.density_kg_m3 - rho) / rho;
                eprintln!(
                    "{model:?} {km} km: {:.4} vs {rho} ({error:+.2} %)",
                    s.density_kg_m3
                );
                assert!(error.abs() < 4.0, "{model:?} {km} km: {error} %");
            }
        }
    }

    #[test]
    fn test_mil_10_out_of_range_altitudes_are_refused_with_the_range() {
        let e = non_standard_atmosphere(AtmosphereModel::Cold, 90_000.0).unwrap_err();
        assert!(
            e.contains("80000") && e.contains("Enter an altitude"),
            "{e}"
        );
        assert!(non_standard_atmosphere(AtmosphereModel::Hot, -1.0).is_err());
    }
}
