//! PST-03: clips the mesh with a cut plane. The kept region is the plane's negative side (the
//! side the 3D view keeps when a cut plane is shown, and ParaView's Clip filter with its default
//! "Invert"): every cell wholly on that side is kept whole, and every cell the plane crosses is
//! cut into the polyhedron on that side (its faces clipped, closed by the plane's section of the
//! cell), as `vtkTableBasedClipDataSet` does with a plane. Each kept piece carries its cell's own
//! value, so the clip's volume and volume-weighted mean can be checked against ParaView.
//!
//! A point within a hair of the plane (1e-12 of the mesh extent) counts as on it: a cell with
//! every point on the plane or behind it is kept whole, and a cell with every point on the plane
//! or in front of it is left out, so a plane through a set of faces keeps the cells behind
//! them whole and cuts none.

use crate::cut_plane::CutPlane;
use crate::vtk_export::ExportMesh;

/// One cell the plane crosses: the polygons that bound its kept part, each wound so that its
/// normal points out of the part.
#[derive(Clone, Debug, PartialEq)]
pub struct ClippedCell {
    pub cell: usize,
    pub faces: Vec<Vec<[f64; 3]>>,
}

impl ClippedCell {
    /// The volume of the kept part.
    pub fn volume(&self) -> f64 {
        closed_volume(self.faces.iter().map(|f| f.as_slice()))
    }
}

/// The clipped mesh: the whole cells kept, the cut cells with their kept parts, and every
/// kept cell's volume.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub plane: CutPlane,
    /// Cells wholly on the kept side, in cell order.
    pub whole_cells: Vec<usize>,
    /// Cells the plane crosses, in cell order.
    pub cut_cells: Vec<ClippedCell>,
    /// (cell, kept volume) for every kept cell, whole or cut, in cell order.
    pub volumes: Vec<(usize, f64)>,
}

impl Clip {
    /// How many cells are kept (whole or cut).
    pub fn cell_count(&self) -> usize {
        self.volumes.len()
    }

    /// The volume of the kept region.
    pub fn volume(&self) -> f64 {
        self.volumes.iter().map(|(_, v)| v).sum()
    }

    /// The mean of `cell_values` weighted by kept volume; `None` for an empty clip, a zero
    /// volume, or a value list too short for a kept cell.
    pub fn volume_weighted_mean(&self, cell_values: &[f64]) -> Option<f64> {
        let (mut weighted, mut total) = (0.0, 0.0);
        for &(cell, volume) in &self.volumes {
            weighted += volume * cell_values.get(cell)?;
            total += volume;
        }
        (total > 0.0).then_some(weighted / total)
    }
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

/// The area vector of a polygon (fan from its first point).
fn area_vector(points: &[[f64; 3]]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for k in 1..points.len().saturating_sub(1) {
        let c = cross(sub(points[k], points[0]), sub(points[k + 1], points[0]));
        sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
    }
    sum.map(|c| 0.5 * c)
}

/// The volume a closed, outward-wound set of polygons encloses (divergence theorem over the
/// fan triangles of each face, about the first point for accuracy).
fn closed_volume<'a>(faces: impl Iterator<Item = &'a [[f64; 3]]> + Clone) -> f64 {
    let Some(reference) = faces.clone().find_map(|f| f.first().copied()) else {
        return 0.0;
    };
    let mut six_v = 0.0;
    for face in faces {
        if face.len() < 3 {
            continue;
        }
        let p0 = sub(face[0], reference);
        for k in 1..face.len() - 1 {
            let (a, b) = (sub(face[k], reference), sub(face[k + 1], reference));
            six_v += dot(p0, cross(a, b));
        }
    }
    six_v / 6.0
}

