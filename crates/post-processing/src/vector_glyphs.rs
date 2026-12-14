//! PST-03 (vectors): one arrow per slice polygon. Each glyph sits at the polygon's
//! area-weighted centroid and carries the cell's vector value, plus that vector with its
//! component along the plane normal removed (the part that lies in the plane).

use crate::slice::{Slice, SlicePolygon};
use std::collections::BTreeMap;

/// The default most arrows drawn, so a fine mesh does not clutter the plane.
pub const DEFAULT_MAX_GLYPHS: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub cell: usize,
    /// The polygon's area-weighted centroid.
    pub base: [f64; 3],
    /// The cell's value.
    pub vector: [f64; 3],
    /// `vector` minus its component along the plane normal.
    pub in_plane: [f64; 3],
}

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

/// The area-weighted centroid of a planar polygon (a fan of triangles from its first point).
fn centroid(polygon: &SlicePolygon) -> [f64; 3] {
    let p0 = polygon.points[0];
    let mut total = [0.0; 3];
    let fans: Vec<([f64; 3], [f64; 3])> = (1..polygon.points.len() - 1)
        .map(|k| {
            let (a, b) = (polygon.points[k], polygon.points[k + 1]);
            let c = cross(sub(a, p0), sub(b, p0));
            total = [total[0] + c[0], total[1] + c[1], total[2] + c[2]];
            (
                c,
                [
                    (p0[0] + a[0] + b[0]) / 3.0,
                    (p0[1] + a[1] + b[1]) / 3.0,
                    (p0[2] + a[2] + b[2]) / 3.0,
                ],
            )
        })
        .collect();
    let (mut sum, mut weight) = ([0.0; 3], 0.0);
    for (c, centre) in fans {
        // Signed against the polygon's own normal, so a concave outline is still right.
        let w = dot(c, total);
        weight += w;
        for i in 0..3 {
            sum[i] += w * centre[i];
        }
    }
    if weight.abs() > 0.0 {
        sum.map(|v| v / weight)
    } else {
        let n = polygon.points.len() as f64;
        let mut mean = [0.0; 3];
        for p in &polygon.points {
            for i in 0..3 {
                mean[i] += p[i] / n;
            }
        }
        mean
    }
}

