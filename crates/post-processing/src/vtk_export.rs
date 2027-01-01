//! PST-13: exports the loaded case to a VTK XML UnstructuredGrid (`.vtu`, ASCII) that ParaView
//! opens with the case's own cell count, and the cell values to CSV (one row per cell).
//!
//! OpenFOAM cells are arbitrary polyhedra, so every cell is written as `VTK_POLYHEDRON`
//! (type 42) with its faces in the `faces`/`faceoffsets` arrays. The cell data are the shown
//! time's volScalarFields (one component) and volVectorFields (three components).
//!
//! Error messages name the problem and the next action and never carry a full file path.

use crate::field_reader::{FieldValue, ResultFields};
use crate::foam_files;
use crate::poly_mesh::PolyMesh;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// How many cells are processed between two looks at the cancel flag.
const CHECK_EVERY: usize = 10_000;

/// Why an export did not produce a file.
#[derive(Clone, Debug, PartialEq)]
pub enum ExportError {
    /// The user cancelled; no file was written and no temporary file is left behind.
    Cancelled,
    /// The export failed; the text names the problem and the next action.
    Failed(String),
}

impl From<String> for ExportError {
    fn from(text: String) -> Self {
        ExportError::Failed(text)
    }
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::Cancelled => f.write_str(ui_text::tr!(
                "post_processing.vtk_export.export_cancelled_no_file_was_written"
            )),
            ExportError::Failed(text) => f.write_str(text),
        }
    }
}

/// Shared between an export thread and the UI: the cells done so far out of `total`
/// (`total` is 0 until the mesh is read), and the cancel flag the writer checks periodically.
#[derive(Debug, Default)]
pub struct ExportProgress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

impl ExportProgress {
    /// The fraction done, 0 to 1 (0 while the total is not known yet).
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0.0;
        }
        (self.done.load(Ordering::Relaxed) as f32 / total as f32).min(1.0)
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn step(&self, cells_done: usize) -> Result<(), ExportError> {
        self.done.store(cells_done, Ordering::Relaxed);
        if cells_done.is_multiple_of(CHECK_EVERY) && self.cancelled() {
            return Err(ExportError::Cancelled);
        }
        Ok(())
    }
}

/// VTK cell type of an arbitrary polyhedron.
pub const VTK_POLYHEDRON: u8 = 42;

/// The topology a `.vtu` needs: `PolyMesh` keeps only boundary faces, so the export reads the
/// case's own `points`, `faces`, `owner` and `neighbour` again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportMesh {
    pub points: Vec<[f64; 3]>,
    pub faces: Vec<Vec<usize>>,
    pub owner: Vec<usize>,
    /// Shorter than `faces`: only internal faces have a neighbour.
    pub neighbour: Vec<usize>,
}

impl ExportMesh {
    /// Reads the case's `constant/polyMesh` topology.
    pub fn load(case_dir: &Path) -> Result<Self, String> {
        let dir = case_dir.join("constant").join("polyMesh");
        let read = |e: foam_files::FileError| e.to_string();
        Ok(Self {
            points: foam_files::read_points(&dir.join("points")).map_err(read)?,
            faces: foam_files::read_faces(&dir.join("faces")).map_err(read)?,
            owner: foam_files::read_labels(&dir.join("owner")).map_err(read)?,
            neighbour: foam_files::read_labels(&dir.join("neighbour")).map_err(read)?,
        })
    }

    /// The number of cells (one more than the largest owner or neighbour).
    pub fn cell_count(&self) -> usize {
        self.owner
            .iter()
            .chain(self.neighbour.iter())
            .max()
            .map_or(0, |m| m + 1)
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        let bad = |why: &str| {
            Err(ui_text::tr!(
                "post_processing.vtk_export.the_mesh_files_do_not_agree",
                why = why
            ))
        };
        if self.owner.len() != self.faces.len() || self.neighbour.len() > self.faces.len() {
            return bad(ui_text::tr!(
                "post_processing.vtk_export.the_owner_list_does_not_match"
            ));
        }
        if self
            .faces
            .iter()
            .any(|f| f.iter().any(|&p| p >= self.points.len()))
        {
            return bad(ui_text::tr!(
                "post_processing.vtk_export.a_face_names_a_point_that"
            ));
        }
        Ok(())
    }
}

