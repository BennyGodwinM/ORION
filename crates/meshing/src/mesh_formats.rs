//! INT-09: mesh exchange formats. ORION writes a Gmsh `.msh` file (version 2.2, ASCII) of a
//! case's OpenFOAM mesh itself, so that a mesh made here can be opened in Gmsh and read back by
//! `gmshToFoam` (the import of MSH-05). Every cell must be a tetrahedron, hexahedron, prism or
//! pyramid, the four shapes Gmsh has; a polyhedral mesh is refused with the way out (mesh it as
//! hex-dominant, or export through the Fluent or VTK route). Each boundary patch becomes a
//! physical surface named like the patch, so the patch names survive the round trip; the cells
//! come as one physical volume.
//!
//! `MeshSummary` is what the round trip is judged on: the cell count and the patch names with
//! their face counts.

use crate::patch_faces::read_boundary;
use crate::poly_topology::PolyTopology;
use std::collections::BTreeMap;
use std::path::Path;

/// The number of cells and the patches (name, faces) of a case's OpenFOAM mesh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshSummary {
    pub cells: usize,
    pub points: usize,
    /// Patch name and face count, by name.
    pub patches: BTreeMap<String, usize>,
}

impl MeshSummary {
    /// Reads `constant/polyMesh` of `case_dir`.
    pub fn of_case(case_dir: &Path) -> Result<Self, String> {
        let topology = PolyTopology::load(case_dir)?;
        let patches = read_boundary(case_dir)?
            .into_iter()
            .map(|p| (p.name, p.n_faces))
            .collect();
        Ok(Self {
            cells: topology.n_cells(),
            points: topology.points.len(),
            patches,
        })
    }

    /// The differences from `other` as text, or `None` when the cell count and the patch names
    /// (with their face counts) are the same. Patches that hold no face are ignored, because a
    /// format may drop an empty patch.
    pub fn difference(&self, other: &Self) -> Option<String> {
        let mut out = Vec::new();
        if self.cells != other.cells {
            out.push(ui_text::tr!(
                "meshing.mesh_formats.cells_against",
                cells = self.cells,
                cells2 = other.cells
            ));
        }
        let named = |s: &Self| -> BTreeMap<String, usize> {
            s.patches
                .iter()
                .filter(|(_, n)| **n > 0)
                .map(|(k, v)| (k.clone(), *v))
                .collect()
        };
        let (a, b) = (named(self), named(other));
        for (name, n) in &a {
            match b.get(name) {
                None => out.push(ui_text::tr!(
                    "meshing.mesh_formats.patch_is_missing",
                    name = name
                )),
                Some(m) if m != n => out.push(ui_text::tr!(
                    "meshing.mesh_formats.patch_has_faces_against",
                    name = name,
                    n = n,
                    m = m
                )),
                _ => {}
            }
        }
        for name in b.keys().filter(|k| !a.contains_key(*k)) {
            out.push(ui_text::tr!(
                "meshing.mesh_formats.patch_is_new",
                name = name
            ));
        }
        (!out.is_empty()).then(|| out.join("; "))
    }
}

/// A Gmsh element type (the numbers of the 2.2 format).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Tri = 2,
    Quad = 3,
    Tet = 4,
    Hex = 5,
    Prism = 6,
    Pyramid = 7,
}

fn contains(face: &[usize], v: usize) -> bool {
    face.contains(&v)
}

