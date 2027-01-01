//! GEO-05: scale, move, rotate and mirror the imported geometry by typed numbers.
//!
//! Every transform is computed in `f64` and written back to the mesh's `f32` vertices. A
//! rotation by a whole multiple of 90 degrees uses exact sines and cosines (0, ±1), so about the
//! origin it only swaps and negates coordinates: a 90-degree rotation followed by its inverse
//! gives back the very same vertices (the GEO-05 pass criterion asks for 1e-9).

use crate::mesh::TriangleMesh;

/// One of the three coordinate axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
        }
    }
}

/// A geometry transform as the user typed it, kept in the project so the change history can
/// name it ("Rotate 90° about Z through (0, 0, 0)").
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GeometryTransform {
    /// Scale by a factor per axis about `center`. A negative factor mirrors along that axis.
    Scale { factors: [f64; 3], center: [f64; 3] },
    /// Move by `offset`.
    Translate { offset: [f64; 3] },
    /// Rotate by `degrees` (right-handed) about the line through `center` along `axis`.
    Rotate {
        axis: Axis,
        degrees: f64,
        center: [f64; 3],
    },
    /// Mirror in the plane normal to `axis` that passes through `axis = offset`.
    Mirror { axis: Axis, offset: f64 },
}

/// Why a typed transform cannot be applied, with the fix (BAS-06).
#[derive(Clone, Debug, PartialEq)]
pub enum TransformError {
    /// A scale factor is zero: the geometry would collapse flat.
    ZeroScale(Axis),
    /// A number is not finite (NaN or infinity).
    NotFinite,
}

impl std::fmt::Display for TransformError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransformError::ZeroScale(axis) => write!(
                f,
                "{}",
                ui_text::tr!(
                    "geometry.transform.the_scale_factor_is_0_which",
                    label = axis.label()
                )
            ),
            TransformError::NotFinite => {
                write!(
                    f,
                    "{}",
                    ui_text::tr!("geometry.transform.a_value_is_not_a_finite")
                )
            }
        }
    }
}

/// A 3x3 linear part plus a translation, in `f64`: `p' = m * p + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub m: [[f64; 3]; 3],
    pub t: [f64; 3],
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let mut out = self.t;
        for (r, o) in out.iter_mut().enumerate() {
            *o += self.m[r][0] * p[0] + self.m[r][1] * p[1] + self.m[r][2] * p[2];
        }
        out
    }

    pub fn determinant(&self) -> f64 {
        let m = &self.m;
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }

    /// `m` about `center`: `p' = m (p - c) + c`.
    fn about(m: [[f64; 3]; 3], center: [f64; 3]) -> Affine {
        let shifted = Affine { m, t: [0.0; 3] }.apply(center);
        Affine {
            m,
            t: [
                center[0] - shifted[0],
                center[1] - shifted[1],
                center[2] - shifted[2],
            ],
        }
    }
}

/// PHY-25: the right-handed rotation by `degrees` about the line through `point` along
/// `direction` (any length; Rodrigues' formula), e.g. a flap about its hinge line. `None` when
/// `direction` is shorter than 1e-12 or a number is not finite.
pub fn rotation_about_line(point: [f64; 3], direction: [f64; 3], degrees: f64) -> Option<Affine> {
    let len =
        (direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2])
            .sqrt();
    if len.is_nan() || len < 1e-12 || !degrees.is_finite() || point.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let [x, y, z] = [direction[0] / len, direction[1] / len, direction[2] / len];
    let (s, c) = sin_cos_degrees(degrees);
    let k = 1.0 - c;
    let m = [
        [c + x * x * k, x * y * k - z * s, x * z * k + y * s],
        [y * x * k + z * s, c + y * y * k, y * z * k - x * s],
        [z * x * k - y * s, z * y * k + x * s, c + z * z * k],
    ];
    Some(Affine::about(m, point))
}

/// PHY-25: applies `affine` to every vertex of the given triangles of `mesh` (a control
/// surface: the flap's triangles about its hinge). Each vertex moves once even when several of
/// the triangles share it. Returns how many vertices moved.
pub fn transform_triangles(
    mesh: &mut crate::mesh::TriangleMesh,
    triangles: &[usize],
    affine: &Affine,
) -> usize {
    let mut chosen = vec![false; mesh.vertices.len()];
    for &t in triangles {
        if let Some(tri) = mesh.triangles.get(t) {
            for &v in tri {
                if let Some(flag) = chosen.get_mut(v as usize) {
                    *flag = true;
                }
            }
        }
    }
    let mut moved = 0;
    for (vertex, _) in mesh
        .vertices
        .iter_mut()
        .zip(&chosen)
        .filter(|(_, chosen)| **chosen)
    {
        let p = affine.apply([vertex[0] as f64, vertex[1] as f64, vertex[2] as f64]);
        *vertex = [p[0] as f32, p[1] as f32, p[2] as f32];
        moved += 1;
    }
    moved
}

