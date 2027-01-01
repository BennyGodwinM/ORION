//! GEO-02: STEP geometry import (AP203, AP214 and AP242) through OpenCASCADE.
//!
//! OpenCASCADE runs in the `orion-step` helper process (built with the `occt` feature), never in
//! the GUI process: a crash in the CAD kernel on a bad file then ends only the helper, and the
//! GUI shows an error instead (ARC-05). This library is the GUI's side of that boundary: it
//! finds the helper, runs it with the user's tessellation tolerance, can stop it (Cancel), and
//! reads its report. The helper writes the tessellated surface as a binary STL in millimetres,
//! so the rest of the import (welding, watertight check, unit conversion) is the STL path's.
//!
//! The report's numbers come from the CAD kernel (face count, deviation) and from the STEP
//! text itself (schema, `ADVANCED_FACE` entity count), so the two can be compared.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The helper's file name (`orion-step.exe` on Windows).
pub const HELPER_NAME: &str = if cfg!(windows) {
    "orion-step.exe"
} else {
    "orion-step"
};

/// Environment variable that names the helper explicitly (tests, unusual installs).
pub const HELPER_ENV: &str = "ORION_STEP_HELPER";

/// The default linear tolerance: 0.1 mm keeps a 1 m wing within a tenth of a millimetre of its
/// CAD surface with a triangle count snappyHexMesh handles comfortably.
pub const DEFAULT_TOLERANCE_MM: f64 = 0.1;
/// The default angular tolerance (OpenCASCADE's own default, 0.5 rad, is about 28.6 degrees).
pub const DEFAULT_ANGLE_DEG: f64 = 20.0;
/// The smallest linear tolerance the importer accepts: finer than this the triangle count of a
/// normal part runs into the hundreds of millions.
pub const MIN_TOLERANCE_MM: f64 = 0.0001;

/// `true` for `.step` / `.stp` files (any letter case).
pub fn is_step_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("step") || e.eq_ignore_ascii_case("stp"))
        .unwrap_or(false)
}

/// GEO-03: `true` for `.igs` / `.iges` files (any letter case).
pub fn is_iges_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("igs") || e.eq_ignore_ascii_case("iges"))
        .unwrap_or(false)
}

/// GEO-03: checks that a file is fixed-format ASCII IGES (80-column records whose column 73
/// names the section; the first record is the Start section, `S`) without the CAD kernel.
pub fn read_iges_header(path: &Path) -> Result<(), StepImportError> {
    use std::io::Read as _;
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(4096).read_to_end(&mut head))
        .map_err(|e| StepImportError::Unreadable(e.to_string()))?;
    parse_iges_header(&head)
}

/// [`read_iges_header`] on bytes already in memory.
pub fn parse_iges_header(bytes: &[u8]) -> Result<(), StepImportError> {
    let first = bytes.split(|&b| b == b'\n').next().unwrap_or(&[]);
    let first = first.strip_suffix(b"\r").unwrap_or(first);
    if first.len() >= 73 && first[72] == b'S' {
        Ok(())
    } else {
        Err(StepImportError::NotIges)
    }
}

/// The application protocol a STEP file declares in its `FILE_SCHEMA` header line.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StepSchema {
    /// `CONFIG_CONTROL_DESIGN` (AP203 edition 1) or `AP203_CONFIGURATION_CONTROLLED_3D_DESIGN...`
    Ap203,
    /// `AUTOMOTIVE_DESIGN`.
    Ap214,
    /// `AP242_MANAGED_MODEL_BASED_3D_ENGINEERING...`.
    Ap242,
    /// Any other schema name, as written.
    Other(String),
}

impl std::fmt::Display for StepSchema {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StepSchema::Ap203 => write!(f, "AP203"),
            StepSchema::Ap214 => write!(f, "AP214"),
            StepSchema::Ap242 => write!(f, "AP242"),
            StepSchema::Other(s) => write!(f, "{s}"),
        }
    }
}

