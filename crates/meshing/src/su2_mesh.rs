//! INT-11: a case's 2D OpenFOAM mesh as an SU2 `.su2` mesh file, so the same project can be run
//! in SU2. SU2 meshes are 2D with `NDIME= 2`; an OpenFOAM 2D case is one layer of hexahedra
//! between two `empty` patches, so the file takes the plane at the smallest z: every cell becomes
//! a quadrilateral from its face on that plane, and every other patch becomes a marker of line
//! elements (the patch's faces cut at the plane). The marker names are the patch names.
//!
//! Quadrilaterals are written counter-clockwise seen from +z, and boundary lines with the cell
//! on their left, the orientation SU2 expects. A mesh that is not one layer thick, or has a cell
//! that is not a hexahedron, is refused with the way out.

use crate::patch_faces::read_boundary;
use crate::poly_topology::PolyTopology;
use std::collections::BTreeMap;
use std::path::Path;

/// The patches an OpenFOAM 2D case marks `empty`: they carry no SU2 marker.
const EMPTY_TYPES: [&str; 2] = ["empty", "wedge"];

/// The number of quadrilaterals and the markers (name, line count) of an SU2 mesh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Su2Summary {
    pub cells: usize,
    pub points: usize,
    pub markers: BTreeMap<String, usize>,
}

fn plane_tolerance(points: &[[f64; 3]]) -> (f64, f64) {
    let zmin = points.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let zmax = points
        .iter()
        .map(|p| p[2])
        .fold(f64::NEG_INFINITY, f64::max);
    (zmin, 1e-9 * (zmax - zmin).abs().max(1e-30))
}

/// The case's mesh as the text of an SU2 `.su2` file, and what it holds.
pub fn su2_text(case_dir: &Path) -> Result<(String, Su2Summary), String> {
    let topology = PolyTopology::load(case_dir)?;
    let patches = read_boundary(case_dir)?;
    let (zmin, tol) = plane_tolerance(&topology.points);
    let on_plane = |v: usize| (topology.points[v][2] - zmin).abs() <= tol;
    let n_cells = topology.n_cells();
    // The face of each cell on the z-min plane (every vertex on the plane), and the cell's
    // vertex count to refuse anything that is not a hexahedron.
    let mut plane_face: Vec<Option<usize>> = vec![None; n_cells];
    let mut face_count = vec![0usize; n_cells];
    for (f, face) in topology.faces.iter().enumerate() {
        let owner = topology.owner[f];
        face_count[owner] += 1;
        if let Some(&n) = topology.neighbour.get(f) {
            face_count[n] += 1;
        }
        if face.len() == 4 && face.iter().all(|&v| on_plane(v)) {
            plane_face[owner] = Some(f);
            if let Some(&n) = topology.neighbour.get(f) {
                plane_face[n] = Some(f);
            }
        }
    }
    if face_count.iter().any(|&n| n != 6) {
        return Err(
            "SU2 needs a 2D mesh of one layer of hexahedra. Make the mesh with one cell across \
             the thickness (a 2D blockMesh case) and export again"
                .into(),
        );
    }
    // Vertices on the plane, renumbered from 0.
    let mut index = vec![usize::MAX; topology.points.len()];
    let mut points: Vec<[f64; 2]> = Vec::new();
    for (v, p) in topology.points.iter().enumerate() {
        if on_plane(v) {
            index[v] = points.len();
            points.push([p[0], p[1]]);
        }
    }
    let area2 = |q: &[usize]| -> f64 {
        let mut s = 0.0;
        for i in 0..q.len() {
            let (a, b) = (points[q[i]], points[q[(i + 1) % q.len()]]);
            s += a[0] * b[1] - b[0] * a[1];
        }
        s
    };
    let mut quads: Vec<Vec<usize>> = Vec::with_capacity(n_cells);
    for (c, f) in plane_face.iter().enumerate() {
        let f = f.ok_or_else(|| {
            format!(
                "cell {c} has no face on the lowest z plane. SU2 needs a 2D mesh of one layer \
                 of hexahedra; make it with a 2D blockMesh case and export again"
            )
        })?;
        let mut q: Vec<usize> = topology.faces[f].iter().map(|&v| index[v]).collect();
        if area2(&q) < 0.0 {
            q.reverse();
        }
        quads.push(q);
    }
    let centre = |q: &[usize]| -> [f64; 2] {
        let n = q.len() as f64;
        [
            q.iter().map(|&v| points[v][0]).sum::<f64>() / n,
            q.iter().map(|&v| points[v][1]).sum::<f64>() / n,
        ]
    };
    let mut markers: Vec<(String, Vec<[usize; 2]>)> = Vec::new();
    for patch in &patches {
        if EMPTY_TYPES.contains(&patch.patch_type.as_str()) {
            continue;
        }
        let mut lines = Vec::new();
        for f in patch.start_face..patch.start_face + patch.n_faces {
            let face = topology
                .faces
                .get(f)
                .ok_or("a boundary face is outside the mesh. Make the mesh again")?;
            let on: Vec<usize> = face
                .iter()
                .copied()
                .filter(|&v| on_plane(v))
                .map(|v| index[v])
                .collect();
            if on.len() != 2 {
                return Err(format!(
                    "patch {} has a face that is not a side of the 2D layer. Put the patches that \
                     are not `empty` on the sides of the layer and export again",
                    patch.name
                ));
            }
            // The owner cell's quadrilateral: put the line so the cell is on its left.
            let q = &quads[topology.owner[f]];
            let (a, b) = (points[on[0]], points[on[1]]);
            let c = centre(q);
            let side = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            lines.push(if side >= 0.0 {
                [on[0], on[1]]
            } else {
                [on[1], on[0]]
            });
        }
        if !lines.is_empty() {
            markers.push((patch.name.clone(), lines));
        }
    }
    let mut out = String::from("NDIME= 2\n");
    out.push_str(&format!("NELEM= {}\n", quads.len()));
    for (i, q) in quads.iter().enumerate() {
        out.push_str(&format!("9 {} {} {} {} {i}\n", q[0], q[1], q[2], q[3]));
    }
    out.push_str(&format!("NPOIN= {}\n", points.len()));
    for (i, p) in points.iter().enumerate() {
        out.push_str(&format!("{:.17e} {:.17e} {i}\n", p[0], p[1]));
    }
    out.push_str(&format!("NMARK= {}\n", markers.len()));
    for (name, lines) in &markers {
        out.push_str(&format!(
            "MARKER_TAG= {name}\nMARKER_ELEMS= {}\n",
            lines.len()
        ));
        for l in lines {
            out.push_str(&format!("3 {} {}\n", l[0], l[1]));
        }
    }
    let summary = Su2Summary {
        cells: quads.len(),
        points: points.len(),
        markers: markers.iter().map(|(n, l)| (n.clone(), l.len())).collect(),
    };
    Ok((out, summary))
}

