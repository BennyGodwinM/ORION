//! INT-09 / INT-10: a mesh, and optionally its results, as a CGNS file (HDF5 based, CGNS 4.x),
//! and the mesh read back from one. ParaView, Fluent and other tools open the file.
//!
//! ORION writes the mesh as an unstructured zone of polyhedra: an `NGON_n` section for the faces
//! (OpenFOAM's face order, so every patch is one contiguous range of face numbers) and an
//! `NFACE_n` section for the cells (a face is negative where the cell is the neighbour, so the
//! orientation is outward from the owner). Each patch is a `BC_t` over its face range, named like
//! the patch, with the OpenFOAM patch type kept in a `UserDefinedData_t` node. Results go into a
//! `FlowSolution_t` at the cell centres; a vector field `U` becomes `UX`, `UY` and `UZ`.
//!
//! Reading takes the same layout (one unstructured zone with `NGON_n` and `NFACE_n` sections), so
//! the file ORION wrote, or any other tool's polyhedral export, comes back with the cell count
//! and the patch names; a file with other element sections is refused with the way out.

use crate::mesh_formats::MeshSummary;
use crate::patch_faces::read_boundary;
use crate::poly_topology::PolyTopology;
use crate::runner::patch_type_from_name;
use crate::vtk_exchange::FaceMesh;
use hdf5_reader::group::Group;
use hdf5_reader::Hdf5File;
use hdf5_writer::{AttributeBuilder, DatasetBuilder, Hdf5Builder, Hdf5Writer, WriteOptions};
use post_processing::field_reader::{FieldValue, ResultFields};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;

const NGON_N: i32 = 22;
const NFACE_N: i32 = 23;
/// The node that carries the OpenFOAM patch type of a boundary condition.
const PATCH_TYPE_NODE: &str = "OrionPatchType";

enum Data {
    None,
    I4(Vec<i32>, Vec<u64>),
    R8(Vec<f64>, Vec<u64>),
    R4(Vec<f32>, Vec<u64>),
    Text(String),
}

struct Tree {
    builder: Hdf5Builder,
}

impl Tree {
    fn node(&mut self, path: &str, label: &str, data: Data) -> Result<(), String> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let ty = match &data {
            Data::None => "MT",
            Data::I4(..) => "I4",
            Data::R8(..) => "R8",
            Data::R4(..) => "R4",
            Data::Text(_) => "C1",
        };
        let e =
            |e: hdf5_writer::Error| ui_text::tr!("meshing.cgns.the_cgns_file_could_not_be", e = e);
        let mut builder = std::mem::take(&mut self.builder);
        for (key, value) in [("name", name), ("label", label), ("type", ty)] {
            builder = builder.group_attribute(path, AttributeBuilder::fixed_string(key, value));
        }
        // not-ui-text-block: CGNS node name
        let at = format!("{path}/ data");
        builder = match data {
            Data::None => builder,
            Data::I4(v, shape) => {
                builder.dataset(DatasetBuilder::typed_data(at, shape, &v).map_err(e)?)
            }
            Data::R8(v, shape) => {
                builder.dataset(DatasetBuilder::typed_data(at, shape, &v).map_err(e)?)
            }
            Data::R4(v, shape) => {
                builder.dataset(DatasetBuilder::typed_data(at, shape, &v).map_err(e)?)
            }
            Data::Text(t) => {
                let bytes: Vec<i8> = t.bytes().map(|b| b as i8).collect();
                builder.dataset(
                    DatasetBuilder::typed_data(at, vec![bytes.len() as u64], &bytes).map_err(e)?,
                )
            }
        };
        self.builder = builder;
        Ok(())
    }
}

fn bc_type(patch_type: &str) -> &'static str {
    match patch_type {
        "wall" => "BCWall",
        "symmetryPlane" | "symmetry" => "BCSymmetryPlane",
        "empty" | "wedge" => "BCTypeNull",
        _ => "BCGeneral",
    }
}

fn components(name: &str) -> [String; 3] {
    [format!("{name}X"), format!("{name}Y"), format!("{name}Z")]
}

fn id(v: usize, what: &str) -> Result<i32, String> {
    i32::try_from(v)
        .map_err(|_| ui_text::tr!("meshing.cgns.the_mesh_has_too_many_for", what = what))
}