impl StepSchema {
    fn from_name(name: &str) -> StepSchema {
        let upper = name.trim().to_ascii_uppercase();
        if upper.starts_with("CONFIG_CONTROL_DESIGN") || upper.starts_with("AP203") {
            StepSchema::Ap203
        } else if upper.starts_with("AUTOMOTIVE_DESIGN") || upper.starts_with("AP214") {
            StepSchema::Ap214
        } else if upper.starts_with("AP242") {
            StepSchema::Ap242
        } else {
            StepSchema::Other(name.trim().to_string())
        }
    }
}

/// What the STEP text itself says, read without the CAD kernel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepHeader {
    pub schema: Option<StepSchema>,
    /// The number of `ADVANCED_FACE` entities: each face definition once, so a part used twice
    /// in an assembly counts once here but twice in [`StepReport::faces`].
    pub advanced_faces: usize,
}

/// Reads the schema and counts the face entities of a STEP file. An error names why the file
/// is not STEP at all (the CAD kernel is not needed to tell).
pub fn read_header(path: &Path) -> Result<StepHeader, StepImportError> {
    let bytes = std::fs::read(path).map_err(|e| StepImportError::Unreadable(e.to_string()))?;
    parse_header(&bytes)
}

/// [`read_header`] on bytes already in memory.
pub fn parse_header(bytes: &[u8]) -> Result<StepHeader, StepImportError> {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    if !bytes[start..].starts_with(b"ISO-10303-21") {
        return Err(StepImportError::NotStep);
    }
    let text = String::from_utf8_lossy(bytes);
    let schema = text.find("FILE_SCHEMA").and_then(|at| {
        let rest = &text[at..];
        let open = rest.find('\'')?;
        let close = rest[open + 1..].find('\'')?;
        let name = &rest[open + 1..open + 1 + close];
        Some(StepSchema::from_name(
            name.split(|c: char| c == '{' || c.is_whitespace())
                .next()
                .unwrap_or(name),
        ))
    });
    Ok(StepHeader {
        schema,
        advanced_faces: count_entities(&text, "ADVANCED_FACE"),
    })
}

/// Counts `= NAME (` entity instances (spaces allowed around `=` and before `(`).
fn count_entities(text: &str, name: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut from = 0;
    while let Some(found) = text[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        let before = text[..at].trim_end();
        let after = text[from..].trim_start();
        let whole_word = bytes
            .get(from)
            .is_none_or(|b| !(b.is_ascii_alphanumeric() || *b == b'_'));
        if before.ends_with('=') && after.starts_with('(') && whole_word {
            count += 1;
        }
    }
    count
}

/// The helper's report of one import (its stdout, JSON).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StepReport {
    /// Faces in the imported shape, each placed occurrence counted (OpenCASCADE's face map).
    pub faces: u32,
    pub solids: u32,
    /// Faces OpenCASCADE could not tessellate (left out of the surface).
    pub untessellated_faces: u32,
    pub triangles: u64,
    /// The linear tolerance the surface was tessellated with, millimetres.
    pub tolerance_mm: f64,
    pub angle_deg: f64,
    /// The largest distance found between a triangle (its centroid and edge midpoints) and the
    /// CAD surface it approximates, millimetres.
    pub max_deviation_mm: f64,
    /// The deflection OpenCASCADE's mesher was given on its last pass: the tolerance, or less
    /// when the first pass strayed further from the surface than the tolerance.
    pub mesh_deflection_mm: f64,
    pub sampled_points: u64,
    /// The length unit the file states (OpenCASCADE's name for it, e.g. "MM", "M", "INCH").
    pub file_unit: Option<String>,
    /// ORN-C-003: the surface's bodies (solids, else shells, else loose faces) in triangle
    /// order: the first `triangles` triangles of the written surface are the first body's, and
    /// so on. Reports from before this field have none.
    #[serde(default)]
    pub bodies: Vec<StepBody>,
}

/// ORN-C-003: one body of a STEP file (an OpenVSP component is one) and how many triangles of
/// the written surface it has.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StepBody {
    /// The name the STEP file gives it, or `solid_N` / `shell_N` / `faces` when it gives none.
    pub name: String,
    pub triangles: u64,
}

