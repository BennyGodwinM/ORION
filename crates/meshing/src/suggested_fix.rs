//! The documented failure-pattern-to-remedy rule table behind the Mesh Workspace's "Suggested
//! Fix" card. TOR-02-tJ0k0k0, MSH-34.
//!
//! The rules are tried in this order and the first that matches gives the card; anything else
//! gets no card. Each remedy changes one group of `snappyHexMeshDict` entries
//! (`case_writer::SnappyTuning`, or the surface levels) and is applied by "Apply and Re-mesh".
//!
//! 1. **Non-orthogonality at a sharp feature.** The Non-orthogonality row failed, and at least
//!    half of the cells that failed it lie within one cell size (the cell's bounding-box
//!    diagonal) of a sharp feature edge of the geometry — an edge whose two triangles' normals
//!    differ by more than `SHARP_FEATURE_ANGLE_DEG`, or an open edge. Remedy: raise
//!    `snappyHexMeshDict`'s surface refinement *max* level by one. snappyHexMesh applies the
//!    max level only where the surface's feature angle exceeds `resolveFeatureAngle` (written
//!    as the same 30 degrees), so the bump refines exactly at sharp features, where castellated
//!    cells otherwise snap into badly non-orthogonal shapes.
//! 2. **Skewed cells at the surface.** The Skewness row failed, and at least half of the cells
//!    that failed it lie within one cell size of the geometry's surface. Snapping pulled
//!    surface cells onto a surface that the patch faces did not follow. Remedy: more patch
//!    smoothing before snapping (`nSmoothPatch` + 3, at most `MAX_SMOOTH_PATCH`).
//! 3. **Snapping did not converge.** snappyHexMesh warned "Did not successfully snap mesh."
//!    (its displacement could not be applied within the quality limits). Remedy: more snap
//!    iterations (`nSolveIter`, `nRelaxIter`, `nFeatureSnapIter` each doubled, at least twice
//!    ORION's defaults 30/5/10 and at most `MAX_SNAP_ITERATIONS`).
//! 4. **Layers removed for mesh quality.** Layers ran, under `LOW_LAYER_COVERAGE_PERCENT` of
//!    the wall faces got them, the layer stage's own quality check found illegal faces
//!    ("Detected N illegal faces" after "Checking mesh with layer ...", N > 0), and the share
//!    of extruded faces fell by more than `QUALITY_LOSS_POINTS` from the first layer iteration
//!    to the last: snappyHexMesh shrank layers back where they broke a limit. Remedy: relaxed quality
//!    controls for layers (`nRelaxedIter` and the `relaxed` sub-dictionary,
//!    `case_writer::RELAXED_QUALITY_CONTROLS`; only limits ORION's gate treats as advisory are
//!    relaxed).
//! 5. **Layers stopped at corners.** Layers ran, under `LOW_LAYER_COVERAGE_PERCENT` of the wall
//!    faces got them, and already the first layer iteration set out to extrude fewer than that
//!    (`first_iteration_coverage_percent`), before any quality check: layers were left out
//!    where the surface bends more than `addLayersControls.featureAngle`. Remedy:
//!    layer relaxation (`featureAngle` 60 → 130 → 180 and `nRelaxIter` + 2, at most
//!    `MAX_LAYER_RELAX_ITERATIONS`).

use crate::case_writer::MeshSettings;
use crate::poly_topology::PolyTopology;
use crate::quality_parser::{QualityCheck, NON_ORTHOGONALITY, SKEWNESS};
use geometry::mesh::TriangleMesh;
use std::collections::HashMap;

/// An edge is a sharp feature when its two triangles' normals differ by more than this — the
/// same value written as snappyHexMesh's `resolveFeatureAngle` (its documented default).
pub const SHARP_FEATURE_ANGLE_DEG: f64 = 30.0;