/// One field's values for every cell, typed.
enum Column {
    Scalar(Vec<f64>),
    Vector(Vec<[f64; 3]>),
}

fn columns(fields: &ResultFields, cell_count: usize) -> Result<Vec<(String, Column)>, String> {
    let mut out = Vec::new();
    for (name, data) in &fields.fields {
        let mismatch = |why: &str| {
            ui_text::tr!(
                "post_processing.vtk_export.field_cannot_be_exported_reload_the",
                name = name,
                why = why
            )
        };
        if let Some(count) = data.count() {
            if count != cell_count {
                return Err(mismatch(&ui_text::tr!(
                    "post_processing.vtk_export.it_holds_values_but_the_mesh",
                    count = count,
                    cell_count = cell_count
                )));
            }
        }
        let first = data.value_at(0).ok_or_else(|| {
            mismatch(ui_text::tr!(
                "post_processing.vtk_export.it_holds_no_values"
            ))
        })?;
        out.push((
            name.clone(),
            match first {
                FieldValue::Scalar(_) => Column::Scalar(
                    (0..cell_count)
                        .map(|i| match data.value_at(i) {
                            Some(FieldValue::Scalar(v)) => Ok(v),
                            _ => Err(mismatch(ui_text::tr!(
                                "post_processing.vtk_export.its_values_are_not_all_scalars"
                            ))),
                        })
                        .collect::<Result<_, _>>()?,
                ),
                FieldValue::Vector(_) => Column::Vector(
                    (0..cell_count)
                        .map(|i| match data.value_at(i) {
                            Some(FieldValue::Vector(v)) => Ok(v),
                            _ => Err(mismatch(ui_text::tr!(
                                "post_processing.vtk_export.its_values_are_not_all_vectors"
                            ))),
                        })
                        .collect::<Result<_, _>>()?,
                ),
            },
        ));
    }
    Ok(out)
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The `.vtu` text for `mesh` with `fields` as cell data.
pub fn vtu_text(mesh: &ExportMesh, fields: &ResultFields) -> Result<String, String> {
    vtu_text_with_progress(mesh, fields, &ExportProgress::default()).map_err(|e| e.to_string())
}

/// `vtu_text`, reporting cells done and stopping early when `progress.cancel` is set.
pub fn vtu_text_with_progress(
    mesh: &ExportMesh,
    fields: &ResultFields,
    progress: &ExportProgress,
) -> Result<String, ExportError> {
    mesh.check()?;
    let cell_count = mesh.cell_count();
    progress.total.store(cell_count, Ordering::Relaxed);
    if cell_count == 0 {
        return Err(
            ui_text::tr!("post_processing.vtk_export.the_mesh_has_no_cells_so")
                .to_string()
                .into(),
        );
    }
    let columns = columns(fields, cell_count)?;

    // Each cell's faces; a neighbour cell sees an internal face reversed so it points outward.
    let mut cell_faces: Vec<Vec<(usize, bool)>> = vec![Vec::new(); cell_count];
    for (f, &o) in mesh.owner.iter().enumerate() {
        cell_faces[o].push((f, false));
        if let Some(&n) = mesh.neighbour.get(f) {
            cell_faces[n].push((f, true));
        }
    }

    let mut connectivity = String::new();
    let mut offsets = String::new();
    let mut types = String::new();
    let mut faces = String::new();
    let mut face_offsets = String::new();
    let (mut conn_len, mut faces_len) = (0usize, 0usize);
    for (done, cell) in cell_faces.iter().enumerate() {
        progress.step(done)?;
        let unique: BTreeSet<usize> = cell
            .iter()
            .flat_map(|&(f, _)| mesh.faces[f].iter().copied())
            .collect();
        for p in &unique {
            let _ = write!(connectivity, "{p} ");
        }
        conn_len += unique.len();
        let _ = write!(offsets, "{conn_len} ");
        let _ = write!(types, "{VTK_POLYHEDRON} ");
        let _ = write!(faces, "{} ", cell.len());
        faces_len += 1;
        for &(f, reversed) in cell {
            let face = &mesh.faces[f];
            let _ = write!(faces, "{} ", face.len());
            faces_len += 1 + face.len();
            if reversed {
                for p in face.iter().rev() {
                    let _ = write!(faces, "{p} ");
                }
            } else {
                for p in face {
                    let _ = write!(faces, "{p} ");
                }
            }
        }
        let _ = write!(face_offsets, "{faces_len} ");
    }
    progress.step(cell_count)?;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "<?xml version=\"1.0\"?>\n<VTKFile type=\"UnstructuredGrid\" version=\"1.0\" \
         byte_order=\"LittleEndian\" header_type=\"UInt32\">\n<UnstructuredGrid>\n\
         <Piece NumberOfPoints=\"{}\" NumberOfCells=\"{cell_count}\">",
        mesh.points.len()
    );
    out.push_str("<PointData>\n</PointData>\n<CellData>\n");
    for (name, column) in &columns {
        let name = xml_escape(name);
        match column {
            Column::Scalar(values) => {
                let _ = writeln!(
                    out,
                    "<DataArray type=\"Float64\" Name=\"{name}\" format=\"ascii\">"
                );
                for v in values {
                    let _ = write!(out, "{v} ");
                }
            }
            Column::Vector(values) => {
                let _ = writeln!(
                    out,
                    "<DataArray type=\"Float64\" Name=\"{name}\" NumberOfComponents=\"3\" \
                     format=\"ascii\">"
                );
                for v in values {
                    let _ = write!(out, "{} {} {} ", v[0], v[1], v[2]);
                }
            }
        }
        out.push_str("\n</DataArray>\n");
    }
    out.push_str("</CellData>\n<Points>\n<DataArray type=\"Float64\" Name=\"Points\" NumberOfComponents=\"3\" format=\"ascii\">\n");
    for p in &mesh.points {
        let _ = write!(out, "{} {} {} ", p[0], p[1], p[2]);
    }
    out.push_str("\n</DataArray>\n</Points>\n<Cells>\n");
    for (name, ty, body) in [
        // not-ui-text: VTK type name
        ("connectivity", "Int64", &connectivity),
        // not-ui-text: VTK type name
        ("offsets", "Int64", &offsets),
        ("types", "UInt8", &types),
        // not-ui-text: VTK type name
        ("faces", "Int64", &faces),
        // not-ui-text: VTK type name
        ("faceoffsets", "Int64", &face_offsets),
    ] {
        let _ = writeln!(
            out,
            "<DataArray type=\"{ty}\" Name=\"{name}\" format=\"ascii\">\n{body}\n</DataArray>"
        );
    }
    out.push_str("</Cells>\n</Piece>\n</UnstructuredGrid>\n</VTKFile>\n");
    Ok(out)
}

fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// One row per cell: `cell,x,y,z`, then each field (a vector as `name_x,name_y,name_z`).
pub fn cell_values_csv(cell_centres: &[[f64; 3]], fields: &ResultFields) -> Result<String, String> {
    cell_values_csv_with_progress(cell_centres, fields, &ExportProgress::default())
        .map_err(|e| e.to_string())
}

/// `cell_values_csv`, reporting cells done and stopping early when `progress.cancel` is set.
pub fn cell_values_csv_with_progress(
    cell_centres: &[[f64; 3]],
    fields: &ResultFields,
    progress: &ExportProgress,
) -> Result<String, ExportError> {
    let cell_count = cell_centres.len();
    progress.total.store(cell_count, Ordering::Relaxed);
    if cell_count == 0 {
        return Err(
            ui_text::tr!("post_processing.vtk_export.the_mesh_has_no_cells_so")
                .to_string()
                .into(),
        );
    }
    let columns = columns(fields, cell_count)?;
    let mut out = String::from("cell,x,y,z");
    for (name, column) in &columns {
        match column {
            Column::Scalar(_) => {
                let _ = write!(out, ",{}", csv_cell(name));
            }
            Column::Vector(_) => {
                for axis in ["x", "y", "z"] {
                    let _ = write!(out, ",{}", csv_cell(&format!("{name}_{axis}")));
                }
            }
        }
    }
    out.push('\n');
    for (i, c) in cell_centres.iter().enumerate() {
        progress.step(i)?;
        let _ = write!(out, "{i},{},{},{}", c[0], c[1], c[2]);
        for (_, column) in &columns {
            match column {
                Column::Scalar(v) => {
                    let _ = write!(out, ",{}", v[i]);
                }
                Column::Vector(v) => {
                    let _ = write!(out, ",{},{},{}", v[i][0], v[i][1], v[i][2]);
                }
            }
        }
        out.push('\n');
    }
    progress.step(cell_count)?;
    Ok(out)
}