/// ORN-C-003: the runs of triangles per body after welding. `triangle_body[i]` is the body of
/// input triangle `i`; `kept` the input index of each kept triangle, in order. Bodies with no
/// kept triangle are left out.
pub fn body_runs(names: &[String], triangle_body: &[u32], kept: &[u32]) -> Vec<StepBody> {
    let mut runs: Vec<StepBody> = Vec::new();
    let mut last = None;
    for &t in kept {
        let b = triangle_body.get(t as usize).copied().unwrap_or(u32::MAX);
        if last == Some(b) {
            runs.last_mut().expect("a run is open").triangles += 1;
        } else {
            let name = names
                .get(b as usize)
                .cloned()
                .unwrap_or_else(|| "faces".to_string());
            runs.push(StepBody { name, triangles: 1 });
            last = Some(b);
        }
    }
    runs
}

impl StepReport {
    /// `true` when the measured deviation is within the tolerance asked for.
    pub fn within_tolerance(&self) -> bool {
        self.max_deviation_mm <= self.tolerance_mm
    }
}

/// Why a STEP import failed. Each message names the problem; [`StepImportError::next_action`]
/// names what the user can do.
#[derive(Clone, Debug, PartialEq)]
pub enum StepImportError {
    /// The helper is not installed beside ORION.
    HelperMissing,
    /// The file could not be read from disk.
    Unreadable(String),
    /// The file does not start with the STEP (ISO 10303-21) header.
    NotStep,
    /// GEO-03: the file is not fixed-format ASCII IGES.
    NotIges,
    /// The tolerance is not a positive number at least [`MIN_TOLERANCE_MM`].
    BadTolerance,
    /// The CAD kernel could not read or tessellate the file (its own reason).
    Kernel(String),
    /// The helper stopped without a report (crashed, or was killed by the system).
    HelperCrashed(String),
    /// The user pressed Cancel.
    Cancelled,
}

impl std::fmt::Display for StepImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StepImportError::HelperMissing => write!(
                f,
                "{}",
                ui_text::tr!(
                    "step_import.the_step_reader_is_not_installed",
                    HELPER_NAME = HELPER_NAME
                )
            ),
            StepImportError::Unreadable(e) => write!(
                f,
                "{}",
                ui_text::tr!("step_import.the_file_could_not_be_read", e = e)
            ),
            StepImportError::NotStep => write!(
                f,
                "{}",
                ui_text::tr!("step_import.the_file_is_not_step_data")
            ),
            StepImportError::NotIges => write!(
                f,
                "{}",
                ui_text::tr!("step_import.the_file_is_not_ascii_iges")
            ),
            StepImportError::BadTolerance => write!(
                f,
                "{}",
                ui_text::tr!(
                    "step_import.the_tessellation_tolerance_must_be_a",
                    MIN_TOLERANCE_MM = MIN_TOLERANCE_MM
                )
            ),
            StepImportError::Kernel(e) => write!(f, "{e}"),
            StepImportError::HelperCrashed(e) => {
                write!(
                    f,
                    "{}",
                    ui_text::tr!("step_import.the_step_reader_stopped_unexpectedly", e = e)
                )
            }
            StepImportError::Cancelled => write!(
                f,
                "{}",
                ui_text::tr!("step_import.the_import_was_cancelled")
            ),
        }
    }
}

impl std::error::Error for StepImportError {}

impl StepImportError {
    /// What the user can do next (BAS-06/BAS-10: every error names the fix).
    pub fn next_action(&self) -> &'static str {
        match self {
            StepImportError::HelperMissing => {
                ui_text::tr!("step_import.reinstall_orion_to_restore_the_step")
            }
            StepImportError::Unreadable(_) => {
                ui_text::tr!("step_import.check_that_the_file_exists_and")
            }
            StepImportError::NotStep => {
                ui_text::tr!("step_import.export_the_geometry_from_your_cad")
            }
            StepImportError::NotIges => {
                ui_text::tr!("step_import.export_the_geometry_from_your_cad_2")
            }
            StepImportError::BadTolerance => {
                ui_text::tr!("step_import.enter_a_tolerance_such_as_0")
            }
            StepImportError::Kernel(_) => {
                ui_text::tr!("step_import.export_the_geometry_again_from_your")
            }
            StepImportError::HelperCrashed(_) => {
                ui_text::tr!("step_import.import_again_with_a_larger_step")
            }
            StepImportError::Cancelled => {
                ui_text::tr!("step_import.import_the_file_again_when_you")
            }
        }
    }
}