/// `sin` and `cos` of an angle in degrees, exact for whole multiples of 90 degrees.
pub fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
    let quarter = degrees / 90.0;
    if quarter.fract() == 0.0 && quarter.abs() < 1e15 {
        match (quarter as i64).rem_euclid(4) {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        }
    } else {
        degrees.to_radians().sin_cos()
    }
}

impl GeometryTransform {
    fn numbers(&self) -> Vec<f64> {
        match *self {
            GeometryTransform::Scale { factors, center } => {
                factors.iter().chain(center.iter()).copied().collect()
            }
            GeometryTransform::Translate { offset } => offset.to_vec(),
            GeometryTransform::Rotate {
                degrees, center, ..
            } => std::iter::once(degrees).chain(center).collect(),
            GeometryTransform::Mirror { offset, .. } => vec![offset],
        }
    }

    /// Checks the typed numbers: all finite, no zero scale factor.
    pub fn validate(&self) -> Result<(), TransformError> {
        if self.numbers().iter().any(|v| !v.is_finite()) {
            return Err(TransformError::NotFinite);
        }
        if let GeometryTransform::Scale { factors, .. } = self {
            if let Some(axis) = Axis::ALL.into_iter().find(|a| factors[a.index()] == 0.0) {
                return Err(TransformError::ZeroScale(axis));
            }
        }
        Ok(())
    }

    pub fn affine(&self) -> Affine {
        match *self {
            GeometryTransform::Scale { factors, center } => Affine::about(
                [
                    [factors[0], 0.0, 0.0],
                    [0.0, factors[1], 0.0],
                    [0.0, 0.0, factors[2]],
                ],
                center,
            ),
            GeometryTransform::Translate { offset } => Affine {
                m: Affine::IDENTITY.m,
                t: offset,
            },
            GeometryTransform::Rotate {
                axis,
                degrees,
                center,
            } => {
                let (s, c) = sin_cos_degrees(degrees);
                let m = match axis {
                    Axis::X => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
                    Axis::Y => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
                    Axis::Z => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
                };
                Affine::about(m, center)
            }
            GeometryTransform::Mirror { axis, offset } => {
                let mut m = Affine::IDENTITY.m;
                m[axis.index()][axis.index()] = -1.0;
                let mut t = [0.0; 3];
                t[axis.index()] = 2.0 * offset;
                Affine { m, t }
            }
        }
    }

    /// The transform that undoes this one.
    pub fn inverse(&self) -> GeometryTransform {
        match *self {
            GeometryTransform::Scale { factors, center } => GeometryTransform::Scale {
                factors: factors.map(|f| 1.0 / f),
                center,
            },
            GeometryTransform::Translate { offset } => GeometryTransform::Translate {
                offset: offset.map(|v| -v),
            },
            GeometryTransform::Rotate {
                axis,
                degrees,
                center,
            } => GeometryTransform::Rotate {
                axis,
                degrees: -degrees,
                center,
            },
            mirror @ GeometryTransform::Mirror { .. } => mirror,
        }
    }

    /// Plain-words label for the change history and the geometry panel.
    pub fn label(&self) -> String {
        let n = |v: f64| format!("{v}");
        let p = |v: [f64; 3]| format!("({}, {}, {})", n(v[0]), n(v[1]), n(v[2]));
        match *self {
            GeometryTransform::Scale { factors, center } => {
                if factors[0] == factors[1] && factors[1] == factors[2] {
                    ui_text::tr!(
                        "geometry.transform.scale_about",
                        factors = n(factors[0]),
                        center = p(center)
                    )
                } else {
                    ui_text::tr!(
                        "geometry.transform.scale_about_2",
                        factors = p(factors),
                        center = p(center)
                    )
                }
            }
            GeometryTransform::Translate { offset } => {
                ui_text::tr!("geometry.transform.move_by", offset = p(offset))
            }
            GeometryTransform::Rotate {
                axis,
                degrees,
                center,
            } => ui_text::tr!(
                "geometry.transform.rotate_about_through",
                degrees = n(degrees),
                label = axis.label(),
                center = p(center)
            ),
            GeometryTransform::Mirror { axis, offset } => {
                ui_text::tr!(
                    "geometry.transform.mirror_in_the_plane",
                    label = axis.label(),
                    offset = n(offset)
                )
            }
        }
    }

