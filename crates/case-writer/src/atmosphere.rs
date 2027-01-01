//! PHY-15: the 1976 US Standard Atmosphere (identical to ISA up to 32 km) from sea level to
//! 86 km geometric altitude, and ADV-03's Sutherland viscosity of air. Pure functions in SI.
//!
//! The atmosphere is computed on geopotential altitude `H = r0 z / (r0 + z)` (r0 = 6 356 766 m)
//! with the seven standard layers below. Pressure follows the hydrostatic equation in each
//! layer; density follows the ideal-gas law with R = 287.052 87 J/(kg K).
//!
//! Viscosity is Sutherland's law with the constants OpenFOAM's `sutherland` transport model uses
//! for air (`As 1.458e-6`, `Ts 110.4`), so a value shown here matches what the solver computes.
//! It is within about 0.7 percent of tabulated air viscosity between 250 K and 1300 K.

/// Standard gravity, m/s^2.
pub const G0: f64 = 9.806_65;
/// Specific gas constant of air, J/(kg K) (R* / M = 8.314 32 / 0.028 964 4).
pub const R_AIR: f64 = 287.052_87;
/// Ratio of specific heats of air.
pub const GAMMA_AIR: f64 = 1.4;
/// Effective Earth radius for geopotential altitude, m.
pub const EARTH_RADIUS_M: f64 = 6_356_766.0;
/// Sea-level temperature and pressure.
pub const T0_K: f64 = 288.15;
pub const P0_PA: f64 = 101_325.0;
/// Sutherland's law constants for air (OpenFOAM `sutherland` transport).
pub const SUTHERLAND_AS: f64 = 1.458e-6;
pub const SUTHERLAND_TS_K: f64 = 110.4;
/// The highest geometric altitude the model covers, m.
pub const MAX_ALTITUDE_M: f64 = 86_000.0;
/// The lowest geometric altitude accepted, m (below sea level, e.g. the Dead Sea).
pub const MIN_ALTITUDE_M: f64 = -5_000.0;

/// Layer base geopotential altitude (m) and temperature lapse rate (K/m) above it.
const LAYERS: [(f64, f64); 7] = [
    (0.0, -0.0065),
    (11_000.0, 0.0),
    (20_000.0, 0.001),
    (32_000.0, 0.0028),
    (47_000.0, 0.0),
    (51_000.0, -0.0028),
    (71_000.0, -0.002),
];

/// MIL-10: the atmosphere model a state belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AtmosphereModel {
    /// The 1976 US Standard Atmosphere (ISA up to 32 km).
    #[default]
    Standard,
    /// MIL-HDBK-310 (1997) hot day: the 1-percent high temperature values, 0 to 80 km.
    Hot,
    /// MIL-HDBK-310 (1997) cold day: the 1-percent low temperature values, 0 to 80 km.
    Cold,
    /// MIL-10 substitute: the AFGL tropical reference atmosphere (15 N, annual mean), 0 to 50 km.
    /// MIL-HDBK-310 gives no such profile; see `atmosphere_310` for the source.
    Tropical,
    /// MIL-10 substitute: the AFGL subarctic winter reference atmosphere (60 N, January), 0 to
    /// 50 km, used as the polar atmosphere. MIL-HDBK-310 gives no such profile.
    Polar,
}

impl AtmosphereModel {
    pub const ALL: [AtmosphereModel; 5] = [
        AtmosphereModel::Standard,
        AtmosphereModel::Hot,
        AtmosphereModel::Cold,
        AtmosphereModel::Tropical,
        AtmosphereModel::Polar,
    ];

