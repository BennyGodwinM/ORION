//! PST-03: iso-surfaces. The surface where a point field equals a level, as triangles that each
//! belong to one mesh cell (so a cell field can colour them).
//!
//! Method: every polyhedral cell is split into tetrahedra. For each face of the cell and each
//! edge of that face, the tetrahedron is (cell centre, face centre, edge start, edge end); the
//! centres are plain means of their points, and carry the mean of the point values. Each
//! tetrahedron is then marched: a vertex is "above" when its value is at least the level (the
//! VTK convention), one or three above vertices give one triangle, two give a quad that is
//! split into two triangles, and crossing points are linearly interpolated along the
//! tetrahedron's edges. Every triangle is oriented so its normal points toward increasing value.
//!
//! VTK's own polyhedron contouring triangulates the cells differently, so tiny differences
//! against ParaView's contour of the same field are expected; hexahedral and tetrahedral meshes
//! give the same level set up to the interpolation inside the cell.

use crate::vtk_export::ExportMesh;
use std::collections::BTreeSet;

/// One triangle of the iso-surface, inside mesh cell `cell`.
#[derive(Clone, Debug, PartialEq)]
pub struct IsoTriangle {
    pub cell: usize,
    pub points: [[f64; 3]; 3],
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl IsoTriangle {
    pub fn area(&self) -> f64 {
        let n = cross(
            sub(self.points[1], self.points[0]),
            sub(self.points[2], self.points[0]),
        );
        0.5 * dot(n, n).sqrt()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IsoSurface {
    pub level: f64,
    pub triangles: Vec<IsoTriangle>,
}

impl IsoSurface {
    /// The total area of the surface.
    pub fn area(&self) -> f64 {
        self.triangles.iter().map(IsoTriangle::area).sum()
    }

    /// The mean of `cell_values` weighted by triangle area; `None` for an empty surface, a zero
    /// area, or a value list too short for a cell the surface crosses.
    pub fn area_weighted_mean(&self, cell_values: &[f64]) -> Option<f64> {
        let (mut weighted, mut total) = (0.0, 0.0);
        for triangle in &self.triangles {
            let area = triangle.area();
            weighted += area * cell_values.get(triangle.cell)?;
            total += area;
        }
        (total > 0.0).then_some(weighted / total)
    }
}

type Vertex = ([f64; 3], f64);

fn mean(vertices: &[Vertex]) -> Vertex {
    let n = vertices.len() as f64;
    let mut p = [0.0; 3];
    let mut v = 0.0;
    for (q, value) in vertices {
        for k in 0..3 {
            p[k] += q[k];
        }
        v += value;
    }
    ([p[0] / n, p[1] / n, p[2] / n], v / n)
}

/// The point on the edge `below` to `above` where the value reaches `level`.
fn crossing(below: Vertex, above: Vertex, level: f64) -> [f64; 3] {
    let t = (level - below.1) / (above.1 - below.1);
    [
        below.0[0] + t * (above.0[0] - below.0[0]),
        below.0[1] + t * (above.0[1] - below.0[1]),
        below.0[2] + t * (above.0[2] - below.0[2]),
    ]
}

fn push_triangle(
    out: &mut Vec<IsoTriangle>,
    cell: usize,
    mut points: [[f64; 3]; 3],
    toward_higher: [f64; 3],
) {
    let n = cross(sub(points[1], points[0]), sub(points[2], points[0]));
    if dot(n, n) <= 0.0 {
        return;
    }
    if dot(n, toward_higher) < 0.0 {
        points.swap(1, 2);
    }
    out.push(IsoTriangle { cell, points });
}

fn march_tet(out: &mut Vec<IsoTriangle>, cell: usize, tet: [Vertex; 4], level: f64) {
    let (mut above, mut below) = (Vec::new(), Vec::new());
    for vertex in tet {
        if vertex.1 >= level {
            above.push(vertex);
        } else {
            below.push(vertex);
        }
    }
    if above.is_empty() || below.is_empty() {
        return;
    }
    let toward = sub(centroid_of(&above), centroid_of(&below));
    match above.len() {
        1 | 3 => {
            let (lone, others) = if above.len() == 1 {
                (above[0], &below)
            } else {
                (below[0], &above)
            };
            let p: Vec<[f64; 3]> = others
                .iter()
                .map(|o| {
                    if above.len() == 1 {
                        crossing(*o, lone, level)
                    } else {
                        crossing(lone, *o, level)
                    }
                })
                .collect();
            push_triangle(out, cell, [p[0], p[1], p[2]], toward);
        }
        _ => {
            let c = |a: Vertex, b: Vertex| crossing(b, a, level);
            let q = [
                c(above[0], below[0]),
                c(above[0], below[1]),
                c(above[1], below[1]),
                c(above[1], below[0]),
            ];
            push_triangle(out, cell, [q[0], q[1], q[2]], toward);
            push_triangle(out, cell, [q[0], q[2], q[3]], toward);
        }
    }
}

fn centroid_of(vertices: &[Vertex]) -> [f64; 3] {
    mean(vertices).0
}

/// The surface where `point_values` (one per mesh point) equals `level`.
pub fn iso_surface(
    mesh: &ExportMesh,
    point_values: &[f64],
    level: f64,
) -> Result<IsoSurface, String> {
    if point_values.len() < mesh.points.len() {
        return Err(format!(
            "The field has {} point values but the mesh has {} points. \
             Reload the case so the mesh and the results match.",
            point_values.len(),
            mesh.points.len()
        ));
    }
    let mut cell_faces: Vec<Vec<usize>> = vec![Vec::new(); mesh.cell_count()];
    for (f, &owner) in mesh.owner.iter().enumerate() {
        cell_faces[owner].push(f);
    }
    for (f, &neighbour) in mesh.neighbour.iter().enumerate() {
        cell_faces[neighbour].push(f);
    }
    let vertex = |i: usize| -> Vertex { (mesh.points[i], point_values[i]) };
    let mut triangles = Vec::new();
    for (cell, faces) in cell_faces.iter().enumerate() {
        let unique: BTreeSet<usize> = faces
            .iter()
            .flat_map(|&f| mesh.faces[f].iter().copied())
            .collect();
        if unique.is_empty() {
            continue;
        }
        let corners: Vec<Vertex> = unique.iter().map(|&i| vertex(i)).collect();
        let cell_centre = mean(&corners);
        for &f in faces {
            let face = &mesh.faces[f];
            if face.len() < 3 {
                continue;
            }
            let face_vertices: Vec<Vertex> = face.iter().map(|&i| vertex(i)).collect();
            let face_centre = mean(&face_vertices);
            for k in 0..face.len() {
                let tet = [
                    cell_centre,
                    face_centre,
                    face_vertices[k],
                    face_vertices[(k + 1) % face.len()],
                ];
                march_tet(&mut triangles, cell, tet, level);
            }
        }
    }
    Ok(IsoSurface { level, triangles })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `nx` x `ny` x `nz` grid of hex cells of edge `h`, origin at 0.
    fn grid(nx: usize, ny: usize, nz: usize, h: f64) -> ExportMesh {
        let id = |i: usize, j: usize, k: usize| (k * (ny + 1) + j) * (nx + 1) + i;
        let mut points = Vec::new();
        for k in 0..=nz {
            for j in 0..=ny {
                for i in 0..=nx {
                    points.push([i as f64 * h, j as f64 * h, k as f64 * h]);
                }
            }
        }
        let mut seen: std::collections::BTreeMap<Vec<usize>, usize> = Default::default();
        let (mut faces, mut owner, mut neighbour_of) = (Vec::new(), Vec::new(), Vec::new());
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let cell = (k * ny + j) * nx + i;
                    let c = |a: usize, b: usize, d: usize| id(i + a, j + b, k + d);
                    let quads = [
                        [c(0, 0, 0), c(1, 0, 0), c(1, 1, 0), c(0, 1, 0)],
                        [c(0, 0, 1), c(1, 0, 1), c(1, 1, 1), c(0, 1, 1)],
                        [c(0, 0, 0), c(1, 0, 0), c(1, 0, 1), c(0, 0, 1)],
                        [c(0, 1, 0), c(1, 1, 0), c(1, 1, 1), c(0, 1, 1)],
                        [c(0, 0, 0), c(0, 1, 0), c(0, 1, 1), c(0, 0, 1)],
                        [c(1, 0, 0), c(1, 1, 0), c(1, 1, 1), c(1, 0, 1)],
                    ];
                    for q in quads {
                        let mut key = q.to_vec();
                        key.sort_unstable();
                        if let Some(&f) = seen.get(&key) {
                            neighbour_of[f] = Some(cell);
                        } else {
                            seen.insert(key, faces.len());
                            faces.push(q.to_vec());
                            owner.push(cell);
                            neighbour_of.push(None);
                        }
                    }
                }
            }
        }
        // Internal faces first, as OpenFOAM orders them.
        let mut order: Vec<usize> = (0..faces.len()).collect();
        order.sort_by_key(|&f| neighbour_of[f].is_none());
        let internal = order
            .iter()
            .take_while(|&&f| neighbour_of[f].is_some())
            .count();
        ExportMesh {
            points,
            faces: order.iter().map(|&f| faces[f].clone()).collect(),
            owner: order.iter().map(|&f| owner[f]).collect(),
            neighbour: order[..internal]
                .iter()
                .map(|&f| neighbour_of[f].unwrap())
                .collect(),
        }
    }

