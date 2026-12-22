//! PHY-03: large-eddy simulation. The sub-grid-scale (SGS) model, the filter width (delta), the
//! time at which averaging starts and the generation of inflow turbulence, and the OpenFOAM
//! text each gives (`momentumTransport` / `turbulenceProperties`, the inlet velocity condition
//! and the `fieldAverage` start time).
//!
//! LES resolves the large eddies in time, so the case is transient (`pimpleFoam`), uses a
//! non-dissipative (central) convection scheme and a time step set from a Courant target of 1 or
//! less. The averaging start time has no default: where the statistics begin depends on how
//! long the flow takes to forget its start, which only the user knows.

/// The largest Courant number an LES time step may target. LES resolves eddies in time, so a
/// step that lets them cross more than a cell is not accurate.
pub const LES_MAX_COURANT: f64 = 1.0;

/// The sub-grid-scale model: how the unresolved eddies act on the resolved ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SgsModel {
    /// The classical algebraic model: one constant for the whole flow, too dissipative near
    /// walls and in transition.
    Smagorinsky,
    /// Wall-adapting local eddy viscosity: goes to zero at a wall without a damping function.
    #[default]
    Wale,
    /// One-equation model: transports the sub-grid kinetic energy `k`.
    KEqn,
    /// One-equation model with its constants computed from the flow (dynamic procedure).
    DynamicKEqn,
}

impl SgsModel {
    pub const ALL: [SgsModel; 4] = [
        SgsModel::Smagorinsky,
        SgsModel::Wale,
        SgsModel::KEqn,
        SgsModel::DynamicKEqn,
    ];

    /// The OpenFOAM model name.
    pub fn name(self) -> &'static str {
        match self {
            SgsModel::Smagorinsky => "Smagorinsky",
            SgsModel::Wale => "WALE",
            SgsModel::KEqn => "kEqn",
            SgsModel::DynamicKEqn => "dynamicKEqn",
        }
    }

    pub fn from_name(name: &str) -> Option<SgsModel> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }

    /// The transported sub-grid fields (each gets a `0/` file, a solver and a convection scheme).
    pub fn transported_fields(self) -> &'static [&'static str] {
        match self {
            SgsModel::KEqn | SgsModel::DynamicKEqn => &["k"],
            SgsModel::Smagorinsky | SgsModel::Wale => &[],
        }
    }

    /// Solves a transport equation for the sub-grid kinetic energy.
    pub fn needs_k(self) -> bool {
        !self.transported_fields().is_empty()
    }
}

/// The filter width: how the cell size sets the smallest resolved eddy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LesDelta {
    /// The cube root of the cell volume.
    #[default]
    CubeRootVol,
    /// The cube root of the cell volume, damped near walls (van Driest).
    VanDriest,
}

impl LesDelta {
    pub const ALL: [LesDelta; 2] = [LesDelta::CubeRootVol, LesDelta::VanDriest];

    pub fn name(self) -> &'static str {
        match self {
            LesDelta::CubeRootVol => "cubeRootVol",
            LesDelta::VanDriest => "vanDriest",
        }
    }

    pub fn from_name(name: &str) -> Option<LesDelta> {
        Self::ALL.into_iter().find(|d| d.name() == name)
    }
}

/// How the turbulence entering the domain is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InflowGeneration {
    /// A steady inflow: the flow has to develop its own turbulence downstream.
    #[default]
    None,
    /// Random fluctuations added to the inlet velocity (`turbulentInlet`), sized from the
    /// turbulence intensity. Not correlated in space or time: a fast route to a turbulent inflow,
    /// not a synthetic-eddy or precursor method.
    RandomFluctuations,
}

impl InflowGeneration {
    pub const ALL: [InflowGeneration; 2] =
        [InflowGeneration::None, InflowGeneration::RandomFluctuations];

    pub fn label(self) -> &'static str {
        match self {
            InflowGeneration::None => "None (steady inflow)",
            InflowGeneration::RandomFluctuations => "Random fluctuations (turbulentInlet)",
        }
    }

    pub fn from_label(label: &str) -> Option<InflowGeneration> {
        Self::ALL.into_iter().find(|g| g.label() == label)
    }
}

