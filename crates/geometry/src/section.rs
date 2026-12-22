//! GEO-14: the section of a surface by a plane perpendicular to one axis — the outline a
//! clipping plane shows where it cuts the model. A plane through the middle of a sphere gives a
//! circle.
//!
//! Moving the plane must stay at 60 frames per second on a large model, so a `SectionIndex`
//! (built once per mesh and axis) lists, for each slab of the model along the axis, the triangles
//! that reach into it. A section then looks at one slab's triangles, not at all of them.

use crate::mesh::TriangleMesh;
use std::collections::HashMap;

/// One closed or open outline of a section: points in model coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionLoop {
    pub points: Vec<[f32; 3]>,
    /// The outline returns to its first point (a closed surface always gives closed outlines;
    /// an open surface can end at its boundary).
    pub closed: bool,
}

/// Triangles by slab along one axis (compressed rows: `starts[k]..starts[k + 1]` in `members`).
#[derive(Clone, Debug)]
pub struct SectionIndex {
    axis: usize,
    low: f32,
    slab: f32,
    slabs: usize,
    starts: Vec<u32>,
    members: Vec<u32>,
}

impl SectionIndex {
    /// Indexes `mesh` along `axis` (0 = x, 1 = y, 2 = z).
    pub fn new(mesh: &TriangleMesh, axis: usize) -> Self {
        assert!(axis < 3, "axis must be 0, 1 or 2");
        let n = mesh.triangles.len();
        let bbox = mesh.bounding_box();
        let (low, high) = (bbox.min[axis], bbox.max[axis]);
        // About a thousand triangles' worth of slabs for a big model; never fewer than 16.
        let slabs = ((n as f64).sqrt().ceil() as usize).clamp(16, 4096);
        let slab = ((high - low) / slabs as f32).max(f32::MIN_POSITIVE);
        let range = |t: &[u32; 3]| {
            let v = t.map(|i| mesh.vertices[i as usize][axis]);
            let (lo, hi) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
            (
                Self::slab_of(lo, low, slab, slabs),
                Self::slab_of(hi, low, slab, slabs),
            )
        };
        let mut starts = vec![0u32; slabs + 1];
        for t in &mesh.triangles {
            let (a, b) = range(t);
            for k in a..=b {
                starts[k + 1] += 1;
            }
        }
        for k in 0..slabs {
            starts[k + 1] += starts[k];
        }
        let mut fill = starts.clone();
        let mut members = vec![0u32; starts[slabs] as usize];
        for (index, t) in mesh.triangles.iter().enumerate() {
            let (a, b) = range(t);
            for k in a..=b {
                members[fill[k] as usize] = index as u32;
                fill[k] += 1;
            }
        }
        Self {
            axis,
            low,
            slab,
            slabs,
            starts,
            members,
        }
    }

    fn slab_of(value: f32, low: f32, slab: f32, slabs: usize) -> usize {
        (((value - low) / slab).floor().max(0.0) as usize).min(slabs - 1)
    }

    pub fn axis(&self) -> usize {
        self.axis
    }

    /// The outlines where the plane `coordinate(axis) = offset` cuts `mesh` (the mesh this index
    /// was built from). A plane outside the model gives none.
    pub fn section(&self, mesh: &TriangleMesh, offset: f32) -> Vec<SectionLoop> {
        let k = Self::slab_of(offset, self.low, self.slab, self.slabs);
        let (from, to) = (self.starts[k] as usize, self.starts[k + 1] as usize);
        let candidates = self.members[from..to].iter().map(|&t| t as usize);
        outlines(mesh, self.axis, offset, candidates)
    }
}

/// An intersection point on the edge between vertices `a < b`, identified by that edge so two
/// triangles that share the edge find the very same point.
type EdgeKey = (u32, u32);

fn edge_point(
    mesh: &TriangleMesh,
    axis: usize,
    offset: f32,
    a: u32,
    b: u32,
) -> ([f32; 3], EdgeKey) {
    let (a, b) = if a < b { (a, b) } else { (b, a) };
    let (pa, pb) = (mesh.vertices[a as usize], mesh.vertices[b as usize]);
    let d = pb[axis] - pa[axis];
    let t = if d == 0.0 {
        0.0
    } else {
        ((offset - pa[axis]) / d).clamp(0.0, 1.0)
    };
    let mut p = [0.0; 3];
    for c in 0..3 {
        p[c] = pa[c] + t * (pb[c] - pa[c]);
    }
    p[axis] = offset;
    (p, (a, b))
}