/// The CGNS file's bytes for the case's mesh, with `fields` as cell-centred solution data.
pub fn cgns_bytes(case_dir: &Path, fields: Option<&ResultFields>) -> Result<Vec<u8>, String> {
    cgns_bytes_stamped(case_dir, fields, &[])
}

/// The node under the base that carries an export's stamp (MIL-03 / MIL-07).
pub const STAMP_NODE: &str = "OrionExportStamp";

/// `cgns_bytes` with `stamp` (name and text pairs, for instance the handling marking and the
/// configuration identity) kept as `Descriptor_t` nodes in a `UserDefinedData_t` node named
/// [`STAMP_NODE`] under the base, where ParaView and the CGNS tools leave it alone and
/// `cgnslist`/`h5dump` show it. An empty `stamp` writes no node.
pub fn cgns_bytes_stamped(
    case_dir: &Path,
    fields: Option<&ResultFields>,
    stamp: &[(String, String)],
) -> Result<Vec<u8>, String> {
    let topology = PolyTopology::load(case_dir)?;
    let patches = read_boundary(case_dir)?;
    let (n_points, n_faces, n_cells) = (
        topology.points.len(),
        topology.faces.len(),
        topology.n_cells(),
    );
    let one = |v: Vec<i32>| {
        let n = v.len() as u64;
        Data::I4(v, vec![n])
    };
    let mut tree = Tree {
        builder: Hdf5Builder::new()
            // not-ui-text-block: CGNS node name
            .attribute(AttributeBuilder::fixed_string("name", "HDF5 MotherNode"))
            .attribute(AttributeBuilder::fixed_string(
                "label",
                // not-ui-text-block: CGNS node name
                "Root Node of HDF5 File",
            ))
            .attribute(AttributeBuilder::fixed_string("type", "MT")),
    };
    let text = |t: &str| {
        let bytes: Vec<i8> = t.bytes().map(|b| b as i8).collect();
        // not-ui-text-block: CGNS node name
        DatasetBuilder::typed_data(" format", vec![bytes.len() as u64], &bytes)
    };
    let e = |e: hdf5_writer::Error| ui_text::tr!("meshing.cgns.the_cgns_file_could_not_be", e = e);
    tree.builder =
        std::mem::take(&mut tree.builder).dataset(text("IEEE_LITTLE_ENDIAN").map_err(e)?);
    tree.node(
        "CGNSLibraryVersion",
        "CGNSLibraryVersion_t",
        Data::R4(vec![4.2], vec![1]),
    )?;
    // not-ui-text-block: CGNS node name
    tree.node("Base", "CGNSBase_t", one(vec![3, 3]))?;
    let stamp: Vec<&(String, String)> = stamp.iter().filter(|(_, t)| !t.is_empty()).collect();
    if !stamp.is_empty() {
        // not-ui-text-block: CGNS node name
        let node = format!("Base/{STAMP_NODE}");
        tree.node(&node, "UserDefinedData_t", Data::None)?;
        for (name, text) in stamp {
            tree.node(
                &format!("{node}/{name}"),
                "Descriptor_t",
                Data::Text(text.clone()),
            )?;
        }
    }
    let zone = "Base/Zone";
    tree.node(
        zone,
        "Zone_t",
        Data::I4(
            vec![id(n_points, "points")?, id(n_cells, "cells")?, 0],
            vec![1, 3],
        ),
    )?;
    tree.node(
        &format!("{zone}/ZoneType"),
        "ZoneType_t",
        // not-ui-text-block: CGNS node name
        Data::Text("Unstructured".into()),
    )?;
    let grid = format!("{zone}/GridCoordinates");
    tree.node(&grid, "GridCoordinates_t", Data::None)?;
    for (k, name) in ["CoordinateX", "CoordinateY", "CoordinateZ"]
        .iter()
        .enumerate()
    {
        tree.node(
            &format!("{grid}/{name}"),
            "DataArray_t",
            Data::R8(
                topology.points.iter().map(|p| p[k]).collect(),
                vec![n_points as u64],
            ),
        )?;
    }
    // Faces.
    let mut offsets = vec![0i32];
    let mut connectivity = Vec::new();
    for f in &topology.faces {
        for &v in f {
            connectivity.push(id(v + 1, "points")?);
        }
        offsets.push(id(
            connectivity.len(),
            ui_text::tr!("meshing.cgns.face_vertices"),
        )?);
    }
    let ngon = format!("{zone}/NGON");
    tree.node(&ngon, "Elements_t", one(vec![NGON_N, 0]))?;
    tree.node(
        &format!("{ngon}/ElementRange"),
        "IndexRange_t",
        one(vec![1, id(n_faces, "faces")?]),
    )?;
    tree.node(
        &format!("{ngon}/ElementStartOffset"),
        "DataArray_t",
        one(offsets),
    )?;
    tree.node(
        &format!("{ngon}/ElementConnectivity"),
        "DataArray_t",
        one(connectivity),
    )?;
    // Cells.
    let mut cell_faces: Vec<Vec<i32>> = vec![Vec::new(); n_cells];
    for (f, &o) in topology.owner.iter().enumerate() {
        cell_faces[o].push(id(f + 1, "faces")?);
    }
    for (f, &n) in topology.neighbour.iter().enumerate() {
        cell_faces[n].push(-id(f + 1, "faces")?);
    }
    let mut offsets = vec![0i32];
    let mut connectivity = Vec::new();
    for faces in &cell_faces {
        connectivity.extend_from_slice(faces);
        offsets.push(id(
            connectivity.len(),
            ui_text::tr!("meshing.cgns.cell_faces"),
        )?);
    }
    let nface = format!("{zone}/NFACE");
    tree.node(&nface, "Elements_t", one(vec![NFACE_N, 0]))?;
    tree.node(
        &format!("{nface}/ElementRange"),
        "IndexRange_t",
        one(vec![
            id(n_faces + 1, "faces")?,
            id(n_faces + n_cells, "cells")?,
        ]),
    )?;
    tree.node(
        &format!("{nface}/ElementStartOffset"),
        "DataArray_t",
        one(offsets),
    )?;
    tree.node(
        &format!("{nface}/ElementConnectivity"),
        "DataArray_t",
        one(connectivity),
    )?;
    // Patches.
    let bc = format!("{zone}/ZoneBC");
    tree.node(&bc, "ZoneBC_t", Data::None)?;
    for patch in &patches {
        if patch.n_faces == 0 {
            continue;
        }
        let path = format!("{bc}/{}", patch.name);
        tree.node(&path, "BC_t", Data::Text(bc_type(&patch.patch_type).into()))?;
        tree.node(
            &format!("{path}/PointRange"),
            "IndexRange_t",
            Data::I4(
                vec![
                    id(patch.start_face + 1, "faces")?,
                    id(patch.start_face + patch.n_faces, "faces")?,
                ],
                vec![2, 1],
            ),
        )?;
        tree.node(
            &format!("{path}/GridLocation"),
            "GridLocation_t",
            Data::Text("FaceCenter".into()),
        )?;
        let own = format!("{path}/{PATCH_TYPE_NODE}");
        tree.node(&own, "UserDefinedData_t", Data::None)?;
        tree.node(
            // not-ui-text-block: CGNS node name
            &format!("{own}/Type"),
            "DataArray_t",
            Data::Text(patch.patch_type.clone()),
        )?;
    }
    if let Some(fields) = fields.filter(|f| !f.fields.is_empty()) {
        let solution = format!("{zone}/FlowSolution");
        tree.node(&solution, "FlowSolution_t", Data::None)?;
        tree.node(
            &format!("{solution}/GridLocation"),
            "GridLocation_t",
            Data::Text("CellCenter".into()),
        )?;
        for (name, data) in &fields.fields {
            if data.count().is_some_and(|c| c != n_cells) {
                return Err(ui_text::tr!(
                    "meshing.cgns.field_does_not_match_the_mesh",
                    name = name
                ));
            }
            let first = data.value_at(0);
            match first {
                Some(FieldValue::Scalar(_)) => {
                    let values: Vec<f64> = (0..n_cells)
                        .map(|i| match data.value_at(i) {
                            Some(FieldValue::Scalar(v)) => v,
                            _ => f64::NAN,
                        })
                        .collect();
                    tree.node(
                        &format!("{solution}/{name}"),
                        "DataArray_t",
                        Data::R8(values, vec![n_cells as u64]),
                    )?;
                }
                Some(FieldValue::Vector(_)) => {
                    for (k, part) in components(name).iter().enumerate() {
                        let values: Vec<f64> = (0..n_cells)
                            .map(|i| match data.value_at(i) {
                                Some(FieldValue::Vector(v)) => v[k],
                                _ => f64::NAN,
                            })
                            .collect();
                        tree.node(
                            &format!("{solution}/{part}"),
                            "DataArray_t",
                            Data::R8(values, vec![n_cells as u64]),
                        )?;
                    }
                }
                None => {}
            }
        }
    }
    let plan = tree
        .builder
        .into_plan()
        .map_err(|e| ui_text::tr!("meshing.cgns.the_cgns_file_could_not_be", e = e))?;
    let cursor = Hdf5Writer::new(Cursor::new(Vec::new()), WriteOptions::default())
        .finish(plan)
        .map_err(|e| ui_text::tr!("meshing.cgns.the_cgns_file_could_not_be_2", e = e))?;
    Ok(cursor.into_inner())
}