/// The wizard's LES inputs.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LesSettings {
    pub sgs_model: SgsModel,
    pub delta: LesDelta,
    /// The simulated time (s) at which averaging starts, as typed. Required: no default.
    pub averaging_start_text: String,
    pub inflow: InflowGeneration,
}

impl LesSettings {
    pub fn is_default(&self) -> bool {
        *self == LesSettings::default()
    }
}

/// The change-history names of the LES choices.
pub const SGS_MODEL_FIELD: &str = "SGS model";
pub const LES_DELTA_FIELD: &str = "LES filter width (delta)";
pub const INFLOW_GENERATION_FIELD: &str = "Inflow turbulence";
pub const AVERAGING_START_FIELD: &str = "Averaging start time (s)";

/// The `delta` coefficient blocks every LES model dictionary carries.
fn delta_blocks() -> &'static str {
    "    cubeRootVolCoeffs\n    {\n        deltaCoeff      1;\n    }\n\n\
         vanDriestCoeffs\n    {\n        delta           cubeRootVol;\n        \
         cubeRootVolCoeffs\n        {\n            deltaCoeff      1;\n        }\n        \
         smoothCoeffs\n        {\n            delta           cubeRootVol;\n            \
         cubeRootVolCoeffs\n            {\n                deltaCoeff      1;\n            }\n            \
         maxDeltaRatio   1.1;\n        }\n        Aplus           26;\n        Cdelta          0.158;\n    }\n"
}

/// The body of the `LES` dictionary (`filter simple` is read by the dynamic model only). `model_key` is `LESModel` (v2406's `turbulenceProperties`)
/// or `model` (`momentumTransport`).
pub fn les_dictionary(settings: &LesSettings, model_key: &str) -> String {
    format!(
        "simulationType LES;\n\nLES\n{{\n    {model_key} {model};\n    delta           {delta};\n    \
         turbulence      on;\n    printCoeffs     on;\n    filter          simple;\n\n{blocks}}}\n",
        model = settings.sgs_model.name(),
        delta = settings.delta.name(),
        blocks = delta_blocks(),
    )
}

/// The velocity entry body of an inlet that adds random fluctuations to the mean inflow `u`
/// (`foam_vector` text). The fluctuation is the turbulence intensity (percent) of the inflow
/// speed in each direction; `alpha` 0.1 keeps most of the previous fluctuation, as OpenFOAM's
/// own LES inlets do.
pub fn turbulent_inlet_entry(u: &str, speed_mps: f64, intensity_percent: f64) -> String {
    let scale = speed_mps * intensity_percent / 100.0;
    format!(
        "        type            turbulentInlet;\n        referenceField  uniform {u};\n        \
         fluctuationScale ({scale} {scale} {scale});\n        alpha           0.1;\n        \
         value           uniform {u};\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_phy_03_sgs_models_round_trip_by_name() {
        for model in SgsModel::ALL {
            assert_eq!(SgsModel::from_name(model.name()), Some(model));
        }
        assert_eq!(SgsModel::Wale.name(), "WALE");
        assert!(SgsModel::KEqn.needs_k() && SgsModel::DynamicKEqn.needs_k());
        assert!(!SgsModel::Smagorinsky.needs_k() && !SgsModel::Wale.needs_k());
    }

    #[test]
    fn test_phy_03_les_dictionary_names_model_and_delta() {
        let settings = LesSettings {
            sgs_model: SgsModel::DynamicKEqn,
            delta: LesDelta::VanDriest,
            ..LesSettings::default()
        };
        let text = les_dictionary(&settings, "model");
        assert!(text.contains("simulationType LES;"));
        assert!(text.contains("model dynamicKEqn;"));
        assert!(text.contains("delta           vanDriest;"));
        assert!(les_dictionary(&settings, "LESModel").contains("LESModel dynamicKEqn;"));
    }

    #[test]
    fn test_phy_03_turbulent_inlet_scales_with_intensity() {
        let text = turbulent_inlet_entry("(10 0 0)", 10.0, 5.0);
        assert!(text.contains("fluctuationScale (0.5 0.5 0.5);"), "{text}");
        assert!(text.contains("referenceField  uniform (10 0 0);"));
    }
}
