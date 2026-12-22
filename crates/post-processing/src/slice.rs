//! MON-15 / PST-03: slices the mesh with a cut plane. Each cell the plane crosses gives one
//! polygon (the plane's section of the cell) that carries the cell's own value, the same as
//! ParaView's `vtkCutter` on cell data.
//!
//! A point exactly on the plane counts as on the positive side, as `vtkCutter` does, so a plane
//! through a set of faces cuts the cells behind those faces once and the cells in front of them
//! not at all: no cell is counted twice or lost.

use crate::cut_plane::CutPlane;
use crate::vtk_export::ExportMesh;
use std::collections::BTreeSet;

/// The section of one cell.
#[derive(Clone, Debug, PartialEq)]
pub struct SlicePolygon {
    pub cell: usize,
    /// At least three points, in winding order around the polygon.
    pub points: Vec<[f64; 3]>,
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl SlicePolygon {
    pub fn area(&self) -> f64 {
        let p0 = self.points[0];
        let mut sum = [0.0; 3];
        for k in 1..self.points.len() - 1 {
            let a = self.points[k];
            let b = self.points[k + 1];
            let c = cross(
                [a[0] - p0[0], a[1] - p0[1], a[2] - p0[2]],
                [b[0] - p0[0], b[1] - p0[1], b[2] - p0[2]],
            );
            sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
        }
        0.5 * (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub plane: CutPlane,
    pub polygons: Vec<SlicePolygon>,
}

impl Slice {
    pub fn cell_count(&self) -> usize {
        self.polygons.len()
    }

    /// The total area of the section.
    pub fn area(&self) -> f64 {
        self.polygons.iter().map(SlicePolygon::area).sum()
    }

    /// The mean of `cell_values` weighted by polygon area; `None` for an empty slice, a zero
    /// area, or a value list too short for a sliced cell.
    pub fn area_weighted_mean(&self, cell_values: &[f64]) -> Option<f64> {
        let (mut weighted, mut total) = (0.0, 0.0);
        for polygon in &self.polygons {
            let area = polygon.area();
            weighted += area * cell_values.get(polygon.cell)?;
            total += area;
        }
        (total > 0.0).then_some(weighted / total)
    }
}

/// Slices `mesh` with `plane`.
pub fn slice(mesh: &ExportMesh, plane: CutPlane) -> Result<Slice, String> {
    slice_impl(mesh, plane, None).map(|(slice, _)| slice)
}

/// A slice whose polygon vertices carry a point value, linearly interpolated along the mesh edge
/// each vertex lies on (or the mesh point's own value for a vertex on the plane): what
/// `vtkCutter` does with point data. `values[k][i]` belongs to `slice.polygons[k].points[i]`.
#[derive(Clone, Debug, PartialEq)]
pub struct ValuedSlice {
    pub slice: Slice,
    pub values: Vec<Vec<f64>>,
}

/// Slices `mesh` with `plane`, carrying `point_values` (one per mesh point, e.g. from
/// `contours::cell_to_point`) onto the polygon vertices.
pub fn slice_point_values(
    mesh: &ExportMesh,
    plane: CutPlane,
    point_values: &[f64],
) -> Result<ValuedSlice, String> {
    mesh.check()?;
    if point_values.len() != mesh.points.len() {
        return Err(format!(
            "The point values do not match the mesh ({} values for {} points). Reload the \
             results, then try again.",
            point_values.len(),
            mesh.points.len()
        ));
    }
    let (slice, values) = slice_impl(mesh, plane, Some(point_values))?;
    Ok(ValuedSlice { slice, values })
}

fn slice_impl(
    mesh: &ExportMesh,
    plane: CutPlane,
    point_values: Option<&[f64]>,
) -> Result<(Slice, Vec<Vec<f64>>), String> {
    mesh.check()?;
    let cell_count = mesh.cell_count();
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.points {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    let extent = (0..3).map(|i| max[i] - min[i]).fold(0.0_f64, f64::max);
    let tol = if extent.is_finite() {
        extent * 1e-12
    } else {
        0.0
    };
    // A point within `tol` of the plane is snapped onto it.
    let distance: Vec<f64> = mesh
        .points
        .iter()
        .map(|&p| {
            let d = plane.signed_distance(p);
            if d.abs() <= tol {
                0.0
            } else {
                d
            }
        })
        .collect();

    let mut cell_edges: Vec<BTreeSet<(usize, usize)>> = vec![BTreeSet::new(); cell_count];
    for (f, face) in mesh.faces.iter().enumerate() {
        let owners = [Some(mesh.owner[f]), mesh.neighbour.get(f).copied()];
        for cell in owners.into_iter().flatten() {
            for k in 0..face.len() {
                let (a, b) = (face[k], face[(k + 1) % face.len()]);
                cell_edges[cell].insert((a.min(b), a.max(b)));
            }
        }
    }

    let mut polygons = Vec::new();
    let mut polygon_values = Vec::new();
    for (cell, edges) in cell_edges.iter().enumerate() {
        let mut points: Vec<[f64; 3]> = Vec::new();
        let mut values: Vec<f64> = Vec::new();
        let (mut above, mut below) = (false, false);
        for &(a, b) in edges {
            let (da, db) = (distance[a], distance[b]);
            above |= da >= 0.0 || db >= 0.0;
            below |= da < 0.0 || db < 0.0;
            if (da >= 0.0) == (db >= 0.0) {
                continue;
            }
            let t = da / (da - db);
            let (pa, pb) = (mesh.points[a], mesh.points[b]);
            let point = [
                pa[0] + t * (pb[0] - pa[0]),
                pa[1] + t * (pb[1] - pa[1]),
                pa[2] + t * (pb[2] - pa[2]),
            ];
            if !points
                .iter()
                .any(|q| (0..3).all(|i| (q[i] - point[i]).abs() <= tol.max(1e-14)))
            {
                points.push(point);
                if let Some(pv) = point_values {
                    values.push(pv[a] + t * (pv[b] - pv[a]));
                }
            }
        }
        if !(above && below) || points.len() < 3 {
            continue;
        }
        let unordered = points.clone();
        plane.order_around_centroid(&mut points);
        if point_values.is_some() {
            // Ordering only permutes the points, so each is found again exactly.
            polygon_values.push(
                points
                    .iter()
                    .map(|p| values[unordered.iter().position(|q| q == p).unwrap_or(0)])
                    .collect(),
            );
        }
        polygons.push(SlicePolygon { cell, points });
    }
    Ok((Slice { plane, polygons }, polygon_values))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cut_plane::Axis;

    /// A box from the origin to (`nx` * dx, `ny`, `nz`) of unit-height hex cells, cell size
    /// `dx` in x and 1 / ny in y.
    pub(crate) fn box_mesh(nx: usize, ny: usize, size: [f64; 3]) -> ExportMesh {
        let (dx, dy, dz) = (size[0] / nx as f64, size[1] / ny as f64, size[2]);
        let id = |i: usize, j: usize, k: usize| (k * (ny + 1) + j) * (nx + 1) + i;
        let mut points = Vec::new();
        for k in 0..2 {
            for j in 0..=ny {
                for i in 0..=nx {
                    points.push([i as f64 * dx, j as f64 * dy, k as f64 * dz]);
                }
            }
        }
        let cell = |i: usize, j: usize| j * nx + i;
        let mut faces = Vec::new();
        let (mut owner, mut neighbour) = (Vec::new(), Vec::new());
        // Internal faces first, as OpenFOAM orders them.
        for j in 0..ny {
            for i in 0..nx {
                if i + 1 < nx {
                    faces.push(vec![
                        id(i + 1, j, 0),
                        id(i + 1, j + 1, 0),
                        id(i + 1, j + 1, 1),
                        id(i + 1, j, 1),
                    ]);
                    owner.push(cell(i, j));
                    neighbour.push(cell(i + 1, j));
                }
                if j + 1 < ny {
                    faces.push(vec![
                        id(i, j + 1, 0),
                        id(i + 1, j + 1, 0),
                        id(i + 1, j + 1, 1),
                        id(i, j + 1, 1),
                    ]);
                    owner.push(cell(i, j));
                    neighbour.push(cell(i, j + 1));
                }
            }
        }
        for j in 0..ny {
            for i in 0..nx {
                let c = cell(i, j);
                let quads = [
                    [id(i, j, 0), id(i + 1, j, 0), id(i + 1, j, 1), id(i, j, 1)],
                    [
                        id(i, j + 1, 0),
                        id(i + 1, j + 1, 0),
                        id(i + 1, j + 1, 1),
                        id(i, j + 1, 1),
                    ],
                    [
                        id(i, j, 0),
                        id(i + 1, j, 0),
                        id(i + 1, j + 1, 0),
                        id(i, j + 1, 0),
                    ],
                    [
                        id(i, j, 1),
                        id(i + 1, j, 1),
                        id(i + 1, j + 1, 1),
                        id(i, j + 1, 1),
                    ],
                    [id(i, j, 0), id(i, j + 1, 0), id(i, j + 1, 1), id(i, j, 1)],
                    [
                        id(i + 1, j, 0),
                        id(i + 1, j + 1, 0),
                        id(i + 1, j + 1, 1),
                        id(i + 1, j, 1),
                    ],
                ];
                // Only boundary faces: skip the ones an internal face already covers.
                let skip = [j > 0, j + 1 < ny, false, false, i > 0, i + 1 < nx];
                for (q, s) in quads.iter().zip(skip) {
                    if !s {
                        faces.push(q.to_vec());
                        owner.push(c);
                    }
                }
            }
        }
        ExportMesh {
            points,
            faces,
            owner,
            neighbour,
        }
    }

    /// MON-15: x = 1.0 on a 4 x 2 x 1 box of 2 x 1 x 1 cuts at x = 1.0 within 0.01 percent
    /// (here exactly) and the section's area is the box's cross-section.
    #[test]
    fn test_slice_at_x_equals_one_is_on_the_plane_with_the_exact_area() {
        let mesh = box_mesh(8, 2, [2.0, 1.0, 1.0]);
        let s = slice(&mesh, CutPlane::axis(Axis::X, 1.0)).unwrap();
        assert_eq!(s.cell_count(), 2);
        for p in s.polygons.iter().flat_map(|p| &p.points) {
            assert!((p[0] - 1.0).abs() <= 1e-4 * 1.0 * 1e-2 + 1e-12, "{p:?}");
        }
        assert!((s.area() - 1.0).abs() < 1e-12, "{}", s.area());
    }

    #[test]
    fn test_slice_between_nodes_cuts_each_cell_once() {
        let mesh = box_mesh(4, 2, [2.0, 1.0, 1.0]);
        let s = slice(&mesh, CutPlane::axis(Axis::X, 0.7)).unwrap();
        assert_eq!(s.cell_count(), 2);
        assert!((s.area() - 1.0).abs() < 1e-12);
        assert!(s
            .polygons
            .iter()
            .flat_map(|p| &p.points)
            .all(|p| (p[0] - 0.7).abs() < 1e-12));
        let values: Vec<f64> = (0..8).map(|c| c as f64).collect();
        // Cells 1 and 5: the second column (x between 0.5 and 1.0) in both rows.
        let mut cells: Vec<usize> = s.polygons.iter().map(|p| p.cell).collect();
        cells.sort();
        assert_eq!(cells, vec![1, 5]);
        assert!((s.area_weighted_mean(&values).unwrap() - 3.0).abs() < 1e-12);
    }

    /// A plane through a layer of nodes (the faces between two columns) is not double counted:
    /// the section is the cross-section once.
    #[test]
    fn test_plane_through_a_face_set_is_not_double_counted() {
        let mesh = box_mesh(4, 2, [2.0, 1.0, 1.0]);
        let s = slice(&mesh, CutPlane::axis(Axis::X, 1.0)).unwrap();
        assert_eq!(s.cell_count(), 2);
        assert!((s.area() - 1.0).abs() < 1e-12);
        let mut cells: Vec<usize> = s.polygons.iter().map(|p| p.cell).collect();
        cells.sort();
        cells.dedup();
        assert_eq!(cells.len(), 2);
    }

    /// A 45-degree plane through a 2 x 1 x 1 box at x + y = 1 cuts a rectangle of
    /// sqrt(2) x 1.
    #[test]
    fn test_tilted_plane_gives_the_analytic_area() {
        let mesh = box_mesh(8, 4, [2.0, 1.0, 1.0]);
        let plane = CutPlane::from_normal([0.5, 0.5, 0.0], [1.0, 1.0, 0.0]).unwrap();
        let s = slice(&mesh, plane).unwrap();
        assert!(s.cell_count() > 0);
        // x + y = 1 runs from (1,0) to (0,1): length sqrt(2), times the depth 1.
        assert!((s.area() - 2.0_f64.sqrt()).abs() < 1e-12, "{}", s.area());
        for p in s.polygons.iter().flat_map(|p| &p.points) {
            assert!(plane.signed_distance(*p).abs() < 1e-12);
        }
    }

    #[test]
    fn test_plane_outside_the_mesh_gives_an_empty_slice() {
        let mesh = box_mesh(4, 2, [2.0, 1.0, 1.0]);
        let s = slice(&mesh, CutPlane::axis(Axis::X, 3.0)).unwrap();
        assert_eq!(s.cell_count(), 0);
        assert_eq!(s.area(), 0.0);
        assert!(s.area_weighted_mean(&[0.0; 8]).is_none());
        // On the far boundary the last column is cut once, at its own face.
        let s = slice(&mesh, CutPlane::axis(Axis::X, 2.0)).unwrap();
        assert_eq!(s.cell_count(), 2);
        assert!((s.area() - 1.0).abs() < 1e-12);
        let s = slice(&mesh, CutPlane::axis(Axis::X, 0.0)).unwrap();
        assert_eq!(s.cell_count(), 0);
    }
}