    /// Applies the transform to every vertex. A transform that turns the geometry inside out
    /// (a mirror, or an odd number of negative scale factors) also reverses every triangle's
    /// winding, so face normals keep pointing out of the body.
    pub fn apply(&self, mesh: &mut TriangleMesh) -> Result<(), TransformError> {
        self.validate()?;
        let a = self.affine();
        for v in &mut mesh.vertices {
            let p = a.apply([v[0] as f64, v[1] as f64, v[2] as f64]);
            *v = [p[0] as f32, p[1] as f32, p[2] as f32];
        }
        if a.determinant() < 0.0 {
            for tri in &mut mesh.triangles {
                tri.swap(1, 2);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tetra() -> TriangleMesh {
        TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [1.25, 0.0, 0.0],
                [0.1, 0.7, 0.0],
                [0.3, 0.2, 0.9],
            ],
            triangles: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]],
        }
    }

    fn max_diff(a: &TriangleMesh, b: &TriangleMesh) -> f64 {
        a.vertices
            .iter()
            .zip(&b.vertices)
            .flat_map(|(p, q)| (0..3).map(move |i| (p[i] as f64 - q[i] as f64).abs()))
            .fold(0.0, f64::max)
    }

    /// GEO-05 pass criterion: a 90-degree rotation and its inverse give vertices within 1e-9
    /// of the first vertices, about each axis.
    #[test]
    fn test_geo05_rotate_90_and_back_within_1e9() {
        for axis in Axis::ALL {
            let original = tetra();
            let mut mesh = original.clone();
            let r = GeometryTransform::Rotate {
                axis,
                degrees: 90.0,
                center: [0.0; 3],
            };
            r.apply(&mut mesh).unwrap();
            assert!(
                max_diff(&mesh, &original) > 0.1,
                "{axis:?} rotation moved nothing"
            );
            r.inverse().apply(&mut mesh).unwrap();
            assert!(max_diff(&mesh, &original) <= 1e-9, "{axis:?}");
            assert_eq!(mesh.triangles, original.triangles);
        }
    }

    #[test]
    fn test_rotate_90_about_z_maps_x_to_y() {
        let mut mesh = tetra();
        GeometryTransform::Rotate {
            axis: Axis::Z,
            degrees: 90.0,
            center: [0.0; 3],
        }
        .apply(&mut mesh)
        .unwrap();
        assert_eq!(mesh.vertices[1], [0.0, 1.25, 0.0]);
    }

    /// Any angle about any pivot round-trips to f64 precision (on the f64 maths itself).
    #[test]
    fn test_arbitrary_rotation_round_trips_in_f64() {
        let r = GeometryTransform::Rotate {
            axis: Axis::Y,
            degrees: 37.5,
            center: [0.3, -2.0, 1.1],
        };
        let p = [1.5, 2.25, -0.75];
        let q = r.inverse().affine().apply(r.affine().apply(p));
        for i in 0..3 {
            assert!((p[i] - q[i]).abs() < 1e-12);
        }
    }

    #[test]
    fn test_scale_move_mirror() {
        let mut mesh = tetra();
        GeometryTransform::Scale {
            factors: [2.0; 3],
            center: [0.0; 3],
        }
        .apply(&mut mesh)
        .unwrap();
        assert_eq!(mesh.vertices[1], [2.5, 0.0, 0.0]);
        GeometryTransform::Translate {
            offset: [1.0, -1.0, 0.5],
        }
        .apply(&mut mesh)
        .unwrap();
        assert_eq!(mesh.vertices[0], [1.0, -1.0, 0.5]);
        let volume = mesh.volume_magnitude();
        GeometryTransform::Mirror {
            axis: Axis::X,
            offset: 0.0,
        }
        .apply(&mut mesh)
        .unwrap();
        assert_eq!(mesh.vertices[1], [-3.5, -1.0, 0.5]);
        // Winding reversed, so the body is not inside out.
        assert_eq!(mesh.triangles[0], [0, 1, 2]);
        assert!((mesh.volume_magnitude() - volume).abs() < 1e-6);
    }

    #[test]
    fn test_mirror_twice_is_identity_and_scale_inverse() {
        let original = tetra();
        let mut mesh = original.clone();
        let m = GeometryTransform::Mirror {
            axis: Axis::Y,
            offset: 0.5,
        };
        m.apply(&mut mesh).unwrap();
        m.inverse().apply(&mut mesh).unwrap();
        assert!(max_diff(&mesh, &original) <= 1e-6);
        assert_eq!(mesh.triangles, original.triangles);
        let s = GeometryTransform::Scale {
            factors: [0.001, 0.001, 0.001],
            center: [0.0; 3],
        };
        s.apply(&mut mesh).unwrap();
        s.inverse().apply(&mut mesh).unwrap();
        assert!(max_diff(&mesh, &original) <= 1e-6);
    }

    #[test]
    fn test_zero_scale_and_nan_are_refused() {
        let mut mesh = tetra();
        let err = GeometryTransform::Scale {
            factors: [1.0, 0.0, 1.0],
            center: [0.0; 3],
        }
        .apply(&mut mesh)
        .unwrap_err();
        assert_eq!(err, TransformError::ZeroScale(Axis::Y));
        assert!(err.to_string().contains("Enter a factor other than 0"));
        assert_eq!(mesh, tetra());
        let err = GeometryTransform::Translate {
            offset: [f64::NAN, 0.0, 0.0],
        }
        .apply(&mut mesh)
        .unwrap_err();
        assert_eq!(err, TransformError::NotFinite);
    }

    #[test]
    fn test_labels() {
        assert_eq!(
            GeometryTransform::Rotate {
                axis: Axis::Z,
                degrees: 90.0,
                center: [0.0; 3]
            }
            .label(),
            "Rotate 90° about Z through (0, 0, 0)"
        );
        assert_eq!(
            GeometryTransform::Scale {
                factors: [0.001; 3],
                center: [0.0; 3]
            }
            .label(),
            "Scale ×0.001 about (0, 0, 0)"
        );
    }
}