/// The stamp a CGNS file carries (the `Descriptor_t` nodes under [`STAMP_NODE`]), in name
/// order; empty when the file has none.
pub fn read_cgns_stamp(path: &Path) -> Result<Vec<(String, String)>, String> {
    let file = Hdf5File::open(path)
        .map_err(|_| ui_text::tr!("meshing.cgns.the_file_is_not_a_cgns").to_string())?;
    let root = file
        .root_group()
        .map_err(|e| ui_text::tr!("meshing.cgns.the_cgns_file_cannot_be_read", e = e))?;
    let mut out = Vec::new();
    for base in child_with_label(&root, "CGNSBase_t")? {
        for node in child_with_label(&base, "UserDefinedData_t")? {
            if node.name().rsplit('/').next() != Some(STAMP_NODE) {
                continue;
            }
            for d in child_with_label(&node, "Descriptor_t")? {
                let name = d.name().rsplit('/').next().unwrap_or_default().to_string();
                out.push((name, text(&d)));
            }
        }
    }
    Ok(out)
}

/// The cell-centred solution arrays of a CGNS file (name and length, in name order), as a
/// reader such as ParaView lists them.
pub fn read_cgns_solution(path: &Path) -> Result<Vec<(String, usize)>, String> {
    let file = Hdf5File::open(path)
        .map_err(|_| ui_text::tr!("meshing.cgns.the_file_is_not_a_cgns").to_string())?;
    let root = file
        .root_group()
        .map_err(|e| ui_text::tr!("meshing.cgns.the_cgns_file_cannot_be_read", e = e))?;
    let mut out = Vec::new();
    for base in child_with_label(&root, "CGNSBase_t")? {
        for zone in child_with_label(&base, "Zone_t")? {
            for solution in child_with_label(&zone, "FlowSolution_t")? {
                for array in child_with_label(&solution, "DataArray_t")? {
                    let name = array
                        .name()
                        .rsplit('/')
                        .next()
                        .unwrap_or_default()
                        .to_string();
                    out.push((name, reals(&array)?.len()));
                }
            }
        }
    }
    Ok(out)
}

