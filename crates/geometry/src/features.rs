//! GEO-10: feature edges of a welded triangle surface at a user-set angle — the edges
//! `snappyHexMesh` snaps to (`castellatedMeshControls.features`, an `.eMesh` file).
//!
//! An edge is a feature when the normals of its two triangles differ by more than the angle
//! (OpenFOAM's `surfaceFeatureExtract` with `includedAngle = 180° - angle`), or when it is an
//! open edge (one triangle) or a non-manifold one (three or more).

use crate::mesh::TriangleMesh;
use std::collections::BTreeMap;

/// The declared default feature angle, degrees — `includedAngle 150` in OpenFOAM's motorBike
/// tutorial `surfaceFeatureExtractDict` (v2406) / `surfaceFeaturesDict` (OpenFOAM 11).
pub const DEFAULT_FEATURE_ANGLE_DEG: f64 = 30.0;

/// The feature edges of `mesh` at `angle_deg` (0 < angle < 180), as sorted vertex-index pairs
/// `(low, high)` — the same answer on every call.
pub fn feature_edges(mesh: &TriangleMesh, angle_deg: f64) -> Vec<[u32; 2]> {
    let normal = |t: &[u32; 3]| -> Option<[f64; 3]> {
        let [a, b, c] = t.map(|i| mesh.vertices[i as usize].map(f64::from));
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        (len > 0.0).then(|| n.map(|x| x / len))
    };
    let mut edges: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (ti, t) in mesh.triangles.iter().enumerate() {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if a != b {
                edges.entry((a.min(b), a.max(b))).or_default().push(ti);
            }
        }
    }
    let cos_limit = angle_deg.to_radians().cos();
    edges
        .into_iter()
        .filter(|(_, tris)| match tris.as_slice() {
            [t0, t1] => match (normal(&mesh.triangles[*t0]), normal(&mesh.triangles[*t1])) {
                (Some(n0), Some(n1)) => n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2] < cos_limit,
                // A degenerate triangle has no normal to compare: not a feature on its own.
                _ => false,
            },
            _ => true,
        })
        .map(|((a, b), _)| [a, b])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A closed unit cube, two triangles per face, welded (8 vertices).
    pub(crate) fn cube() -> TriangleMesh {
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
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let triangles = quads
            .iter()
            .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
            .collect();
        TriangleMesh {
            vertices,
            triangles,
        }
    }

    /// GEO-10.1: a cube gives exactly 12 feature edges at 30 degrees (the face diagonals are
    /// flat and are not features).
    #[test]
    fn test_geo_10_cube_has_twelve_feature_edges_at_30_degrees() {
        let cube = cube();
        assert_eq!(cube.triangles.len(), 12);
        assert_eq!(feature_edges(&cube, 30.0).len(), 12);
        // Above 90° nothing on a cube is sharper than the angle.
        assert_eq!(feature_edges(&cube, 91.0).len(), 0);
    }

    /// An open edge is always a feature; a flat open square has its 4 rim edges only.
    #[test]
    fn test_geo_10_open_edges_are_features() {
        let square = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        };
        assert_eq!(
            feature_edges(&square, 30.0),
            vec![[0, 1], [0, 3], [1, 2], [2, 3]]
        );
    }
}
