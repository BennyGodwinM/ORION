//! TOR-05-z7SkUGs: an axis-aligned cut plane and ray–plane intersection against it. No TOR or
//! wireframe control names plane orientation, so this is the simplest plane that still makes
//! the point-pick well-defined.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }
}

/// MON-15: a cut plane through `origin` with unit `normal`. The axis-aligned cases are built
/// with `CutPlane::axis`; any other direction with `CutPlane::from_normal`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutPlane {
    pub origin: [f64; 3],
    /// Always of length 1.
    pub normal: [f64; 3],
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

impl CutPlane {
    /// The plane `axis = value` (e.g. `x = 1.0`).
    pub fn axis(axis: Axis, value: f64) -> Self {
        let mut origin = [0.0; 3];
        let mut normal = [0.0; 3];
        origin[axis.index()] = value;
        normal[axis.index()] = 1.0;
        Self { origin, normal }
    }

    /// The plane through `origin` with `normal` (normalised here). `None` when the normal is
    /// zero or either vector holds a non-finite number.
    pub fn from_normal(origin: [f64; 3], normal: [f64; 3]) -> Option<Self> {
        let length = dot(normal, normal).sqrt();
        if !length.is_finite()
            || length <= 0.0
            || origin.iter().any(|v| !v.is_finite())
            || normal.iter().any(|v| !v.is_finite())
        {
            return None;
        }
        Some(Self {
            origin,
            normal: normal.map(|v| v / length),
        })
    }

    /// The axis and position when the plane is normal to a coordinate axis.
    pub fn axis_aligned(&self) -> Option<(Axis, f64)> {
        [Axis::X, Axis::Y, Axis::Z].into_iter().find_map(|a| {
            let i = a.index();
            (self.normal[i].abs() == 1.0).then(|| (a, self.origin[i]))
        })
    }

    /// The distance of `point` from the plane, positive on the side the normal points to.
    pub fn signed_distance(&self, point: [f64; 3]) -> f64 {
        dot(
            [
                point[0] - self.origin[0],
                point[1] - self.origin[1],
                point[2] - self.origin[2],
            ],
            self.normal,
        )
    }

    /// Two unit vectors that span the plane.
    pub fn basis(&self) -> ([f64; 3], [f64; 3]) {
        let n = self.normal;
        let helper = if n[0].abs() <= n[1].abs() && n[0].abs() <= n[2].abs() {
            [1.0, 0.0, 0.0]
        } else if n[1].abs() <= n[2].abs() {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let u = cross(n, helper);
        let ul = dot(u, u).sqrt();
        let u = u.map(|v| v / ul);
        (u, cross(n, u))
    }

    /// Sorts coplanar `points` by angle around their centroid in the plane's own 2D basis.
    pub fn order_around_centroid(&self, points: &mut [[f64; 3]]) {
        if points.len() < 3 {
            return;
        }
        let n = points.len() as f64;
        let c = points.iter().fold([0.0; 3], |a, p| {
            [a[0] + p[0] / n, a[1] + p[1] / n, a[2] + p[2] / n]
        });
        let (u, v) = self.basis();
        let angle = |p: &[f64; 3]| {
            let d = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
            dot(d, v).atan2(dot(d, u))
        };
        points.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
    }
}

/// A Z-axis plane through the mesh's own center — a reasonable default.
pub fn default_cut_plane(center: [f64; 3]) -> CutPlane {
    CutPlane::axis(Axis::Z, center[2])
}

/// `None` when the ray is parallel to the plane, or the intersection is behind the ray's origin.
pub fn ray_plane_intersection(
    origin: [f64; 3],
    direction: [f64; 3],
    plane: CutPlane,
) -> Option<[f64; 3]> {
    let denom = dot(direction, plane.normal);
    if denom.abs() < 1e-9 {
        return None;
    }
    let t = -plane.signed_distance(origin) / denom;
    if t < 0.0 {
        return None;
    }
    Some([
        origin[0] + direction[0] * t,
        origin[1] + direction[1] * t,
        origin[2] + direction[2] * t,
    ])
}

fn distance_squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// A linear scan, not an accelerated spatial lookup — documented as acceptable for this
/// epic's scale; a real large mesh's lookup performance is a later concern no TOR raises.
/// `total_cmp` keeps a NaN distance from panicking (the mesh loader already rejects
/// non-finite points, so none should reach here).
pub fn nearest_cell(point: [f64; 3], cell_centers: &[[f64; 3]]) -> Option<usize> {
    cell_centers
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            distance_squared(point, **a).total_cmp(&distance_squared(point, **b))
        })
        .map(|(i, _)| i)
}

