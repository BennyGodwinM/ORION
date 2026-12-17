//! The y-plus first-layer-thickness calculator on the Mesh Workspace (S-02). TOR-02-Ioz8qju.
//!
//! Uses the flat-plate skin-friction estimate `Cf = 0.026 * Re^(-1/7)` (a standard, documented
//! engineering estimate — not confirmed against a real boundary-layer solve in this session;
//! the per-crate convention is to validate that nightly/weekly, not in a fast unit test). From
//! `Cf`, the wall shear stress, friction velocity, and finally the first cell height for the
//! target y-plus follow the standard derivation:
//! `Re = U*L/nu`; `tau_wall = Cf * 0.5 * rho * U^2`; `u_tau = sqrt(tau_wall/rho)`;
//! `y1 = y_plus * nu / u_tau`.

/// The exact statement the Mesh Workspace shows next to the calculator (TOR-02-Ioz8qju).
pub const CF_FORMULA_STATEMENT: &str =
    "Uses the flat-plate skin-friction estimate Cf = 0.026 Re^(-1/7).";

/// What the target y-plus means, shown next to the calculator (MSH-13). Checked on a real
/// flat-plate solve (`tests/real_flat_plate_yplus.rs`): OpenFOAM's `yPlus` reads at the cell
/// centre, which is half the layer height, so it shows half the target.
pub const Y_PLUS_CONVENTION_STATEMENT: &str =
    "The target is y-plus at the outer face of the first layer. OpenFOAM's yPlus is read at the cell centre and shows half of it.";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YPlusInputs {
    pub freestream_speed_mps: f64,
    pub reference_length_m: f64,
    pub density_kg_m3: f64,
    pub kinematic_viscosity_m2s: f64,
    pub target_y_plus: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YPlusError {
    /// A speed, length, density, viscosity, or target y-plus that is zero or negative. No
    /// silent fallback or clamping — the caller must supply a valid physical input.
    NonPositiveInput,
}

/// The first boundary-layer cell's height, in meters, for `inputs.target_y_plus`.
pub fn first_layer_thickness_m(inputs: &YPlusInputs) -> Result<f64, YPlusError> {
    if inputs.freestream_speed_mps <= 0.0
        || inputs.reference_length_m <= 0.0
        || inputs.density_kg_m3 <= 0.0
        || inputs.kinematic_viscosity_m2s <= 0.0
        || inputs.target_y_plus <= 0.0
    {
        return Err(YPlusError::NonPositiveInput);
    }

    let reynolds =
        inputs.freestream_speed_mps * inputs.reference_length_m / inputs.kinematic_viscosity_m2s;
    let cf = 0.026 * reynolds.powf(-1.0 / 7.0);
    let tau_wall = cf * 0.5 * inputs.density_kg_m3 * inputs.freestream_speed_mps.powi(2);
    let u_tau = (tau_wall / inputs.density_kg_m3).sqrt();
    Ok(inputs.target_y_plus * inputs.kinematic_viscosity_m2s / u_tau)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-02-Ioz8qju: the exact inputs the TOR names produce a first-layer thickness within 1%
    /// of 7.69e-6 m.
    #[test]
    fn test_first_layer_thickness_matches_tor_example() {
        let inputs = YPlusInputs {
            freestream_speed_mps: 50.0,
            reference_length_m: 1.0,
            density_kg_m3: 1.225,
            kinematic_viscosity_m2s: 1.5e-5,
            target_y_plus: 1.0,
        };
        let y1 = first_layer_thickness_m(&inputs).expect("valid inputs should calculate");
        let expected = 7.69e-6;
        let relative_error = (y1 - expected).abs() / expected;
        assert!(
            relative_error <= 0.01,
            "expected ~{expected}, got {y1} ({relative_error:.4} relative error)"
        );
    }

    /// TOR-02-Ioz8qju: the calculator states the exact Cf formula it uses.
    #[test]
    fn test_formula_statement_names_cf_formula() {
        assert!(CF_FORMULA_STATEMENT.contains("Cf = 0.026 Re^(-1/7)"));
    }

    /// No silent fallback: a non-positive input (speed, length, density, viscosity, or target
    /// y-plus) is rejected rather than producing a nonsensical or infinite result.
    #[test]
    fn test_non_positive_inputs_are_rejected() {
        let base = YPlusInputs {
            freestream_speed_mps: 50.0,
            reference_length_m: 1.0,
            density_kg_m3: 1.225,
            kinematic_viscosity_m2s: 1.5e-5,
            target_y_plus: 1.0,
        };
        assert_eq!(
            first_layer_thickness_m(&YPlusInputs {
                freestream_speed_mps: 0.0,
                ..base
            }),
            Err(YPlusError::NonPositiveInput)
        );
        assert_eq!(
            first_layer_thickness_m(&YPlusInputs {
                kinematic_viscosity_m2s: -1.0,
                ..base
            }),
            Err(YPlusError::NonPositiveInput)
        );
        assert_eq!(
            first_layer_thickness_m(&YPlusInputs {
                target_y_plus: 0.0,
                ..base
            }),
            Err(YPlusError::NonPositiveInput)
        );
    }
}
