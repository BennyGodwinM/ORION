//! Loads everything Post-Processing shows for one case, straight from the case folder
//! — the final time directory's fields, the polyMesh, `nu`, and the solver named in
//! `system/controlDict` — so a case solved from a plain WSL terminal reads exactly like one
//! solved through the application (TOR-05-jOrfkkV). Designed to run on a background thread
//! (UX Baseline "Progress feedback"): it checks a cancel flag between files, and every way a
//! case can fail to load is a distinct `CaseLoadError` so the screen can name the actual
//! problem and its fix (TOR-05-NdYX1ws).

use crate::field_reader::{self, ResultFields};
use crate::poly_mesh::{self, strip_comments, PolyMesh};
use crate::PostProcessingError;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, PartialEq)]
pub struct LoadedCase {
    pub poly_mesh: PolyMesh,
    pub fields: ResultFields,
    /// The loaded time directory's own name, e.g. `"1000"` (the final time unless another
    /// was asked for).
    pub time_name: String,
    /// PST-02: every result time directory past `0`, earliest first (`result_times`).
    pub times: Vec<String>,
    /// See `derived_fields::read_case_kinematic_viscosity`.
    pub nu: Option<f64>,
    /// The `application` entry of `system/controlDict`, or the problem reading it.
    pub solver: Result<String, String>,
    /// TOR-05-qfryvEN: the wall-based derived fields, computed here on the loader's thread —
    /// once per load, never per frame. The cell fields are computed when first selected
    /// (PST-16, `derived_fields::compute_cell_field`).
    pub derived: crate::derived_fields::DerivedFields,
    /// PST-06: the case's ideal gas (or why it cannot be read), the one input of the lazily
    /// computed Mach number that is not in the fields.
    pub gas: Option<Result<crate::derived_fields::IdealGas, String>>,
    /// TOR-05-vVxfHwY: the Force Breakdown, read here once per load (and again on Retry /
    /// Reload Results), never per frame.
    pub forces: crate::forces_reader::ForceBreakdownState,
    /// NUM-04: the wall-treatment check (y+ against each wall's model), or why there is none.
    pub wall_check: Result<crate::wall_treatment::WallTreatmentCheck, String>,
    /// Issue #134 review: the reconstruct marker names this time but there is no processor copy
    /// to check it against, so it may be incomplete — shown as a warning on S-05.
    pub unchecked_time: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaseLoadError {
    /// Issue #153: a mesh or result file exists only as a compressed `.gz` copy, which ORION
    /// does not read. Carries the file, relative to the case (`constant/polyMesh/points`).
    Compressed(String),
    /// Issue #153: a layout ORION does not read (a binary field type it does not know, or
    /// binary faces that are not a faceCompactList). Carries the file, relative to the case.
    UnsupportedLayout(String),
    /// Issue #151: a mesh or result file with no `FoamFile` header, not text where it should be,
    /// or holding an impossible value: damaged, or not an OpenFOAM file. Carries the file,
    /// relative to the case, and the cause.
    Damaged { file: String, detail: String },
    /// No time directory past `0` exists (and no decomposed results either).
    NoResults,
    /// Results exist only inside `processor*` directories — a decomposed parallel run that
    /// was never reconstructed.
    DecomposedOnly,
    /// `constant/polyMesh` is absent.
    MeshMissing,
    /// Issue #134: the final time at the case root is named by `.orion-reconstructing` and
    /// is not a whole reconstruction — a reconstruct is still writing it, or was stopped.
    Reconstructing,
    /// TOR-05-NdYX1ws, issue #151: a mesh or result file that is still being written, ends
    /// early, or is missing from the final time directory (the typed `Incomplete` kind): the
    /// file relative to the case, and why. Waiting for the run to finish fixes it.
    IncompleteFile { file: String, detail: String },
    /// Issue #151 review: a result file that reads fine but does not match the mesh (a value
    /// count that is not the cell count, a field of the wrong type). Waiting does not fix it.
    Mismatched { file: String, detail: String },
    /// Issue #151: a mesh or result file that could not be opened or read (a permission error, a
    /// file in use): the file relative to the case, and the cause.
    Unreadable { file: String, detail: String },
    /// PST-02: the time directory chosen on the time slider is no longer in the case folder
    /// (deleted, or the case was re-run). Carries the time's name.
    TimeMissing(String),
    /// The user cancelled the load.
    Cancelled,
}

/// Issue #151: the case-load error a file problem maps to, by its typed kind, never by message
/// text. An error that carries no file (the parsers' own untyped `Incomplete`) is named for
/// `fallback_file`, what was being read — no case-load error is ever without a file name.
fn file_problem(error: &PostProcessingError, fallback_file: &str) -> CaseLoadError {
    use crate::foam_files::FileErrorKind;
    let PostProcessingError::File(e) = error else {
        return CaseLoadError::IncompleteFile {
            file: fallback_file.to_string(),
            detail: ui_text::tr!("post_processing.case_loader.it_ends_early_or_holds_a").into(),
        };
    };
    let (file, detail) = (e.file.clone(), e.detail.clone());
    match e.kind {
        FileErrorKind::Compressed => CaseLoadError::Compressed(file),
        FileErrorKind::Unsupported => CaseLoadError::UnsupportedLayout(file),
        FileErrorKind::Damaged => CaseLoadError::Damaged { file, detail },
        FileErrorKind::Incomplete => CaseLoadError::IncompleteFile { file, detail },
        FileErrorKind::Mismatched => CaseLoadError::Mismatched { file, detail },
        FileErrorKind::Unreadable => CaseLoadError::Unreadable { file, detail },
    }
}

/// Issue #153: a `.gz` copy of a mesh or result file with no plain one is a named refusal, not a
/// "mesh missing" or "incomplete" report.
fn compressed_case_files(mesh_dir: &Path, time_dir: &Path) -> Option<CaseLoadError> {
    let names = [
        (mesh_dir, "points"),
        (mesh_dir, "faces"),
        (mesh_dir, "owner"),
        (mesh_dir, "neighbour"),
        (time_dir, "U"),
        (time_dir, "p"),
    ];
    names
        .iter()
        .find_map(|(dir, name)| crate::foam_files::compressed_sibling(&dir.join(name)))
        .map(|e| CaseLoadError::Compressed(e.file))
}

fn has_processor_dirs(case_dir: &Path) -> bool {
    std::fs::read_dir(case_dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                e.file_type().is_ok_and(|t| t.is_dir())
                    && e.file_name().to_string_lossy().starts_with("processor")
            })
        })
        .unwrap_or(false)
}

