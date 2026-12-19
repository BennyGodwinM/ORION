//! MSH-20: the coarse-shock-zone warning for compressible and hypersonic blunt-body cases.
//!
//! The recommended cell size across the shock comes from the shock layer: the bow shock's
//! standoff distance ahead of the body (Billig 1967: a cylinder 0.386 R exp(4.67 / M^2), a
//! sphere 0.143 R exp(3.24 / M^2)) over `CELLS_ACROSS_SHOCK_LAYER`, so the layer between the
//! shock and the body has at least that many cells.
//!
//! The shock zone of a solved case is found from its pressure: a face is in the shock when
//! the pressures of its two cells differ by more than `SHOCK_PRESSURE_RATIO`. The spacing
//! across the shock is the distance between those two cell centres. When the largest spacing
//! is above the recommended size, `ShockZone::warning` names it and the fix; after refinement
//! of the shock zone the warning goes away.

use crate::poly_topology::PolyTopology;
use std::path::Path;

/// Cells the shock layer (shock to body) should have, at least.
pub const CELLS_ACROSS_SHOCK_LAYER: f64 = 10.0;
/// A face is in the shock when its cells' pressures differ by more than this ratio.
pub const SHOCK_PRESSURE_RATIO: f64 = 1.5;

/// The blunt body's nose shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BluntBody {
    /// A 2D cylinder or a wing's blunt leading edge.
    Cylinder,
    /// A sphere or a blunt 3D nose.
    Sphere,
}

impl BluntBody {
    pub fn label(self) -> &'static str {
        match self {
            BluntBody::Cylinder => "cylinder",
            BluntBody::Sphere => "sphere",
        }
    }
}

/// The bow shock's standoff distance ahead of the nose, in the units of `nose_radius`
/// (Billig's correlation; valid for Mach above about 1.5).
pub fn standoff_distance(body: BluntBody, mach: f64, nose_radius: f64) -> f64 {
    let m2 = mach * mach;
    match body {
        BluntBody::Cylinder => 0.386 * nose_radius * (4.67 / m2).exp(),
        BluntBody::Sphere => 0.143 * nose_radius * (3.24 / m2).exp(),
    }
}

/// The recommended cell size across the shock: the standoff distance over
/// `CELLS_ACROSS_SHOCK_LAYER`.
pub fn recommended_cell_size(body: BluntBody, mach: f64, nose_radius: f64) -> f64 {
    standoff_distance(body, mach, nose_radius) / CELLS_ACROSS_SHOCK_LAYER
}

/// The shock zone of a solved case.
#[derive(Clone, Debug, PartialEq)]
pub struct ShockZone {
    /// Faces whose cells' pressures differ by more than `SHOCK_PRESSURE_RATIO`.
    pub faces: usize,
    /// The cells on either side of those faces, sorted.
    pub cells: Vec<usize>,
    /// The largest distance between the two cell centres of a shock face, in the mesh's units.
    pub largest_spacing: f64,
    /// The recommended size, in the same units.
    pub recommended: f64,
}

impl ShockZone {
    /// The warning when the shock zone is coarser than recommended; `None` when it is fine (or
    /// there is no shock).
    pub fn warning(&self) -> Option<String> {
        if self.faces == 0 || self.largest_spacing <= self.recommended {
            return None;
        }
        Some(format!(
            "The shock zone is too coarse: cells across the shock are up to {:.4} apart, above \
             the recommended {:.4} (the standoff distance over {}). Refine the {} shock cells \
             (for example with Refine from result or a refinement region around the shock) \
             and run again.",
            self.largest_spacing,
            self.recommended,
            CELLS_ACROSS_SHOCK_LAYER,
            self.cells.len()
        ))
    }
}

