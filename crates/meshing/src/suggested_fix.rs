//! The documented failure-pattern-to-remedy rule table behind the Mesh Workspace's "Suggested
//! Fix" card. TOR-02-tJ0k0k0.
//!
//! Documented patterns (the only ones; anything else gets no card):
//!
//! 1. **Non-orthogonality at a sharp feature.** The Non-orthogonality row failed, and at least
//!    half of the cells that failed it lie within one cell size (the cell's bounding-box
//!    diagonal) of a sharp feature edge of the geometry — an edge whose two triangles' normals
//!    differ by more than `SHARP_FEATURE_ANGLE_DEG`, or an open edge. Remedy: raise
//!    `snappyHexMeshDict`'s surface refinement *max* level by one. snappyHexMesh applies the
//!    max level only where the surface's feature angle exceeds `resolveFeatureAngle` (written
//!    as the same 30 degrees), so the bump refines exactly at sharp features, where castellated
//!    cells otherwise snap into badly non-orthogonal shapes.

use crate::case_writer::MeshSettings;
use crate::poly_topology::PolyTopology;
use crate::quality_parser::{QualityCheck, NON_ORTHOGONALITY};
use geometry::mesh::TriangleMesh;
use std::collections::HashMap;

/// An edge is a sharp feature when its two triangles' normals differ by more than this — the
/// same value written as snappyHexMesh's `resolveFeatureAngle` (its documented default).
pub const SHARP_FEATURE_ANGLE_DEG: f64 = 30.0;

/// A concrete change to the mesh settings that a Suggested Fix applies before re-meshing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsChange {
    /// Raise the surface refinement max level (applied at sharp features) from `from` to `to`.
    FeatureRefinementLevel { from: u32, to: u32 },
}

