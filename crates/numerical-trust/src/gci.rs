//! Richardson extrapolation and the Grid Convergence Index (GCI) for a three-mesh study.
//! TOR-07-m4G4lEn.
//!
//! Follows the procedure in Celik, Ghia, Roache, Freitas, Coleman & Raad, "Procedure for
//! Estimation and Reporting of Uncertainty Due to Discretization in CFD Applications",
//! J. Fluids Eng. 130(7), 078001 (2008) — the standardized form of Roache's GCI:
//!
//! - representative cell size `h_i = N_i^(-1/d)` for `N_i` cells in `d` dimensions (the domain
//!   volume is the same for all three meshes, so it cancels out of every ratio used here);
//! - apparent order `p` from the fixed-point iteration
//!   `p = |ln|ε32/ε21| + q(p)| / ln r21`, `q(p) = ln((r21^p − s) / (r32^p − s))`,
//!   `s = sign(ε32/ε21)`;
//! - extrapolated value `φ_ext21 = (r21^p φ1 − φ2) / (r21^p − 1)`;
//! - `GCI_fine21 = Fs · e_a21 / (r21^p − 1)` with `Fs = 1.25` for a three-mesh study.
//!
//! No silent fallbacks: a zero difference between meshes, a non-finite input, a refinement
//! ratio that is not greater than 1, or an order iteration that does not converge is a named
//! `GciError` — never a default value.

use serde::{Deserialize, Serialize};

/// Roache's factor of safety for a GCI computed from three meshes (Celik et al. 2008, eq. 7).
pub const SAFETY_FACTOR_THREE_GRID: f64 = 1.25;

const MAX_ORDER_ITERATIONS: usize = 500;
const ORDER_TOLERANCE: f64 = 1e-12;

/// Three solutions of one output quantity, ordered fine → medium → coarse (Celik's 1, 2, 3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GciInput {
    pub cell_counts: [usize; 3],
    pub values: [f64; 3],
    /// Spatial dimension of the mesh (2 or 3) — sets `h = N^(-1/d)`.
    pub dimension: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GciResult {
    /// Refinement ratio between the medium and the fine mesh, `h2/h1`.
    pub r21: f64,
    /// Refinement ratio between the coarse and the medium mesh, `h3/h2`.
    pub r32: f64,
    /// Apparent (observed) order of convergence.
    pub p: f64,
    /// Richardson-extrapolated value from the two finest meshes.
    pub phi_ext: f64,
    /// Approximate relative error between the two finest meshes, as a fraction.
    pub e_a21: f64,
    /// Extrapolated relative error of the finest mesh, as a fraction.
    pub e_ext21: f64,
    /// Fine-mesh Grid Convergence Index, as a fraction (0.018 = 1.8 %).
    pub gci_fine21: f64,
    /// Fine-mesh GCI of the medium/coarse pair, as a fraction — used by the asymptotic-range
    /// check.
    pub gci_32: f64,
    /// `GCI_32 / (r21^p · GCI_21)`: ≈ 1 when the solutions are in the asymptotic range.
    pub asymptotic_ratio: f64,
    /// `true` when the solutions converge oscillatorily (`ε32/ε21 < 0`).
    pub oscillatory: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GciError {
    /// Two consecutive meshes gave exactly the same value, so no order can be estimated.
    ZeroDifference,
    /// The fine-mesh value is zero, so the relative error is undefined.
    ZeroFineValue,
    /// The refinement ratio between two meshes is not greater than 1 (the meshes are not
    /// ordered fine → coarse, or two share a cell count).
    NonPositiveRatio { r21: f64, r32: f64 },
    /// A value or cell count was NaN, infinite, or zero.
    NonFiniteValue,
    /// The dimension was not 2 or 3.
    InvalidDimension(u8),
    /// The apparent-order iteration did not converge (or `q(p)` became undefined).
    OrderDidNotConverge,
}

impl std::fmt::Display for GciError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GciError::ZeroDifference => write!(
                f,
                "{}",
                ui_text::tr!("numerical_trust.gci.two_meshes_gave_the_same_value")
            ),
            GciError::ZeroFineValue => write!(
                f,
                "{}",
                ui_text::tr!("numerical_trust.gci.the_finest_mesh_gave_a_value")
            ),
            GciError::NonPositiveRatio { r21, r32 } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "numerical_trust.gci.the_meshes_are_not_refined_fine",
                    r21 = format!("{:.3}", r21),
                    r32 = format!("{:.3}", r32)
                )
            ),
            GciError::NonFiniteValue => {
                write!(
                    f,
                    "{}",
                    ui_text::tr!("numerical_trust.gci.a_value_or_cell_count_is")
                )
            }
            GciError::InvalidDimension(d) => write!(
                f,
                "{}",
                ui_text::tr!("numerical_trust.gci.mesh_dimension_is_not_2_or", d = d)
            ),
            GciError::OrderDidNotConverge => write!(
                f,
                "{}",
                ui_text::tr!("numerical_trust.gci.the_observed_order_of_convergence_could")
            ),
        }
    }
}

impl std::error::Error for GciError {}

