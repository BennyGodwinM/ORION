//! PHY-03 / PHY-04: large-eddy and detached-eddy simulation. The sub-grid-scale (SGS) model, the filter width (delta), the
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
            // not-ui-text: OpenFOAM model name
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

    // not-ui-text-block: saved in history and parsed back by from_label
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
// not-ui-text-block: change-history field name
pub const SGS_MODEL_FIELD: &str = "SGS model";
// not-ui-text-block: change-history field name
pub const LES_DELTA_FIELD: &str = "LES filter width (delta)";
// not-ui-text-block: change-history field name
pub const INFLOW_GENERATION_FIELD: &str = "Inflow turbulence";
// not-ui-text-block: change-history field name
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

// ---- PHY-04: detached-eddy simulation ---------------------------------------------------------

/// The shield of a detached-eddy model between the RANS and the eddy-resolving region.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DesVariant {
    /// The original DES: the model switches to LES wherever the cell is finer than the
    /// turbulence length, even inside a boundary layer (grid-induced separation if the mesh is
    /// fine there).
    Des,
    /// Delayed DES: a shielding function keeps the boundary layer in RANS mode.
    #[default]
    Ddes,
    /// Improved delayed DES: shielding plus a wall-modelled LES branch.
    Iddes,
}

impl DesVariant {
    pub const ALL: [DesVariant; 3] = [DesVariant::Des, DesVariant::Ddes, DesVariant::Iddes];

    // not-ui-text-block: saved in history and parsed back by from_label
    pub fn label(self) -> &'static str {
        match self {
            DesVariant::Des => "DES",
            DesVariant::Ddes => "DDES (delayed, shielded)",
            DesVariant::Iddes => "IDDES (improved delayed)",
        }
    }

    /// The suffix of the OpenFOAM model name (`SpalartAllmaras` + `DDES`).
    pub fn suffix(self) -> &'static str {
        match self {
            DesVariant::Des => "DES",
            DesVariant::Ddes => "DDES",
            DesVariant::Iddes => "IDDES",
        }
    }

    pub fn from_label(label: &str) -> Option<DesVariant> {
        Self::ALL.into_iter().find(|v| v.label() == label)
    }

    /// The filter width the variant is written with: IDDES has its own, the others the largest
    /// cell dimension.
    pub fn delta(self) -> &'static str {
        match self {
            DesVariant::Iddes => "IDDESDelta",
            DesVariant::Des | DesVariant::Ddes => "maxDeltaxyz",
        }
    }
}

/// The wizard's DES inputs (the base RANS model is the case's turbulence model).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DesSettings {
    pub variant: DesVariant,
    /// The cell size in the separated (eddy-resolving) region, as typed, in the project's
    /// length unit. Optional: with the shear-layer thickness it drives the grey-area check.
    pub separated_cell_size_text: String,
    /// The thickness of the shear layer that region must resolve, as typed.
    pub shear_layer_thickness_text: String,
}

impl DesSettings {
    pub fn is_default(&self) -> bool {
        *self == DesSettings::default()
    }
}

// not-ui-text-block: change-history field name
pub const DES_VARIANT_FIELD: &str = "DES variant";
// not-ui-text-block: change-history field name
pub const SEPARATED_CELL_SIZE_FIELD: &str = "Separated-region cell size";
// not-ui-text-block: change-history field name
pub const SHEAR_LAYER_THICKNESS_FIELD: &str = "Shear-layer thickness";

/// The cells across the shear layer the separated region needs for the eddy-resolving branch
/// to take over from the model there (the "grey area" check). A default chosen here, not a
/// published limit: DES literature asks for the cell size to be a small fraction of the layer
/// thickness, and 1/20 is a common rule of thumb. Flagged for review.
pub const DES_CELLS_ACROSS_SHEAR_LAYER: f64 = 20.0;

/// The grey-area warning: a cell larger than a twentieth of the shear layer is too coarse for
/// the eddy-resolving branch, so the model stays in RANS mode and a DES result is a URANS result
/// in disguise. `None` when the cell is fine enough.
pub fn grey_area_warning(cell_m: f64, thickness_m: f64) -> Option<String> {
    let limit = thickness_m / DES_CELLS_ACROSS_SHEAR_LAYER;
    (cell_m > limit).then(|| {
        ui_text::tr!(
            "case_writer.les.the_separated_region_cell_size_m",
            cell_m = format!("{:e}", cell_m),
            n = DES_CELLS_ACROSS_SHEAR_LAYER as u32,
            thickness_m = format!("{:e}", thickness_m),
            limit = format!("{:e}", limit)
        )
    })
}

/// The `LES` dictionary of a DES case: `base_name` (`SpalartAllmaras`, `kOmegaSST`) with the
/// variant, and the variant's filter width. `model_key` is `LESModel` (v2406's
/// `turbulenceProperties`) or `model` (`momentumTransport`).
pub fn des_dictionary(base_name: &str, variant: DesVariant, model_key: &str) -> String {
    let model = format!("{base_name}{}", variant.suffix());
    let delta = variant.delta();
    format!(
        "simulationType LES;\n\nLES\n{{\n    {model_key} {model};\n    {model}Coeffs\n    {{\n    }}\n\n    \
         delta           {delta};\n    {delta}Coeffs\n    {{\n    }}\n\n    turbulence      on;\n    \
         printCoeffs     on;\n}}\n"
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
    fn test_phy_04_des_dictionary_names_model_variant_and_delta() {
        let text = des_dictionary("kOmegaSST", DesVariant::Ddes, "model");
        assert!(text.contains("model kOmegaSSTDDES;"), "{text}");
        assert!(text.contains("delta           maxDeltaxyz;"));
        let text = des_dictionary("SpalartAllmaras", DesVariant::Iddes, "LESModel");
        assert!(text.contains("LESModel SpalartAllmarasIDDES;"));
        assert!(text.contains("delta           IDDESDelta;"));
    }

    #[test]
    fn test_phy_04_grey_area_warns_when_the_cell_is_over_a_twentieth_of_the_layer() {
        assert!(
            grey_area_warning(0.001, 0.02).is_none(),
            "1/20 exactly is fine"
        );
        let warning = grey_area_warning(0.002, 0.02).expect("a coarse cell warns");
        assert!(warning.contains("grey area") && warning.contains("Refine"));
    }

    #[test]
    fn test_phy_03_turbulent_inlet_scales_with_intensity() {
        let text = turbulent_inlet_entry("(10 0 0)", 10.0, 5.0);
        assert!(text.contains("fluctuationScale (0.5 0.5 0.5);"), "{text}");
        assert!(text.contains("referenceField  uniform (10 0 0);"));
    }
}