/// Writes `text` to a temporary file beside `path`, flushes it, and renames it over `path`.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    write_atomic_with_progress(path, text, &ExportProgress::default()).map_err(|e| e.to_string())
}

/// `write_atomic`, checking `progress.cancel` between chunks and before the rename; a cancelled
/// write removes its temporary file and leaves `path` untouched.
pub fn write_atomic_with_progress(
    path: &Path,
    text: &str,
    progress: &ExportProgress,
) -> Result<(), ExportError> {
    write_atomic_bytes_with_progress(path, text.as_bytes(), progress)
}

/// `write_atomic_with_progress` for a binary file (a CGNS file, INT-10).
pub fn write_atomic_bytes_with_progress(
    path: &Path,
    bytes: &[u8],
    progress: &ExportProgress,
) -> Result<(), ExportError> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let fail = |e: std::io::Error| {
        ui_text::tr!(
            "post_processing.vtk_export.could_not_write_choose_a_folder",
            name = name,
            kind = e.kind()
        )
    };
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".orion-tmp");
    let tmp = path.with_file_name(tmp_name);
    let result = (|| {
        if progress.cancelled() {
            return Ok(false);
        }
        let mut file = std::fs::File::create(&tmp)?;
        for chunk in bytes.chunks(8 << 20) {
            if progress.cancelled() {
                return Ok(false);
            }
            file.write_all(chunk)?;
        }
        file.sync_all()?;
        drop(file);
        if progress.cancelled() {
            return Ok(false);
        }
        std::fs::rename(&tmp, path)?;
        Ok(true)
    })();
    match result {
        Ok(true) => Ok(()),
        Ok(false) => {
            let _ = std::fs::remove_file(&tmp);
            Err(ExportError::Cancelled)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(ExportError::Failed(fail(e)))
        }
    }
}

/// Exports the case's mesh and `fields` to `path` as a `.vtu`; returns the cell count written.
pub fn export_vtk(case_dir: &Path, fields: &ResultFields, path: &Path) -> Result<usize, String> {
    export_vtk_with_progress(case_dir, fields, path, &ExportProgress::default())
        .map_err(|e| e.to_string())
}

/// `export_vtk` for a background thread: reports progress and honours `progress.cancel`.
pub fn export_vtk_with_progress(
    case_dir: &Path,
    fields: &ResultFields,
    path: &Path,
    progress: &ExportProgress,
) -> Result<usize, ExportError> {
    export_vtk_stamped(case_dir, fields, path, progress, |text| text)
}

/// `export_vtk_with_progress` with `stamp` applied to the file's text before it is written
/// (MIL-03 / MIL-07: the identity and marking go in as an XML comment).
pub fn export_vtk_stamped(
    case_dir: &Path,
    fields: &ResultFields,
    path: &Path,
    progress: &ExportProgress,
    stamp: impl FnOnce(String) -> String,
) -> Result<usize, ExportError> {
    let mesh = ExportMesh::load(case_dir)?;
    if progress.cancelled() {
        return Err(ExportError::Cancelled);
    }
    let text = stamp(vtu_text_with_progress(&mesh, fields, progress)?);
    write_atomic_with_progress(path, &text, progress)?;
    Ok(mesh.cell_count())
}

/// Exports every cell's centre and `fields` to `path` as CSV; returns the cell count written.
pub fn export_cell_values(
    mesh: &PolyMesh,
    fields: &ResultFields,
    path: &Path,
) -> Result<usize, String> {
    export_cell_values_with_progress(&mesh.cell_centers, fields, path, &ExportProgress::default())
        .map_err(|e| e.to_string())
}