/// Finds the shock zone of `topology` from the cell pressures `p`.
pub fn shock_zone(
    topology: &PolyTopology,
    p: &[f64],
    recommended: f64,
) -> Result<ShockZone, String> {
    if p.len() != topology.n_cells() {
        return Err(format!(
            "the pressure field has {} values but the mesh has {} cells",
            p.len(),
            topology.n_cells()
        ));
    }
    let centre = crate::quality_stats::cell_centres(topology);
    let mut faces = 0;
    let mut cells = Vec::new();
    let mut largest = 0.0f64;
    for (f, &n) in topology.neighbour.iter().enumerate() {
        let o = topology.owner[f];
        let (lo, hi) = (p[o].min(p[n]), p[o].max(p[n]));
        if lo > 0.0 && hi / lo > SHOCK_PRESSURE_RATIO {
            faces += 1;
            cells.push(o);
            cells.push(n);
            let d = [0, 1, 2].map(|a| centre[n][a] - centre[o][a]);
            largest = largest.max((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt());
        }
    }
    cells.sort_unstable();
    cells.dedup();
    Ok(ShockZone {
        faces,
        cells,
        largest_spacing: largest,
        recommended,
    })
}

/// The shock zone of the latest written time of the solved case `case_dir` (its `p` field),
/// for a blunt body of `nose_radius` (metres) at `mach`.
pub fn check_case(
    case_dir: &Path,
    body: BluntBody,
    mach: f64,
    nose_radius: f64,
) -> Result<ShockZone, String> {
    if !(mach > 1.0 && mach.is_finite()) {
        return Err(format!(
            "Mach {mach} has no shock. Enter the freestream Mach number, above 1."
        ));
    }
    if !(nose_radius > 0.0 && nose_radius.is_finite()) {
        return Err("The nose radius must be above 0. Enter it in metres.".to_string());
    }
    let topology = PolyTopology::load(case_dir)?;
    let time = post_processing::field_reader::find_latest_time_dir(case_dir)
        .ok_or("the case has no written time folder. Run the solver first.")?;
    let path = time.join("p");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "the latest time folder has no readable p field ({}). Run the solver until it writes p.",
            e.kind()
        )
    })?;
    let p = match post_processing::field_reader::parse_field_file(&text)
        .map_err(|e| format!("the p field could not be read: {e:?}"))?
    {
        post_processing::field_reader::FieldData::Scalars(v) => v,
        post_processing::field_reader::FieldData::Uniform(_) => {
            vec![1.0; topology.n_cells()]
        }
        post_processing::field_reader::FieldData::Vectors(_) => {
            return Err("p is a vector field. Check that the case is compressible.".to_string())
        }
    };
    shock_zone(
        &topology,
        &p,
        recommended_cell_size(body, mach, nose_radius),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(n: usize) -> PolyTopology {
        let (points, faces, owner, neighbour) = stub_backend::fixtures::block_row_topology(n);
        PolyTopology {
            points,
            faces,
            owner,
            neighbour,
        }
    }

    /// MSH-20: Billig's standoff at Mach 6: a cylinder of radius 1 stands the shock 0.4395
    /// ahead (0.386 exp(4.67/36)); the recommended size is a tenth of it.
    #[test]
    fn test_msh_20_standoff_and_recommended_size() {
        let s = standoff_distance(BluntBody::Cylinder, 6.0, 1.0);
        assert!((s - 0.386 * (4.67f64 / 36.0).exp()).abs() < 1e-12);
        assert!((s - 0.4395).abs() < 1e-4, "{s}");
        assert!((recommended_cell_size(BluntBody::Cylinder, 6.0, 0.1) - 0.004395).abs() < 1e-6);
        let sphere = standoff_distance(BluntBody::Sphere, 6.0, 1.0);
        assert!((sphere - 0.143 * (3.24f64 / 36.0).exp()).abs() < 1e-12);
    }

    /// MSH-20: a pressure jump of 4 between unit cells (centres 1 apart) is a shock face; the
    /// warning appears when the recommended size is below 1 and not when it is 1 or more.
    #[test]
    fn test_msh_20_shock_faces_and_warning() {
        let t = row(6);
        let p = [1.0, 1.0, 1.2, 4.8, 4.9, 4.9];
        let zone = shock_zone(&t, &p, 0.5).unwrap();
        assert_eq!(zone.faces, 1, "only the 1.2 -> 4.8 face is a shock face");
        assert_eq!(zone.cells, vec![2, 3]);
        assert!((zone.largest_spacing - 1.0).abs() < 1e-12);
        let w = zone.warning().unwrap();
        assert!(w.contains("too coarse") && w.contains("Refine"), "{w}");
        assert!(shock_zone(&t, &p, 1.0).unwrap().warning().is_none());
        assert!(shock_zone(&t, &[1.0; 6], 0.1).unwrap().warning().is_none());
        assert!(shock_zone(&t, &[1.0; 5], 0.1).is_err());
    }
}
