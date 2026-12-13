//! TOR-02-uCWaKpo (issue #55): the mesh resolution the Mesh Workspace (S-02) fills in from the
//! geometry before the user changes anything. The values are shown as editable fields labelled
//! as derived from the geometry, and recorded as such in the change history when a run uses
//! them. They are never applied unseen.
//!
//! The rule is chosen so the defaults resolve every named surface:
//! - **Base cell size:** the geometry's largest bounding-box extent ÷ 2.
//! - **Each surface region:** the target surface cell is the region's smallest (non-zero)
//!   bounding-box extent ÷ 10. Max level is the smallest level L with base ÷ 2^L ≤ that target
//!   (capped at `MAX_SURFACE_LEVEL`). Min level equals it: snappyHexMesh applies Max only at
//!   sharp features, so a lower Min would leave flat faces coarser than the target.
//!
//! For the wing box reference case (1000 × 100 × 200 mm, `docs/requirements/fixtures/wing-box.md`)
//! that gives a 500 mm base and `wing` levels 6/6. Level 6 is 500 ÷ 64 = 7.8 mm, within the
//! 10 mm the requirement allows.

use crate::case_writer::{face_owners, PatchLevels, MAX_SURFACE_LEVEL, UNNAMED_REGION};
use geometry::mesh::TriangleMesh;
use geometry::patch::PatchSet;

/// The divisor applied to a surface's smallest extent to get its target surface cell size.
pub const CELLS_ACROSS_SMALLEST_EXTENT: f64 = 10.0;

/// The divisor applied to the geometry's largest extent to get the base cell size.
pub const BASE_CELLS_ACROSS_LARGEST_EXTENT: f64 = 2.0;

/// The default base cell size for `mesh`, in its own unit.
pub fn default_base_cell_size(mesh: &TriangleMesh) -> f64 {
    let bbox = mesh.bounding_box();
    let largest = (0..3).map(|a| bbox.extent(a) as f64).fold(0.0f64, f64::max);
    largest / BASE_CELLS_ACROSS_LARGEST_EXTENT
}

/// The smallest level whose cell (base ÷ 2^level) is no larger than `target`, capped at
/// `MAX_SURFACE_LEVEL`.
pub fn level_for_target(base: f64, target: f64) -> u32 {
    let mut level = 0;
    while level < MAX_SURFACE_LEVEL && base / f64::from(1u32 << level) > target {
        level += 1;
    }
    level
}

/// The smallest positive extent of the triangles `faces` of `mesh` (falling back to the whole
/// geometry's smallest positive extent for a flat or degenerate region).
fn smallest_extent(mesh: &TriangleMesh, faces: &[usize]) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &f in faces {
        for &vi in &mesh.triangles[f] {
            let v = mesh.vertices[vi as usize];
            for a in 0..3 {
                lo[a] = lo[a].min(v[a] as f64);
                hi[a] = hi[a].max(v[a] as f64);
            }
        }
    }
    let positive = |ext: [f64; 3]| {
        ext.into_iter()
            .filter(|e| e.is_finite() && *e > 0.0)
            .fold(f64::INFINITY, f64::min)
    };
    let own = positive([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]);
    if own.is_finite() {
        return own;
    }
    let bbox = mesh.bounding_box();
    positive([0, 1, 2].map(|a| bbox.extent(a) as f64))
}