/// The vertices of the cell in Gmsh's order for its shape: the base first, its normal pointing
/// into the cell, then the rest. `outward` holds the cell's faces, each listed so that its
/// normal points out of the cell.
fn gmsh_order(outward: &[Vec<usize>]) -> Result<(Shape, Vec<usize>), String> {
    let tris = outward.iter().filter(|f| f.len() == 3).count();
    let quads = outward.iter().filter(|f| f.len() == 4).count();
    let (shape, base_len) = match (outward.len(), tris, quads) {
        (4, 4, 0) => (Shape::Tet, 3),
        (6, 0, 6) => (Shape::Hex, 4),
        (5, 2, 3) => (Shape::Prism, 3),
        (5, 4, 1) => (Shape::Pyramid, 4),
        _ => {
            return Err(ui_text::tr!(
                "meshing.mesh_formats.a_cell_has_faces_triangles_quadrilaterals",
                outward = outward.len(),
                tris = tris,
                quads = quads
            ))
        }
    };
    let base_face = outward
        .iter()
        .find(|f| f.len() == base_len)
        .expect("a face of the base length");
    // Reversed, the outward face's normal points into the cell.
    let base: Vec<usize> = base_face.iter().rev().copied().collect();
    let mut nodes = base.clone();
    match shape {
        Shape::Tet | Shape::Pyramid => {
            let apex = outward
                .iter()
                .flatten()
                .copied()
                .find(|v| !contains(&base, *v))
                .ok_or(ui_text::tr!(
                    "meshing.mesh_formats.a_cell_has_no_apex_vertex"
                ))?;
            nodes.push(apex);
        }
        _ => {
            // The vertex above each base vertex: its neighbour along a side edge that is not on
            // the base.
            for &b in &base {
                let above = outward
                    .iter()
                    .filter(|f| f.len() == 4 && f != &base_face && contains(f, b))
                    .find_map(|f| {
                        let i = f.iter().position(|v| *v == b)?;
                        [f[(i + 1) % 4], f[(i + 3) % 4]]
                            .into_iter()
                            .find(|v| !contains(&base, *v))
                    })
                    .ok_or(ui_text::tr!(
                        "meshing.mesh_formats.a_cell_s_side_edge_could"
                    ))?;
                nodes.push(above);
            }
        }
    }
    Ok((shape, nodes))
}