/// Writes the case's mesh (and `fields`, when given) as the new file `out`.
pub fn export_cgns(
    case_dir: &Path,
    fields: Option<&ResultFields>,
    out: &Path,
) -> Result<MeshSummary, String> {
    let summary = MeshSummary::of_case(case_dir)?;
    let bytes = cgns_bytes(case_dir, fields)?;
    std::fs::write(out, bytes).map_err(|e| {
        ui_text::tr!(
            "meshing.cgns.could_not_write_the_cgns_file",
            kind = e.kind()
        )
    })?;
    Ok(summary)
}

fn label_of(group: &Group) -> String {
    group
        .attribute("label")
        .and_then(|a| a.read_string())
        .unwrap_or_default()
}

fn child_with_label(group: &Group, label: &str) -> Result<Vec<Group>, String> {
    Ok(group
        .groups()
        .map_err(|e| ui_text::tr!("meshing.cgns.the_cgns_file_cannot_be_read", e = e))?
        .into_iter()
        .filter(|g| label_of(g) == label)
        .collect())
}

fn ints(group: &Group) -> Result<Vec<i64>, String> {
    // not-ui-text-block: CGNS node name
    let data = group
        .dataset(" data")
        .map_err(|_| ui_text::tr!("meshing.cgns.a_cgns_node_has_no_data").to_string())?;
    if let Ok(a) = data.read_array::<i32>() {
        return Ok(a.iter().map(|&v| i64::from(v)).collect());
    }
    data.read_array::<i64>()
        .map(|a| a.iter().copied().collect())
        .map_err(|e| ui_text::tr!("meshing.cgns.the_cgns_file_cannot_be_read", e = e))
}