/// Pattern 4 and 5: layers count as stopped when fewer wall faces than this (percent) got them.
pub const LOW_LAYER_COVERAGE_PERCENT: f64 = 95.0;
/// Pattern 4: the quality checks count as having removed layers when the coverage fell by more
/// than this many percentage points from the first layer iteration to the last.
pub const QUALITY_LOSS_POINTS: f64 = 0.5;
/// Pattern 2: the most patch-smoothing iterations a fix asks for.
pub const MAX_SMOOTH_PATCH: u32 = 12;
/// Pattern 3: the most `[nSolveIter, nRelaxIter, nFeatureSnapIter]` a fix asks for.
pub const MAX_SNAP_ITERATIONS: [u32; 3] = [300, 20, 40];
/// Pattern 5: the most layer relaxation iterations a fix asks for.
pub const MAX_LAYER_RELAX_ITERATIONS: u32 = 10;
/// Pattern 5: snappyHexMesh's layer `featureAngle` steps (degrees); 180 extrudes everywhere.
const LAYER_FEATURE_ANGLE_STEPS: [u32; 2] = [130, 180];

/// A concrete change to the mesh settings that a Suggested Fix applies before re-meshing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsChange {
    /// Raise the surface refinement max level (applied at sharp features) from `from` to `to`.
    FeatureRefinementLevel { from: u32, to: u32 },
    /// Pattern 2: `snapControls.nSmoothPatch` from `from` to `to`.
    PatchSmoothing { from: u32, to: u32 },
    /// Pattern 3: `[nSolveIter, nRelaxIter, nFeatureSnapIter]` from `from` to `to`.
    SnapIterations { from: [u32; 3], to: [u32; 3] },
    /// Pattern 4: write `nRelaxedIter` and the `relaxed` quality sub-dictionary.
    RelaxedLayerQuality,
    /// Pattern 5: layer `featureAngle` (degrees) and `nRelaxIter`, each `(from, to)`.
    LayerRelaxation {
        feature_angle: (u32, u32),
        relax_iter: (u32, u32),
    },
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
            SettingsChange::PatchSmoothing { to, .. } => settings.tuning.n_smooth_patch = to,
            SettingsChange::SnapIterations { to, .. } => {
                settings.tuning.n_solve_iter = to[0];
                settings.tuning.n_relax_iter = to[1];
                settings.tuning.n_feature_snap_iter = to[2];
            }
            SettingsChange::RelaxedLayerQuality => settings.tuning.relaxed_quality = true,
            SettingsChange::LayerRelaxation {
                feature_angle,
                relax_iter,
            } => {
                settings.tuning.layer_feature_angle_deg = feature_angle.1;
                settings.tuning.layer_relax_iter = relax_iter.1;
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

/// Distance from `p` to the triangle `(a, b, c)`.
fn distance_to_triangle(p: [f64; 3], [a, b, c]: [[f64; 3]; 3]) -> f64 {
    let sub = |x: [f64; 3], y: [f64; 3]| [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
    let dot = |x: [f64; 3], y: [f64; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let n2 = dot(n, n);
    if n2 > 0.0 {
        // Barycentric coordinates of p's projection onto the triangle's plane.
        let (d00, d01, d11) = (dot(ab, ab), dot(ab, ac), dot(ac, ac));
        let (d20, d21) = (dot(ap, ab), dot(ap, ac));
        let denom = d00 * d11 - d01 * d01;
        let v = (d11 * d20 - d01 * d21) / denom;
        let w = (d00 * d21 - d01 * d20) / denom;
        if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
            return dot(ap, n).abs() / n2.sqrt();
        }
    }
    [(a, b), (b, c), (c, a)]
        .into_iter()
        .map(|edge| distance_to_segment(p, edge))
        .fold(f64::INFINITY, f64::min)
}

/// Whether at least half of `cells` lie within one cell size of something `distance` measures.
fn mostly_near(
    topology: &PolyTopology,
    cells: &[usize],
    distance: impl Fn([f64; 3]) -> f64,
) -> bool {
    let near = cells
        .iter()
        .filter(|&&cell| {
            let (center, size) = topology.cell_center_and_size(cell);
            distance(center) <= size
        })
        .count();
    !cells.is_empty() && near * 2 >= cells.len()
}

fn failed<'a>(checks: &'a [QualityCheck], name: &str) -> Option<&'a QualityCheck> {
    checks
        .iter()
        .find(|c| c.name == name && !c.passed && !c.failed_cells.is_empty())
}