/// The x extent and the z thickness of the named patch (m): the length of a 2D wall and the span
/// of the one-layer mesh, which a force coefficient needs as its reference area.
pub fn patch_extent(case_dir: &Path, patch: &str) -> Result<(f64, f64), String> {
    let topology = PolyTopology::load(case_dir)?;
    let found = read_boundary(case_dir)?
        .into_iter()
        .find(|p| p.name == patch)
        .ok_or_else(|| format!("the mesh has no patch named {patch}. Check the patch names"))?;
    let mut x = (f64::INFINITY, f64::NEG_INFINITY);
    let mut z = (f64::INFINITY, f64::NEG_INFINITY);
    for f in found.start_face..found.start_face + found.n_faces {
        for &v in topology
            .faces
            .get(f)
            .ok_or("a boundary face is outside the mesh. Make the mesh again")?
        {
            let p = topology.points[v];
            x = (x.0.min(p[0]), x.1.max(p[0]));
            z = (z.0.min(p[2]), z.1.max(p[2]));
        }
    }
    Ok((x.1 - x.0, z.1 - z.0))
}

/// Reads the counts back from the text of an `.su2` file (a check of what was written).
pub fn read_su2_summary(text: &str) -> Result<Su2Summary, String> {
    let mut cells = 0;
    let mut points = 0;
    let mut markers = BTreeMap::new();
    let mut tag = String::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("NELEM=") {
            cells = v.trim().parse().map_err(|_| "NELEM is not a number")?;
        } else if let Some(v) = line.strip_prefix("NPOIN=") {
            points = v
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
                .ok_or("NPOIN is not a number")?;
        } else if let Some(v) = line.strip_prefix("MARKER_TAG=") {
            tag = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("MARKER_ELEMS=") {
            let n: usize = v
                .trim()
                .parse()
                .map_err(|_| "MARKER_ELEMS is not a number")?;
            markers.insert(tag.clone(), n);
        }
    }
    Ok(Su2Summary {
        cells,
        points,
        markers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mesh::{temp_case, write_case};

    /// INT-11: a one-layer two-cell mesh becomes two quadrilaterals (counter-clockwise) and the
    /// markers keep the patch names; the empty patch has no marker.
    #[test]
    fn test_int_11_two_cell_mesh_becomes_su2() {
        let dir = temp_case("two");
        write_case(&dir);
        let (text, summary) = su2_text(&dir).unwrap();
        assert_eq!(summary.cells, 2);
        assert_eq!(summary.points, 6);
        assert_eq!(
            summary.markers,
            [
                ("inlet".to_string(), 1),
                ("outlet".to_string(), 1),
                ("wall".to_string(), 4)
            ]
            .into()
        );
        assert!(text.starts_with("NDIME= 2\nNELEM= 2\n"));
        assert_eq!(read_su2_summary(&text).unwrap(), summary);
        // Every quadrilateral is counter-clockwise: positive area.
        let pts: Vec<[f64; 2]> = text
            .lines()
            .skip_while(|l| !l.starts_with("NPOIN="))
            .skip(1)
            .take(6)
            .map(|l| {
                let v: Vec<f64> = l.split_whitespace().map(|x| x.parse().unwrap()).collect();
                [v[0], v[1]]
            })
            .collect();
        for l in text.lines().filter(|l| l.starts_with("9 ")) {
            let q: Vec<usize> = l
                .split_whitespace()
                .skip(1)
                .take(4)
                .map(|x| x.parse().unwrap())
                .collect();
            let mut a = 0.0;
            for i in 0..4 {
                let (p, r) = (pts[q[i]], pts[q[(i + 1) % 4]]);
                a += p[0] * r[1] - r[0] * p[1];
            }
            assert!(a > 0.0, "{l}");
        }
    }

    /// INT-11: a mesh with a cell that is not a hexahedron is refused with the way out.
    #[test]
    fn test_int_11_refuses_a_mesh_that_is_not_one_layer() {
        let dir = temp_case("refuse");
        write_case(&dir);
        let owner = dir.join("constant/polyMesh/owner");
        // Hand the wall face of cell 0 to cell 1: cell 0 is left with five faces.
        let text = std::fs::read_to_string(&owner).unwrap();
        let text = text.replacen("\n0\n0\n1\n0\n1\n", "\n0\n0\n1\n1\n1\n", 1);
        std::fs::write(&owner, text).unwrap();
        let err = su2_text(&dir).unwrap_err();
        assert!(err.contains("2D"), "{err}");
    }
}
