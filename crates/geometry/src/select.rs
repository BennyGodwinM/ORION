//! GEO-09: growing a clicked triangle into a face selection — by feature angle (a flood fill that
//! stops at feature edges) or by connected surface (a flood fill across every shared edge).
//!
//! Both work on a welded mesh (shared vertex indices), like `features::feature_edges`, whose
//! edge test the feature-angle fill reuses: the fill never crosses an edge that is a feature at
//! the same angle, so the selection ends exactly where the feature edges drawn for the mesh are.

use crate::features::feature_edges;
use crate::mesh::TriangleMesh;
use std::collections::{BTreeMap, BTreeSet};

/// Triangles reachable from `seed` through shared edges for which `crossable(edge)` holds,
/// sorted ascending. A seed outside the mesh selects nothing.
fn flood(mesh: &TriangleMesh, seed: u32, crossable: impl Fn(&(u32, u32)) -> bool) -> Vec<u32> {
    if seed as usize >= mesh.triangles.len() {
        return Vec::new();
    }
    let mut by_edge: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
    for (ti, t) in mesh.triangles.iter().enumerate() {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if a != b {
                by_edge
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push(ti as u32);
            }
        }
    }
    let mut seen = BTreeSet::from([seed]);
    let mut stack = vec![seed];
    while let Some(t) = stack.pop() {
        let tri = mesh.triangles[t as usize];
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let key = (a.min(b), a.max(b));
            if a == b || !crossable(&key) {
                continue;
            }
            for &n in &by_edge[&key] {
                if seen.insert(n) {
                    stack.push(n);
                }
            }
        }
    }
    seen.into_iter().collect()
}

/// GEO-09: the triangles connected to `seed` without crossing a feature edge at `angle_deg`
/// (0 < angle < 180): two neighbouring triangles stay together when their normals differ by no
/// more than the angle. A cube face at 30° selects exactly its two triangles.
pub fn select_by_feature_angle(mesh: &TriangleMesh, seed: u32, angle_deg: f64) -> Vec<u32> {
    let features: BTreeSet<(u32, u32)> = feature_edges(mesh, angle_deg)
        .into_iter()
        .map(|[a, b]| (a, b))
        .collect();
    flood(mesh, seed, |edge| !features.contains(edge))
}

/// GEO-09: the whole connected surface (shell) `seed` belongs to — the fill crosses every shared
/// edge, so a second body that shares no vertex with it is not selected.
pub fn select_connected(mesh: &TriangleMesh, seed: u32) -> Vec<u32> {
    flood(mesh, seed, |_| true)
}

/// GEO-09: how a click on the model selects faces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FaceSelectMode {
    /// The clicked triangle alone.
    #[default]
    Click,
    /// A dragged rectangle (the box region pick).
    Box,
    /// The clicked face grown across edges flatter than the feature angle.
    FeatureAngle,
    /// The whole connected surface the click lands on.
    ConnectedSurface,
}

impl FaceSelectMode {
    pub const ALL: [FaceSelectMode; 4] = [
        FaceSelectMode::Click,
        FaceSelectMode::Box,
        FaceSelectMode::FeatureAngle,
        FaceSelectMode::ConnectedSurface,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FaceSelectMode::Click => ui_text::tr!("geometry.select.click"),
            FaceSelectMode::Box => ui_text::tr!("geometry.select.box"),
            FaceSelectMode::FeatureAngle => ui_text::tr!("geometry.select.feature_angle"),
            FaceSelectMode::ConnectedSurface => ui_text::tr!("geometry.select.connected_surface"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            FaceSelectMode::Click => ui_text::tr!("geometry.select.click_a_face_to_select_that"),
            FaceSelectMode::Box => ui_text::tr!("geometry.select.drag_a_rectangle_to_select_every"),
            FaceSelectMode::FeatureAngle => {
                ui_text::tr!("geometry.select.click_a_face_to_select_it")
            }
            FaceSelectMode::ConnectedSurface => {
                ui_text::tr!("geometry.select.click_a_face_to_select_the")
            }
        }
    }