/// The illegal-face counts of the layer stage's own quality check in `log`: each
/// `Detected N illegal faces` line that follows a `Checking mesh with layer ...` line
/// (`snappyLayerDriver`, v2406 and OpenFOAM 11).
pub fn layer_check_illegal_faces(log: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let mut after_layer_check = false;
    for line in log.lines() {
        let line = line.trim();
        if line.starts_with("Checking mesh with layer") {
            after_layer_check = true;
        } else if after_layer_check {
            if let Some(n) = line
                .strip_prefix("Detected ")
                .and_then(|r| r.split_once(" illegal faces"))
                .and_then(|(n, _)| n.trim().parse().ok())
            {
                out.push(n);
                after_layer_check = false;
            }
        }
    }
    out
}

/// The share (percent) of wall faces that got layers, from the log's last
/// `Extruding N out of M faces` line; `None` when layers did not run.
fn wall_face_coverage_percent(log: &str) -> Option<f64> {
    let c = crate::layer_coverage::parse_wall_face_coverage(log)?;
    (c.total_faces > 0).then_some(100.0 * c.extruded_faces as f64 / c.total_faces as f64)
}

/// The share (percent) of wall faces snappyHexMesh set out to extrude in its first layer
/// iteration — before any quality check removed a layer — from the log's first `Extruding N
/// out of M faces` line. Faces missing here were left out by the layer `featureAngle` (or the
/// medial-axis limits), not by the quality limits.
pub fn first_iteration_coverage_percent(log: &str) -> Option<f64> {
    log.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("Extruding ")?;
        let (extruded, rest) = rest.split_once(" out of ")?;
        let (total, _) = rest.split_once(" faces")?;
        let (e, t): (f64, f64) = (extruded.trim().parse().ok()?, total.trim().parse().ok()?);
        (t > 0.0).then_some(100.0 * e / t)
    })
}

/// Returns the documented remedy when the finished run matches a documented pattern (see the
/// module doc), or `None` otherwise. `log` is the mesher's log (`MeshRunOutcome::log_text`);
/// `topology` is the mesh read back, needed only by the cell-based rules 1 and 2 (`None` skips
/// them).
pub fn suggest_fix(
    checks: &[QualityCheck],
    log: &str,
    geometry: &TriangleMesh,
    topology: Option<&PolyTopology>,
    settings: &MeshSettings,
) -> Option<SuggestedFix> {
    if let Some(topology) = topology {
        if let Some(fix) = feature_non_orthogonality(checks, geometry, topology, settings) {
            return Some(fix);
        }
        if let Some(fix) = surface_skewness(checks, geometry, topology, settings) {
            return Some(fix);
        }
    }
    let t = settings.tuning;
    if log.contains("Did not successfully snap mesh.") {
        let from = [t.n_solve_iter, t.n_relax_iter, t.n_feature_snap_iter];
        let d = crate::case_writer::SnappyTuning::default();
        let defaults = [d.n_solve_iter, d.n_relax_iter, d.n_feature_snap_iter];
        // Doubled, and never less than twice ORION's defaults.
        let to = [0, 1, 2].map(|i| {
            (from[i].max(defaults[i]) * 2)
                .min(MAX_SNAP_ITERATIONS[i])
                .max(from[i])
        });
        if to != from {
            return Some(SuggestedFix {
                remedy: format!(
                    "snappyHexMesh did not finish snapping the mesh to the surface: use more \
                     snap iterations (nSolveIter {} → {}, nRelaxIter {} → {}, \
                     nFeatureSnapIter {} → {}).",
                    from[0], to[0], from[1], to[1], from[2], to[2]
                ),
                change: SettingsChange::SnapIterations { from, to },
            });
        }
    }
    let coverage = wall_face_coverage_percent(log)?;
    if !settings.stages.add_layers || coverage >= LOW_LAYER_COVERAGE_PERCENT {
        return None;
    }
    let first = first_iteration_coverage_percent(log).unwrap_or(coverage);
    let illegal = layer_check_illegal_faces(log).into_iter().any(|n| n > 0);
    // Rule 4: the quality checks removed layers (the coverage fell after the first iteration).
    if illegal && !t.relaxed_quality && first - coverage > QUALITY_LOSS_POINTS {
        return Some(SuggestedFix {
            remedy: format!(
                "Only {coverage:.1}% of the wall faces got layers, and snappyHexMesh removed \
                 layers that broke its quality limits: relax the quality controls for layers \
                 (twist, determinant, interpolation weight and concavity; the non-orthogonality \
                 and skewness limits stay)."
            ),
            change: SettingsChange::RelaxedLayerQuality,
        });
    }
    // Rule 5: faces were left out before any quality check: at corners sharper than the
    // layer featureAngle.
    if first >= LOW_LAYER_COVERAGE_PERCENT {
        return None;
    }
    let angle_to = LAYER_FEATURE_ANGLE_STEPS
        .into_iter()
        .find(|&a| a > t.layer_feature_angle_deg)?;
    let relax_to = (t.layer_relax_iter + 2)
        .min(MAX_LAYER_RELAX_ITERATIONS)
        .max(t.layer_relax_iter);
    Some(SuggestedFix {
        remedy: format!(
            "Only {coverage:.1}% of the wall faces got layers: relax the layer extrusion \
             (layers round corners up to {angle_to}°, was {}°; layer nRelaxIter {} → \
             {relax_to}).",
            t.layer_feature_angle_deg, t.layer_relax_iter
        ),
        change: SettingsChange::LayerRelaxation {
            feature_angle: (t.layer_feature_angle_deg, angle_to),
            relax_iter: (t.layer_relax_iter, relax_to),
        },
    })
}