/// Whether the case folder holds any solver results at all — a time directory past `0`, or
/// `processor*` directories — the only evidence of a run made outside the application
/// (TOR-05-jOrfkkV).
pub fn has_results_on_disk(case_dir: &Path) -> bool {
    final_result_time_dir(case_dir).is_some() || has_processor_dirs(case_dir)
}

/// The final time directory past `0`, as (`path`, `name`) — `None` when only `0` (the
/// initial conditions) or nothing exists.
pub fn final_result_time_dir(case_dir: &Path) -> Option<(std::path::PathBuf, String)> {
    let dir = field_reader::find_latest_time_dir(case_dir)?;
    let name = dir.file_name()?.to_string_lossy().to_string();
    let time: f64 = name.parse().ok()?;
    (time > 0.0).then_some((dir, name))
}

/// PST-02: the names of every result time directory past `0` (a name that parses as a
/// number), earliest first — what the time slider steps through.
pub fn result_times(case_dir: &Path) -> Vec<String> {
    let mut times: Vec<(f64, String)> = std::fs::read_dir(case_dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let time: f64 = name.parse().ok()?;
                    (time > 0.0 && time.is_finite()).then_some((time, name))
                })
                .collect()
        })
        .unwrap_or_default();
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    times.into_iter().map(|(_, name)| name).collect()
}

/// Reads `application <name>;` from `system/controlDict`.
pub fn read_solver_application(case_dir: &Path) -> Result<String, String> {
    let text =
        std::fs::read_to_string(case_dir.join("system").join("controlDict")).map_err(|_| {
            ui_text::tr!("post_processing.case_loader.system_controldict_could_not_be_read")
                .to_string()
        })?;
    strip_comments(&text)
        .lines()
        .find_map(|line| {
            let rest = line.trim().strip_prefix("application")?;
            if !rest.starts_with(char::is_whitespace) {
                return None;
            }
            let name = rest.trim().trim_end_matches(';').trim();
            (!name.is_empty()).then(|| name.to_string())
        })
        .ok_or_else(|| {
            ui_text::tr!("post_processing.case_loader.system_controldict_has_no_application")
                .to_string()
        })
}

fn check(cancel: &AtomicBool) -> Result<(), CaseLoadError> {
    if cancel.load(Ordering::SeqCst) {
        Err(CaseLoadError::Cancelled)
    } else {
        Ok(())
    }
}