/// Representative cell size `N^(-1/d)`.
pub fn cell_size(cells: usize, dimension: u8) -> f64 {
    (cells as f64).powf(-1.0 / dimension as f64)
}

/// (MSH-39: Richardson extrapolation, the GCI and the observed order of convergence.)
pub fn compute_gci(input: &GciInput, safety_factor: f64) -> Result<GciResult, GciError> {
    if input.dimension != 2 && input.dimension != 3 {
        return Err(GciError::InvalidDimension(input.dimension));
    }
    if input.cell_counts.contains(&0)
        || input.values.iter().any(|v| !v.is_finite())
        || !safety_factor.is_finite()
        || safety_factor <= 0.0
    {
        return Err(GciError::NonFiniteValue);
    }
    let [n1, n2, n3] = input.cell_counts;
    let h = [
        cell_size(n1, input.dimension),
        cell_size(n2, input.dimension),
        cell_size(n3, input.dimension),
    ];
    compute_gci_from_spacings(h, input.values, safety_factor)
}

/// The same procedure on spacings given directly, fine → coarse: cell sizes, or the time steps
/// of a time-step study (NUM-06), where `h` is the time step itself.
pub fn compute_gci_from_spacings(
    spacings: [f64; 3],
    values: [f64; 3],
    safety_factor: f64,
) -> Result<GciResult, GciError> {
    if spacings.iter().any(|h| !h.is_finite() || *h <= 0.0)
        || values.iter().any(|v| !v.is_finite())
        || !safety_factor.is_finite()
        || safety_factor <= 0.0
    {
        return Err(GciError::NonFiniteValue);
    }
    let [h1, h2, h3] = spacings;
    let [phi1, phi2, phi3] = values;
    let r21 = h2 / h1;
    let r32 = h3 / h2;
    if !(r21 > 1.0 && r32 > 1.0) {
        return Err(GciError::NonPositiveRatio { r21, r32 });
    }

    let eps21 = phi2 - phi1;
    let eps32 = phi3 - phi2;
    if eps21 == 0.0 || eps32 == 0.0 {
        return Err(GciError::ZeroDifference);
    }
    if phi1 == 0.0 || phi2 == 0.0 {
        return Err(GciError::ZeroFineValue);
    }
    let ratio = eps32 / eps21;
    let s = ratio.signum();
    let ln_ratio = ratio.abs().ln();
    let ln_r21 = r21.ln();

    let q = |p: f64| -> Option<f64> {
        let num = r21.powf(p) - s;
        let den = r32.powf(p) - s;
        if num <= 0.0 || den <= 0.0 {
            None
        } else {
            Some((num / den).ln())
        }
    };

    let mut p = (ln_ratio / ln_r21).abs();
    let mut converged = false;
    for _ in 0..MAX_ORDER_ITERATIONS {
        let Some(qp) = q(p) else {
            return Err(GciError::OrderDidNotConverge);
        };
        let next = ((ln_ratio + qp) / ln_r21).abs();
        if !next.is_finite() {
            return Err(GciError::OrderDidNotConverge);
        }
        let delta = (next - p).abs();
        p = next;
        if delta < ORDER_TOLERANCE {
            converged = true;
            break;
        }
    }
    if !converged || p <= 0.0 {
        return Err(GciError::OrderDidNotConverge);
    }

    let r21p = r21.powf(p);
    let r32p = r32.powf(p);
    let phi_ext = (r21p * phi1 - phi2) / (r21p - 1.0);
    let e_a21 = ((phi1 - phi2) / phi1).abs();
    let e_ext21 = ((phi_ext - phi1) / phi_ext).abs();
    let gci_fine21 = safety_factor * e_a21 / (r21p - 1.0);
    let e_a32 = ((phi2 - phi3) / phi2).abs();
    let gci_32 = safety_factor * e_a32 / (r32p - 1.0);
    let asymptotic_ratio = gci_32 / (r21p * gci_fine21);
    // An extrapolated value of zero (possible for Cl or Cm near zero) makes the extrapolated
    // relative error infinite — or, after rounding, a meaningless ~1e15. JSON has no infinity,
    // so an infinite result would be saved as `null` and make the whole study file unreadable:
    // refuse both here, by name.
    let phi_ext_is_zero = phi_ext.abs() <= 64.0 * f64::EPSILON * phi1.abs().max(phi2.abs());
    if phi_ext_is_zero
        || ![
            phi_ext,
            e_a21,
            e_ext21,
            gci_fine21,
            e_a32,
            gci_32,
            asymptotic_ratio,
        ]
        .iter()
        .all(|v| v.is_finite())
    {
        return Err(GciError::NonFiniteValue);
    }

    Ok(GciResult {
        r21,
        r32,
        p,
        phi_ext,
        e_a21,
        e_ext21,
        gci_fine21,
        gci_32,
        asymptotic_ratio,
        oscillatory: s < 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(a: f64, b: f64) -> f64 {
        ((a - b) / b).abs()
    }

    /// TOR-07-m4G4lEn / MSH-39: the published worked example (Celik et al. 2008, Table 1,
    /// first column — dimensionless reattachment length on three 2D meshes) reproduces the
    /// published order of convergence, extrapolated value, and fine-mesh GCI within 1 percent.
    #[test]
    fn test_tor_07_m4g4len_published_celik_2008_example_within_1_percent() {
        let input = GciInput {
            cell_counts: [18_000, 8_000, 4_500],
            values: [6.063, 5.972, 5.863],
            dimension: 2,
        };
        let r = compute_gci(&input, SAFETY_FACTOR_THREE_GRID).unwrap();
        assert!(rel(r.r21, 1.5) < 1e-12, "r21 = {}", r.r21);
        assert!(rel(r.r32, 1.333) < 1e-3, "r32 = {}", r.r32);
        assert!(rel(r.p, 1.53) < 0.01, "p = {}", r.p);
        assert!(rel(r.phi_ext, 6.1685) < 0.01, "phi_ext = {}", r.phi_ext);
        assert!(rel(r.e_a21, 0.015) < 0.01, "e_a21 = {}", r.e_a21);
        assert!(rel(r.e_ext21, 0.017) < 0.05, "e_ext21 = {}", r.e_ext21);
        // Published 2.2 % is rounded to two significant figures; the unrounded value is 2.18 %.
        assert!(
            rel(r.gci_fine21 * 100.0, 2.18) < 0.01,
            "GCI = {}",
            r.gci_fine21
        );
        assert!(!r.oscillatory);
    }

    /// TOR-07-m4G4lEn: Given three completed runs at three mesh refinements in a 2:1 ratio
    /// sequence (64 000 / 8 000 / 1 000 cells in 3D, so h = 1/40, 1/20, 1/10), with a
    /// manufactured solution φ(h) = 1 + 0.5·h², the extrapolation recovers the exact order
    /// (2) and the exact continuum value (1) to 1e-9.
    #[test]
    fn test_tor_07_m4g4len_manufactured_solution_2_to_1_ratio_exact() {
        let phi = |n: usize| 1.0 + 0.5 * cell_size(n, 3).powi(2);
        let counts = [64_000, 8_000, 1_000];
        let input = GciInput {
            cell_counts: counts,
            values: [phi(counts[0]), phi(counts[1]), phi(counts[2])],
            dimension: 3,
        };
        let r = compute_gci(&input, SAFETY_FACTOR_THREE_GRID).unwrap();
        assert!((r.r21 - 2.0).abs() < 1e-9);
        assert!((r.r32 - 2.0).abs() < 1e-9);
        assert!((r.p - 2.0).abs() < 1e-9, "p = {}", r.p);
        assert!((r.phi_ext - 1.0).abs() < 1e-9, "phi_ext = {}", r.phi_ext);
        // An exact power law is in the asymptotic range by construction: the ratio is φ1/φ2.
        assert!((r.asymptotic_ratio - input.values[0] / input.values[1]).abs() < 1e-9);
    }

    /// An extrapolated value of zero (here phi_ext = (2*1 - 2)/(2 - 1)) gives an infinite (or,
    /// after rounding, ~1e15) relative error; that is a named error, not a result holding `inf`
    /// (which would be saved as `null` and break the study file).
    #[test]
    fn test_infinite_relative_error_is_named_error() {
        let input = GciInput {
            cell_counts: [8_000, 1_000, 125],
            values: [1.0, 2.0, 4.0],
            dimension: 3,
        };
        assert_eq!(
            compute_gci(&input, SAFETY_FACTOR_THREE_GRID),
            Err(GciError::NonFiniteValue)
        );
    }

    #[test]
    fn test_zero_difference_between_meshes_is_named_error() {
        let input = GciInput {
            cell_counts: [8_000, 1_000, 125],
            values: [1.0, 1.0, 1.1],
            dimension: 3,
        };
        assert_eq!(
            compute_gci(&input, SAFETY_FACTOR_THREE_GRID),
            Err(GciError::ZeroDifference)
        );
    }

    #[test]
    fn test_non_finite_value_is_named_error() {
        let input = GciInput {
            cell_counts: [8_000, 1_000, 125],
            values: [1.0, f64::NAN, 1.1],
            dimension: 3,
        };
        assert_eq!(
            compute_gci(&input, SAFETY_FACTOR_THREE_GRID),
            Err(GciError::NonFiniteValue)
        );
    }

    #[test]
    fn test_meshes_not_ordered_fine_to_coarse_is_named_error() {
        let input = GciInput {
            cell_counts: [1_000, 8_000, 64_000],
            values: [1.0, 1.1, 1.2],
            dimension: 3,
        };
        assert!(matches!(
            compute_gci(&input, SAFETY_FACTOR_THREE_GRID),
            Err(GciError::NonPositiveRatio { .. })
        ));
    }

    #[test]
    fn test_invalid_dimension_is_named_error() {
        let input = GciInput {
            cell_counts: [8_000, 1_000, 125],
            values: [1.0, 1.1, 1.2],
            dimension: 1,
        };
        assert_eq!(
            compute_gci(&input, SAFETY_FACTOR_THREE_GRID),
            Err(GciError::InvalidDimension(1))
        );
    }
}