    #[test]
    fn test_iso_of_x_is_a_plane_with_the_exact_area_and_normal() {
        let mesh = grid(4, 3, 2, 1.0);
        let values: Vec<f64> = mesh.points.iter().map(|p| p[0]).collect();
        let iso = iso_surface(&mesh, &values, 1.3).unwrap();
        assert!(!iso.triangles.is_empty());
        assert!((iso.area() - 6.0).abs() < 1e-12, "area {}", iso.area());
        for t in &iso.triangles {
            for p in t.points {
                assert!((p[0] - 1.3).abs() < 1e-12);
            }
            let n = cross(sub(t.points[1], t.points[0]), sub(t.points[2], t.points[0]));
            assert!(n[0] > 0.0, "normal {n:?} does not point toward +x");
        }
    }

    #[test]
    fn test_iso_level_outside_the_range_is_empty() {
        let mesh = grid(4, 3, 2, 1.0);
        let values: Vec<f64> = mesh.points.iter().map(|p| p[0]).collect();
        assert!(iso_surface(&mesh, &values, 9.0)
            .unwrap()
            .triangles
            .is_empty());
        assert!(iso_surface(&mesh, &values, -1.0)
            .unwrap()
            .triangles
            .is_empty());
    }

    #[test]
    fn test_iso_of_distance_is_a_sphere() {
        let n = 12;
        let mesh = grid(n, n, n, 1.0 / n as f64);
        let c = [0.5; 3];
        let values: Vec<f64> = mesh
            .points
            .iter()
            .map(|p| dot(sub(*p, c), sub(*p, c)).sqrt())
            .collect();
        let r = 0.3;
        let area = iso_surface(&mesh, &values, r).unwrap().area();
        let exact = 4.0 * std::f64::consts::PI * r * r;
        assert!(
            (area - exact).abs() / exact < 0.05,
            "area {area} vs {exact}"
        );
    }

    #[test]
    fn test_area_weighted_mean_of_a_constant_is_the_constant() {
        let mesh = grid(4, 3, 2, 1.0);
        let values: Vec<f64> = mesh.points.iter().map(|p| p[0]).collect();
        let iso = iso_surface(&mesh, &values, 1.3).unwrap();
        let cells = vec![7.5; mesh.cell_count()];
        let m = iso.area_weighted_mean(&cells).unwrap();
        assert!((m - 7.5).abs() < 1e-12);
        assert!(iso.area_weighted_mean(&[1.0]).is_none());
    }

    #[test]
    fn test_short_point_values_name_the_problem_and_fix() {
        let mesh = grid(2, 2, 2, 1.0);
        let err = iso_surface(&mesh, &[0.0], 0.5).unwrap_err();
        assert!(err.contains("Reload the case"), "{err}");
    }
}
