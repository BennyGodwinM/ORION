//! GEO-11: measure tools — distance, angle, bounding box, surface area and enclosed volume.
//! All results are `f64` in the model's own units (lengths, areas as length², volumes as
//! length³); callers label the unit.

use crate::mesh::TriangleMesh;
use crate::watertight::{non_manifold_edges, open_edge_loops};

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// Straight-line distance between two points.
pub fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    norm(sub(a, b))
}

/// The angle in degrees at `vertex` between the rays to `a` and `b` (0–180). `None` when
/// either ray has zero length, because the angle is then undefined.
pub fn angle_at_vertex(a: [f64; 3], vertex: [f64; 3], b: [f64; 3]) -> Option<f64> {
    angle_between(sub(a, vertex), sub(b, vertex))
}

/// The angle in degrees between two direction vectors, e.g. two face normals (0–180). `None`
/// when either has zero length.
pub fn angle_between(u: [f64; 3], v: [f64; 3]) -> Option<f64> {
    let (nu, nv) = (norm(u), norm(v));
    if nu == 0.0 || nv == 0.0 {
        return None;
    }
    Some((dot(u, v) / (nu * nv)).clamp(-1.0, 1.0).acos().to_degrees())
}

/// The unit normal of triangle `index` (right-hand rule), or `None` for a degenerate or
/// missing triangle.
pub fn face_normal(mesh: &TriangleMesh, index: usize) -> Option<[f64; 3]> {
    let tri = mesh.triangles.get(index)?;
    let p = |i: u32| mesh.vertices[i as usize].map(f64::from);
    let n = cross(sub(p(tri[1]), p(tri[0])), sub(p(tri[2]), p(tri[0])));
    let len = norm(n);
    (len > 0.0).then(|| n.map(|c| c / len))
}

/// Angle in degrees between the normals of two triangles.
pub fn face_angle(mesh: &TriangleMesh, a: usize, b: usize) -> Option<f64> {
    angle_between(face_normal(mesh, a)?, face_normal(mesh, b)?)
}

/// Total surface area: the sum of the triangle areas.
pub fn surface_area(mesh: &TriangleMesh) -> f64 {
    mesh.triangles
        .iter()
        .map(|t| {
            let p = |i: u32| mesh.vertices[i as usize].map(f64::from);
            0.5 * norm(cross(sub(p(t[1]), p(t[0])), sub(p(t[2]), p(t[0]))))
        })
        .sum()
}

/// Enclosed volume by the divergence theorem (sum of signed tetrahedra against an apex).
/// Meaningful for a closed surface; use [`measure`] to learn whether it is.
pub fn enclosed_volume(mesh: &TriangleMesh) -> f64 {
    mesh.volume_magnitude()
}

/// Everything the Measure panel shows about a model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurements {
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub surface_area: f64,
    pub enclosed_volume: f64,
    /// True when the surface is closed and manifold, so `enclosed_volume` is a real volume.
    pub volume_is_reliable: bool,
}

impl Measurements {
    /// Bounding-box size along each axis.
    pub fn bbox_size(&self) -> [f64; 3] {
        sub(self.bbox_max, self.bbox_min)
    }
}

/// Measures a mesh; `None` when it has no triangles.
pub fn measure(mesh: &TriangleMesh) -> Option<Measurements> {
    if mesh.triangles.is_empty() || mesh.vertices.is_empty() {
        return None;
    }
    let bbox = mesh.bounding_box();
    Some(Measurements {
        bbox_min: bbox.min.map(f64::from),
        bbox_max: bbox.max.map(f64::from),
        surface_area: surface_area(mesh),
        enclosed_volume: enclosed_volume(mesh),
        volume_is_reliable: open_edge_loops(mesh).is_empty() && non_manifold_edges(mesh) == 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn unit_cube() -> TriangleMesh {
        crate::fixtures::unit_cube()
    }

    /// Subdivided icosahedron projected onto a sphere of radius `r`.
    fn sphere(r: f32, levels: u32) -> TriangleMesh {
        crate::fixtures::icosphere(r, levels)
    }

    #[test]
    fn test_geo_11_unit_cube_area_is_6_and_volume_is_1() {
        let m = measure(&unit_cube()).unwrap();
        assert!((m.surface_area - 6.0).abs() < 1e-9, "{}", m.surface_area);
        assert!((m.enclosed_volume - 1.0).abs() < 1e-9);
        assert!(m.volume_is_reliable);
        assert_eq!(m.bbox_size(), [1.0, 1.0, 1.0]);
    }

    #[test]
    fn test_geo_11_unit_sphere_volume_within_half_a_percent() {
        let v = enclosed_volume(&sphere(1.0, 4));
        let exact = 4.0 / 3.0 * std::f64::consts::PI;
        assert!(((v - exact) / exact).abs() < 0.005, "volume {v}");
        assert!((exact - 4.18879).abs() < 1e-5);
    }

    #[test]
    fn test_geo_11_distance_and_angles() {
        assert!((distance([0.0; 3], [3.0, 4.0, 0.0]) - 5.0).abs() < 1e-12);
        let right = angle_at_vertex([1.0, 0.0, 0.0], [0.0; 3], [0.0, 1.0, 0.0]).unwrap();
        assert!((right - 90.0).abs() < 1e-9);
        assert_eq!(angle_at_vertex([0.0; 3], [0.0; 3], [1.0, 0.0, 0.0]), None);
        // Bottom (z=0) and front (y=0) faces of the cube meet at 90 degrees; a face with
        // itself at 0.
        let cube = unit_cube();
        assert!((face_angle(&cube, 0, 4).unwrap() - 90.0).abs() < 1e-6);
        assert!(face_angle(&cube, 0, 1).unwrap().abs() < 1e-6);
    }

    #[test]
    fn test_geo_11_open_surface_is_flagged_and_empty_mesh_has_no_measurements() {
        let mut cube = unit_cube();
        cube.triangles.pop();
        assert!(!measure(&cube).unwrap().volume_is_reliable);
        assert!(measure(&TriangleMesh::default()).is_none());
    }
}
