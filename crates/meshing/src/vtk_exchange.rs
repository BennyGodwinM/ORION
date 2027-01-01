//! INT-09 / INT-10: a mesh through VTK with its patch names. ORION writes the layout `foamToVTK`
//! uses for ParaView: a folder with `internal.vtu` (the cells) and `boundary/<patch>.vtp` (one
//! file of polygons per patch, the patch name being the file name), plus `boundary.vtm` that
//! lists the patches in order. It reads that layout back (the folder `foamToVTK -ascii` wrote, or
//! ORION's own) into a `constant/polyMesh`, so that the cell count and the patch names survive
//! the round trip.
//!
//! Reading takes ASCII `DataArray`s only (`foamToVTK -ascii`; ParaView's "Save Data" with data mode
//! ASCII) and the cell types hexahedron, tetrahedron, wedge, pyramid and polyhedron. A face that
//! no patch file names goes to the patch `defaultFaces`: `foamToVTK` leaves `empty` patches out,
//! and ORION's own export writes them, so a 2D case keeps its `empty` patch through ORION's
//! export but not through `foamToVTK`.

use crate::mesh_formats::MeshSummary;
use crate::patch_faces::read_boundary;
use crate::runner::patch_type_from_name;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// A mesh in OpenFOAM's face-based form.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceMesh {
    pub points: Vec<[f64; 3]>,
    /// Internal faces first (ordered by owner, then neighbour), then each patch's faces.
    pub faces: Vec<Vec<usize>>,
    pub owner: Vec<usize>,
    pub neighbour: Vec<usize>,
    /// Patch name, type and face count, in face order after the internal faces.
    pub patches: Vec<(String, String, usize)>,
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=");
    let at = tag.find(&key)? + key.len();
    let rest = &tag[at..];
    let quote = rest.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    let end = rest[1..].find(quote)?;
    Some(rest[1..1 + end].to_string())
}

/// Every `DataArray` of `text` as (name, body).
fn arrays(text: &str, file: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("<DataArray") {
        let tag_end = rest[at..].find('>').ok_or_else(|| {
            ui_text::tr!(
                "meshing.vtk_exchange.is_cut_off_export_the_mesh",
                file = file
            )
        })? + at;
        let tag = &rest[at..tag_end];
        let body_end = rest[tag_end..].find("</DataArray>").ok_or_else(|| {
            ui_text::tr!(
                "meshing.vtk_exchange.is_cut_off_export_the_mesh",
                file = file
            )
        })? + tag_end;
        if let Some(format) = attribute(tag, "format") {
            if format != "ascii" {
                return Err(ui_text::tr!(
                    "meshing.vtk_exchange.holds_data_which_orion_cannot_read",
                    file = file,
                    format = format
                ));
            }
        }
        out.push((
            // not-ui-text: VTK XML names
            attribute(tag, "Name").unwrap_or_default(),
            rest[tag_end + 1..body_end].to_string(),
        ));
        rest = &rest[body_end + "</DataArray>".len()..];
    }
    Ok(out)
}

fn array<'a>(all: &'a [(String, String)], name: &str, file: &str) -> Result<&'a str, String> {
    all.iter()
        .find(|(n, _)| n == name)
        .map(|(_, b)| b.as_str())
        .ok_or_else(|| {
            ui_text::tr!(
                "meshing.vtk_exchange.has_no_array_export_the_mesh",
                file = file,
                name = name
            )
        })
}

fn numbers<T: std::str::FromStr>(text: &str, file: &str) -> Result<Vec<T>, String> {
    text.split_whitespace()
        .map(|t| {
            t.parse().map_err(|_| {
                ui_text::tr!(
                    "meshing.vtk_exchange.has_where_a_number_belongs_export",
                    file = file,
                    t = t
                )
            })
        })
        .collect()
}

fn triples(values: Vec<f64>, file: &str) -> Result<Vec<[f64; 3]>, String> {
    if !values.len().is_multiple_of(3) {
        return Err(ui_text::tr!(
            "meshing.vtk_exchange.has_a_point_list_that_is",
            file = file
        ));
    }
    Ok(values.chunks(3).map(|c| [c[0], c[1], c[2]]).collect())
}

/// The coordinates as a key: the bit patterns of the three numbers.
fn point_key(p: [f64; 3]) -> [u64; 3] {
    [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]
}