    /// The faces a click on triangle `seed` selects in this mode (`Box` has no click form: it
    /// selects the clicked triangle only, a rectangle is picked separately).
    pub fn faces_for_click(self, mesh: &TriangleMesh, seed: u32, angle_deg: f64) -> Vec<u32> {
        match self {
            FaceSelectMode::Click | FaceSelectMode::Box => vec![seed],
            FaceSelectMode::FeatureAngle => select_by_feature_angle(mesh, seed, angle_deg),
            FaceSelectMode::ConnectedSurface => select_connected(mesh, seed),
        }
    }
}

/// The problem with a feature angle for face selection, naming the fix.
pub fn selection_angle_problem(angle_deg: f64) -> Option<String> {
    (!(angle_deg.is_finite() && angle_deg > 0.0 && angle_deg < 180.0))
        .then(|| ui_text::tr!("geometry.select.feature_angle_must_be_between_0").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(offset: f32, base: u32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
        let v: Vec<[f32; 3]> = (0..8u32)
            .map(|i| {
                [
                    (i & 1 ^ (i >> 1 & 1)) as f32 + offset,
                    (i >> 1 & 1) as f32,
                    (i >> 2 & 1) as f32,
                ]
            })
            .collect();
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let t = quads
            .iter()
            .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
            .map(|t: [u32; 3]| t.map(|i| i + base))
            .collect();
        (v, t)
    }

    fn one_cube() -> TriangleMesh {
        let (vertices, triangles) = cube(0.0, 0);
        TriangleMesh {
            vertices,
            triangles,
        }
    }

    /// GEO-09 acceptance: a click on a cube face at 30° selects exactly that planar face.
    #[test]
    fn test_geo_09_feature_angle_30_selects_exactly_the_clicked_cube_face() {
        let mesh = one_cube();
        // Triangles 2k and 2k+1 are face k.
        for face in 0..6u32 {
            for seed in [2 * face, 2 * face + 1] {
                assert_eq!(
                    select_by_feature_angle(&mesh, seed, 30.0),
                    vec![2 * face, 2 * face + 1],
                    "seed {seed}"
                );
            }
        }
    }

    /// Above the cube's 90° edges the fill leaks across them: the whole cube.
    #[test]
    fn test_geo_09_feature_angle_above_90_selects_the_whole_cube() {
        assert_eq!(select_by_feature_angle(&one_cube(), 0, 91.0).len(), 12);
    }

    #[test]
    fn test_geo_09_connected_surface_selects_the_whole_shell_only() {
        let mesh = one_cube();
        assert_eq!(select_connected(&mesh, 5), (0..12).collect::<Vec<u32>>());

        let (v1, t1) = cube(0.0, 0);
        let (v2, t2) = cube(10.0, 8);
        let two = TriangleMesh {
            vertices: [v1, v2].concat(),
            triangles: [t1, t2].concat(),
        };
        assert_eq!(select_connected(&two, 3), (0..12).collect::<Vec<u32>>());
        assert_eq!(select_connected(&two, 15), (12..24).collect::<Vec<u32>>());
    }

    #[test]
    fn test_geo_09_seed_outside_the_mesh_selects_nothing() {
        assert!(select_connected(&one_cube(), 99).is_empty());
        assert!(select_by_feature_angle(&one_cube(), 99, 30.0).is_empty());
    }

    /// An open tube of 16 flat facets (22.5° between neighbours) with two flat end strips:
    /// at 30° the smooth side is one group, at 20° every facet is its own group.
    #[test]
    fn test_geo_09_smooth_facets_below_the_angle_group_together() {
        let n = 16u32;
        let mut vertices = Vec::new();
        for ring in 0..2 {
            for k in 0..n {
                let a = std::f32::consts::TAU * k as f32 / n as f32;
                vertices.push([a.cos(), a.sin(), ring as f32]);
            }
        }
        let mut triangles = Vec::new();
        for k in 0..n {
            let k1 = (k + 1) % n;
            triangles.push([k, k1, n + k1]);
            triangles.push([k, n + k1, n + k]);
        }
        let tube = TriangleMesh {
            vertices,
            triangles,
        };
        let side = select_by_feature_angle(&tube, 0, 30.0);
        assert_eq!(side, (0..2 * n).collect::<Vec<u32>>());
        // Below the 22.5° facet bend only the facet's own two triangles stay together.
        assert_eq!(select_by_feature_angle(&tube, 0, 20.0), vec![0, 1]);
    }
}
