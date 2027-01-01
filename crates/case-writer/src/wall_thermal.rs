//! ADV-05: the thermal condition of a compressible case's walls: adiabatic, isothermal or
//! radiative equilibrium, and the OpenFOAM `0/T` entry each one writes.
//!
//! A radiative-equilibrium wall radiates to its surroundings exactly the heat the gas conducts
//! into it: `-k dT/dn = emissivity sigma (Tw^4 - Ts^4)`. OpenFOAM v2406 has this as
//! `externalWallHeatFluxTemperature` in `coefficient` mode with a heat-transfer coefficient of
//! zero, which leaves only the radiation term to the surroundings at `Ta`.

use serde::{Deserialize, Serialize};

/// Which thermal condition the walls have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallThermalKind {
    /// No heat crosses the wall (`zeroGradient`).
    #[default]
    Adiabatic,
    /// The wall is held at a temperature (`fixedValue`).
    Isothermal,
    /// The wall radiates the heat it receives to the surroundings.
    RadiativeEquilibrium,
}

impl WallThermalKind {
    pub const ALL: [WallThermalKind; 3] = [
        WallThermalKind::Adiabatic,
        WallThermalKind::Isothermal,
        WallThermalKind::RadiativeEquilibrium,
    ];

    // not-ui-text-block: saved in history and parsed back by from_label
    pub fn label(self) -> &'static str {
        match self {
            WallThermalKind::Adiabatic => "Adiabatic (no heat flux)",
            WallThermalKind::Isothermal => "Isothermal (fixed temperature)",
            WallThermalKind::RadiativeEquilibrium => "Radiative equilibrium",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.label() == label)
    }

    pub fn is_adiabatic(&self) -> bool {
        *self == WallThermalKind::Adiabatic
    }
}

/// A validated wall thermal condition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallThermal {
    Adiabatic,
    Isothermal {
        temperature_k: f64,
    },
    RadiativeEquilibrium {
        /// Above 0, at most 1.
        emissivity: f64,
        /// The temperature of the surroundings the wall radiates to, K.
        surroundings_k: f64,
    },
}

impl WallThermal {
    /// The `T` entry of a wall patch (the lines between its braces). `start_k` is the value the
    /// radiative wall starts from.
    pub fn temperature_entry(self, start_k: f64) -> String {
        match self {
            WallThermal::Adiabatic => "        type zeroGradient;\n".to_string(),
            WallThermal::Isothermal { temperature_k } => {
                format!("        type fixedValue;\n        value uniform {temperature_k};\n")
            }
            WallThermal::RadiativeEquilibrium {
                emissivity,
                surroundings_k,
            } => format!(
                "        type externalWallHeatFluxTemperature;\n        mode coefficient;\n\
                 \x20       h uniform 0;\n        Ta uniform {surroundings_k};\n\
                 \x20       emissivity {emissivity};\n        kappaMethod fluidThermo;\n\
                 \x20       qr none;\n        value uniform {start_k};\n"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADV-05: each of the three wall types writes its own OpenFOAM condition.
    #[test]
    fn test_adv_05_each_wall_type_writes_its_condition() {
        assert_eq!(
            WallThermal::Adiabatic.temperature_entry(300.0),
            "        type zeroGradient;\n"
        );
        assert_eq!(
            WallThermal::Isothermal {
                temperature_k: 400.0
            }
            .temperature_entry(300.0),
            "        type fixedValue;\n        value uniform 400;\n"
        );
        let r = WallThermal::RadiativeEquilibrium {
            emissivity: 0.8,
            surroundings_k: 250.0,
        }
        .temperature_entry(300.0);
        for needle in [
            "type externalWallHeatFluxTemperature;",
            "mode coefficient;",
            "h uniform 0;",
            "Ta uniform 250;",
            "emissivity 0.8;",
            "kappaMethod fluidThermo;",
            "value uniform 300;",
        ] {
            assert!(r.contains(needle), "{needle} missing in {r}");
        }
    }
}