impl SettingsChange {
    pub fn apply(&self, settings: &mut MeshSettings) {
        match *self {
            SettingsChange::FeatureRefinementLevel { to, .. } => {
                // Issue #55: levels are per surface region; raise every region still below the
                // suggested level (and it becomes a user value, recorded as such).
                for levels in &mut settings.surface_levels {
                    if levels.max < to {
                        levels.max = to;
                        levels.derived = false;
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuggestedFix {
    /// The documented remedy, as shown on the card.
    pub remedy: String,
    pub change: SettingsChange,
}

/// Sharp feature edges of `geometry` as segment endpoints.
pub fn sharp_feature_edges(geometry: &TriangleMesh) -> Vec<([f64; 3], [f64; 3])> {
    let to64 = |p: [f32; 3]| [p[0] as f64, p[1] as f64, p[2] as f64];
    let normal = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| to64(geometry.vertices[i as usize]));
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len > 0.0 {
            n.map(|x| x / len)
        } else {
            [0.0; 3]
        }
    };
    let mut edges: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (ti, t) in geometry.triangles.iter().enumerate() {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            edges.entry((a.min(b), a.max(b))).or_default().push(ti);
        }
    }
    let cos_limit = SHARP_FEATURE_ANGLE_DEG.to_radians().cos();
    let mut out = Vec::new();
    for ((a, b), tris) in edges {
        let sharp = match tris.as_slice() {
            [t0, t1] => {
                let (n0, n1) = (
                    normal(&geometry.triangles[*t0]),
                    normal(&geometry.triangles[*t1]),
                );
                n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2] < cos_limit
            }
            _ => true, // open or non-manifold edge
        };
        if sharp {
            out.push((
                to64(geometry.vertices[a as usize]),
                to64(geometry.vertices[b as usize]),
            ));
        }
    }
    out
}

fn distance_to_segment(p: [f64; 3], (a, b): ([f64; 3], [f64; 3])) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if len2 > 0.0 {
        ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = [ap[0] - t * ab[0], ap[1] - t * ab[1], ap[2] - t * ab[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// Returns the documented remedy when the failed checks match a documented pattern (see the
/// module doc), or `None` otherwise.
pub fn suggest_fix(
    checks: &[QualityCheck],
    geometry: &TriangleMesh,
    topology: &PolyTopology,
    settings: &MeshSettings,
) -> Option<SuggestedFix> {
    let non_ortho = checks
        .iter()
        .find(|c| c.name == NON_ORTHOGONALITY && !c.passed)?;
    if non_ortho.failed_cells.is_empty() {
        return None;
    }
    let features = sharp_feature_edges(geometry);
    if features.is_empty() {
        return None;
    }
    let near = non_ortho
        .failed_cells
        .iter()
        .filter(|&&cell| {
            let (center, size) = topology.cell_center_and_size(cell);
            features
                .iter()
                .any(|&edge| distance_to_segment(center, edge) <= size)
        })
        .count();
    if near * 2 < non_ortho.failed_cells.len() {
        return None;
    }
    let from = settings.surface_levels.iter().map(|l| l.max).min()?;
    // Already at the highest level ORION writes: there is no further refinement to suggest.
    if from >= crate::case_writer::MAX_SURFACE_LEVEL {
        return None;
    }
    let to = from + 1;
    Some(SuggestedFix {
        remedy: format!(
            "Non-orthogonal cells are at a sharp feature: add a refinement level at sharp \
             features (level {from} → {to})."
        ),
        change: SettingsChange::FeatureRefinementLevel { from, to },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use stub_backend::fixtures;

    /// The cube surface at level 0 everywhere (issue #55: levels are per surface region).
    fn cube_settings() -> MeshSettings {
        MeshSettings {
            base_cell_size: Some(1.0),
            surface_levels: vec![crate::case_writer::PatchLevels {
                patch: crate::case_writer::UNNAMED_REGION.to_string(),
                min: 0,
                max: 0,
                derived: true,
            }],
            ..MeshSettings::default()
        }
    }

    fn unit_cube() -> TriangleMesh {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        let triangles = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [3, 6, 2],
            [3, 7, 6],
            [0, 7, 3],
            [0, 4, 7],
            [1, 2, 6],
            [1, 6, 5],
        ];
        TriangleMesh {
            vertices,
            triangles,
        }
    }

    fn topology(n: usize) -> PolyTopology {
        let (points, faces, owner, neighbour) = fixtures::block_row_topology(n);
        PolyTopology {
            points,
            faces,
            owner,
            neighbour,
        }
    }

    fn non_ortho_failing(cells: Vec<usize>) -> Vec<QualityCheck> {
        vec![QualityCheck {
            name: NON_ORTHOGONALITY.to_string(),
            value: 82.4,
            value_text: "82.4".to_string(),
            limit: "max 70".to_string(),
            passed: false,
            failed_cells: cells,
            failed_cells_problem: None,
            advisory: None,
            overridable_blocked: false,
            problem: None,
        }]
    }

    /// A cube's 12 edges are all 90-degree sharp features; its face diagonals are flat.
    #[test]
    fn test_cube_has_twelve_sharp_edges() {
        assert_eq!(sharp_feature_edges(&unit_cube()).len(), 12);
    }

    /// TOR-02-tJ0k0k0: non-orthogonality failing in cells touching the cube's sharp edges gets
    /// the documented remedy with a concrete level bump from the current settings.
    #[test]
    fn test_non_orthogonality_near_sharp_feature_suggests_level_bump() {
        let fix = suggest_fix(
            &non_ortho_failing(vec![0, 1]),
            &unit_cube(),
            &topology(6),
            &cube_settings(),
        )
        .expect("documented pattern");
        assert_eq!(
            fix.change,
            SettingsChange::FeatureRefinementLevel { from: 0, to: 1 }
        );
        assert_eq!(
            fix.remedy,
            "Non-orthogonal cells are at a sharp feature: add a refinement level at sharp \
             features (level 0 → 1)."
        );
        let mut settings = cube_settings();
        fix.change.apply(&mut settings);
        assert_eq!(settings.surface_levels[0].max, 1);
        assert!(!settings.surface_levels[0].derived);
    }

    /// Non-orthogonality failing far from any sharp feature is not the documented pattern.
    #[test]
    fn test_non_orthogonality_away_from_features_has_no_fix() {
        assert_eq!(
            suggest_fix(
                &non_ortho_failing(vec![4, 5]),
                &unit_cube(),
                &topology(6),
                &cube_settings()
            ),
            None
        );
    }

    #[test]
    fn test_other_failures_have_no_fix() {
        let checks = vec![QualityCheck {
            name: "Skewness".to_string(),
            passed: false,
            failed_cells: vec![0],
            ..QualityCheck::default()
        }];
        assert_eq!(
            suggest_fix(&checks, &unit_cube(), &topology(6), &cube_settings()),
            None
        );
    }
}