/// The axis-aligned bounding box (`min`, `max`) of `points`; `None` for no points.
pub fn bounds(points: &[[f64; 3]]) -> Option<([f64; 3], [f64; 3])> {
    let first = *points.first()?;
    let mut min = first;
    let mut max = first;
    for p in points {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    Some((min, max))
}

/// Whether `point` lies within the box (`min`, `max`), allowing `tolerance` on every side.
pub fn within_bounds(point: [f64; 3], (min, max): ([f64; 3], [f64; 3]), tolerance: f64) -> bool {
    (0..3).all(|i| point[i] >= min[i] - tolerance && point[i] <= max[i] + tolerance)
}

/// The corners of `plane` clipped to the box (`min`, `max`), in winding order (three to six
/// points; none when the plane misses the box) — the polygon Post-Processing draws (projected
/// through the viewport camera) and picks on.
pub fn plane_corners(plane: CutPlane, (min, max): ([f64; 3], [f64; 3])) -> Vec<[f64; 3]> {
    let extent = (0..3).map(|i| max[i] - min[i]).fold(0.0_f64, f64::max);
    let tol = extent * 1e-12;
    let corner = |k: usize| {
        [
            if k & 1 == 0 { min[0] } else { max[0] },
            if k & 2 == 0 { min[1] } else { max[1] },
            if k & 4 == 0 { min[2] } else { max[2] },
        ]
    };
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut add = |p: [f64; 3]| {
        if !points
            .iter()
            .any(|q| (0..3).all(|i| (q[i] - p[i]).abs() <= tol.max(1e-12)))
        {
            points.push(p);
        }
    };
    for k in 0..8usize {
        for bit in [1usize, 2, 4] {
            if k & bit != 0 {
                continue;
            }
            let (a, b) = (corner(k), corner(k | bit));
            let (da, db) = (plane.signed_distance(a), plane.signed_distance(b));
            if da.abs() <= tol {
                add(a);
            }
            if db.abs() <= tol {
                add(b);
            }
            if (da < -tol && db > tol) || (da > tol && db < -tol) {
                let t = da / (da - db);
                add([
                    a[0] + t * (b[0] - a[0]),
                    a[1] + t * (b[1] - a[1]),
                    a[2] + t * (b[2] - a[2]),
                ]);
            }
        }
    }
    plane.order_around_centroid(&mut points);
    points
}

/// The centre of `plane` within the box — the keyboard pick target ("Pick at Plane Centre"):
/// the middle of the clipped polygon, or the box centre projected onto the plane when the
/// plane misses the box.
pub fn plane_centre(plane: CutPlane, (min, max): ([f64; 3], [f64; 3])) -> [f64; 3] {
    let corners = plane_corners(plane, (min, max));
    if !corners.is_empty() {
        let n = corners.len() as f64;
        return corners.iter().fold([0.0; 3], |a, p| {
            [a[0] + p[0] / n, a[1] + p[1] / n, a[2] + p[2] / n]
        });
    }
    let c = [
        (min[0] + max[0]) / 2.0,
        (min[1] + max[1]) / 2.0,
        (min[2] + max[2]) / 2.0,
    ];
    let d = plane.signed_distance(c);
    [
        c[0] - d * plane.normal[0],
        c[1] - d * plane.normal[1],
        c[2] - d * plane.normal[2],
    ]
}

impl Axis {
    /// `"x"`, `"y"`, or `"z"` — for the plane's on-screen and report description.
    pub fn name(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Y => "y",
            Axis::Z => "z",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-05-z7SkUGs: a ray straight down the Z axis hits a Z-plane at exactly the plane's
    /// offset, at the ray's own X/Y.
    #[test]
    fn test_ray_plane_intersection_on_axis_aligned_plane() {
        let plane = CutPlane::axis(Axis::Z, 2.0);
        let hit = ray_plane_intersection([1.0, 3.0, -5.0], [0.0, 0.0, 1.0], plane).unwrap();
        assert_eq!(hit, [1.0, 3.0, 2.0]);

        // Parallel to the plane: no intersection.
        assert!(ray_plane_intersection([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], plane).is_none());
        // Behind the ray's origin: no intersection.
        assert!(ray_plane_intersection([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], plane).is_none());
    }

    #[test]
    fn test_nearest_cell_picks_the_closest_center() {
        let centers = vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [5.0, 5.0, 0.0]];
        assert_eq!(nearest_cell([9.0, 0.5, 0.0], &centers), Some(1));
        assert_eq!(nearest_cell([0.1, 0.1, 0.0], &centers), Some(0));
    }

    /// A NaN centre never panics the nearest-cell lookup.
    #[test]
    fn test_nearest_cell_does_not_panic_on_nan() {
        let centers = vec![[f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]];
        assert!(nearest_cell([1.0, 0.0, 0.0], &centers).is_some());
    }

    #[test]
    fn test_plane_corners_and_centre_lie_on_the_plane_within_the_box() {
        let plane = CutPlane::axis(Axis::Z, 0.5);
        let bbox = ([0.0, 0.0, 0.0], [5.0, 2.0, 1.0]);
        let corners = plane_corners(plane, bbox);
        assert!(corners.iter().all(|c| c[2] == 0.5));
        assert!(corners.iter().all(|c| within_bounds(*c, bbox, 0.0)));
        assert_eq!(corners.len(), 4);
        assert_eq!(plane_centre(plane, bbox), [2.5, 1.0, 0.5]);
        assert_eq!(bounds(&corners), Some(([0.0, 0.0, 0.5], [5.0, 2.0, 0.5])));
    }

    /// MON-15: a tilted plane through a box centre is clipped to a polygon on the plane, inside
    /// the box; a plane outside the box has no corners.
    #[test]
    fn test_tilted_plane_polygon_lies_on_the_plane_and_in_the_box() {
        let bbox = ([0.0, 0.0, 0.0], [2.0, 1.0, 1.0]);
        let plane = CutPlane::from_normal([1.0, 0.5, 0.5], [1.0, 1.0, 0.0]).unwrap();
        let corners = plane_corners(plane, bbox);
        assert!(corners.len() >= 4 && corners.len() <= 6);
        for c in &corners {
            assert!(plane.signed_distance(*c).abs() < 1e-12);
            assert!(within_bounds(*c, bbox, 1e-12));
        }
        let outside = CutPlane::axis(Axis::X, 5.0);
        assert!(plane_corners(outside, bbox).is_empty());
        assert!(CutPlane::from_normal([0.0; 3], [0.0; 3]).is_none());
        assert!(CutPlane::from_normal([f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]).is_none());
        assert_eq!(plane.axis_aligned(), None);
        assert_eq!(
            CutPlane::axis(Axis::Y, 3.0).axis_aligned(),
            Some((Axis::Y, 3.0))
        );
    }

    #[test]
    fn test_ray_hits_a_tilted_plane() {
        let plane = CutPlane::from_normal([0.0, 0.0, 0.0], [1.0, 1.0, 0.0]).unwrap();
        let hit = ray_plane_intersection([2.0, 0.0, 0.0], [-1.0, 0.0, 0.0], plane).unwrap();
        assert!(plane.signed_distance(hit).abs() < 1e-12);
        assert!(hit[0].abs() < 1e-12);
    }
}
