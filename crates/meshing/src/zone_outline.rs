//! GEO-13: the outlines the viewport draws for each refinement shape — box, sphere, cylinder,
//! and surface-offset shell — as 3D polylines in the geometry's own coordinates (the project's
//! length unit, the same coordinates the zone was typed in). Every outline point lies exactly on
//! the shape (circle points are at exactly `radius` from the centre, and each circle includes
//! its points on the shape's extreme axes), so the size measured from the outline equals the
//! typed size to rounding.

use crate::refinement_zone::ZoneShape;

/// Segments per circle. A multiple of 4, so each circle includes its four extreme points.
pub const CIRCLE_SEGMENTS: usize = 64;

/// One open or closed polyline (a closed one repeats its first point at the end).
pub type Polyline = Vec<[f64; 3]>;

/// The 12 edges of the axis-aligned box `min`..`max`.
pub fn box_outline(min: [f64; 3], max: [f64; 3]) -> Vec<Polyline> {
    let c = |x: bool, y: bool, z: bool| {
        [
            if x { max[0] } else { min[0] },
            if y { max[1] } else { min[1] },
            if z { max[2] } else { min[2] },
        ]
    };
    let bottom = vec![
        c(false, false, false),
        c(true, false, false),
        c(true, true, false),
        c(false, true, false),
        c(false, false, false),
    ];
    let top = vec![
        c(false, false, true),
        c(true, false, true),
        c(true, true, true),
        c(false, true, true),
        c(false, false, true),
    ];
    let mut out = vec![bottom, top];
    for (x, y) in [(false, false), (true, false), (true, true), (false, true)] {
        out.push(vec![c(x, y, false), c(x, y, true)]);
    }
    out
}

/// A closed circle of `radius` round `centre` in the plane spanned by unit vectors `u`, `v`.
fn circle(centre: [f64; 3], radius: f64, u: [f64; 3], v: [f64; 3]) -> Polyline {
    (0..=CIRCLE_SEGMENTS)
        .map(|i| {
            let t = std::f64::consts::TAU * (i % CIRCLE_SEGMENTS) as f64 / CIRCLE_SEGMENTS as f64;
            let (s, c) = exact_sin_cos(i % CIRCLE_SEGMENTS, t);
            [0, 1, 2].map(|k| centre[k] + radius * (c * u[k] + s * v[k]))
        })
        .collect()
}

/// `sin`/`cos` of `t`, exact (0 or ±1) at the quarter points so the extreme points sit exactly
/// at `radius`.
fn exact_sin_cos(i: usize, t: f64) -> (f64, f64) {
    let quarter = CIRCLE_SEGMENTS / 4;
    if i.is_multiple_of(quarter) {
        match i / quarter {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        }
    } else {
        t.sin_cos()
    }
}

/// Three great circles (in the xy, yz and zx planes) of the sphere.
pub fn sphere_outline(centre: [f64; 3], radius: f64) -> Vec<Polyline> {
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    vec![
        circle(centre, radius, x, y),
        circle(centre, radius, y, z),
        circle(centre, radius, z, x),
    ]
}