/// The arrows for `vectors` (one value per mesh cell) on `slice`, at most `max` of them, in
/// cell order. A polygon whose cell has no value is skipped. With more polygons than `max`, the
/// plane is divided into a grid of at most `max` bins and the polygon nearest each bin's centre
/// is kept, so the arrows spread evenly over the plane; the choice is deterministic.
pub fn vector_glyphs(slice: &Slice, vectors: &[[f64; 3]], max: usize) -> Vec<Glyph> {
    let n = slice.plane.normal;
    let mut all: Vec<Glyph> = slice
        .polygons
        .iter()
        .filter_map(|polygon| {
            let vector = *vectors.get(polygon.cell)?;
            let along = dot(vector, n);
            Some(Glyph {
                cell: polygon.cell,
                base: centroid(polygon),
                vector,
                in_plane: [
                    vector[0] - along * n[0],
                    vector[1] - along * n[1],
                    vector[2] - along * n[2],
                ],
            })
        })
        .collect();
    all.sort_by_key(|g| g.cell);
    if max == 0 {
        return Vec::new();
    }
    if all.len() <= max {
        return all;
    }
    let (u, v) = slice.plane.basis();
    let coords: Vec<(f64, f64)> = all
        .iter()
        .map(|g| (dot(g.base, u), dot(g.base, v)))
        .collect();
    let fold = |f: fn(f64, f64) -> f64, init: f64, pick: fn(&(f64, f64)) -> f64| {
        coords.iter().map(pick).fold(init, f)
    };
    let (u0, u1) = (
        fold(f64::min, f64::INFINITY, |c| c.0),
        fold(f64::max, f64::NEG_INFINITY, |c| c.0),
    );
    let (v0, v1) = (
        fold(f64::min, f64::INFINITY, |c| c.1),
        fold(f64::max, f64::NEG_INFINITY, |c| c.1),
    );
    let (wu, wv) = ((u1 - u0).max(0.0), (v1 - v0).max(0.0));
    // Bins nu x nv with nu * nv <= max, in proportion to the plane's extent.
    let (nu, nv) = if wu <= 0.0 && wv <= 0.0 {
        (1, 1)
    } else if wv <= wu * 1e-9 {
        (max, 1)
    } else if wu <= wv * 1e-9 {
        (1, max)
    } else {
        let nu = (((max as f64) * wu / wv).sqrt().floor() as usize).clamp(1, max);
        (nu, (max / nu).max(1))
    };
    let bin_of = |t: f64, lo: f64, w: f64, count: usize| -> usize {
        if w <= 0.0 {
            0
        } else {
            (((t - lo) / w * count as f64).floor().max(0.0) as usize).min(count - 1)
        }
    };
    // For each bin, the polygon nearest its centre (ties go to the lower cell id).
    let mut best: BTreeMap<(usize, usize), (f64, usize)> = BTreeMap::new();
    for (i, &(cu, cv)) in coords.iter().enumerate() {
        let (bu, bv) = (bin_of(cu, u0, wu, nu), bin_of(cv, v0, wv, nv));
        let centre_u = u0 + (bu as f64 + 0.5) * wu / nu as f64;
        let centre_v = v0 + (bv as f64 + 0.5) * wv / nv as f64;
        let d = (cu - centre_u).powi(2) + (cv - centre_v).powi(2);
        let entry = best.entry((bu, bv)).or_insert((d, i));
        if d < entry.0 {
            *entry = (d, i);
        }
    }
    let mut keep: Vec<usize> = best.values().map(|&(_, i)| i).collect();
    keep.sort_unstable();
    keep.into_iter().map(|i| all[i].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut_plane::{Axis, CutPlane};

    fn square(cell: usize, x: f64, y: f64, size: f64) -> SlicePolygon {
        SlicePolygon {
            cell,
            points: vec![
                [x, y, 0.0],
                [x + size, y, 0.0],
                [x + size, y + size, 0.0],
                [x, y + size, 0.0],
            ],
        }
    }

    fn z_plane() -> CutPlane {
        CutPlane::axis(Axis::Z, 0.0)
    }

    #[test]
    fn centroid_of_a_rectangle_and_an_l_shape_is_area_weighted() {
        let rect = SlicePolygon {
            cell: 0,
            points: vec![
                [0.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
                [4.0, 2.0, 0.0],
                [0.0, 2.0, 0.0],
            ],
        };
        let c = centroid(&rect);
        assert!((c[0] - 2.0).abs() < 1e-12 && (c[1] - 1.0).abs() < 1e-12);
        // An L: 2x2 square minus its top-right 1x1. Centroid (5/6, 5/6).
        let l = SlicePolygon {
            cell: 0,
            points: vec![
                [0.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 2.0, 0.0],
                [0.0, 2.0, 0.0],
            ],
        };
        let c = centroid(&l);
        assert!((c[0] - 5.0 / 6.0).abs() < 1e-12 && (c[1] - 5.0 / 6.0).abs() < 1e-12);
    }

    #[test]
    fn normal_component_is_removed_for_a_tilted_plane() {
        let plane = CutPlane::from_normal([0.0; 3], [1.0, 1.0, 0.0]).unwrap();
        let slice = Slice {
            plane,
            polygons: vec![square(0, 0.0, 0.0, 1.0)],
        };
        let g = &vector_glyphs(&slice, &[[2.0, 0.0, 3.0]], 10)[0];
        assert_eq!(g.vector, [2.0, 0.0, 3.0]);
        // Remove the component along (1,1,0)/sqrt2: (2,0,3) - 1*(1,1,0) = (1,-1,3).
        for (a, b) in g.in_plane.iter().zip([1.0, -1.0, 3.0]) {
            assert!((a - b).abs() < 1e-12, "{:?}", g.in_plane);
        }
        let along: f64 = dot(g.in_plane, plane.normal);
        assert!(along.abs() < 1e-12);
    }

    #[test]
    fn subsampling_is_bounded_even_and_deterministic() {
        let polygons: Vec<SlicePolygon> = (0..30)
            .flat_map(|i| (0..30).map(move |j| square(i * 30 + j, i as f64, j as f64, 1.0)))
            .collect();
        let slice = Slice {
            plane: z_plane(),
            polygons,
        };
        let vectors = vec![[1.0, 0.0, 0.0]; 900];
        let a = vector_glyphs(&slice, &vectors, 100);
        let b = vector_glyphs(&slice, &vectors, 100);
        assert_eq!(a, b);
        assert!(a.len() <= 100 && a.len() >= 80, "{}", a.len());
        assert!(a.windows(2).all(|w| w[0].cell < w[1].cell));
        // Spread over the whole plane, not one corner.
        let max_x = a.iter().map(|g| g.base[0]).fold(0.0, f64::max);
        let max_y = a.iter().map(|g| g.base[1]).fold(0.0, f64::max);
        assert!(max_x > 25.0 && max_y > 25.0);
        // Under the cap nothing is dropped; a polygon without a value is skipped.
        assert_eq!(vector_glyphs(&slice, &vectors, usize::MAX).len(), 900);
        assert_eq!(vector_glyphs(&slice, &vectors[..10], usize::MAX).len(), 10);
        assert!(vector_glyphs(&slice, &vectors, 0).is_empty());
    }
}