/// Clips `mesh` with `plane`, keeping its negative side.
pub fn clip(mesh: &ExportMesh, plane: CutPlane) -> Result<Clip, String> {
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

    // Each cell's faces, wound outward (OpenFOAM faces point out of their owner).
    let mut cell_faces: Vec<Vec<(usize, bool)>> = vec![Vec::new(); cell_count];
    for f in 0..mesh.faces.len() {
        cell_faces[mesh.owner[f]].push((f, false));
        if let Some(&n) = mesh.neighbour.get(f) {
            cell_faces[n].push((f, true));
        }
    }
    // Faces are turned to point away from the cell's point centroid, so a mesh whose faces
    // do not follow OpenFOAM's owner rule still gives positive volumes.
    let outward = |f: usize, reversed: bool, centre: [f64; 3]| -> Vec<usize> {
        let mut ids = mesh.faces[f].clone();
        if reversed {
            ids.reverse();
        }
        let points: Vec<[f64; 3]> = ids.iter().map(|&p| mesh.points[p]).collect();
        let n = points.len().max(1) as f64;
        let face_centre = points
            .iter()
            .fold([0.0; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]])
            .map(|c| c / n);
        if dot(area_vector(&points), sub(face_centre, centre)) < 0.0 {
            ids.reverse();
        }
        ids
    };

    let mut whole_cells = Vec::new();
    let mut cut_cells = Vec::new();
    let mut volumes = Vec::new();
    for (cell, faces) in cell_faces.iter().enumerate() {
        let ids = || {
            faces
                .iter()
                .flat_map(|&(f, _)| mesh.faces[f].iter().copied())
        };
        let any_behind = ids().any(|p| distance[p] < 0.0);
        let any_front = ids().any(|p| distance[p] > 0.0);
        if !any_behind {
            continue;
        }
        let mut unique: Vec<usize> = ids().collect();
        unique.sort_unstable();
        unique.dedup();
        let centre = unique
            .iter()
            .fold([0.0; 3], |s, &p| {
                let q = mesh.points[p];
                [s[0] + q[0], s[1] + q[1], s[2] + q[2]]
            })
            .map(|c| c / unique.len().max(1) as f64);
        if !any_front {
            let polygons: Vec<Vec<[f64; 3]>> = faces
                .iter()
                .map(|&(f, r)| {
                    outward(f, r, centre)
                        .iter()
                        .map(|&p| mesh.points[p])
                        .collect()
                })
                .collect();
            whole_cells.push(cell);
            volumes.push((cell, closed_volume(polygons.iter().map(|f| f.as_slice()))));
            continue;
        }
        // Cut: clip each face to the kept side (Sutherland-Hodgman), collecting the points
        // where its edges meet the plane, then close the part with the section polygon.
        let mut kept_faces = Vec::new();
        let mut section: Vec<[f64; 3]> = Vec::new();
        let add_section = |q: [f64; 3], section: &mut Vec<[f64; 3]>| {
            if !section
                .iter()
                .any(|s| (0..3).all(|i| (s[i] - q[i]).abs() <= tol.max(1e-14)))
            {
                section.push(q);
            }
        };
        for &(f, reversed) in faces {
            let face = outward(f, reversed, centre);
            let mut kept: Vec<[f64; 3]> = Vec::new();
            for k in 0..face.len() {
                let (a, b) = (face[k], face[(k + 1) % face.len()]);
                let (da, db) = (distance[a], distance[b]);
                let (pa, pb) = (mesh.points[a], mesh.points[b]);
                if da <= 0.0 {
                    kept.push(pa);
                    if da == 0.0 {
                        add_section(pa, &mut section);
                    }
                }
                if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
                    let t = da / (da - db);
                    let q = [
                        pa[0] + t * (pb[0] - pa[0]),
                        pa[1] + t * (pb[1] - pa[1]),
                        pa[2] + t * (pb[2] - pa[2]),
                    ];
                    kept.push(q);
                    add_section(q, &mut section);
                }
            }
            if kept.len() >= 3 {
                kept_faces.push(kept);
            }
        }
        if section.len() >= 3 {
            plane.order_around_centroid(&mut section);
            // The section closes the kept (negative) side, so it faces along the normal.
            if dot(area_vector(&section), plane.normal) < 0.0 {
                section.reverse();
            }
            kept_faces.push(section);
        }
        let part = ClippedCell {
            cell,
            faces: kept_faces,
        };
        volumes.push((cell, part.volume()));
        cut_cells.push(part);
    }
    Ok(Clip {
        plane,
        whole_cells,
        cut_cells,
        volumes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut_plane::Axis;
    use crate::slice::tests::box_mesh;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn an_axis_plane_keeps_whole_cells_behind_it_and_cuts_the_crossed_ones() {
        // 4 x 2 cells over 2 x 1 x 0.5: cells are 0.5 wide in x.
        let mesh = box_mesh(4, 2, [2.0, 1.0, 0.5]);
        let clip = clip(&mesh, CutPlane::axis(Axis::X, 0.75)).unwrap();
        // x < 0.5 whole (column 0), x in (0.5, 1.0) cut (column 1).
        assert_eq!(clip.whole_cells, vec![0, 4]);
        assert_eq!(
            clip.cut_cells.iter().map(|c| c.cell).collect::<Vec<_>>(),
            vec![1, 5]
        );
        assert!(close(clip.volume(), 0.75 * 1.0 * 0.5), "{}", clip.volume());
        for part in &clip.cut_cells {
            assert!(close(part.volume(), 0.25 * 0.5 * 0.5));
        }
        // A field equal to the cell index: whole 0 and 4 (0.125 each), cut 1 and 5 (0.0625).
        let values: Vec<f64> = (0..8).map(|c| c as f64).collect();
        let mean = clip.volume_weighted_mean(&values).unwrap();
        let expect = (0.125 * (0.0 + 4.0) + 0.0625 * (1.0 + 5.0)) / 0.375;
        assert!(close(mean, expect), "{mean} vs {expect}");
    }

    #[test]
    fn a_plane_on_a_face_layer_cuts_nothing_and_an_oblique_plane_keeps_the_exact_volume() {
        let mesh = box_mesh(4, 2, [2.0, 1.0, 0.5]);
        let on_faces = clip(&mesh, CutPlane::axis(Axis::X, 1.0)).unwrap();
        assert!(on_faces.cut_cells.is_empty());
        assert_eq!(on_faces.whole_cells, vec![0, 1, 4, 5]);
        assert!(close(on_faces.volume(), 0.5));
        // The plane x + y = 1.5 keeps the part of the 2 x 1 rectangle with x + y < 1.5:
        // area = integral over y in [0, 1] of (1.5 - y) dy = 1.0, times the 0.5 depth.
        let oblique = clip(
            &mesh,
            CutPlane::from_normal([1.5, 0.0, 0.0], [1.0, 1.0, 0.0]).unwrap(),
        )
        .unwrap();
        assert!(close(oblique.volume(), 1.0 * 0.5), "{}", oblique.volume());
        // Every part is closed: its outward area vectors sum to zero.
        for part in &oblique.cut_cells {
            let sum = part
                .faces
                .iter()
                .map(|f| area_vector(f))
                .fold([0.0; 3], |s, a| [s[0] + a[0], s[1] + a[1], s[2] + a[2]]);
            assert!(sum.iter().all(|c| c.abs() < 1e-12), "{sum:?}");
            assert!(part.volume() > 0.0);
        }
        // Whole cells' volumes are positive (outward winding) and add up with the cut parts.
        let full = clip(&mesh, CutPlane::axis(Axis::X, 5.0)).unwrap();
        assert_eq!(full.cell_count(), 8);
        assert!(close(full.volume(), 1.0));
        let none = clip(&mesh, CutPlane::axis(Axis::X, -1.0)).unwrap();
        assert_eq!(none.cell_count(), 0);
        assert_eq!(none.volume_weighted_mean(&[0.0; 8]), None);
    }
}