    /// The model's name as the calculator shows it.
    pub fn name(&self) -> &'static str {
        match self {
            AtmosphereModel::Standard => {
                ui_text::tr!("case_writer.atmosphere.n_1976_us_standard_atmosphere")
            }
            AtmosphereModel::Hot => {
                ui_text::tr!("case_writer.atmosphere.mil_hdbk_310_hot_atmosphere_1")
            }
            AtmosphereModel::Cold => {
                ui_text::tr!("case_writer.atmosphere.mil_hdbk_310_cold_atmosphere_1")
            }
            AtmosphereModel::Tropical => {
                ui_text::tr!("case_writer.atmosphere.tropical_atmosphere_afgl_tr_86_0110")
            }
            AtmosphereModel::Polar => {
                ui_text::tr!("case_writer.atmosphere.polar_atmosphere_afgl_tr_86_0110")
            }
        }
    }

    /// The short label for a choice list.
    pub fn label(&self) -> &'static str {
        match self {
            AtmosphereModel::Standard => ui_text::tr!("case_writer.atmosphere.standard_1976_us"),
            AtmosphereModel::Hot => ui_text::tr!("case_writer.atmosphere.hot_mil_hdbk_310"),
            AtmosphereModel::Cold => ui_text::tr!("case_writer.atmosphere.cold_mil_hdbk_310"),
            AtmosphereModel::Tropical => {
                ui_text::tr!("case_writer.atmosphere.tropical_afgl_substitute")
            }
            AtmosphereModel::Polar => {
                ui_text::tr!("case_writer.atmosphere.polar_afgl_subarctic_winter_substitute")
            }
        }
    }

    /// The atmosphere of this model at geometric altitude `altitude_m`.
    pub fn at(&self, altitude_m: f64) -> Result<AtmosphereState, String> {
        crate::atmosphere_310::non_standard_atmosphere(*self, altitude_m)
    }
}

/// The atmosphere's state at one altitude, SI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphereState {
    /// MIL-10: the model the state comes from.
    pub model: AtmosphereModel,
    pub altitude_m: f64,
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub density_kg_m3: f64,
    pub speed_of_sound_mps: f64,
    pub dynamic_viscosity_pa_s: f64,
    pub kinematic_viscosity_m2_s: f64,
}

/// Sutherland's law: the dynamic viscosity of air at `temperature_k`, Pa s.
pub fn sutherland_viscosity(temperature_k: f64) -> f64 {
    SUTHERLAND_AS * temperature_k.powf(1.5) / (temperature_k + SUTHERLAND_TS_K)
}

/// The speed of sound in air at `temperature_k`, m/s.
pub fn speed_of_sound(temperature_k: f64) -> f64 {
    (GAMMA_AIR * R_AIR * temperature_k).sqrt()
}

/// The standard atmosphere at geometric altitude `altitude_m`. `Err` names the valid range.
pub fn standard_atmosphere(altitude_m: f64) -> Result<AtmosphereState, String> {
    if !altitude_m.is_finite() || !(MIN_ALTITUDE_M..=MAX_ALTITUDE_M).contains(&altitude_m) {
        return Err(ui_text::tr!(
            "case_writer.atmosphere.altitude_must_be_between_m_and",
            MIN_ALTITUDE_M = MIN_ALTITUDE_M,
            MAX_ALTITUDE_M = MAX_ALTITUDE_M
        ));
    }
    let h = EARTH_RADIUS_M * altitude_m / (EARTH_RADIUS_M + altitude_m);
    let (mut t_base, mut p_base) = (T0_K, P0_PA);
    let mut state = (T0_K, P0_PA);
    for (i, &(h_base, lapse)) in LAYERS.iter().enumerate() {
        let h_top = LAYERS.get(i + 1).map(|l| l.0).unwrap_or(f64::INFINITY);
        // Below sea level the first layer extends downward.
        let dh = h.min(h_top) - h_base;
        let (t, p) = if lapse == 0.0 {
            (t_base, p_base * (-G0 * dh / (R_AIR * t_base)).exp())
        } else {
            let t = t_base + lapse * dh;
            (t, p_base * (t / t_base).powf(-G0 / (lapse * R_AIR)))
        };
        state = (t, p);
        if h < h_top {
            break;
        }
        (t_base, p_base) = (t, p);
    }
    let (t, p) = state;
    let rho = p / (R_AIR * t);
    let mu = sutherland_viscosity(t);
    Ok(AtmosphereState {
        model: AtmosphereModel::Standard,
        altitude_m,
        temperature_k: t,
        pressure_pa: p,
        density_kg_m3: rho,
        speed_of_sound_mps: speed_of_sound(t),
        dynamic_viscosity_pa_s: mu,
        kinematic_viscosity_m2_s: mu / rho,
    })
}