/// Loads `case_dir`'s final time for Post-Processing. Returns `Cancelled` as soon as `cancel`
/// is seen set.
pub fn load_case(case_dir: &Path, cancel: &AtomicBool) -> Result<LoadedCase, CaseLoadError> {
    load_case_at(case_dir, None, cancel)
}

/// PST-02: loads `case_dir` at the time directory named `time` (the final time when `None`).
/// A named time that is no longer on disk is `TimeMissing`.
pub fn load_case_at(
    case_dir: &Path,
    time: Option<&str>,
    cancel: &AtomicBool,
) -> Result<LoadedCase, CaseLoadError> {
    check(cancel)?;
    if crate::reconstruct_marker::incomplete_marked_time(case_dir).is_some() {
        return Err(CaseLoadError::Reconstructing);
    }
    let Some((final_dir, final_name)) = final_result_time_dir(case_dir) else {
        return Err(if has_processor_dirs(case_dir) {
            CaseLoadError::DecomposedOnly
        } else {
            CaseLoadError::NoResults
        });
    };
    let times = result_times(case_dir);
    let (time_dir, time_name) = match time {
        None => (final_dir, final_name),
        Some(name) if times.iter().any(|t| t == name) => (case_dir.join(name), name.to_string()),
        Some(name) => return Err(CaseLoadError::TimeMissing(name.to_string())),
    };

    check(cancel)?;
    let mesh_dir = case_dir.join("constant").join("polyMesh");
    if let Some(error) = compressed_case_files(&mesh_dir, &time_dir) {
        return Err(error);
    }
    if !mesh_dir.join("faces").is_file() {
        return Err(if has_processor_dirs(case_dir) {
            CaseLoadError::DecomposedOnly
        } else {
            CaseLoadError::MeshMissing
        });
    }
    let poly_mesh =
        poly_mesh::load_poly_mesh(case_dir).map_err(|e| file_problem(&e, "constant/polyMesh"))?;

    check(cancel)?;
    let time_label = ui_text::tr!(
        "post_processing.case_loader.the_time_directory",
        time_name = time_name
    );
    let mut fields =
        field_reader::read_result_fields(&time_dir).map_err(|e| file_problem(&e, &time_label))?;
    fields.set_aside_mismatched_extras(poly_mesh.cell_centers.len());
    fields
        .validate_against_cell_count(poly_mesh.cell_centers.len(), &time_dir)
        .map_err(|e| file_problem(&e, &time_label))?;

    check(cancel)?;
    let nu = crate::derived_fields::read_case_kinematic_viscosity(case_dir);
    let gas = crate::derived_fields::read_case_ideal_gas(case_dir);
    let mut derived = crate::derived_fields::compute_derived_fields(&poly_mesh, &fields, nu);
    if let Ok(samples) = &mut derived.wall {
        derived.y_plus_method =
            crate::y_plus::apply_to_samples(&time_dir, &poly_mesh, &fields, nu, samples);
    }

    check(cancel)?;
    let wall_patches: Vec<String> = poly_mesh.wall_faces.keys().cloned().collect();
    let forces =
        crate::forces_reader::read_force_breakdown(case_dir, &wall_patches, fields.unit("p"));

    let wall_check = match &derived.wall {
        Ok(samples) => crate::wall_treatment::check_case(case_dir, &time_name, samples),
        Err(e) => Err(ui_text::tr!(
            "post_processing.case_loader.no_wall_treatment_check_y_is",
            e = e
        )),
    };

    check(cancel)?;
    Ok(LoadedCase {
        wall_check,
        nu,
        gas,
        derived,
        forces,
        unchecked_time: crate::reconstruct_marker::unchecked_marked_time(case_dir),
        solver: read_solver_application(case_dir),
        poly_mesh,
        fields,
        time_name,
        times,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU32;

    fn unique_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "orion-case-loader-test-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Every real OpenFOAM mesh and field file starts with a `FoamFile` header.
    const FOAM_HEADER: &str = "FoamFile
{
    format ascii;
    class dictionary;
    object x;
}
";

    fn write_one_cell_mesh(case_dir: &Path, first_point: &str) {
        let dir = case_dir.join("constant").join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("points"),
            format!("{FOAM_HEADER}8\n(\n{first_point}\n(1 0 0)\n(1 1 0)\n(0 1 0)\n(0 0 1)\n(1 0 1)\n(1 1 1)\n(0 1 1)\n)\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("faces"),
            format!("{FOAM_HEADER}1\n(\n4(0 1 2 3)\n)\n"),
        )
        .unwrap();
        std::fs::write(dir.join("owner"), format!("{FOAM_HEADER}1\n(\n0\n)\n")).unwrap();
        std::fs::write(dir.join("neighbour"), format!("{FOAM_HEADER}0\n(\n)\n")).unwrap();
    }

    fn write_fields(time_dir: &Path) {
        std::fs::create_dir_all(time_dir).unwrap();
        std::fs::write(
            time_dir.join("p"),
            format!("{FOAM_HEADER}internalField uniform 1;\n"),
        )
        .unwrap();
        std::fs::write(
            time_dir.join("U"),
            format!("{FOAM_HEADER}internalField uniform (1 0 0);\n"),
        )
        .unwrap();
    }

    fn load(case_dir: &Path) -> Result<LoadedCase, CaseLoadError> {
        load_case(case_dir, &AtomicBool::new(false))
    }

    /// Issue #151 review: a result file that disagrees with the mesh is the permanent
    /// `Mismatched` error naming the file (not "incomplete, wait"), and a parser error that
    /// carries no file is named for what was being read, never for a made-up file.
    #[test]
    fn test_issue_151_a_field_that_does_not_match_the_mesh_is_mismatched_not_incomplete() {
        let case_dir = unique_dir("mismatch");
        write_one_cell_mesh(&case_dir, "(0 0 0)");
        write_fields(&case_dir.join("1000"));
        // The mesh has 1 cell; `p` lists 3 values.
        std::fs::write(
            case_dir.join("1000").join("p"),
            format!("{FOAM_HEADER}internalField nonuniform List<scalar>\n3\n(\n1\n2\n3\n)\n;\n"),
        )
        .unwrap();
        match load(&case_dir) {
            Err(CaseLoadError::Mismatched { file, detail }) => {
                assert_eq!(file, "1000/p");
                assert!(
                    detail.contains("3 values but the mesh has 1 cells"),
                    "{detail}"
                );
            }
            other => panic!("expected Mismatched, got {:?}", other.err()),
        }
        let bare = file_problem(&PostProcessingError::Incomplete, "the 1000 time directory");
        assert_eq!(
            bare,
            CaseLoadError::IncompleteFile {
                file: "the 1000 time directory".into(),
                detail: "it ends early or holds a value that cannot be read".into()
            }
        );
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// Issue #153: a case whose mesh files (or result fields) exist only as `.gz` is the named
    /// `Compressed` refusal, not "mesh missing" or "incomplete"; a binary field of a type this
    /// reader does not know is the named `UnsupportedLayout`; a case with plain files is read.
    #[test]
    fn test_issue_153_compressed_and_unsupported_cases_are_named() {
        let case_dir = unique_dir("gz");
        write_one_cell_mesh(&case_dir, "(0 0 0)");
        write_fields(&case_dir.join("1000"));
        assert!(load(&case_dir).is_ok());

        // The mesh's `faces` replaced by a compressed copy only.
        let faces = case_dir.join("constant/polyMesh/faces");
        std::fs::rename(&faces, case_dir.join("constant/polyMesh/faces.gz")).unwrap();
        assert_eq!(
            load(&case_dir),
            Err(CaseLoadError::Compressed(
                "constant/polyMesh/faces".to_string()
            ))
        );
        std::fs::rename(case_dir.join("constant/polyMesh/faces.gz"), &faces).unwrap();

        // A result field replaced by a compressed copy only.
        let p = case_dir.join("1000/p");
        std::fs::rename(&p, case_dir.join("1000/p.gz")).unwrap();
        assert_eq!(
            load(&case_dir),
            Err(CaseLoadError::Compressed("1000/p".to_string()))
        );
        std::fs::rename(case_dir.join("1000/p.gz"), &p).unwrap();

        // A binary p of a type the reader does not know.
        let mut bytes =
            b"FoamFile\n{\n    format binary;\n    class volSymmTensorField;\n    object p;\n}\n\
             dimensions [0 0 0 0 0 0 0];\ninternalField nonuniform List<symmTensor> \n1\n("
                .to_vec();
        bytes.extend([0u8; 48]);
        bytes.extend(b")\n;\n");
        std::fs::write(&p, bytes).unwrap();
        assert_eq!(
            load(&case_dir),
            Err(CaseLoadError::UnsupportedLayout("1000/p".to_string()))
        );

        // Issue #151: a field with no FoamFile header is damaged (named), not "still being
        // written".
        std::fs::write(
            &p,
            "internalField uniform 0;
",
        )
        .unwrap();
        match load(&case_dir) {
            Err(CaseLoadError::Damaged { file, detail }) => {
                assert_eq!(file, "1000/p");
                assert!(detail.contains("no FoamFile header"), "{detail}");
            }
            other => panic!("expected Damaged, got {:?}", other.err()),
        }
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_each_failure_is_named_distinctly() {
        // Only the initial conditions: no results.
        let case_dir = unique_dir("no-results");
        write_one_cell_mesh(&case_dir, "(0 0 0)");
        write_fields(&case_dir.join("0"));
        assert_eq!(load(&case_dir), Err(CaseLoadError::NoResults));

        // Results only inside processor* directories.
        write_fields(&case_dir.join("processor0").join("1000"));
        assert_eq!(load(&case_dir), Err(CaseLoadError::DecomposedOnly));
        let _ = std::fs::remove_dir_all(&case_dir);

        // A time directory but no mesh at all.
        let case_dir = unique_dir("no-mesh");
        write_fields(&case_dir.join("1000"));
        assert_eq!(load(&case_dir), Err(CaseLoadError::MeshMissing));

        // A mesh with a NaN coordinate is damaged, not loaded.
        write_one_cell_mesh(&case_dir, "(nan 0 0)");
        assert_eq!(
            load(&case_dir),
            Err(CaseLoadError::Damaged {
                file: "constant/polyMesh".into(),
                detail: "the points, faces, owner and neighbour files do not agree. A face names a point that does not exist, or an owner list does not match the faces".into(),
            })
        );

        // A good mesh, but U not yet written: incomplete.
        write_one_cell_mesh(&case_dir, "(0 0 0)");
        std::fs::remove_file(case_dir.join("1000").join("U")).unwrap();
        match load(&case_dir) {
            Err(CaseLoadError::IncompleteFile { file, detail }) => {
                assert_eq!(file, "1000/U");
                assert!(detail.contains("not in the time directory"), "{detail}");
            }
            other => panic!("expected IncompleteFile, got {:?}", other.err()),
        }

        // A field that cannot be opened (here a folder where the file should be; in the field a
        // permission error) is Unreadable and named, not "incomplete".
        std::fs::create_dir(case_dir.join("1000").join("U")).unwrap();
        match load(&case_dir) {
            Err(CaseLoadError::Unreadable { file, detail }) => {
                assert_eq!(file, "1000/U");
                assert!(!detail.is_empty());
            }
            other => panic!("expected Unreadable, got {:?}", other.err()),
        }
        std::fs::remove_dir(case_dir.join("1000").join("U")).unwrap();

        // Complete.
        write_fields(&case_dir.join("1000"));
        let loaded = load(&case_dir).unwrap();
        assert_eq!(loaded.time_name, "1000");
        assert_eq!(loaded.poly_mesh.boundary_faces.len(), 1);
        assert_eq!(
            loaded.solver,
            Err("system/controlDict could not be read".to_string())
        );

        // A cancelled load stops.
        assert_eq!(
            load_case(&case_dir, &AtomicBool::new(true)),
            Err(CaseLoadError::Cancelled)
        );
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_solver_is_read_from_control_dict_application() {
        let case_dir = unique_dir("solver");
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        std::fs::write(
            case_dir.join("system/controlDict"),
            "// comment application wrong;\napplicationClass x;\napplication     pimpleFoam;\n",
        )
        .unwrap();
        assert_eq!(
            read_solver_application(&case_dir),
            Ok("pimpleFoam".to_string())
        );
        std::fs::write(
            case_dir.join("system/controlDict"),
            "startFrom latestTime;\n",
        )
        .unwrap();
        assert_eq!(
            read_solver_application(&case_dir),
            Err("system/controlDict has no application entry".to_string())
        );
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// PST-02: result times are every numeric directory past 0, in numeric (not text) order.
    #[test]
    fn test_pst_02_result_times_are_numeric_past_zero_in_order() {
        let dir = unique_dir("pst02-times");
        for name in [
            "0",
            "10",
            "2",
            "0.5",
            "1e2",
            "constant",
            "system",
            "processor0",
        ] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        std::fs::write(dir.join("5"), "a file, not a time").unwrap();
        assert_eq!(result_times(&dir), vec!["0.5", "2", "10", "1e2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