/// The case's mesh as a Gmsh 2.2 ASCII file (see the module text).
pub fn gmsh_text(case_dir: &Path) -> Result<String, String> {
    let topology = PolyTopology::load(case_dir)?;
    let patches = read_boundary(case_dir)?;
    let n_cells = topology.n_cells();
    let mut cell_faces: Vec<Vec<usize>> = vec![Vec::new(); n_cells];
    for (f, &o) in topology.owner.iter().enumerate() {
        cell_faces[o].push(f);
    }
    for (f, &n) in topology.neighbour.iter().enumerate() {
        cell_faces[n].push(f);
    }
    let mut elements = Vec::new();
    for (c, faces) in cell_faces.iter().enumerate() {
        let outward: Vec<Vec<usize>> = faces
            .iter()
            .map(|&f| {
                let face = &topology.faces[f];
                if topology.owner[f] == c {
                    face.clone()
                } else {
                    face.iter().rev().copied().collect()
                }
            })
            .collect();
        let (shape, nodes) = gmsh_order(&outward)
            .map_err(|e| ui_text::tr!("meshing.mesh_formats.cell", c = c, e = e))?;
        elements.push((shape, 0, nodes));
    }
    let volume_tag = patches.len() + 1;
    for e in &mut elements {
        e.1 = volume_tag;
    }
    for (i, patch) in patches.iter().enumerate() {
        for f in patch.start_face..patch.start_face + patch.n_faces {
            let face = topology.faces.get(f).ok_or(ui_text::tr!(
                "meshing.mesh_formats.a_boundary_face_is_outside_the"
            ))?;
            let shape = match face.len() {
                3 => Shape::Tri,
                4 => Shape::Quad,
                n => {
                    return Err(ui_text::tr!(
                        "meshing.mesh_formats.patch_has_a_face_with_vertices",
                        patch = patch.name,
                        n = n
                    ))
                }
            };
            elements.push((shape, i + 1, face.clone()));
        }
    }
    let mut out = String::from("$MeshFormat\n2.2 0 8\n$EndMeshFormat\n$PhysicalNames\n");
    out.push_str(&format!("{}\n", patches.len() + 1));
    for (i, p) in patches.iter().enumerate() {
        out.push_str(&format!("2 {} \"{}\"\n", i + 1, p.name));
    }
    out.push_str(&format!(
        // not-ui-text: Gmsh file syntax
        "3 {volume_tag} \"internalMesh\"\n$EndPhysicalNames\n"
    ));
    out.push_str(&format!("$Nodes\n{}\n", topology.points.len()));
    for (i, p) in topology.points.iter().enumerate() {
        out.push_str(&format!(
            "{} {:.17e} {:.17e} {:.17e}\n",
            i + 1,
            p[0],
            p[1],
            p[2]
        ));
    }
    out.push_str(&format!("$EndNodes\n$Elements\n{}\n", elements.len()));
    for (i, (shape, tag, nodes)) in elements.iter().enumerate() {
        out.push_str(&format!("{} {} 2 {tag} {tag}", i + 1, *shape as u8));
        for n in nodes {
            out.push_str(&format!(" {}", n + 1));
        }
        out.push('\n');
    }
    out.push_str("$EndElements\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_hex_outward() -> Vec<Vec<usize>> {
        // Vertices 0-3 the bottom (z = 0) counter-clockwise seen from above, 4-7 the top.
        // Outward-pointing faces.
        vec![
            vec![0, 3, 2, 1], // bottom, normal -z
            vec![4, 5, 6, 7], // top, normal +z
            vec![0, 1, 5, 4], // front, -y
            vec![1, 2, 6, 5], // right, +x
            vec![2, 3, 7, 6], // back, +y
            vec![3, 0, 4, 7], // left, -x
        ]
    }

    /// INT-09: a hexahedron comes out in Gmsh's order: the base first (normal into the cell),
    /// the top vertices above their base vertices.
    #[test]
    fn test_int_09_hexahedron_is_ordered_for_gmsh() {
        let (shape, nodes) = gmsh_order(&unit_hex_outward()).unwrap();
        assert_eq!(shape, Shape::Hex);
        // The first face is the bottom reversed: 1 2 3 0 (counter-clockwise from above).
        assert_eq!(&nodes[..4], &[1, 2, 3, 0]);
        // Each top vertex sits above its base vertex: 1 -> 5, 2 -> 6, 3 -> 7, 0 -> 4.
        assert_eq!(&nodes[4..], &[5, 6, 7, 4]);
    }

    /// INT-09: a tetrahedron, a prism and a pyramid are recognised; a cell with five quads or a
    /// face of five vertices is refused with the way out.
    #[test]
    fn test_int_09_other_shapes_and_the_refusal() {
        let tet = vec![vec![0, 2, 1], vec![0, 1, 3], vec![1, 2, 3], vec![2, 0, 3]];
        let (shape, nodes) = gmsh_order(&tet).unwrap();
        assert_eq!((shape, nodes.len()), (Shape::Tet, 4));
        let prism = vec![
            vec![0, 2, 1],
            vec![3, 4, 5],
            vec![0, 1, 4, 3],
            vec![1, 2, 5, 4],
            vec![2, 0, 3, 5],
        ];
        let (shape, nodes) = gmsh_order(&prism).unwrap();
        assert_eq!((shape, nodes.len()), (Shape::Prism, 6));
        let pyramid = vec![
            vec![0, 3, 2, 1],
            vec![0, 1, 4],
            vec![1, 2, 4],
            vec![2, 3, 4],
            vec![3, 0, 4],
        ];
        let (shape, nodes) = gmsh_order(&pyramid).unwrap();
        assert_eq!((shape, nodes.len()), (Shape::Pyramid, 5));
        assert_eq!(nodes[4], 4);
        let poly = vec![vec![0, 1, 2, 3, 4], vec![0, 1, 5], vec![1, 2, 5]];
        let err = gmsh_order(&poly).unwrap_err();
        assert!(err.contains("hex-dominant"), "{err}");
    }

    /// INT-09: the summary compares cell counts and patch names, and names the difference.
    #[test]
    fn test_int_09_summary_difference_names_the_change() {
        let a = MeshSummary {
            cells: 10,
            points: 30,
            patches: [("inlet".to_string(), 4), ("wall".to_string(), 8)].into(),
        };
        assert_eq!(a.difference(&a.clone()), None);
        let mut b = a.clone();
        b.cells = 9;
        b.patches.remove("wall");
        b.patches.insert("defaultFaces".into(), 8);
        let d = a.difference(&b).unwrap();
        assert!(d.contains("cells 10 against 9"), "{d}");
        assert!(d.contains("patch wall is missing"), "{d}");
        assert!(d.contains("patch defaultFaces is new"), "{d}");
        // An empty patch is not a difference.
        let mut c = a.clone();
        c.patches.insert("empty".into(), 0);
        assert_eq!(a.difference(&c), None);
    }
}