/// How the flight speed is given to the flow-condition calculator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpeedInput {
    /// True airspeed, m/s.
    Velocity,
    Mach,
    /// Reynolds number based on a reference length.
    Reynolds,
}

impl SpeedInput {
    pub const ALL: [SpeedInput; 3] = [SpeedInput::Velocity, SpeedInput::Mach, SpeedInput::Reynolds];

    pub fn label(&self) -> &'static str {
        match self {
            SpeedInput::Velocity => ui_text::tr!("case_writer.atmosphere.velocity"),
            SpeedInput::Mach => ui_text::tr!("case_writer.atmosphere.mach_number"),
            SpeedInput::Reynolds => ui_text::tr!("case_writer.atmosphere.reynolds_number"),
        }
    }
}

/// PHY-15: a flow condition from altitude plus one of velocity, Mach or Reynolds number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowCondition {
    pub atmosphere: AtmosphereState,
    pub velocity_mps: f64,
    pub mach: f64,
    /// Reynolds number on `reference_length_m`.
    pub reynolds: f64,
    pub reference_length_m: f64,
    /// Dynamic pressure 0.5 rho V^2, Pa.
    pub dynamic_pressure_pa: f64,
}

/// Mach above which an incompressible solver's results lose accuracy.
pub const INCOMPRESSIBLE_MACH_LIMIT: f64 = 0.3;

/// The flow condition at `altitude_m` for `value` given as `input`, with Reynolds number on
/// `reference_length_m` (> 0).
pub fn flow_condition(
    altitude_m: f64,
    input: SpeedInput,
    value: f64,
    reference_length_m: f64,
) -> Result<FlowCondition, String> {
    flow_condition_in(
        AtmosphereModel::Standard,
        altitude_m,
        input,
        value,
        reference_length_m,
    )
}