/// Where the helper is: `ORION_STEP_HELPER` if set, else beside the running executable (the
/// installed layout), else in the Cargo target folders next to it (a development build, where
/// test binaries live one folder deeper in `deps/`).
pub fn helper_path() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os(HELPER_ENV) {
        let p = PathBuf::from(explicit);
        return p.is_file().then_some(p);
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let mut candidates = vec![dir.join(HELPER_NAME)];
    if dir.file_name().is_some_and(|n| n == "deps") {
        if let Some(profile) = dir.parent() {
            candidates.push(profile.join(HELPER_NAME));
        }
    }
    if let Some(target) = dir
        .ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == "target"))
    {
        candidates.push(target.join("release").join(HELPER_NAME));
        candidates.push(target.join("debug").join(HELPER_NAME));
    }
    candidates.into_iter().find(|c| c.is_file())
}

/// One STEP import request.
#[derive(Clone, Debug)]
pub struct Request<'a> {
    pub input: &'a Path,
    /// Where the helper writes the tessellated surface (binary STL, millimetres).
    pub output_stl: &'a Path,
    pub tolerance_mm: f64,
    pub angle_deg: f64,
}

/// Runs the helper for `request`, polling `cancelled` so Cancel stops it within ~50 ms (the
/// helper process is killed: OpenCASCADE cannot be interrupted from inside).
pub fn run(
    helper: &Path,
    request: &Request<'_>,
    cancelled: &AtomicBool,
) -> Result<StepReport, StepImportError> {
    if !(request.tolerance_mm.is_finite() && request.tolerance_mm >= MIN_TOLERANCE_MM) {
        return Err(StepImportError::BadTolerance);
    }
    let mut child = Command::new(helper)
        .arg("tessellate")
        .arg(request.input)
        .arg("--tolerance-mm")
        .arg(request.tolerance_mm.to_string())
        .arg("--angle-deg")
        .arg(request.angle_deg.to_string())
        .arg("--out")
        .arg(request.output_stl)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            StepImportError::HelperCrashed(ui_text::tr!("step_import.could_not_start_it", e = e))
        })?;
    // Drain both pipes on their own threads so a chatty helper never blocks on a full pipe.
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let out_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let status = loop {
        if cancelled.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(StepImportError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(StepImportError::HelperCrashed(e.to_string())),
        }
    };
    let stdout = out_reader.join().unwrap_or_default();
    let stderr = err_reader.join().unwrap_or_default();
    if status.success() {
        return serde_json::from_str(stdout.trim()).map_err(|e| {
            StepImportError::HelperCrashed(ui_text::tr!(
                "step_import.its_report_was_unreadable",
                e = e
            ))
        });
    }
    // Exit 1 with "Error: <problem>." on stderr is the helper's own diagnosis of the file.
    if status.code() == Some(1) {
        if let Some(problem) = stderr
            .lines()
            .find_map(|l| l.strip_prefix("Error: "))
            .map(|p| p.trim_end_matches('.').to_string())
        {
            return Err(StepImportError::Kernel(problem));
        }
    }
    let how = match status.code() {
        Some(code) => ui_text::tr!("step_import.exit_code", code = code),
        None => ui_text::tr!("step_import.it_was_stopped_by_the_system").to_string(),
    };
    Err(StepImportError::HelperCrashed(how))
}

/// Joins the per-face triangulations OpenCASCADE makes into one surface: nodes closer than
/// `eps` (the same point reached from two faces, or from both sides of a closed surface's seam)
/// become one vertex, and triangles that collapse to a line or a point (at a sphere's poles)
/// are dropped. `nodes` holds x, y, z per node; `triangles` three node indices each.
pub fn weld(nodes: &[f64], triangles: &[u32], eps: f64) -> geometry::mesh::TriangleMesh {
    weld_tracked(nodes, triangles, eps).0
}

