//! The shared triangle-mesh representation every geometry operation (import, watertight check,
//! repair, patches, domain sizing) reads and writes.

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TriangleMesh {
    pub vertices: Vec<[f32; 3]>,
    /// Each triangle is three indices into `vertices`.
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundingBox {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl BoundingBox {
    pub fn extent(&self, axis: usize) -> f32 {
        self.max[axis] - self.min[axis]
    }

    pub fn center(&self) -> [f32; 3] {
        [
            (self.min[0] + self.max[0]) / 2.0,
            (self.min[1] + self.max[1]) / 2.0,
            (self.min[2] + self.max[2]) / 2.0,
        ]
    }

    pub fn half_extents(&self) -> [f32; 3] {
        [
            self.extent(0) / 2.0,
            self.extent(1) / 2.0,
            self.extent(2) / 2.0,
        ]
    }
}

impl TriangleMesh {
    pub fn triangle_centroid(&self, tri: &[u32; 3]) -> [f32; 3] {
        let [a, b, c] = tri.map(|i| self.vertices[i as usize]);
        [
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ]
    }

    pub fn bounding_box(&self) -> BoundingBox {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in &self.vertices {
            for axis in 0..3 {
                min[axis] = min[axis].min(v[axis]);
                max[axis] = max[axis].max(v[axis]);
            }
        }
        BoundingBox { min, max }
    }

    /// The mesh's enclosed volume magnitude, computed from the sum of signed tetrahedron
    /// volumes formed by each triangle and the origin, then made non-negative. Correct for a
    /// closed (watertight) mesh regardless of the origin's position; used only to measure the
    /// *change* in volume before/after repair, so an open mesh's "volume" here is just a
    /// consistent scalar to diff, not a physical claim. Named `_magnitude`, not `signed_*`,
    /// because the tetrahedron sum's sign (which would indicate winding/orientation) is
    /// discarded below — callers must not rely on this ever being negative.
    pub fn volume_magnitude(&self) -> f64 {
        self.volume_magnitude_about([0.0; 3])
    }

    /// Like [`Self::volume_magnitude`], but sums the tetrahedra from `apex` instead of the
    /// origin. For a closed mesh the apex makes no difference; for an open mesh the result
    /// depends on it, and an apex on the plane of a hole gives the volume the mesh would have
    /// with that hole capped flat.
    pub fn volume_magnitude_about(&self, apex: [f64; 3]) -> f64 {
        let mut volume = 0.0_f64;
        for tri in &self.triangles {
            let p = |i: u32| {
                let v = self.vertices[i as usize];
                [
                    v[0] as f64 - apex[0],
                    v[1] as f64 - apex[1],
                    v[2] as f64 - apex[2],
                ]
            };
            let (a, b, c) = (p(tri[0]), p(tri[1]), p(tri[2]));
            // Scalar triple product a . (b x c), divided by 6.
            let cross = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            volume += (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0;
        }
        volume.abs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_cube() -> TriangleMesh {
        // 8 corners of a unit cube, 12 triangles (2 per face), consistently wound.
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
            // bottom (z=0)
            [0, 1, 2],
            [0, 2, 3],
            // top (z=1)
            [4, 6, 5],
            [4, 7, 6],
            // front (y=0)
            [0, 5, 1],
            [0, 4, 5],
            // back (y=1)
            [3, 2, 6],
            [3, 6, 7],
            // left (x=0)
            [0, 3, 7],
            [0, 7, 4],
            // right (x=1)
            [1, 5, 6],
            [1, 6, 2],
        ];
        TriangleMesh {
            vertices,
            triangles,
        }
    }

    #[test]
    fn test_bounding_box_of_unit_cube() {
        let bbox = unit_cube().bounding_box();
        assert_eq!(bbox.min, [0.0, 0.0, 0.0]);
        assert_eq!(bbox.max, [1.0, 1.0, 1.0]);
        assert!((bbox.extent(0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_volume_magnitude_of_unit_cube_is_one() {
        let volume = unit_cube().volume_magnitude();
        assert!((volume - 1.0).abs() < 1e-4, "expected ~1.0, got {volume}");
    }
}