/// MIL-10: `flow_condition` in the chosen atmosphere model.
pub fn flow_condition_in(
    model: AtmosphereModel,
    altitude_m: f64,
    input: SpeedInput,
    value: f64,
    reference_length_m: f64,
) -> Result<FlowCondition, String> {
    let atmosphere = model.at(altitude_m)?;
    if !(reference_length_m.is_finite() && reference_length_m > 0.0) {
        return Err(
            ui_text::tr!("case_writer.atmosphere.reference_length_must_be_a_positive").into(),
        );
    }
    if !(value.is_finite() && value > 0.0) {
        return Err(ui_text::tr!(
            "case_writer.atmosphere.must_be_a_positive_number_enter",
            label = input.label()
        ));
    }
    let velocity = match input {
        SpeedInput::Velocity => value,
        SpeedInput::Mach => value * atmosphere.speed_of_sound_mps,
        SpeedInput::Reynolds => value * atmosphere.kinematic_viscosity_m2_s / reference_length_m,
    };
    Ok(FlowCondition {
        atmosphere,
        velocity_mps: velocity,
        mach: velocity / atmosphere.speed_of_sound_mps,
        reynolds: velocity * reference_length_m / atmosphere.kinematic_viscosity_m2_s,
        reference_length_m,
        dynamic_pressure_pa: 0.5 * atmosphere.density_kg_m3 * velocity * velocity,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn within(value: f64, reference: f64, percent: f64) -> bool {
        ((value - reference) / reference).abs() * 100.0 < percent
    }

    /// PHY-15.1-3: 10 000 m geometric, 1976 US Standard Atmosphere table: T 223.252 K,
    /// p 2.6500e4 Pa, rho 0.41351 kg/m^3 — within 0.1 percent.
    #[test]
    fn phy_15_ten_kilometres_matches_the_table() {
        let s = standard_atmosphere(10_000.0).unwrap();
        assert!(within(s.temperature_k, 223.252, 0.1), "{s:?}");
        assert!(within(s.pressure_pa, 26_499.9, 0.1), "{s:?}");
        assert!(within(s.density_kg_m3, 0.41351, 0.1), "{s:?}");
        assert!(within(s.speed_of_sound_mps, 299.53, 0.1), "{s:?}");
    }

    #[test]
    fn sea_level_and_other_layers_match_the_table() {
        let s = standard_atmosphere(0.0).unwrap();
        assert!(within(s.temperature_k, 288.15, 1e-9));
        assert!(within(s.pressure_pa, 101_325.0, 1e-9));
        assert!(within(s.density_kg_m3, 1.2250, 0.01));
        assert!(within(s.speed_of_sound_mps, 340.29, 0.01));
        assert!(within(s.kinematic_viscosity_m2_s, 1.4607e-5, 0.1), "{s:?}");
        // 1976 USSA table, geometric altitude.
        for (z, t, p, rho) in [
            (5_000.0, 255.676, 54_048.3, 0.73643),
            (20_000.0, 216.650, 5_529.3, 0.088910),
            (30_000.0, 226.509, 1_197.0, 0.018410),
            (50_000.0, 270.650, 79.779, 0.0010269),
            (-1_000.0, 294.651, 113_929.0, 1.3470),
        ] {
            let s = standard_atmosphere(z).unwrap();
            assert!(within(s.temperature_k, t, 0.1), "{z}: {s:?}");
            assert!(within(s.pressure_pa, p, 0.1), "{z}: {s:?}");
            assert!(within(s.density_kg_m3, rho, 0.1), "{z}: {s:?}");
        }
    }

    #[test]
    fn out_of_range_altitudes_are_refused_with_the_range() {
        let e = standard_atmosphere(90_000.0).unwrap_err();
        assert!(e.contains("86000"), "{e}");
        assert!(standard_atmosphere(f64::NAN).is_err());
    }

    /// ADV-03: Sutherland viscosity against tabulated air (Cengel & Cimbala Table A-9):
    /// 25 C 1.849e-5, 300 C 2.934e-5, 1000 C 4.826e-5 Pa s. Sutherland with OpenFOAM's
    /// constants is 0.2 to 0.8 percent low over this range.
    #[test]
    fn adv_03_sutherland_viscosity_is_close_to_tabulated_air() {
        for (t, mu) in [(298.15, 1.849e-5), (573.15, 2.934e-5), (1273.15, 4.826e-5)] {
            assert!(within(sutherland_viscosity(t), mu, 1.0), "{t}");
        }
        // The textbook Sutherland value at 300 K.
        assert!(within(sutherland_viscosity(300.0), 1.846e-5, 0.05));
    }

    #[test]
    fn flow_condition_from_mach_velocity_or_reynolds_agrees() {
        let by_mach = flow_condition(10_000.0, SpeedInput::Mach, 0.8, 4.0).unwrap();
        assert!(within(by_mach.velocity_mps, 0.8 * 299.53, 0.1));
        let by_v =
            flow_condition(10_000.0, SpeedInput::Velocity, by_mach.velocity_mps, 4.0).unwrap();
        assert!(within(by_v.mach, 0.8, 1e-9));
        let by_re = flow_condition(10_000.0, SpeedInput::Reynolds, by_mach.reynolds, 4.0).unwrap();
        assert!(within(by_re.velocity_mps, by_mach.velocity_mps, 1e-9));
        assert!(within(
            by_mach.dynamic_pressure_pa,
            0.5 * 0.41351 * by_mach.velocity_mps.powi(2),
            0.1
        ));
        assert!(flow_condition(0.0, SpeedInput::Mach, 0.0, 1.0).is_err());
        assert!(flow_condition(0.0, SpeedInput::Mach, 0.2, 0.0).is_err());
    }
}