fn reals(group: &Group) -> Result<Vec<f64>, String> {
    // not-ui-text-block: CGNS node name
    let data = group
        .dataset(" data")
        .map_err(|_| ui_text::tr!("meshing.cgns.a_cgns_node_has_no_data").to_string())?;
    if let Ok(a) = data.read_array::<f64>() {
        return Ok(a.iter().copied().collect());
    }
    data.read_array::<f32>()
        .map(|a| a.iter().map(|&v| f64::from(v)).collect())
        .map_err(|e| ui_text::tr!("meshing.cgns.the_cgns_file_cannot_be_read", e = e))
}

fn text(group: &Group) -> String {
    group
        // not-ui-text-block: CGNS node name
        .dataset(" data")
        .and_then(|d| d.read_array::<i8>())
        .map(|a| {
            a.iter()
                .take_while(|&&b| b != 0)
                .map(|&b| b as u8 as char)
                .collect()
        })
        .unwrap_or_default()
}

struct Section {
    kind: i32,
    start: i64,
    offsets: Vec<i64>,
    connectivity: Vec<i64>,
}

/// The mesh read from a CGNS file: one unstructured zone of `NGON_n` and `NFACE_n` sections.
pub fn read_cgns(path: &Path) -> Result<FaceMesh, String> {
    let file = Hdf5File::open(path)
        .map_err(|_| ui_text::tr!("meshing.cgns.the_file_is_not_a_cgns_2").to_string())?;
    let root = file
        .root_group()
        .map_err(|e| ui_text::tr!("meshing.cgns.the_cgns_file_cannot_be_read", e = e))?;
    let base = child_with_label(&root, "CGNSBase_t")?
        .into_iter()
        .next()
        .ok_or(ui_text::tr!("meshing.cgns.the_file_has_no_cgns_base"))?;
    let zone = child_with_label(&base, "Zone_t")?
        .into_iter()
        .next()
        .ok_or(ui_text::tr!("meshing.cgns.the_file_has_no_zone_choose"))?;
    let coordinates = child_with_label(&zone, "GridCoordinates_t")?
        .into_iter()
        .next()
        .ok_or(ui_text::tr!(
            "meshing.cgns.the_zone_has_no_coordinates_choose"
        ))?;
    let axis =
        |name: &str| -> Result<Vec<f64>, String> {
            reals(&coordinates.group(name).map_err(|_| {
                ui_text::tr!("meshing.cgns.the_zone_has_no_orion_reads", name = name)
            })?)
        };
    let (x, y, z) = (
        axis("CoordinateX")?,
        axis("CoordinateY")?,
        axis("CoordinateZ")?,
    );
    let points: Vec<[f64; 3]> = (0..x.len()).map(|i| [x[i], y[i], z[i]]).collect();
    let mut ngon = None;
    let mut nface = None;
    for section in child_with_label(&zone, "Elements_t")? {
        let head = ints(&section)?;
        let kind = i32::try_from(head.first().copied().unwrap_or(0)).unwrap_or(0);
        let child = |name: &str| -> Result<Vec<i64>, String> {
            ints(&section.group(name).map_err(|_| {
                ui_text::tr!("meshing.cgns.an_element_section_has_no_export", name = name)
            })?)
        };
        let parsed = Section {
            kind,
            start: child("ElementRange")?.first().copied().unwrap_or(1),
            offsets: match section.group("ElementStartOffset") {
                Ok(g) => ints(&g)?,
                Err(_) => {
                    return Err(ui_text::tr!("meshing.cgns.the_file_s_polyhedra_have_no").into())
                }
            },
            connectivity: child("ElementConnectivity")?,
        };
        match kind {
            NGON_N => ngon = Some(parsed),
            NFACE_N => nface = Some(parsed),
            _ => {
                return Err(ui_text::tr!("meshing.cgns.the_file_has_element_sections_other").into())
            }
        }
    }
    let (ngon, nface) = match (ngon, nface) {
        (Some(a), Some(b)) => (a, b),
        _ => return Err(ui_text::tr!("meshing.cgns.the_file_has_no_ngon_n").into()),
    };
    debug_assert!(ngon.kind == NGON_N && nface.kind == NFACE_N);
    let n_file_faces = ngon.offsets.len().saturating_sub(1);
    let bad = || ui_text::tr!("meshing.cgns.the_file_s_element_lists_do").to_string();
    let mut faces: Vec<Vec<usize>> = Vec::with_capacity(n_file_faces);
    for i in 0..n_file_faces {
        let (a, b) = (ngon.offsets[i] as usize, ngon.offsets[i + 1] as usize);
        let slice = ngon.connectivity.get(a..b).ok_or_else(bad)?;
        let face: Vec<usize> = slice
            .iter()
            .map(|&v| usize::try_from(v - 1).map_err(|_| bad()))
            .collect::<Result<_, _>>()?;
        if face.iter().any(|&v| v >= points.len()) {
            return Err(bad());
        }
        faces.push(face);
    }
    let n_cells = nface.offsets.len().saturating_sub(1);
    let mut owner: Vec<Option<usize>> = vec![None; n_file_faces];
    let mut neighbour: Vec<Option<usize>> = vec![None; n_file_faces];
    for c in 0..n_cells {
        let (a, b) = (nface.offsets[c] as usize, nface.offsets[c + 1] as usize);
        for &signed in nface.connectivity.get(a..b).ok_or_else(bad)? {
            // Face numbers are element numbers: NGON starts at `ngon.start`.
            let f = usize::try_from(signed.abs() - ngon.start).map_err(|_| bad())?;
            if f >= n_file_faces {
                return Err(bad());
            }
            let slot = if signed > 0 {
                &mut owner[f]
            } else {
                &mut neighbour[f]
            };
            if slot.replace(c).is_some() {
                return Err(ui_text::tr!("meshing.cgns.a_face_is_used_twice_by").into());
            }
        }
    }
    // Patches from the boundary conditions' face ranges.
    let mut patch_of: Vec<Option<usize>> = vec![None; n_file_faces];
    let mut patch_list: Vec<(String, String)> = Vec::new();
    if let Some(bcs) = child_with_label(&zone, "ZoneBC_t")?.into_iter().next() {
        for bc in child_with_label(&bcs, "BC_t")? {
            let name = bc.name().rsplit('/').next().unwrap_or("").to_string();
            let kind = bc
                .group(PATCH_TYPE_NODE)
                // not-ui-text-block: CGNS node name
                .and_then(|g| g.group("Type"))
                .map(|g| text(&g))
                .ok()
                .filter(|t| !t.is_empty())
                .or_else(|| match text(&bc).as_str() {
                    "BCWall" => Some("wall".to_string()),
                    "BCSymmetryPlane" => Some("symmetryPlane".to_string()),
                    _ => patch_type_from_name(&name).map(str::to_string),
                })
                .unwrap_or_else(|| "patch".to_string());
            let range = ints(&bc.group("PointRange").map_err(|_| {
                ui_text::tr!(
                    "meshing.cgns.boundary_has_no_pointrange_export_the",
                    name = name
                )
            })?)?;
            if range.len() != 2 {
                return Err(ui_text::tr!(
                    "meshing.cgns.boundary_is_not_a_range_of",
                    name = name
                ));
            }
            let index = patch_list.len();
            patch_list.push((name, kind));
            for f in range[0]..=range[1] {
                let at = usize::try_from(f - ngon.start).map_err(|_| bad())?;
                *patch_of.get_mut(at).ok_or_else(bad)? = Some(index);
            }
        }
    }
    let mut internal: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    let mut boundary: BTreeMap<usize, Vec<(usize, Vec<usize>)>> = BTreeMap::new();
    let default_index = patch_list.len();
    for (f, face) in faces.into_iter().enumerate() {
        match (owner[f], neighbour[f]) {
            (Some(o), Some(n)) => internal.push((o, n, face)),
            (Some(o), None) => boundary
                .entry(patch_of[f].unwrap_or(default_index))
                .or_default()
                .push((o, face)),
            (None, Some(n)) => {
                let mut flipped = face;
                flipped.reverse();
                boundary
                    .entry(patch_of[f].unwrap_or(default_index))
                    .or_default()
                    .push((n, flipped));
            }
            (None, None) => {
                return Err(ui_text::tr!("meshing.cgns.a_face_belongs_to_no_cell").into())
            }
        }
    }
    // An internal face is outward from the lower-numbered cell.
    let mut ordered: Vec<(usize, usize, Vec<usize>)> = internal
        .into_iter()
        .map(|(o, n, mut face)| {
            if o > n {
                face.reverse();
                (n, o, face)
            } else {
                (o, n, face)
            }
        })
        .collect();
    ordered.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    let mut mesh = FaceMesh {
        points,
        faces: Vec::new(),
        owner: Vec::new(),
        neighbour: Vec::new(),
        patches: Vec::new(),
    };
    for (o, n, f) in ordered {
        mesh.faces.push(f);
        mesh.owner.push(o);
        mesh.neighbour.push(n);
    }
    for (p, mut list) in boundary {
        list.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let (name, kind) = if p == default_index {
            ("defaultFaces".to_string(), "patch".to_string())
        } else {
            patch_list[p].clone()
        };
        mesh.patches.push((name, kind, list.len()));
        for (c, f) in list {
            mesh.faces.push(f);
            mesh.owner.push(c);
        }
    }
    Ok(mesh)
}