/// Both end circles of the cylinder from `point1` to `point2`, plus four lines along its side.
/// Empty when the two points coincide (validation refuses that cylinder).
pub fn cylinder_outline(point1: [f64; 3], point2: [f64; 3], radius: f64) -> Vec<Polyline> {
    let axis = [0, 1, 2].map(|k| point2[k] - point1[k]);
    let len = norm(axis);
    if len <= 0.0 || !len.is_finite() {
        return Vec::new();
    }
    let a = axis.map(|v| v / len);
    // Any unit vector not parallel to the axis, made perpendicular.
    let seed = if a[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize(cross(a, seed));
    let v = cross(a, u);
    let c1 = circle(point1, radius, u, v);
    let c2 = circle(point2, radius, u, v);
    let quarter = CIRCLE_SEGMENTS / 4;
    let mut out: Vec<Polyline> = (0..4)
        .map(|q| vec![c1[q * quarter], c2[q * quarter]])
        .collect();
    out.insert(0, c2);
    out.insert(0, c1);
    out
}

/// GEO-13: a surface-offset shell at `distance` from a body with bounds `body_min`..`body_max`.
/// The offset surface of a body (its Minkowski sum with a ball of radius `distance`) has exactly
/// the body's bounds grown by `distance` on every side, so the shell is drawn as that box: its
/// extent is exact, though its corners are drawn square where the real shell is rounded.
pub fn shell_outline(body_min: [f64; 3], body_max: [f64; 3], distance: f64) -> Vec<Polyline> {
    box_outline(
        body_min.map(|v| v - distance),
        body_max.map(|v| v + distance),
    )
}

/// The outline of one zone's shape. A closed-surface zone is drawn as its surface's bounds when
/// `surface_bounds` is given (the surface itself is not loaded here), else not at all.
pub fn zone_outline(
    shape: &ZoneShape,
    surface_bounds: Option<([f64; 3], [f64; 3])>,
) -> Vec<Polyline> {
    match shape {
        ZoneShape::Box { min, max } => box_outline(*min, *max),
        ZoneShape::Sphere { centre, radius } => sphere_outline(*centre, *radius),
        ZoneShape::Cylinder {
            point1,
            point2,
            radius,
        } => cylinder_outline(*point1, *point2, *radius),
        ZoneShape::ClosedSurface { .. } => surface_bounds
            .map(|(min, max)| box_outline(min, max))
            .unwrap_or_default(),
    }
}

/// The extent of `outline` along each axis (max minus min of every point) — what a measurement
/// in the viewport reads off the drawn shape.
pub fn measured_extent(outline: &[Polyline]) -> [f64; 3] {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in outline.iter().flatten() {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    [0, 1, 2].map(|k| max[k] - min[k])
}

fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let n = norm(v);
    v.map(|x| x / n)
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pct(got: f64, want: f64) -> f64 {
        ((got - want) / want).abs() * 100.0
    }

    /// GEO-13.1: each shape's size measured from its drawn outline is within 0.01 percent of
    /// the typed dimensions.
    #[test]
    fn test_geo_13_each_shape_draws_at_its_typed_size() {
        let b = box_outline([-1.0, 0.5, 2.0], [3.0, 1.75, 2.2]);
        let e = measured_extent(&b);
        for (got, want) in e.iter().zip([4.0, 1.25, 0.2]) {
            assert!(pct(*got, want) < 0.01, "box {e:?}");
        }
        assert_eq!(b.iter().map(|p| p.len() - 1).sum::<usize>(), 12, "12 edges");

        let s = sphere_outline([10.0, -2.0, 0.3], 0.75);
        for got in measured_extent(&s) {
            assert!(pct(got, 1.5) < 0.01, "sphere diameter {got}");
        }
        for p in s.iter().flatten() {
            let r = norm([p[0] - 10.0, p[1] + 2.0, p[2] - 0.3]);
            assert!(pct(r, 0.75) < 1e-9, "every point on the sphere: {r}");
        }

        // An axis-aligned cylinder: length 5 along z, diameter 0.5.
        let c = cylinder_outline([1.0, 1.0, 0.0], [1.0, 1.0, 5.0], 0.25);
        let e = measured_extent(&c);
        assert!(
            pct(e[2], 5.0) < 0.01 && pct(e[0], 0.5) < 0.01 && pct(e[1], 0.5) < 0.01,
            "{e:?}"
        );
        // A tilted one: every circle point is exactly `radius` from its end point.
        let c = cylinder_outline([0.0, 0.0, 0.0], [1.0, 2.0, 3.0], 0.4);
        for p in &c[0] {
            assert!(pct(norm(*p), 0.4) < 1e-9);
        }

        let shell = shell_outline([0.0, 0.0, 0.0], [2.0, 1.0, 0.5], 0.1);
        let e = measured_extent(&shell);
        for (got, want) in e.iter().zip([2.2, 1.2, 0.7]) {
            assert!(pct(*got, want) < 0.01, "shell {e:?}");
        }
    }

    #[test]
    fn test_a_degenerate_cylinder_draws_nothing() {
        assert!(cylinder_outline([1.0; 3], [1.0; 3], 0.5).is_empty());
    }
}
