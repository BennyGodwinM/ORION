//! ADV-02: warns when the flow is energetic enough to need chemistry or thermal nonequilibrium,
//! which ORION's perfect-gas solvers do not model.
//!
//! The test is on the stagnation temperature `T0 = T (1 + (gamma - 1) / 2 M^2)` of a
//! calorically perfect gas (equivalently the total enthalpy `h0 = cp T0`). The limit is the
//! temperature at which oxygen starts to dissociate at 1 atm, about 2000 K (J. D. Anderson,
//! *Hypersonic and High-Temperature Gas Dynamics*; vibrational excitation starts near 800 K and
//! nitrogen dissociates from about 4000 K). The perfect-gas `T0` is above the temperature a
//! real gas reaches, because a real gas spends energy on these processes; that is the point of
//! the warning.

/// The stagnation temperature above which the warning appears, K.
pub const NONEQUILIBRIUM_LIMIT_K: f64 = 2000.0;

/// The stagnation temperature of a perfect gas, K.
pub fn stagnation_temperature_k(mach: f64, static_temperature_k: f64, gamma: f64) -> f64 {
    static_temperature_k * (1.0 + 0.5 * (gamma - 1.0) * mach * mach)
}

/// The total enthalpy `cp T0`, J/kg.
pub fn total_enthalpy_j_kg(stagnation_temperature_k: f64, cp: f64) -> f64 {
    cp * stagnation_temperature_k
}

/// The warning text when `T0` is above the limit, otherwise `None`. It names the limit.
pub fn nonequilibrium_warning(
    mach: f64,
    static_temperature_k: f64,
    gamma: f64,
    cp: f64,
) -> Option<String> {
    let t0 = stagnation_temperature_k(mach, static_temperature_k, gamma);
    if !(t0.is_finite() && t0 > NONEQUILIBRIUM_LIMIT_K) {
        return None;
    }
    Some(format!(
        "Stagnation temperature {t0:.0} K (total enthalpy {:.2} MJ/kg) is above the {:.0} K \
         limit where oxygen starts to dissociate. The flow needs chemistry and thermal \
         nonequilibrium models, which perfect-gas solvers do not have. Use a lower Mach number \
         or treat temperatures and heat loads here as unreliable.",
        total_enthalpy_j_kg(t0, cp) / 1e6,
        NONEQUILIBRIUM_LIMIT_K
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atmosphere::{standard_atmosphere, GAMMA_AIR};

    /// ADV-02: Mach 12 at 30 km warns once (T = 226.51 K, T0 = 226.51 x 29.8 = 6750 K);
    /// Mach 2 at the same altitude does not (408 K).
    #[test]
    fn test_adv_02_mach_12_at_30_km_warns_and_mach_2_does_not() {
        let t = standard_atmosphere(30_000.0).unwrap().temperature_k;
        assert!((t - 226.509).abs() < 0.01, "{t}");
        let warnings = |mach| {
            nonequilibrium_warning(mach, t, GAMMA_AIR, 1005.0)
                .into_iter()
                .collect::<Vec<_>>()
        };
        let hot = warnings(12.0);
        assert_eq!(hot.len(), 1);
        assert!(
            hot[0].contains("6750 K") && hot[0].contains("2000 K"),
            "{}",
            hot[0]
        );
        assert_eq!(warnings(2.0).len(), 0);
    }
}
