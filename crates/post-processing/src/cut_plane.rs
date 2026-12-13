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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutPlane {
    pub axis: Axis,
    pub offset: f64,
}

/// A Z-axis plane through the mesh's own center — a reasonable default with no control panel
/// input required yet.
pub fn default_cut_plane(center: [f64; 3]) -> CutPlane {
    CutPlane {
        axis: Axis::Z,
        offset: center[2],
    }
}

/// `None` when the ray is parallel to the plane, or the intersection is behind the ray's origin.
pub fn ray_plane_intersection(
    origin: [f64; 3],
    direction: [f64; 3],
    plane: CutPlane,
) -> Option<[f64; 3]> {
    let i = plane.axis.index();
    let denom = direction[i];
    if denom.abs() < 1e-9 {
        return None;
    }
    let t = (plane.offset - origin[i]) / denom;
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

/// The four corners of `plane` clipped to the box (`min`, `max`), in winding order — the
/// rectangle Post-Processing draws (projected through the viewport camera) and picks on.
pub fn plane_corners(plane: CutPlane, (min, max): ([f64; 3], [f64; 3])) -> [[f64; 3]; 4] {
    let a = plane.axis.index();
    let (u, v) = ((a + 1) % 3, (a + 2) % 3);
    let corner = |cu: f64, cv: f64| {
        let mut p = [0.0; 3];
        p[a] = plane.offset;
        p[u] = cu;
        p[v] = cv;
        p
    };
    [
        corner(min[u], min[v]),
        corner(max[u], min[v]),
        corner(max[u], max[v]),
        corner(min[u], max[v]),
    ]
}

/// The centre of `plane` within the box — the keyboard pick target ("Pick at Plane Centre").
pub fn plane_centre(plane: CutPlane, (min, max): ([f64; 3], [f64; 3])) -> [f64; 3] {
    let mut centre = [
        (min[0] + max[0]) / 2.0,
        (min[1] + max[1]) / 2.0,
        (min[2] + max[2]) / 2.0,
    ];
    centre[plane.axis.index()] = plane.offset;
    centre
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
        let plane = CutPlane {
            axis: Axis::Z,
            offset: 2.0,
        };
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
        let plane = CutPlane {
            axis: Axis::Z,
            offset: 0.5,
        };
        let bbox = ([0.0, 0.0, 0.0], [5.0, 2.0, 1.0]);
        let corners = plane_corners(plane, bbox);
        assert!(corners.iter().all(|c| c[2] == 0.5));
        assert!(corners.iter().all(|c| within_bounds(*c, bbox, 0.0)));
        assert_eq!(plane_centre(plane, bbox), [2.5, 1.0, 0.5]);
        assert_eq!(bounds(&corners), Some(([0.0, 0.0, 0.5], [5.0, 2.0, 0.5])));
    }
}
