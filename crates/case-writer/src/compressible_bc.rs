//! ADV-09: inlet and outlet conditions for compressible cases (`rhoCentralFoam`,
//! `rhoPimpleFoam`): supersonic and subsonic inlets, and supersonic, fixed-pressure and
//! non-reflecting subsonic outlets. Each kind gives the OpenFOAM boundary entries of `p`, `U` and
//! `T` for one patch.
//!
//! The non-reflecting outlet is OpenFOAM's `waveTransmissive` condition on pressure, velocity
//! and temperature: each is advected out of the domain at `u + c`
//! (`dphi/dt + (u + c) dphi/dn = 0`), relaxed towards its far-field value over the length `lInf`
//! so the mean state cannot drift. All three are needed: with `waveTransmissive` on pressure
//! alone and a zero-gradient velocity, OpenFOAM v2406 `rhoCentralFoam` reflects 39 percent of an
//! acoustic pulse; on all three, 0.1 percent (`acoustic_pulse`, ADV-09). A fixed-pressure outlet reflects an acoustic wave with its sign
//! reversed and nearly its full amplitude, so it should only be used where no wave reaches it.

use serde::{Deserialize, Serialize};

/// A compressible inlet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum InletKind {
    /// Supersonic: every quantity is fixed (all characteristics enter the domain).
    Supersonic {
        velocity_m_s: [f64; 3],
        pressure_pa: f64,
        temperature_k: f64,
    },
    /// Subsonic: total pressure and total temperature fixed, the velocity taken from the
    /// flux (one characteristic leaves the domain).
    SubsonicTotal {
        total_pressure_pa: f64,
        total_temperature_k: f64,
        /// The static pressure and temperature the fields start from.
        static_pressure_pa: f64,
        static_temperature_k: f64,
        gamma: f64,
    },
}

/// A compressible outlet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum OutletKind {
    /// Supersonic: everything extrapolated (all characteristics leave the domain).
    Supersonic,
    /// Subsonic with a fixed static pressure. Reflects acoustic waves.
    FixedPressure { pressure_pa: f64 },
    /// Subsonic non-reflecting (`waveTransmissive` on p, U and T): the far-field state and the
    /// relaxation length.
    NonReflecting {
        far_field_pressure_pa: f64,
        far_field_velocity_m_s: [f64; 3],
        far_field_temperature_k: f64,
        relaxation_length_m: f64,
        gamma: f64,
    },
}

impl OutletKind {
    pub fn label(&self) -> &'static str {
        match self {
            OutletKind::Supersonic => {
                ui_text::tr!("case_writer.compressible_bc.supersonic_extrapolated")
            }
            OutletKind::FixedPressure { .. } => {
                ui_text::tr!("case_writer.compressible_bc.fixed_static_pressure")
            }
            OutletKind::NonReflecting { .. } => {
                ui_text::tr!("case_writer.compressible_bc.non_reflecting_wavetransmissive")
            }
        }
    }

    /// Problems with the values, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        match *self {
            OutletKind::Supersonic => {}
            OutletKind::FixedPressure { pressure_pa } => {
                if !(pressure_pa > 0.0 && pressure_pa.is_finite()) {
                    out.push(ui_text::tr!(
                        "case_writer.compressible_bc.outlet_pressure_pa_is_not_positive",
                        pressure_pa = pressure_pa
                    ));
                }
            }
            OutletKind::NonReflecting {
                far_field_pressure_pa,
                far_field_temperature_k,
                relaxation_length_m,
                gamma,
                ..
            } => {
                if !(far_field_temperature_k > 0.0 && far_field_temperature_k.is_finite()) {
                    out.push(ui_text::tr!(
                        "case_writer.compressible_bc.far_field_temperature_k_is_not",
                        far_field_temperature_k = far_field_temperature_k
                    ));
                }
                if !(far_field_pressure_pa > 0.0 && far_field_pressure_pa.is_finite()) {
                    out.push(ui_text::tr!(
                        "case_writer.compressible_bc.far_field_pressure_pa_is_not",
                        far_field_pressure_pa = far_field_pressure_pa
                    ));
                }
                if !(relaxation_length_m >= 0.0 && relaxation_length_m.is_finite()) {
                    out.push(ui_text::tr!(
                        "case_writer.compressible_bc.relaxation_length_m_is_negative_enter",
                        relaxation_length_m = relaxation_length_m
                    ));
                }
                if !(gamma > 1.0 && gamma.is_finite()) {
                    out.push(ui_text::tr!(
                        "case_writer.compressible_bc.ratio_of_specific_heats_is_not",
                        gamma = gamma
                    ));
                }
            }
        }
        out
    }

    /// The `p`, `U` and `T` entries (the text between the patch's braces).
    pub fn entries(&self, temperature_k: f64) -> PatchEntries {
        let t = format!(
            "type inletOutlet; inletValue uniform {temperature_k}; value uniform {temperature_k};"
        );
        let u = "type zeroGradient;".to_string();
        match *self {
            OutletKind::Supersonic => PatchEntries {
                p: "type zeroGradient;".into(),
                u,
                t: "type zeroGradient;".into(),
            },
            OutletKind::FixedPressure { pressure_pa } => PatchEntries {
                p: format!("type fixedValue; value uniform {pressure_pa};"),
                u,
                t,
            },
            OutletKind::NonReflecting {
                far_field_pressure_pa,
                far_field_velocity_m_s: [ux, uy, uz],
                far_field_temperature_k,
                relaxation_length_m,
                gamma,
            } => {
                let wave = |field: &str, value: String| {
                    format!(
                        "type waveTransmissive; field {field}; phi phi; rho rho; psi thermo:psi; \
                         gamma {gamma}; fieldInf {value}; lInf {relaxation_length_m}; \
                         value uniform {value};"
                    )
                };
                PatchEntries {
                    p: wave("p", far_field_pressure_pa.to_string()),
                    u: wave("U", format!("({ux} {uy} {uz})")),
                    t: wave("T", far_field_temperature_k.to_string()),
                }
            }
        }
    }
}