/// The derived levels for every surface region `case_writer` writes (each named patch that owns
/// faces, then `UNNAMED_REGION` if any face is unnamed), for a given base cell size.
pub fn default_surface_levels(
    mesh: &TriangleMesh,
    patches: &PatchSet,
    base: f64,
) -> Vec<PatchLevels> {
    let (owner, used) = face_owners(mesh, patches);
    let mut regions: Vec<(String, Vec<usize>)> =
        used.iter().map(|n| (n.to_string(), Vec::new())).collect();
    let mut unnamed = Vec::new();
    for (face, o) in owner.iter().enumerate() {
        match o {
            Some(pi) => {
                let name = &patches.patches[*pi].name;
                if let Some((_, faces)) = regions.iter_mut().find(|(n, _)| n == name) {
                    faces.push(face);
                }
            }
            None => unnamed.push(face),
        }
    }
    if !unnamed.is_empty() {
        regions.push((UNNAMED_REGION.to_string(), unnamed));
    }
    regions
        .into_iter()
        .map(|(patch, faces)| {
            let target = smallest_extent(mesh, &faces) / CELLS_ACROSS_SMALLEST_EXTENT;
            let max = level_for_target(base, target);
            PatchLevels {
                patch,
                min: max,
                max,
                derived: true,
            }
        })
        .collect()
}

/// The full derived resolution for `mesh` — every value marked as a geometry-derived default.
/// What a project that never changed a resolution field meshes with.
pub fn default_settings(
    mesh: &TriangleMesh,
    patches: &PatchSet,
) -> crate::case_writer::MeshSettings {
    let base = default_base_cell_size(mesh);
    crate::case_writer::MeshSettings {
        base_cell_size: Some(base),
        base_cell_size_derived: true,
        surface_levels: default_surface_levels(mesh, patches, base),
        ..crate::case_writer::MeshSettings::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geometry::patch::Patch;

    /// The wing box reference case: a closed box from (0,0,0) to (1000,100,200) mm, every face
    /// named `wing` (docs/requirements/fixtures/wing-box.md).
    pub(crate) fn wing_box() -> (TriangleMesh, PatchSet) {
        let (x, y, z) = (1000.0f32, 100.0f32, 200.0f32);
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [x, 0.0, 0.0],
            [x, y, 0.0],
            [0.0, y, 0.0],
            [0.0, 0.0, z],
            [x, 0.0, z],
            [x, y, z],
            [0.0, y, z],
        ];
        let triangles = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        let mesh = TriangleMesh {
            vertices,
            triangles,
        };
        let patches = PatchSet {
            patches: vec![Patch {
                name: "wing".to_string(),
                face_indices: (0..12).collect(),
                kind: Default::default(),
            }],
        };
        (mesh, patches)
    }

    /// TOR-02-uCWaKpo: the wing box defaults are a 500 mm base and `wing` levels 6/6, so the
    /// surface cell (500 ÷ 64 = 7.8125 mm) is at most 10 mm, one tenth of the patch's smallest
    /// bounding-box extent (100 mm).
    #[test]
    fn test_tor_02_ucwakpo_wing_box_defaults_resolve_wing() {
        let (mesh, patches) = wing_box();
        let base = default_base_cell_size(&mesh);
        assert_eq!(base, 500.0);
        let levels = default_surface_levels(&mesh, &patches, base);
        assert_eq!(
            levels,
            vec![PatchLevels {
                patch: "wing".to_string(),
                min: 6,
                max: 6,
                derived: true,
            }]
        );
        let surface_cell = base / f64::from(1u32 << levels[0].max);
        assert!(surface_cell <= 10.0, "{surface_cell}");
    }

    #[test]
    fn test_level_for_target_is_smallest_meeting_it_and_capped() {
        assert_eq!(level_for_target(500.0, 10.0), 6);
        assert_eq!(level_for_target(250.0, 7.8125), 5);
        assert_eq!(level_for_target(10.0, 20.0), 0);
        assert_eq!(level_for_target(1e9, 1e-9), MAX_SURFACE_LEVEL);
    }

    /// Faces no patch names get their own derived row (`UNNAMED_REGION`).
    #[test]
    fn test_unnamed_faces_get_their_own_levels() {
        let (mesh, mut patches) = wing_box();
        patches.patches[0].face_indices = vec![0, 1];
        let levels = default_surface_levels(&mesh, &patches, 500.0);
        let names: Vec<&str> = levels.iter().map(|l| l.patch.as_str()).collect();
        assert_eq!(names, ["wing", UNNAMED_REGION]);
    }
}