/// Imports the CGNS file `source` as `case_dir`'s mesh and says what the case now holds.
pub fn import_cgns(source: &Path, case_dir: &Path) -> Result<MeshSummary, String> {
    let mesh = read_cgns(source)?;
    crate::vtk_exchange::write_poly_mesh(&mesh, case_dir)?;
    MeshSummary::of_case(case_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mesh::{temp_case, write_case};

    /// INT-09: a mesh written as CGNS and read into a new case keeps its cells, its patches and
    /// their types (the empty patch too).
    #[test]
    fn test_int_09_cgns_round_trip_keeps_patch_names() {
        let case = temp_case("cgns-source");
        write_case(&case);
        let file = temp_case("cgns-file").join("mesh.cgns");
        let written = export_cgns(&case, None, &file).unwrap();
        let back = temp_case("cgns-back");
        let read = import_cgns(&file, &back).unwrap();
        assert_eq!(written.difference(&read), None);
        assert_eq!(read.cells, 2);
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

    /// INT-10: the results come out as cell-centred solution data, a vector in three parts.
    #[test]
    fn test_int_10_results_are_written_at_the_cell_centres() {
        let case = temp_case("cgns-fields-source");
        write_case(&case);
        let mut fields = ResultFields::default();
        fields.fields.insert(
            "p".into(),
            post_processing::field_reader::FieldData::Uniform(
                post_processing::field_reader::FieldValue::Scalar(3.5),
            ),
        );
        let file = temp_case("cgns-fields-file").join("mesh.cgns");
        export_cgns(&case, Some(&fields), &file).unwrap();
        let h5 = Hdf5File::open(&file).unwrap();
        let solution = h5.dataset("/Base/Zone/FlowSolution/p/ data").unwrap();
        assert_eq!(solution.shape(), &[2]);
    }

    /// INT-10: the stamp comes back as written; a file without one reads as empty, and the
    /// solution arrays are listed with the cell count.
    #[test]
    fn test_int_10_the_stamp_and_the_solution_read_back() {
        let case = temp_case("cgns-stamp-source");
        write_case(&case);
        let mut fields = ResultFields::default();
        fields.fields.insert(
            "p".into(),
            post_processing::field_reader::FieldData::Uniform(
                post_processing::field_reader::FieldValue::Scalar(1.0),
            ),
        );
        let stamp = vec![
            ("Marking".to_string(), "CUI".to_string()),
            ("Identity".to_string(), "ORION v0".to_string()),
            ("Empty".to_string(), String::new()),
        ];
        let file = temp_case("cgns-stamp-file").join("mesh.cgns");
        let bytes = cgns_bytes_stamped(&case, Some(&fields), &stamp).unwrap();
        std::fs::write(&file, bytes).unwrap();
        let mut written = stamp[..2].to_vec();
        written.sort();
        assert_eq!(read_cgns_stamp(&file).unwrap(), written);
        assert_eq!(
            read_cgns_solution(&file).unwrap(),
            vec![("p".to_string(), 2)]
        );
        assert!(
            read_cgns(&file).is_ok(),
            "the stamp does not break the mesh reader"
        );

        let plain = temp_case("cgns-stamp-plain").join("mesh.cgns");
        export_cgns(&case, None, &plain).unwrap();
        assert!(read_cgns_stamp(&plain).unwrap().is_empty());
    }

    /// INT-09: a file that is not HDF5 is refused with the way out.
    #[test]
    fn test_int_09_a_text_file_is_refused() {
        let dir = temp_case("cgns-text");
        let file = dir.join("mesh.cgns");
        std::fs::write(&file, "not a cgns file").unwrap();
        let err = read_cgns(&file).unwrap_err();
        assert!(err.contains("CGNS"), "{err}");
    }
}