impl InletKind {
    pub fn label(&self) -> &'static str {
        match self {
            InletKind::Supersonic { .. } => {
                ui_text::tr!("case_writer.compressible_bc.supersonic_all_fixed")
            }
            InletKind::SubsonicTotal { .. } => {
                ui_text::tr!("case_writer.compressible_bc.subsonic_total_pressure_and_temperature")
            }
        }
    }

    /// The `p`, `U` and `T` entries.
    pub fn entries(&self) -> PatchEntries {
        match *self {
            InletKind::Supersonic {
                velocity_m_s: [ux, uy, uz],
                pressure_pa,
                temperature_k,
            } => PatchEntries {
                p: format!("type fixedValue; value uniform {pressure_pa};"),
                u: format!("type fixedValue; value uniform ({ux} {uy} {uz});"),
                t: format!("type fixedValue; value uniform {temperature_k};"),
            },
            InletKind::SubsonicTotal {
                total_pressure_pa,
                total_temperature_k,
                static_pressure_pa,
                static_temperature_k,
                gamma,
            } => PatchEntries {
                p: format!(
                    "type totalPressure; p0 uniform {total_pressure_pa}; psi thermo:psi; \
                     gamma {gamma}; value uniform {static_pressure_pa};"
                ),
                u: "type pressureInletOutletVelocity; value uniform (0 0 0);".into(),
                t: format!(
                    "type totalTemperature; T0 uniform {total_temperature_k}; psi thermo:psi; \
                     gamma {gamma}; value uniform {static_temperature_k};"
                ),
            },
        }
    }
}

/// One patch's boundary entries for the three fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchEntries {
    pub p: String,
    pub u: String,
    pub t: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_09_outlet_entries_name_the_openfoam_conditions() {
        let nr = OutletKind::NonReflecting {
            far_field_pressure_pa: 1e5,
            far_field_velocity_m_s: [10.0, 0.0, 0.0],
            far_field_temperature_k: 300.0,
            relaxation_length_m: 2.0,
            gamma: 1.4,
        };
        let e = nr.entries(300.0);
        for k in [
            "type waveTransmissive;",
            "psi thermo:psi;",
            "gamma 1.4;",
            "fieldInf 100000;",
            "lInf 2;",
            "value uniform 100000;",
        ] {
            assert!(e.p.contains(k), "{k}: {}", e.p);
        }
        assert!(
            e.u.contains("field U;") && e.u.contains("fieldInf (10 0 0);"),
            "{}",
            e.u
        );
        assert!(
            e.t.contains("field T;") && e.t.contains("value uniform 300;"),
            "{}",
            e.t
        );
        let f = OutletKind::FixedPressure { pressure_pa: 1e5 }.entries(300.0);
        assert_eq!(f.p, "type fixedValue; value uniform 100000;");
        let s = OutletKind::Supersonic.entries(300.0);
        assert!(s.p.contains("zeroGradient") && s.t.contains("zeroGradient"));
    }

    #[test]
    fn adv_09_inlet_entries_fix_everything_supersonic_and_totals_subsonic() {
        let sup = InletKind::Supersonic {
            velocity_m_s: [694.0, 0.0, 0.0],
            pressure_pa: 1e5,
            temperature_k: 300.0,
        }
        .entries();
        assert!(sup.u.contains("fixedValue; value uniform (694 0 0)"));
        assert!(sup.p.starts_with("type fixedValue"));
        let sub = InletKind::SubsonicTotal {
            total_pressure_pa: 1.2e5,
            total_temperature_k: 310.0,
            static_pressure_pa: 1e5,
            static_temperature_k: 300.0,
            gamma: 1.4,
        }
        .entries();
        assert!(sub.p.contains("totalPressure; p0 uniform 120000;"));
        assert!(sub.t.contains("totalTemperature; T0 uniform 310;"));
        assert!(sub.u.contains("pressureInletOutletVelocity"));
    }

    #[test]
    fn adv_09_bad_outlet_values_name_the_fix() {
        let p = OutletKind::NonReflecting {
            far_field_pressure_pa: -1.0,
            far_field_velocity_m_s: [0.0; 3],
            far_field_temperature_k: 0.0,
            relaxation_length_m: -2.0,
            gamma: 0.9,
        }
        .problems();
        assert_eq!(p.len(), 4, "{p:?}");
        assert!(p[2].contains("domain length"));
        assert!(OutletKind::FixedPressure { pressure_pa: 0.0 }.problems()[0].contains("101325"));
        assert!(OutletKind::Supersonic.problems().is_empty());
    }
}