/// `export_cell_values` for a background thread (it needs only the cell centres): reports
/// progress and honours `progress.cancel`.
pub fn export_cell_values_with_progress(
    cell_centres: &[[f64; 3]],
    fields: &ResultFields,
    path: &Path,
    progress: &ExportProgress,
) -> Result<usize, ExportError> {
    export_cell_values_stamped(cell_centres, fields, path, progress, |text| text)
}

/// `export_cell_values_with_progress` with `stamp` applied to the file's text before it is
/// written (MIL-03 / MIL-07: `# ` identity and marking lines).
pub fn export_cell_values_stamped(
    cell_centres: &[[f64; 3]],
    fields: &ResultFields,
    path: &Path,
    progress: &ExportProgress,
    stamp: impl FnOnce(String) -> String,
) -> Result<usize, ExportError> {
    let text = stamp(cell_values_csv_with_progress(
        cell_centres,
        fields,
        progress,
    )?);
    write_atomic_with_progress(path, &text, progress)?;
    Ok(cell_centres.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field_reader::FieldData;
    use std::collections::BTreeMap;

    fn id(i: usize, j: usize, k: usize) -> usize {
        i * 4 + j * 2 + k
    }

    /// `n` unit hexahedra in a row along x: faces 0..n-1 are the internal ones.
    fn strip_mesh(n: usize) -> ExportMesh {
        let mut points = Vec::new();
        for i in 0..=n {
            for j in 0..2 {
                for k in 0..2 {
                    points.push([i as f64, j as f64, k as f64]);
                }
            }
        }
        let x_face = |i: usize| vec![id(i, 0, 0), id(i, 1, 0), id(i, 1, 1), id(i, 0, 1)];
        let (mut faces, mut owner, mut neighbour) = (Vec::new(), Vec::new(), Vec::new());
        for i in 1..n {
            faces.push(x_face(i));
            owner.push(i - 1);
            neighbour.push(i);
        }
        for c in 0..n {
            for j in 0..2 {
                faces.push(vec![
                    id(c, j, 0),
                    id(c + 1, j, 0),
                    id(c + 1, j, 1),
                    id(c, j, 1),
                ]);
                owner.push(c);
            }
            for k in 0..2 {
                faces.push(vec![
                    id(c, 0, k),
                    id(c + 1, 0, k),
                    id(c + 1, 1, k),
                    id(c, 1, k),
                ]);
                owner.push(c);
            }
        }
        faces.push(x_face(0));
        owner.push(0);
        faces.push(x_face(n));
        owner.push(n - 1);
        ExportMesh {
            points,
            faces,
            owner,
            neighbour,
        }
    }

    fn fields(n: usize) -> ResultFields {
        let mut map = BTreeMap::new();
        map.insert(
            "p".to_string(),
            FieldData::Scalars((0..n).map(|i| i as f64 * 10.0).collect()),
        );
        map.insert(
            "U".to_string(),
            FieldData::Vectors((0..n).map(|i| [i as f64, 0.5, -1.0]).collect()),
        );
        map.insert(
            "T".to_string(),
            FieldData::Uniform(FieldValue::Scalar(300.0)),
        );
        ResultFields {
            fields: map,
            ..Default::default()
        }
    }

    /// The numbers inside the `DataArray` named `name` (the cell-data one for field names).
    fn array(text: &str, name: &str) -> Vec<f64> {
        let key = format!("Name=\"{name}\"");
        let at = text.find(&key).unwrap_or_else(|| panic!("array {name}"));
        let body_start = text[at..].find('>').unwrap() + at + 1;
        let body_end = text[body_start..].find("</DataArray>").unwrap() + body_start;
        text[body_start..body_end]
            .split_whitespace()
            .map(|t| t.parse().unwrap())
            .collect()
    }

    #[test]
    fn test_vtu_has_one_polyhedron_per_cell_with_consistent_arrays() {
        let mesh = strip_mesh(3);
        let text = vtu_text(&mesh, &fields(3)).unwrap();
        if let Ok(dump) = std::env::var("ORION_DUMP_VTK") {
            std::fs::write(dump, &text).unwrap();
        }
        assert!(text.contains("NumberOfCells=\"3\""));
        assert!(text.contains("NumberOfPoints=\"16\""));
        let types = array(&text, "types");
        assert_eq!(types, vec![42.0; 3]);
        let connectivity = array(&text, "connectivity");
        let offsets = array(&text, "offsets");
        assert_eq!(offsets, vec![8.0, 16.0, 24.0]);
        assert_eq!(*offsets.last().unwrap() as usize, connectivity.len());
        let faces = array(&text, "faces");
        let face_offsets = array(&text, "faceoffsets");
        assert_eq!(face_offsets.len(), 3);
        let mut at = 0;
        for end in face_offsets {
            let n_faces = faces[at] as usize;
            assert_eq!(n_faces, 6);
            at += 1;
            for _ in 0..n_faces {
                let n_pts = faces[at] as usize;
                assert_eq!(n_pts, 4);
                for p in &faces[at + 1..at + 1 + n_pts] {
                    assert!((*p as usize) < 16);
                }
                at += 1 + n_pts;
            }
            assert_eq!(at, end as usize);
        }
        assert_eq!(at, faces.len());
    }

    #[test]
    fn test_vtu_field_arrays_match_the_cell_count() {
        let text = vtu_text(&strip_mesh(4), &fields(4)).unwrap();
        assert_eq!(array(&text, "p"), vec![0.0, 10.0, 20.0, 30.0]);
        assert_eq!(array(&text, "U").len(), 12);
        assert!(text.contains("Name=\"U\" NumberOfComponents=\"3\""));
        assert_eq!(array(&text, "T"), vec![300.0; 4]);
    }

    #[test]
    fn test_a_neighbour_cell_sees_an_internal_face_reversed() {
        let mesh = strip_mesh(2);
        let text = vtu_text(&mesh, &fields(2)).unwrap();
        let faces = array(&text, "faces");
        let shared = &mesh.faces[0];
        let reversed: Vec<f64> = shared.iter().rev().map(|&p| p as f64).collect();
        let forward: Vec<f64> = shared.iter().map(|&p| p as f64).collect();
        let has = |needle: &[f64]| faces.windows(5).any(|w| w[0] == 4.0 && &w[1..] == needle);
        assert!(has(&forward) && has(&reversed));
    }

    #[test]
    fn test_a_field_with_the_wrong_count_is_refused_with_the_next_action() {
        let err = vtu_text(&strip_mesh(3), &fields(2)).unwrap_err();
        assert!(
            err.contains("holds 2 values but the mesh has 3 cells"),
            "{err}"
        );
        assert!(err.contains("export again"), "{err}");
    }

    #[test]
    fn test_cell_values_csv_has_a_row_per_cell_with_vector_components() {
        let centres = vec![[0.5, 0.5, 0.5], [1.5, 0.5, 0.5]];
        let csv = cell_values_csv(&centres, &fields(2)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "cell,x,y,z,T,U_x,U_y,U_z,p");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[2], "1,1.5,0.5,0.5,300,1,0.5,-1,10");
    }

    #[test]
    fn test_write_atomic_leaves_no_temp_file_and_errors_name_no_path() {
        let dir = std::env::temp_dir().join(format!("orion-vtk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("a.csv");
        write_atomic(&out, "x").unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "x");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let err = write_atomic(&dir.join("missing").join("b.vtu"), "x").unwrap_err();
        assert!(
            err.contains("b.vtu") && !err.contains(dir.to_str().unwrap()),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_set_cancel_flag_leaves_no_file_and_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("orion-vtk-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.vtu");
        let progress = ExportProgress::default();
        progress.cancel.store(true, Ordering::SeqCst);
        let result = write_atomic_with_progress(&path, "text", &progress);
        assert_eq!(result, Err(ExportError::Cancelled));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);

        let centres = vec![[0.0; 3]; 3];
        let fields = ResultFields::default();
        let result = export_cell_values_with_progress(&centres, &fields, &path, &progress);
        assert_eq!(result, Err(ExportError::Cancelled));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