/// [`weld`], also giving the input index of each triangle kept (ORN-C-003 keeps each body's
/// triangles together through it).
pub fn weld_tracked(
    nodes: &[f64],
    triangles: &[u32],
    eps: f64,
) -> (geometry::mesh::TriangleMesh, Vec<u32>) {
    use std::collections::HashMap;
    let cell = |v: f64| (v / eps).floor() as i64;
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut kept: Vec<[f64; 3]> = Vec::new();
    let mut index_of = Vec::with_capacity(nodes.len() / 3);
    for p in nodes.as_chunks::<3>().0.iter() {
        let p = [p[0], p[1], p[2]];
        let c = p.map(cell);
        let mut found = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        for &i in list {
                            let q = kept[i as usize];
                            let d2 = (p[0] - q[0]).powi(2)
                                + (p[1] - q[1]).powi(2)
                                + (p[2] - q[2]).powi(2);
                            if d2 <= eps * eps {
                                found = Some(i);
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
        let i = found.unwrap_or_else(|| {
            let i = kept.len() as u32;
            kept.push(p);
            grid.entry(c).or_default().push(i);
            i
        });
        index_of.push(i);
    }
    let (triangles, kept_index): (Vec<[u32; 3]>, Vec<u32>) = triangles
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [t[0], t[1], t[2]].map(|n| index_of[n as usize]))
        .enumerate()
        .filter(|(_, t)| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
        .map(|(i, t)| (t, i as u32))
        .unzip();
    let mesh = geometry::mesh::TriangleMesh {
        vertices: kept
            .into_iter()
            .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
            .collect(),
        triangles,
    };
    (mesh, kept_index)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AP214_HEAD: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('x'),'2;1');\n\
        FILE_NAME('a.step','2026-12-19',(''),(''),'','','');\n\
        FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n\
        #10 = ADVANCED_FACE ( 'NONE', ( #11 ), #12, .T. ) ;\n#20=ADVANCED_FACE('',(#21),#22,.F.);\n\
        #30 = FACE_BOUND('',#31,.T.);\n#40 = ADVANCED_FACE_X('');\nENDSEC;\nEND-ISO-10303-21;\n";

    #[test]
    fn test_geo_02_step_extensions_are_recognised() {
        assert!(is_step_extension(Path::new("wing.step")));
        assert!(is_step_extension(Path::new("WING.STP")));
        assert!(is_step_extension(Path::new("a.Step")));
        assert!(!is_step_extension(Path::new("wing.stl")));
        assert!(!is_step_extension(Path::new("step")));
    }

    #[test]
    fn test_geo_03_iges_extensions_and_header() {
        assert!(is_iges_extension(Path::new("wing.igs")));
        assert!(is_iges_extension(Path::new("WING.IGES")));
        assert!(!is_iges_extension(Path::new("wing.step")));
        assert!(!is_step_extension(Path::new("wing.igs")));
        let mut record = format!("{:<72}S      1\n", "start section");
        assert!(parse_iges_header(record.as_bytes()).is_ok());
        record = record.replace("\n", "\r\n");
        assert!(parse_iges_header(record.as_bytes()).is_ok());
        assert_eq!(
            parse_iges_header(b"solid x\nendsolid x\n"),
            Err(StepImportError::NotIges)
        );
        assert!(!StepImportError::NotIges.next_action().is_empty());
    }

    #[test]
    fn test_geo_02_header_names_the_schema_and_counts_faces() {
        let h = parse_header(AP214_HEAD.as_bytes()).unwrap();
        assert_eq!(h.schema, Some(StepSchema::Ap214));
        // Two ADVANCED_FACE instances; FACE_BOUND and ADVANCED_FACE_X are other entities.
        assert_eq!(h.advanced_faces, 2);
    }

    #[test]
    fn test_geo_02_each_protocol_name_maps_to_its_ap() {
        for (name, ap) in [
            ("CONFIG_CONTROL_DESIGN", StepSchema::Ap203),
            ("AP203_CONFIGURATION_CONTROLLED_3D_DESIGN_OF_MECHANICAL_PARTS_AND_ASSEMBLIES_MIM_LF", StepSchema::Ap203),
            ("AUTOMOTIVE_DESIGN", StepSchema::Ap214),
            ("AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF", StepSchema::Ap242),
        ] {
            assert_eq!(StepSchema::from_name(name), ap, "{name}");
        }
        assert_eq!(
            StepSchema::from_name("IFC4"),
            StepSchema::Other("IFC4".to_string())
        );
    }

    #[test]
    fn test_geo_02_a_non_step_file_is_refused_with_the_fix() {
        let err = parse_header(b"solid cube\nendsolid cube\n").unwrap_err();
        assert_eq!(err, StepImportError::NotStep);
        assert!(err.to_string().contains("ISO-10303-21"));
        assert!(err.next_action().contains("STEP"));
    }

    #[test]
    fn test_geo_02_tolerance_below_the_floor_is_refused_before_starting_the_helper() {
        let req = Request {
            input: Path::new("a.step"),
            output_stl: Path::new("a.stl"),
            tolerance_mm: 0.0,
            angle_deg: DEFAULT_ANGLE_DEG,
        };
        let never = AtomicBool::new(false);
        let err = run(Path::new("no-such-helper"), &req, &never).unwrap_err();
        assert_eq!(err, StepImportError::BadTolerance);
        let nan = Request {
            tolerance_mm: f64::NAN,
            ..req
        };
        assert_eq!(
            run(Path::new("no-such-helper"), &nan, &never).unwrap_err(),
            StepImportError::BadTolerance
        );
    }

    #[test]
    fn test_geo_02_weld_joins_seam_nodes_and_drops_collapsed_triangles() {
        // Two triangles sharing an edge whose ends differ by 1e-9 (a seam), plus one triangle
        // whose corners collapse onto one point (a pole).
        let nodes = [
            0.0,
            0.0,
            0.0, //
            1.0,
            0.0,
            0.0, //
            0.0,
            1.0,
            0.0, //
            1.0 + 1e-9,
            0.0,
            0.0, //
            0.0,
            1.0 - 1e-9,
            0.0, //
            1.0,
            1.0,
            0.0, //
            5.0,
            5.0,
            5.0, //
            5.0,
            5.0,
            5.0 + 1e-10, //
            6.0,
            5.0,
            5.0,
        ];
        let triangles = [0, 1, 2, 3, 5, 4, 6, 7, 8];
        let mesh = weld(&nodes, &triangles, 1e-6);
        assert_eq!(mesh.vertices.len(), 6);
        assert_eq!(mesh.triangles, vec![[0, 1, 2], [1, 3, 2]]);
    }

    #[test]
    fn test_geo_02_every_error_names_a_next_action() {
        for e in [
            StepImportError::HelperMissing,
            StepImportError::Unreadable("x".into()),
            StepImportError::NotStep,
            StepImportError::BadTolerance,
            StepImportError::Kernel("x".into()),
            StepImportError::HelperCrashed("x".into()),
            StepImportError::Cancelled,
        ] {
            assert!(!e.to_string().is_empty());
            assert!(e.next_action().ends_with('.'), "{e:?}");
        }
    }
}

/// ORN-C-003: body runs survive the weld's dropped triangles.
#[cfg(test)]
mod body_run_tests {
    use super::*;

    #[test]
    fn runs_follow_the_kept_triangles() {
        let names = vec!["wing".to_string(), "fuselage".to_string()];
        // Five triangles: bodies 0,0,1,1,1; triangle 1 and 4 dropped by the weld.
        let runs = body_runs(&names, &[0, 0, 1, 1, 1], &[0, 2, 3]);
        assert_eq!(
            runs,
            vec![
                StepBody {
                    name: "wing".into(),
                    triangles: 1
                },
                StepBody {
                    name: "fuselage".into(),
                    triangles: 2
                },
            ]
        );
        // A body whose triangles were all dropped is left out.
        let runs = body_runs(&names, &[0, 1], &[1]);
        assert_eq!(
            runs,
            vec![StepBody {
                name: "fuselage".into(),
                triangles: 1
            }]
        );
    }

    #[test]
    fn weld_tracked_reports_the_kept_triangles() {
        // Two triangles, the second degenerate (two equal corners).
        let nodes = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0];
        let (mesh, kept) = weld_tracked(&nodes, &[0, 1, 2, 1, 3, 2], 1e-6);
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(kept, vec![0]);
    }
}
