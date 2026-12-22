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
//! The handbook has no "tropical" or "polar" atmosphere in this form (MIL-10 asks for them, but
//! MIL-HDBK-310 only tabulates the 1-percent hot and cold days). As a documented substitute,
//! `Tropical` and `Polar` use two of the AFGL reference atmospheres, published by the US Air
//! Force: Anderson, Clough, Kneizys, Chetwynd and Shettle, "AFGL Atmospheric Constituent
//! Profiles (0-120 km)", AFGL-TR-86-0110 (1986), DTIC ADA175173 (a US Government report, public
//! release), building on McClatchey et al., AFCRL-72-0497 (1972). Tropical is model 1 (15 N,
//! annual mean) and Polar is model 5 (subarctic winter, 60 N, January: the coldest of the six
//! models). Their temperatures are tabulated at 0 to 50 km here (the values as distributed in
//! the RFM `tro.atm` and `saw.atm` files). They are NOT MIL-HDBK-310 values and are flagged
//! for the user's review: a program that needs the handbook's own tropical or polar day should
//! replace the two tables with the handbook's (MIL-STD-210 climatic categories).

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

/// AFGL model 1, tropical (15 N, annual mean): geometric altitude (km) and K (not degC).
pub const TROPICAL_AFGL: [(f64, f64); 36] = [
    (0.0, 299.7),
    (1.0, 293.7),
    (2.0, 287.7),
    (3.0, 283.7),
    (4.0, 277.0),
    (5.0, 270.3),
    (6.0, 263.6),
    (7.0, 257.0),
    (8.0, 250.3),
    (9.0, 243.6),
    (10.0, 237.0),
    (11.0, 230.1),
    (12.0, 223.6),
    (13.0, 217.0),
    (14.0, 210.3),
    (15.0, 203.7),
    (16.0, 197.0),
    (17.0, 194.8),
    (18.0, 198.8),
    (19.0, 202.7),
    (20.0, 206.7),
    (21.0, 210.7),
    (22.0, 214.6),
    (23.0, 217.0),
    (24.0, 219.2),
    (25.0, 221.4),
    (27.5, 227.0),
    (30.0, 232.3),
    (32.5, 237.7),
    (35.0, 243.1),
    (37.5, 248.5),
    (40.0, 254.0),
    (42.5, 259.4),
    (45.0, 264.8),
    (47.5, 269.6),
    (50.0, 270.2),
];

/// AFGL model 5, subarctic winter (60 N, January): geometric altitude (km) and K (not degC).
pub const POLAR_AFGL: [(f64, f64); 36] = [
    (0.0, 257.2),
    (1.0, 259.1),
    (2.0, 255.9),
    (3.0, 252.7),
    (4.0, 247.7),
    (5.0, 240.9),
    (6.0, 234.1),
    (7.0, 227.3),
    (8.0, 220.6),
    (9.0, 217.2),
    (10.0, 217.2),
    (11.0, 217.2),
    (12.0, 217.2),
    (13.0, 217.2),
    (14.0, 217.2),
    (15.0, 217.2),
    (16.0, 216.6),
    (17.0, 216.0),
    (18.0, 215.4),
    (19.0, 214.8),
    (20.0, 214.2),
    (21.0, 213.6),
    (22.0, 213.0),
    (23.0, 212.4),
    (24.0, 211.8),
    (25.0, 211.2),
    (27.5, 213.6),
    (30.0, 216.0),
    (32.5, 218.5),
    (35.0, 222.3),
    (37.5, 228.5),
    (40.0, 234.7),
    (42.5, 240.8),
    (45.0, 247.0),
    (47.5, 253.2),
    (50.0, 259.3),
];

/// A table's temperatures: degC for the handbook's hot and cold days, K for the AFGL models.
fn table(model: AtmosphereModel) -> Option<(&'static [(f64, f64)], f64)> {
    match model {
        AtmosphereModel::Standard => None,
        AtmosphereModel::Hot => Some((&HOT_1_PERCENT, 273.15)),
        AtmosphereModel::Cold => Some((&COLD_1_PERCENT, 273.15)),
        AtmosphereModel::Tropical => Some((&TROPICAL_AFGL, 0.0)),
        AtmosphereModel::Polar => Some((&POLAR_AFGL, 0.0)),
    }
}

