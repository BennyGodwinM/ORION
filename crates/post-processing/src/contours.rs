//! PST-03 (contours): contour lines of a scalar on the cut plane.
//!
//! The scalar is cell data, so it is first averaged onto the mesh points (`cell_to_point`, the
//! same as VTK's `vtkCellDataToPointData`), carried onto the slice's polygon vertices by linear
//! interpolation along the mesh edges (`slice::slice_point_values`, what `vtkCutter` does), and
//! each polygon is then marched for the levels (`contour_lines`, what `vtkContourFilter` does
//! on the cut surface).

use crate::slice::ValuedSlice;
use crate::vtk_export::ExportMesh;

/// One piece of a contour line, inside a single polygon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContourSegment {
    pub level: f64,
    pub a: [f64; 3],
    pub b: [f64; 3],
}

impl ContourSegment {
    pub fn length(&self) -> f64 {
        (0..3)
            .map(|i| (self.b[i] - self.a[i]).powi(2))
            .sum::<f64>()
            .sqrt()
    }
}

/// Each mesh point's value: the plain average of the cells that use it (a cell counted once
/// per point however many of its faces contain the point). A point no cell uses gets 0.
/// `cell_values` shorter than the mesh's cell count gives an empty list.
pub fn cell_to_point(mesh: &ExportMesh, cell_values: &[f64]) -> Vec<f64> {
    if cell_values.len() < mesh.cell_count() {
        return Vec::new();
    }
    let mut cells: Vec<Vec<usize>> = vec![Vec::new(); mesh.points.len()];
    for (f, face) in mesh.faces.iter().enumerate() {
        let users = [Some(mesh.owner[f]), mesh.neighbour.get(f).copied()];
        for cell in users.into_iter().flatten() {
            for &p in face {
                if let Some(list) = cells.get_mut(p) {
                    list.push(cell);
                }
            }
        }
    }
    cells
        .into_iter()
        .map(|mut list| {
            list.sort_unstable();
            list.dedup();
            if list.is_empty() {
                0.0
            } else {
                list.iter().map(|&c| cell_values[c]).sum::<f64>() / list.len() as f64
            }
        })
        .collect()
}

/// `n` levels strictly inside `(min, max)`, evenly spaced: ParaView's "Generate range" without
/// the two ends. Empty for `n == 0` or a range that is not increasing.
pub fn even_levels(min: f64, max: f64, n: usize) -> Vec<f64> {
    if n == 0
        || max.partial_cmp(&min) != Some(std::cmp::Ordering::Greater)
        || !min.is_finite()
        || !max.is_finite()
    {
        return Vec::new();
    }
    (1..=n)
        .map(|i| min + (max - min) * i as f64 / (n + 1) as f64)
        .collect()
}

/// The smallest and largest vertex value of the slice; `None` when it has no vertices.
pub fn value_range(slice: &ValuedSlice) -> Option<(f64, f64)> {
    let mut all = slice.values.iter().flatten().copied();
    let first = all.next()?;
    Some(all.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v))))
}

/// The contour segments of every polygon for every level. A vertex counts as at or above a
/// level when its value is `>=` it (VTK's convention), so a level through a vertex is not
/// found twice. Crossings are found edge by edge around the polygon and paired in that order
/// (1st with 2nd, 3rd with 4th, ...). A polygon with four or more crossings is the ambiguous
/// saddle of marching squares; consecutive pairing cuts off the corner of each lower (or
/// higher) vertex in turn, one fixed choice of the two valid ones, and `vtkQuad::Contour`
/// makes a similar fixed choice. Segments of zero length are dropped.
pub fn contour_lines(slice: &ValuedSlice, levels: &[f64]) -> Vec<ContourSegment> {
    let mut out = Vec::new();
    for (polygon, values) in slice.slice.polygons.iter().zip(&slice.values) {
        let n = polygon.points.len();
        if values.len() != n {
            continue;
        }
        for &level in levels {
            let mut crossings: Vec<[f64; 3]> = Vec::new();
            for i in 0..n {
                let j = (i + 1) % n;
                let (vi, vj) = (values[i], values[j]);
                if (vi >= level) == (vj >= level) {
                    continue;
                }
                let t = (level - vi) / (vj - vi);
                let (pi, pj) = (polygon.points[i], polygon.points[j]);
                crossings.push([
                    pi[0] + t * (pj[0] - pi[0]),
                    pi[1] + t * (pj[1] - pi[1]),
                    pi[2] + t * (pj[2] - pi[2]),
                ]);
            }
            for pair in crossings.as_chunks::<2>().0.iter() {
                let segment = ContourSegment {
                    level,
                    a: pair[0],
                    b: pair[1],
                };
                if segment.length() > 0.0 {
                    out.push(segment);
                }
            }
        }
    }
    out
}