/// The faces of a standard VTK cell, as local vertex indices, outward when the cell is convex
/// and the vertices are in VTK order (fixed up afterwards by the cell's centre).
fn standard_faces(vtk_type: u8) -> Option<&'static [&'static [usize]]> {
    match vtk_type {
        // Tetrahedron.
        10 => Some(&[&[0, 2, 1], &[0, 1, 3], &[1, 2, 3], &[0, 3, 2]]),
        // Hexahedron.
        12 => Some(&[
            &[0, 3, 2, 1],
            &[4, 5, 6, 7],
            &[0, 1, 5, 4],
            &[1, 2, 6, 5],
            &[2, 3, 7, 6],
            &[3, 0, 4, 7],
        ]),
        // Wedge.
        13 => Some(&[
            &[0, 1, 2],
            &[3, 5, 4],
            &[0, 3, 4, 1],
            &[1, 4, 5, 2],
            &[2, 5, 3, 0],
        ]),
        // Pyramid.
        14 => Some(&[
            &[0, 3, 2, 1],
            &[0, 1, 4],
            &[1, 2, 4],
            &[2, 3, 4],
            &[3, 0, 4],
        ]),
        _ => None,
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

/// The area vector of a polygon (Newell) and its centre of vertices.
fn area_vector(points: &[[f64; 3]], face: &[usize]) -> ([f64; 3], [f64; 3]) {
    let mut n = [0.0; 3];
    let mut c = [0.0; 3];
    for i in 0..face.len() {
        let (a, b) = (points[face[i]], points[face[(i + 1) % face.len()]]);
        let x = cross(a, b);
        for k in 0..3 {
            n[k] += 0.5 * x[k];
            c[k] += a[k] / face.len() as f64;
        }
    }
    (n, c)
}

/// The mesh read from a VTK folder: `internal.vtu` and `boundary/*.vtp`.
pub fn read_vtk_folder(dir: &Path) -> Result<FaceMesh, String> {
    let vtu_path = dir.join("internal.vtu");
    let vtu = std::fs::read_to_string(&vtu_path).map_err(|_| {
        ui_text::tr!("meshing.vtk_exchange.the_folder_has_no_internal_vtu").to_string()
    })?;
    let found = arrays(&vtu, "internal.vtu")?;
    let points = triples(
        // not-ui-text: VTK XML names
        numbers(array(&found, "Points", "internal.vtu")?, "internal.vtu")?,
        "internal.vtu",
    )?;
    let connectivity: Vec<usize> = numbers(
        array(&found, "connectivity", "internal.vtu")?,
        "internal.vtu",
    )?;
    let offsets: Vec<usize> = numbers(array(&found, "offsets", "internal.vtu")?, "internal.vtu")?;
    let types: Vec<u8> = numbers(array(&found, "types", "internal.vtu")?, "internal.vtu")?;
    let face_stream: Vec<usize> = match array(&found, "faces", "internal.vtu") {
        Ok(t) => numbers(t, "internal.vtu")?,
        Err(_) => Vec::new(),
    };
    let face_offsets: Vec<usize> = match array(&found, "faceoffsets", "internal.vtu") {
        Ok(t) => numbers(t, "internal.vtu")?,
        Err(_) => Vec::new(),
    };
    let n_cells = types.len();
    if offsets.len() != n_cells {
        return Err(
            ui_text::tr!("meshing.vtk_exchange.internal_vtu_has_a_different_number").into(),
        );
    }
    // The outward faces of every cell.
    let mut cell_faces: Vec<Vec<Vec<usize>>> = Vec::with_capacity(n_cells);
    let mut start = 0;
    let mut face_start = 0;
    for c in 0..n_cells {
        let verts = connectivity.get(start..offsets[c]).ok_or(ui_text::tr!(
            "meshing.vtk_exchange.internal_vtu_has_offsets_outside_its"
        ))?;
        start = offsets[c];
        let mut faces: Vec<Vec<usize>> = Vec::new();
        if types[c] == 42 {
            let end = *face_offsets.get(c).ok_or(ui_text::tr!(
                "meshing.vtk_exchange.internal_vtu_has_polyhedra_but_no"
            ))?;
            let stream = face_stream.get(face_start..end).ok_or(ui_text::tr!(
                "meshing.vtk_exchange.internal_vtu_has_faceoffsets_outside_its"
            ))?;
            face_start = end;
            let n_faces = *stream.first().ok_or(ui_text::tr!(
                "meshing.vtk_exchange.a_polyhedron_has_no_faces"
            ))?;
            let mut at = 1;
            for _ in 0..n_faces {
                let n = *stream
                    .get(at)
                    .ok_or(ui_text::tr!("meshing.vtk_exchange.a_polyhedron_is_cut_off"))?;
                faces.push(
                    stream
                        .get(at + 1..at + 1 + n)
                        .ok_or(ui_text::tr!("meshing.vtk_exchange.a_polyhedron_is_cut_off"))?
                        .to_vec(),
                );
                at += 1 + n;
            }
        } else {
            let table = standard_faces(types[c]).ok_or_else(|| {
                ui_text::tr!(
                    "meshing.vtk_exchange.cell_has_vtk_type_which_orion",
                    c = c,
                    c2 = types[c]
                )
            })?;
            let mut centre = [0.0; 3];
            for &v in verts {
                let p = points.get(v).ok_or(ui_text::tr!(
                    "meshing.vtk_exchange.a_cell_names_a_point_that"
                ))?;
                for k in 0..3 {
                    centre[k] += p[k] / verts.len() as f64;
                }
            }
            for f in table {
                let mut face: Vec<usize> = f.iter().map(|&i| verts[i]).collect();
                let (n, fc) = area_vector(&points, &face);
                if dot(n, sub(fc, centre)) < 0.0 {
                    face.reverse();
                }
                faces.push(face);
            }
        }
        cell_faces.push(faces);
    }
    // Faces shared by two cells are internal; the rest are boundary faces.
    let mut shared: HashMap<Vec<usize>, Vec<(usize, Vec<usize>)>> = HashMap::new();
    for (c, faces) in cell_faces.iter().enumerate() {
        for f in faces {
            if f.iter().any(|&v| v >= points.len()) {
                return Err(
                    ui_text::tr!("meshing.vtk_exchange.a_cell_names_a_point_that_2").into(),
                );
            }
            let mut key = f.clone();
            key.sort_unstable();
            shared.entry(key).or_default().push((c, f.clone()));
        }
    }
    // The patch files: each polygon's face key through the coordinates.
    let by_coordinates: HashMap<[u64; 3], usize> = points
        .iter()
        .enumerate()
        .map(|(i, p)| (point_key(*p), i))
        .collect();
    let mut patch_names: Vec<String> = Vec::new();
    let boundary_dir = dir.join("boundary");
    if let Ok(vtm) = std::fs::read_to_string(dir.join("boundary.vtm")) {
        let mut rest = vtm.as_str();
        while let Some(at) = rest.find("<DataSet") {
            let end = rest[at..].find('>').map_or(rest.len(), |e| e + at);
            if let Some(name) = attribute(&rest[at..end], "name") {
                patch_names.push(name);
            }
            rest = &rest[end..];
        }
    }
    if patch_names.is_empty() {
        let mut names: Vec<String> = std::fs::read_dir(&boundary_dir)
            .map(|d| {
                d.flatten()
                    .filter_map(|e| {
                        let n = e.file_name().to_string_lossy().to_string();
                        n.strip_suffix(".vtp").map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        patch_names = names;
    }
    let mut patch_of_face: HashMap<Vec<usize>, usize> = HashMap::new();
    let mut patch_types: Vec<String> = Vec::new();
    for (index, name) in patch_names.iter().enumerate() {
        let file = format!("{name}.vtp");
        let text = std::fs::read_to_string(boundary_dir.join(&file)).map_err(|_| {
            ui_text::tr!(
                "meshing.vtk_exchange.boundary_is_missing_export_the_mesh",
                file = file
            )
        })?;
        let kind = text
            .find("<!--")
            .and_then(|a| text[a..].find("-->").map(|b| &text[a..a + b]))
            .and_then(|c| attribute(c, "type"));
        patch_types.push(
            kind.or_else(|| patch_type_from_name(name).map(str::to_string))
                .unwrap_or_else(|| "patch".to_string()),
        );
        let found = arrays(&text, &file)?;
        // not-ui-text: VTK XML names
        let local = triples(numbers(array(&found, "Points", &file)?, &file)?, &file)?;
        let connectivity: Vec<usize> = numbers(array(&found, "connectivity", &file)?, &file)?;
        let offsets: Vec<usize> = numbers(array(&found, "offsets", &file)?, &file)?;
        let mut at = 0;
        for end in offsets {
            let mut key = Vec::new();
            for &l in connectivity.get(at..end).ok_or_else(|| {
                ui_text::tr!(
                    "meshing.vtk_exchange.has_offsets_outside_its_connectivity",
                    file = file
                )
            })? {
                let p = local.get(l).ok_or_else(|| {
                    ui_text::tr!(
                        "meshing.vtk_exchange.names_a_point_that_does_not",
                        file = file
                    )
                })?;
                key.push(*by_coordinates.get(&point_key(*p)).ok_or_else(|| {
                    ui_text::tr!("meshing.vtk_exchange.a_point_of_patch_is_not", name = name)
                })?);
            }
            at = end;
            key.sort_unstable();
            patch_of_face.insert(key, index);
        }
    }
    // Internal faces ordered by owner then neighbour; boundary faces by patch.
    let mut internal: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    let mut boundary: BTreeMap<usize, Vec<(usize, Vec<usize>)>> = BTreeMap::new();
    let default_index = patch_names.len();
    for (key, entries) in shared {
        match entries.len() {
            1 => {
                let (c, f) = entries.into_iter().next().unwrap();
                let p = patch_of_face.get(&key).copied().unwrap_or(default_index);
                boundary.entry(p).or_default().push((c, f));
            }
            2 => {
                let (a, b) = (&entries[0], &entries[1]);
                let (first, second) = if a.0 <= b.0 { (a, b) } else { (b, a) };
                internal.push((first.0, second.0, first.1.clone()));
            }
            n => {
                return Err(ui_text::tr!(
                    "meshing.vtk_exchange.a_face_is_shared_by_cells",
                    n = n
                ))
            }
        }
    }
    internal.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    let mut mesh = FaceMesh {
        points,
        faces: Vec::new(),
        owner: Vec::new(),
        neighbour: Vec::new(),
        patches: Vec::new(),
    };
    for (o, n, f) in internal {
        mesh.faces.push(f);
        mesh.owner.push(o);
        mesh.neighbour.push(n);
    }
    for (p, mut faces) in boundary {
        faces.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let (name, kind) = if p == default_index {
            ("defaultFaces".to_string(), "patch".to_string())
        } else {
            (patch_names[p].clone(), patch_types[p].clone())
        };
        mesh.patches.push((name, kind, faces.len()));
        for (c, f) in faces {
            mesh.faces.push(f);
            mesh.owner.push(c);
        }
    }
    // A patch file with no face is still a patch of the mesh.
    for (index, name) in patch_names.iter().enumerate() {
        if !mesh.patches.iter().any(|p| &p.0 == name) {
            mesh.patches
                .push((name.clone(), patch_types[index].clone(), 0));
        }
    }
    Ok(mesh)
}

fn header(class: &str, object: &str, note: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n{note}    object      {object};\n}}\n\n"
    )
}

/// Writes `constant/polyMesh` of `case_dir` from `mesh`.
pub fn write_poly_mesh(mesh: &FaceMesh, case_dir: &Path) -> Result<(), String> {
    let dir = case_dir.join("constant").join("polyMesh");
    std::fs::create_dir_all(&dir).map_err(|e| {
        ui_text::tr!(
            "meshing.vtk_exchange.could_not_create_the_mesh_folder",
            kind = e.kind()
        )
    })?;
    let write = |name: &str, text: String| {
        std::fs::write(dir.join(name), text).map_err(|e| {
            ui_text::tr!(
                "meshing.vtk_exchange.could_not_write_choose_a_folder",
                name = name,
                kind = e.kind()
            )
        })
    };
    let mut points = header("vectorField", "points", "");
    let _ = writeln!(points, "{}\n(", mesh.points.len());
    for p in &mesh.points {
        let _ = writeln!(points, "({} {} {})", p[0], p[1], p[2]);
    }
    points.push_str(")\n");
    write("points", points)?;
    let mut faces = header("faceList", "faces", "");
    let _ = writeln!(faces, "{}\n(", mesh.faces.len());
    for f in &mesh.faces {
        let _ = write!(faces, "{}(", f.len());
        faces.push_str(&f.iter().map(usize::to_string).collect::<Vec<_>>().join(" "));
        faces.push_str(")\n");
    }
    faces.push_str(")\n");
    write("faces", faces)?;
    let n_cells = mesh
        .owner
        .iter()
        .chain(&mesh.neighbour)
        .max()
        .map_or(0, |m| m + 1);
    let note = format!(
        "    note        \"nPoints:{}  nCells:{n_cells}  nFaces:{}  nInternalFaces:{}\";\n",
        mesh.points.len(),
        mesh.faces.len(),
        mesh.neighbour.len()
    );
    for (name, list) in [("owner", &mesh.owner), ("neighbour", &mesh.neighbour)] {
        let mut text = header("labelList", name, &note);
        let _ = writeln!(text, "{}\n(", list.len());
        for v in list {
            let _ = writeln!(text, "{v}");
        }
        text.push_str(")\n");
        write(name, text)?;
    }
    let mut boundary = header("polyBoundaryMesh", "boundary", "");
    let _ = writeln!(boundary, "{}\n(", mesh.patches.len());
    let mut start = mesh.neighbour.len();
    for (name, kind, n) in &mesh.patches {
        let _ = writeln!(
            boundary,
            "    {name}\n    {{\n        type            {kind};\n        nFaces          {n};\n        startFace       {start};\n    }}"
        );
        start += n;
    }
    boundary.push_str(")\n");
    write("boundary", boundary)
}

/// Imports the VTK folder `source` as `case_dir`'s mesh and says what the case now holds.
pub fn import_vtk(source: &Path, case_dir: &Path) -> Result<MeshSummary, String> {
    let mesh = read_vtk_folder(source)?;
    write_poly_mesh(&mesh, case_dir)?;
    MeshSummary::of_case(case_dir)
}

fn vtp_text(name: &str, kind: &str, points: &[[f64; 3]], polygons: &[Vec<usize>]) -> String {
    let mut local: HashMap<usize, usize> = HashMap::new();
    let mut coordinates = String::new();
    let mut connectivity = String::new();
    let mut offsets = String::new();
    let mut total = 0;
    for polygon in polygons {
        for &v in polygon {
            let next = local.len();
            let index = *local.entry(v).or_insert_with(|| {
                let p = points[v];
                let _ = write!(coordinates, "{} {} {} ", p[0], p[1], p[2]);
                next
            });
            let _ = write!(connectivity, "{index} ");
        }
        total += polygon.len();
        let _ = write!(offsets, "{total} ");
    }
    format!(
        "<?xml version=\"1.0\"?>\n<!-- patch='{name}' type='{kind}' -->\n<VTKFile type=\"PolyData\" version=\"0.1\" byte_order=\"LittleEndian\">\n<PolyData>\n<Piece NumberOfPoints=\"{}\" NumberOfVerts=\"0\" NumberOfLines=\"0\" NumberOfStrips=\"0\" NumberOfPolys=\"{}\">\n<Points>\n<DataArray type=\"Float64\" Name=\"Points\" NumberOfComponents=\"3\" format=\"ascii\">\n{coordinates}\n</DataArray>\n</Points>\n<Polys>\n<DataArray type=\"Int64\" Name=\"connectivity\" format=\"ascii\">\n{connectivity}\n</DataArray>\n<DataArray type=\"Int64\" Name=\"offsets\" format=\"ascii\">\n{offsets}\n</DataArray>\n</Polys>\n</Piece>\n</PolyData>\n</VTKFile>\n",
        local.len(),
        polygons.len()
    )
}

/// Writes the case's mesh into the new folder `out` as `internal.vtu`, `boundary/<patch>.vtp` and
/// `boundary.vtm` (the `foamToVTK` layout), every patch including `empty` ones.
pub fn export_vtk_folder(case_dir: &Path, out: &Path) -> Result<MeshSummary, String> {
    let summary = MeshSummary::of_case(case_dir)?;
    let patches = read_boundary(case_dir)?;
    let mesh = post_processing::vtk_export::ExportMesh::load(case_dir)?;
    let internal = post_processing::vtk_export::vtu_text(
        &mesh,
        &post_processing::field_reader::ResultFields::default(),
    )?;
    let boundary: PathBuf = out.join("boundary");
    std::fs::create_dir_all(&boundary).map_err(|e| {
        ui_text::tr!(
            "meshing.vtk_exchange.could_not_create_the_output_folder",
            kind = e.kind()
        )
    })?;
    let put = |path: PathBuf, text: String| {
        std::fs::write(&path, text).map_err(|e| {
            ui_text::tr!(
                "meshing.vtk_exchange.could_not_write_a_vtk_file",
                kind = e.kind()
            )
        })
    };
    put(out.join("internal.vtu"), internal)?;
    let mut listing = String::from(
        "<?xml version=\"1.0\"?>\n<VTKFile type=\"vtkMultiBlockDataSet\" version=\"1.0\" byte_order=\"LittleEndian\">\n<vtkMultiBlockDataSet>\n",
    );
    for patch in &patches {
        let polygons: Vec<Vec<usize>> = mesh
            .faces
            .get(patch.start_face..patch.start_face + patch.n_faces)
            .ok_or(ui_text::tr!(
                "meshing.vtk_exchange.a_boundary_face_is_outside_the"
            ))?
            .to_vec();
        put(
            boundary.join(format!("{}.vtp", patch.name)),
            vtp_text(&patch.name, &patch.patch_type, &mesh.points, &polygons),
        )?;
        let _ = writeln!(
            listing,
            "<DataSet name='{}' file='boundary/{}.vtp' />",
            patch.name, patch.name
        );
    }
    listing.push_str("</vtkMultiBlockDataSet>\n</VTKFile>\n");
    put(out.join("boundary.vtm"), listing)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mesh::{temp_case, write_case};

    /// INT-09: a mesh exported to the VTK folder and imported into a new case keeps its cell
    /// count, its patches (the empty one too) and their types.
    #[test]
    fn test_int_09_vtk_folder_round_trip_keeps_patch_names() {
        let case = temp_case("vtk-source");
        write_case(&case);
        let out = temp_case("vtk-folder").join("mesh");
        let exported = export_vtk_folder(&case, &out).unwrap();
        assert!(out.join("internal.vtu").is_file());
        assert!(out.join("boundary/wall.vtp").is_file());
        let back = temp_case("vtk-back");
        let imported = import_vtk(&out, &back).unwrap();
        assert_eq!(exported.difference(&imported), None);
        assert_eq!(imported.cells, 2);
        let boundary = std::fs::read_to_string(back.join("constant/polyMesh/boundary")).unwrap();
        assert!(boundary.contains("frontAndBack"), "{boundary}");
        let types = read_boundary(&back).unwrap();
        let kind = |n: &str| {
            types
                .iter()
                .find(|p| p.name == n)
                .map(|p| p.patch_type.clone())
                .unwrap()
        };
        assert_eq!(kind("wall"), "wall");
        assert_eq!(kind("frontAndBack"), "empty");
        assert_eq!(kind("inlet"), "patch");
    }

    /// INT-09: a face that no patch file names goes to `defaultFaces`, and a folder with no
    /// `internal.vtu` is refused with the way out.
    #[test]
    fn test_int_09_unnamed_faces_and_a_missing_file() {
        let case = temp_case("vtk-default-source");
        write_case(&case);
        let out = temp_case("vtk-default-folder").join("mesh");
        export_vtk_folder(&case, &out).unwrap();
        std::fs::remove_file(out.join("boundary/wall.vtp")).unwrap();
        std::fs::write(
            out.join("boundary.vtm"),
            "<DataSet name='inlet' file='x'/>\n<DataSet name='outlet' file='x'/>\n<DataSet name='frontAndBack' file='x'/>\n",
        )
        .unwrap();
        let back = temp_case("vtk-default-back");
        let imported = import_vtk(&out, &back).unwrap();
        assert_eq!(imported.patches["defaultFaces"], 4);
        let err = read_vtk_folder(&temp_case("vtk-empty")).unwrap_err();
        assert!(err.contains("internal.vtu"), "{err}");
    }

    /// INT-09: binary VTK data is refused with the way to write ASCII.
    #[test]
    fn test_int_09_binary_data_is_refused() {
        let dir = temp_case("vtk-binary");
        std::fs::write(
            dir.join("internal.vtu"),
            "<DataArray type='Float32' Name='Points' format='binary'>AAAA</DataArray>",
        )
        .unwrap();
        let err = read_vtk_folder(&dir).unwrap_err();
        assert!(err.contains("ASCII"), "{err}");
    }
}