/// The temperature at geometric altitude `z_m` (linear between rows), K; `offset` turns the
/// table's unit into K.
fn temperature_k(table: &[(f64, f64)], offset: f64, z_m: f64) -> f64 {
    let z_km = z_m / 1000.0;
    let i = table
        .windows(2)
        .position(|w| z_km <= w[1].0)
        .unwrap_or(table.len() - 2);
    let ((z0, t0), (z1, t1)) = (table[i], table[i + 1]);
    offset + t0 + (t1 - t0) * (z_km - z0) / (z1 - z0)
}

/// The hot or cold atmosphere at geometric altitude `altitude_m`; `Err` names the range.
pub fn non_standard_atmosphere(
    model: AtmosphereModel,
    altitude_m: f64,
) -> Result<AtmosphereState, String> {
    let Some((table, offset)) = table(model) else {
        return crate::atmosphere::standard_atmosphere(altitude_m);
    };
    let max_m = table.last().map_or(MAX_ALTITUDE_M, |r| r.0 * 1000.0);
    if !altitude_m.is_finite() || !(0.0..=max_m).contains(&altitude_m) {
        return Err(format!(
            "Altitude must be between 0 m and {max_m} m (the {} table's range). Enter an \
             altitude in that range.",
            model.label()
        ));
    }
    let t = temperature_k(table, offset, altitude_m);
    // Simpson's rule on ln p, 10 m panels (an even count).
    let g = |z: f64| G0 * (EARTH_RADIUS_M / (EARTH_RADIUS_M + z)).powi(2);
    let integrand = |z: f64| g(z) / (R_AIR * temperature_k(table, offset, z));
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

    /// MIL-10 substitute: the tropical and polar tables reproduce every AFGL row in K.
    #[test]
    fn test_mil_10_tropical_and_polar_rows_are_reproduced() {
        for (model, rows) in [
            (AtmosphereModel::Tropical, &TROPICAL_AFGL[..]),
            (AtmosphereModel::Polar, &POLAR_AFGL[..]),
        ] {
            for (km, kelvin) in rows {
                let s = non_standard_atmosphere(model, km * 1000.0).unwrap();
                assert!((s.temperature_k - kelvin).abs() < 1e-9, "{model:?} {km} km");
            }
        }
        let tropical = non_standard_atmosphere(AtmosphereModel::Tropical, 5_000.0).unwrap();
        assert!((tropical.temperature_k - 270.3).abs() < 0.5, "{tropical:?}");
        assert!(AtmosphereModel::Tropical.name().contains("AFGL-TR-86-0110"));
    }

    /// The hydrostatic pressure against the AFGL tables' own pressure column (mb): within 1.5
    /// percent from sea level to 30 km on both days.
    #[test]
    fn test_mil_10_tropical_and_polar_pressure_matches_the_afgl_column() {
        let tropical = [(5.0, 559.0), (10.0, 286.0), (20.0, 56.5), (30.0, 12.2)];
        let polar = [(5.0, 515.8), (10.0, 241.8), (20.0, 50.14), (30.0, 10.2)];
        for (model, rows) in [
            (AtmosphereModel::Tropical, &tropical),
            (AtmosphereModel::Polar, &polar),
        ] {
            for (km, millibar) in rows {
                let s = non_standard_atmosphere(model, km * 1000.0).unwrap();
                let error = 100.0 * (s.pressure_pa / 100.0 - millibar) / millibar;
                assert!(error.abs() < 1.5, "{model:?} {km} km: {error} %");
            }
        }
    }

    #[test]
    fn test_mil_10_tropical_and_polar_ranges_stop_at_50_km() {
        for model in [AtmosphereModel::Tropical, AtmosphereModel::Polar] {
            assert!(non_standard_atmosphere(model, 50_000.0).is_ok());
            let e = non_standard_atmosphere(model, 60_000.0).unwrap_err();
            assert!(
                e.contains("50000") && e.contains("Enter an altitude"),
                "{e}"
            );
        }
    }
}