/// The summed length of the segments at `level`.
pub fn total_length(segments: &[ContourSegment], level: f64) -> f64 {
    segments
        .iter()
        .filter(|s| s.level == level)
        .map(ContourSegment::length)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut_plane::{Axis, CutPlane};
    use crate::slice::slice_point_values;
    use crate::slice::tests::box_mesh;

    #[test]
    fn test_cell_to_point_averages_the_cells_that_use_each_point() {
        // Two unit cubes side by side along x: 12 points, the 4 shared ones see both cells.
        let mesh = box_mesh(2, 1, [2.0, 1.0, 1.0]);
        let p = cell_to_point(&mesh, &[1.0, 3.0]);
        assert_eq!(p.len(), 12);
        for (point, v) in mesh.points.iter().zip(&p) {
            let want = if point[0] < 0.5 {
                1.0
            } else if point[0] > 1.5 {
                3.0
            } else {
                2.0
            };
            assert_eq!(*v, want, "{point:?}");
        }
        assert!(cell_to_point(&mesh, &[1.0]).is_empty());
    }

    #[test]
    fn test_even_levels_are_strictly_inside_the_range() {
        let l = even_levels(0.0, 10.0, 4);
        assert_eq!(l.len(), 4);
        for (got, want) in l.iter().zip([2.0, 4.0, 6.0, 8.0]) {
            assert!((got - want).abs() < 1e-12);
        }
        assert!(even_levels(1.0, 1.0, 3).is_empty());
        assert!(even_levels(0.0, 1.0, 0).is_empty());
    }

    /// A field linear in y on a 4 x 4 x 1 box, cut at z = 0.5: every contour is the straight
    /// line y = level across the full 4 m width.
    #[test]
    fn test_a_linear_field_gives_straight_lines_of_the_analytic_length() {
        let mesh = box_mesh(8, 8, [4.0, 4.0, 1.0]);
        // The point value is the point's own y: set it directly so the field is exactly linear.
        let point_values: Vec<f64> = mesh.points.iter().map(|p| p[1]).collect();
        let s = slice_point_values(&mesh, CutPlane::axis(Axis::Z, 0.5), &point_values).unwrap();
        let (lo, hi) = value_range(&s).unwrap();
        assert!((lo - 0.0).abs() < 1e-12 && (hi - 4.0).abs() < 1e-12);
        let levels = even_levels(lo, hi, 3);
        let lines = contour_lines(&s, &levels);
        for &level in &levels {
            assert!((total_length(&lines, level) - 4.0).abs() < 1e-9, "{level}");
            for seg in lines.iter().filter(|g| g.level == level) {
                assert!((seg.a[1] - level).abs() < 1e-9 && (seg.b[1] - level).abs() < 1e-9);
            }
        }
        // A level on a vertex row (y = 2) is found once, not twice.
        let on_nodes = contour_lines(&s, &[2.0]);
        assert!((total_length(&on_nodes, 2.0) - 4.0).abs() < 1e-9);
    }

    #[test]
    fn test_levels_outside_the_values_give_no_segments() {
        let mesh = box_mesh(2, 2, [1.0, 1.0, 1.0]);
        let s = slice_point_values(&mesh, CutPlane::axis(Axis::Z, 0.5), &[1.0; 18]).unwrap();
        assert!(contour_lines(&s, &[0.5, 1.5]).is_empty());
        assert!(slice_point_values(&mesh, CutPlane::axis(Axis::Z, 0.5), &[1.0]).is_err());
    }

    #[test]
    fn test_a_saddle_polygon_gives_two_segments() {
        use crate::slice::{Slice, SlicePolygon};
        let plane = CutPlane::axis(Axis::Z, 0.0);
        let s = ValuedSlice {
            slice: Slice {
                plane,
                polygons: vec![SlicePolygon {
                    cell: 0,
                    points: vec![
                        [0.0, 0.0, 0.0],
                        [1.0, 0.0, 0.0],
                        [1.0, 1.0, 0.0],
                        [0.0, 1.0, 0.0],
                    ],
                }],
            },
            values: vec![vec![0.0, 1.0, 0.0, 1.0]],
        };
        assert_eq!(contour_lines(&s, &[0.5]).len(), 2);
    }
}