/// The section of the given triangles by the plane, chained into outlines.
fn outlines(
    mesh: &TriangleMesh,
    axis: usize,
    offset: f32,
    candidates: impl Iterator<Item = usize>,
) -> Vec<SectionLoop> {
    // Each cut triangle gives one segment between two edge points. A vertex exactly on the plane
    // counts as on the upper side, so a cut never yields a zero-length segment twice.
    let mut points: HashMap<EdgeKey, [f32; 3]> = HashMap::new();
    let mut segments: Vec<(EdgeKey, EdgeKey)> = Vec::new();
    for t in candidates {
        let tri = mesh.triangles[t];
        let upper = tri.map(|i| mesh.vertices[i as usize][axis] >= offset);
        if upper[0] == upper[1] && upper[1] == upper[2] {
            continue;
        }
        let mut ends = Vec::with_capacity(2);
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            if upper[i] != upper[j] {
                let (p, key) = edge_point(mesh, axis, offset, tri[i], tri[j]);
                points.insert(key, p);
                ends.push(key);
            }
        }
        segments.push((ends[0], ends[1]));
    }
    // Chain: an edge point on a closed surface is the end of exactly two segments.
    let mut at: HashMap<EdgeKey, Vec<usize>> = HashMap::new();
    for (i, (a, b)) in segments.iter().enumerate() {
        at.entry(*a).or_default().push(i);
        at.entry(*b).or_default().push(i);
    }
    let mut used = vec![false; segments.len()];
    let mut loops = Vec::new();
    for start in 0..segments.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let (first, mut current) = segments[start];
        let mut keys = vec![first, current];
        let mut closed = false;
        loop {
            let next = at[&current].iter().copied().find(|&s| !used[s]);
            let Some(s) = next else { break };
            used[s] = true;
            let (a, b) = segments[s];
            current = if a == current { b } else { a };
            if current == first {
                closed = true;
                break;
            }
            keys.push(current);
        }
        if closed {
            keys.pop();
        }
        loops.push(SectionLoop {
            points: keys.iter().map(|k| points[k]).collect(),
            closed,
        });
    }
    loops
}

/// The section by a plane, scanning every triangle (no index): for small models and for tests.
pub fn section(mesh: &TriangleMesh, axis: usize, offset: f32) -> Vec<SectionLoop> {
    outlines(mesh, axis, offset, 0..mesh.triangles.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{icosphere, unit_cube};

    fn radius(p: [f32; 3]) -> f32 {
        (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()
    }

    /// GEO-14: a plane through the centre of a sphere shows a circle — one closed outline, in the
    /// plane, every point at the sphere's radius, going all the way round.
    #[test]
    fn test_geo_14_plane_through_a_spheres_centre_is_a_circle() {
        let r = 5.0;
        let sphere = icosphere(r, 4);
        for axis in 0..3 {
            let loops = section(&sphere, axis, 0.0);
            assert_eq!(loops.len(), 1, "axis {axis}: one outline");
            let outline = &loops[0];
            assert!(outline.closed);
            assert!(outline.points.len() > 30);
            for p in &outline.points {
                assert_eq!(p[axis], 0.0, "the point lies in the plane");
                assert!(
                    (radius(*p) - r).abs() < 0.01 * r,
                    "axis {axis}: point at radius {} of {r}",
                    radius(*p)
                );
            }
            // Its length is a circle's: 2 pi r, within 1 percent.
            let n = outline.points.len();
            let length: f32 = (0..n)
                .map(|i| {
                    let (a, b) = (outline.points[i], outline.points[(i + 1) % n]);
                    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
                })
                .sum();
            let circle = 2.0 * std::f32::consts::PI * r;
            assert!(
                (length - circle).abs() < 0.01 * circle,
                "axis {axis}: outline length {length} vs circle {circle}"
            );
        }
    }

    /// Off-centre the section is a smaller circle, of radius sqrt(r^2 - d^2).
    #[test]
    fn test_geo_14_off_centre_section_is_a_smaller_circle() {
        let (r, d) = (5.0f32, 3.0f32);
        let sphere = icosphere(r, 4);
        let loops = section(&sphere, 2, d);
        assert_eq!(loops.len(), 1);
        let expected = (r * r - d * d).sqrt();
        for p in &loops[0].points {
            let flat = (p[0] * p[0] + p[1] * p[1]).sqrt();
            assert!(
                (flat - expected).abs() < 0.02 * expected,
                "{flat} vs {expected}"
            );
        }
    }

    #[test]
    fn test_geo_14_a_plane_outside_the_model_cuts_nothing() {
        let sphere = icosphere(1.0, 2);
        assert!(section(&sphere, 0, 2.0).is_empty());
        assert!(section(&sphere, 0, -2.0).is_empty());
    }

    /// The indexed section equals the scan of every triangle, wherever the plane is.
    #[test]
    fn test_geo_14_indexed_section_equals_a_full_scan() {
        let sphere = icosphere(2.0, 4);
        for axis in 0..3 {
            let index = SectionIndex::new(&sphere, axis);
            for k in 0..=20 {
                let offset = -2.1 + 4.2 * k as f32 / 20.0;
                let mut a = index.section(&sphere, offset);
                let mut b = section(&sphere, axis, offset);
                let key = |l: &SectionLoop| l.points.len();
                a.sort_by_key(key);
                b.sort_by_key(key);
                assert_eq!(a.len(), b.len(), "axis {axis} offset {offset}");
                for (x, y) in a.iter().zip(&b) {
                    assert_eq!(x.points.len(), y.points.len());
                    assert_eq!(x.closed, y.closed);
                }
            }
        }
    }

    /// A cube's section is its square outline, closed.
    #[test]
    fn test_geo_14_cube_section_is_a_closed_square() {
        let cube = unit_cube();
        let loops = section(&cube, 2, 0.5);
        assert_eq!(loops.len(), 1);
        assert!(loops[0].closed);
        for p in &loops[0].points {
            assert_eq!(p[2], 0.5);
            let on_side = [p[0], p[1]].iter().any(|&c| c == 0.0 || c == 1.0);
            assert!(on_side, "{p:?} lies on the square's sides");
        }
    }
}