/// Rule 1 (see the module doc).
fn feature_non_orthogonality(
    checks: &[QualityCheck],
    geometry: &TriangleMesh,
    topology: &PolyTopology,
    settings: &MeshSettings,
) -> Option<SuggestedFix> {
    let non_ortho = failed(checks, NON_ORTHOGONALITY)?;
    let features = sharp_feature_edges(geometry);
    if features.is_empty() {
        return None;
    }
    let near_feature = |p| {
        features
            .iter()
            .map(|&edge| distance_to_segment(p, edge))
            .fold(f64::INFINITY, f64::min)
    };
    if !mostly_near(topology, &non_ortho.failed_cells, near_feature) {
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

/// Rule 2 (see the module doc).
fn surface_skewness(
    checks: &[QualityCheck],
    geometry: &TriangleMesh,
    topology: &PolyTopology,
    settings: &MeshSettings,
) -> Option<SuggestedFix> {
    let skewness = failed(checks, SKEWNESS)?;
    let to64 = |p: [f32; 3]| [p[0] as f64, p[1] as f64, p[2] as f64];
    let triangles: Vec<[[f64; 3]; 3]> = geometry
        .triangles
        .iter()
        .map(|t| t.map(|i| to64(geometry.vertices[i as usize])))
        .collect();
    if triangles.is_empty() {
        return None;
    }
    let near_surface = |p| {
        triangles
            .iter()
            .map(|&t| distance_to_triangle(p, t))
            .fold(f64::INFINITY, f64::min)
    };
    if !mostly_near(topology, &skewness.failed_cells, near_surface) {
        return None;
    }
    let from = settings.tuning.n_smooth_patch;
    let to = (from + 3).min(MAX_SMOOTH_PATCH);
    if to <= from {
        return None;
    }
    Some(SuggestedFix {
        remedy: format!(
            "Skewed cells are at the surface, where snapping pulled them: smooth the surface \
             patches more before snapping (nSmoothPatch {from} → {to})."
        ),
        change: SettingsChange::PatchSmoothing { from, to },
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
            "",
            &unit_cube(),
            Some(&topology(6)),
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
                "",
                &unit_cube(),
                Some(&topology(6)),
                &cube_settings()
            ),
            None
        );
    }

    fn skewness_failing(cells: Vec<usize>) -> Vec<QualityCheck> {
        vec![QualityCheck {
            name: SKEWNESS.to_string(),
            passed: false,
            failed_cells: cells,
            ..QualityCheck::default()
        }]
    }

    /// MSH-34 pattern 2: skewed cells at the surface get more patch smoothing.
    #[test]
    fn test_msh_34_skewness_at_surface_suggests_patch_smoothing() {
        let settings = cube_settings();
        let fix = suggest_fix(
            &skewness_failing(vec![0, 1]),
            "",
            &unit_cube(),
            Some(&topology(6)),
            &settings,
        )
        .expect("documented pattern");
        assert_eq!(
            fix.change,
            SettingsChange::PatchSmoothing { from: 3, to: 6 }
        );
        assert!(fix.remedy.contains("nSmoothPatch 3 → 6"), "{}", fix.remedy);
        let mut changed = settings.clone();
        fix.change.apply(&mut changed);
        assert_eq!(changed.tuning.n_smooth_patch, 6);
        // At the cap there is nothing further to suggest.
        changed.tuning.n_smooth_patch = MAX_SMOOTH_PATCH;
        assert_eq!(
            suggest_fix(
                &skewness_failing(vec![0, 1]),
                "",
                &unit_cube(),
                Some(&topology(6)),
                &changed
            ),
            None
        );
    }

    /// Skewness failing away from the surface, or with no mesh to read, is not a pattern.
    #[test]
    fn test_skewness_away_from_surface_has_no_fix() {
        for topo in [Some(topology(6)), None] {
            assert_eq!(
                suggest_fix(
                    &skewness_failing(vec![5]),
                    "",
                    &unit_cube(),
                    topo.as_ref(),
                    &cube_settings()
                ),
                None
            );
        }
    }

    /// v2406's snapping warning (snappySnapDriver.C), as it appears in the log.
    const SNAP_FAILED_LOG: &str = "Morph iteration 2\n--> FOAM Warning :\n    From Foam::autoPtr<Foam::mapPolyMesh> Foam::snappySnapDriver::repatchToSurface(...)\nDid not successfully snap mesh. Continuing to snap to resolve easy\n    surfaces but the resulting mesh will not satisfy your quality constraints\n";

    /// MSH-34 pattern 3: an unconverged snap gets doubled snap iterations, up to the caps.
    #[test]
    fn test_msh_34_snap_not_converged_suggests_more_snap_iterations() {
        let settings = cube_settings();
        let fix = suggest_fix(&[], SNAP_FAILED_LOG, &unit_cube(), None, &settings)
            .expect("documented pattern");
        assert_eq!(
            fix.change,
            SettingsChange::SnapIterations {
                from: [30, 5, 10],
                to: [60, 10, 20]
            }
        );
        let mut changed = settings.clone();
        fix.change.apply(&mut changed);
        assert_eq!(
            [
                changed.tuning.n_solve_iter,
                changed.tuning.n_relax_iter,
                changed.tuning.n_feature_snap_iter
            ],
            [60, 10, 20]
        );
        changed.tuning.n_solve_iter = MAX_SNAP_ITERATIONS[0];
        changed.tuning.n_relax_iter = MAX_SNAP_ITERATIONS[1];
        changed.tuning.n_feature_snap_iter = MAX_SNAP_ITERATIONS[2];
        assert_eq!(
            suggest_fix(&[], SNAP_FAILED_LOG, &unit_cube(), None, &changed),
            None
        );
    }

    /// A layer stage of two iterations: `first` then `last` faces of 1000 extruded, the
    /// layer check finding `illegal` faces in the first (v2406's wording).
    fn layer_log(first: u32, last: u32, illegal: u32) -> String {
        let extruding = |n: u32| {
            format!(
                "Extruding {n} out of 1000 faces ({}%). Removed extrusion at {} faces.\n",
                n as f64 / 10.0,
                1000 - n
            )
        };
        format!(
            "Layer addition iteration 0\nChecking mesh with layer ...\nDetected {illegal} illegal faces (concave, zero area or negative cell pyramid volume)\n{}Layer addition iteration 1\nChecking mesh with layer ...\nDetected 0 illegal faces (concave, zero area or negative cell pyramid volume)\n{}",
            extruding(first),
            extruding(last)
        )
    }

    fn layered_settings() -> MeshSettings {
        let mut s = cube_settings();
        s.stages.add_layers = true;
        s
    }

    /// MSH-34 pattern 4: layers removed for quality get relaxed quality controls; once those
    /// are on, the next suggestion is pattern 5's layer relaxation.
    #[test]
    fn test_msh_34_layers_removed_for_quality_suggest_relaxed_quality_controls() {
        let log = layer_log(940, 700, 12);
        assert_eq!(layer_check_illegal_faces(&log), vec![12, 0]);
        assert_eq!(first_iteration_coverage_percent(&log), Some(94.0));
        let settings = layered_settings();
        let fix = suggest_fix(&[], &log, &unit_cube(), None, &settings).expect("pattern");
        assert_eq!(fix.change, SettingsChange::RelaxedLayerQuality);
        assert!(fix.remedy.contains("Only 70.0%"), "{}", fix.remedy);
        let mut changed = settings.clone();
        fix.change.apply(&mut changed);
        assert!(changed.tuning.relaxed_quality);
        let next = suggest_fix(&[], &log, &unit_cube(), None, &changed).expect("pattern 5");
        assert!(matches!(
            next.change,
            SettingsChange::LayerRelaxation { .. }
        ));
    }

    /// MSH-34 pattern 5: low coverage with a clean layer check gets layer relaxation: 60 →
    /// 130 → 180 degrees, then nothing further.
    #[test]
    fn test_msh_34_low_layer_coverage_suggests_layer_relaxation() {
        let log = layer_log(800, 800, 0);
        let mut settings = layered_settings();
        let fix = suggest_fix(&[], &log, &unit_cube(), None, &settings).expect("pattern");
        assert_eq!(
            fix.change,
            SettingsChange::LayerRelaxation {
                feature_angle: (60, 130),
                relax_iter: (3, 5)
            }
        );
        fix.change.apply(&mut settings);
        assert_eq!(settings.tuning.layer_feature_angle_deg, 130);
        assert_eq!(settings.tuning.layer_relax_iter, 5);
        let fix = suggest_fix(&[], &log, &unit_cube(), None, &settings).expect("pattern");
        fix.change.apply(&mut settings);
        assert_eq!(settings.tuning.layer_feature_angle_deg, 180);
        assert_eq!(suggest_fix(&[], &log, &unit_cube(), None, &settings), None);
    }

    /// Good coverage, layers switched off, or no layer stage at all: no layer pattern.
    #[test]
    fn test_layer_patterns_need_low_coverage_with_layers_on() {
        let good = layer_log(990, 980, 3);
        assert_eq!(
            suggest_fix(&[], &good, &unit_cube(), None, &layered_settings()),
            None
        );
        let low = layer_log(600, 500, 3);
        let mut off = cube_settings();
        off.stages.add_layers = false;
        assert_eq!(suggest_fix(&[], &low, &unit_cube(), None, &off), None);
        assert_eq!(
            suggest_fix(&[], "", &unit_cube(), None, &layered_settings()),
            None
        );
    }

    /// Seen on real v2406 (star prism, relaxed quality on): 95.1 % set out in the first
    /// iteration, 94.9 % kept. Nothing was left out at corners, so raising the layer
    /// featureAngle is not suggested (it lowered the coverage to 93.7 % there).
    #[test]
    fn test_msh_34_no_corner_remedy_when_the_first_iteration_had_the_faces() {
        let mut settings = layered_settings();
        settings.tuning.relaxed_quality = true;
        let log = layer_log(951, 949, 6);
        assert_eq!(suggest_fix(&[], &log, &unit_cube(), None, &settings), None);
    }

    /// The illegal-face count of the snap stage is not the layer check's.
    #[test]
    fn test_layer_check_illegal_faces_reads_only_the_layer_check() {
        let log = "Detected 40 illegal faces (concave, zero area or negative cell pyramid volume)\nChecking mesh with layer ...\nDetected 0 illegal faces (concave, zero area or negative cell pyramid volume)\n";
        assert_eq!(layer_check_illegal_faces(log), vec![0]);
    }
}
