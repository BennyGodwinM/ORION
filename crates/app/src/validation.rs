//! NUM-13: the validation library. Each case of `docs/verification/validation-library.toml`
//! is written, meshed, solved and compared with its published value in one step
//! (`orion validate <case-id>`), by the mesh and solve path every other case uses.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use run_control::session::{RunSession, RunStatus};
use serde::Deserialize;
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion};

use crate::validation_cases as cases;

/// The embedded library manifest.
pub const LIBRARY_TOML: &str = include_str!("../../../docs/verification/validation-library.toml");

/// The header of the comparison table `orion validate` prints (tab-separated).
pub const TABLE_HEADER: &str =
    // not-ui-text: TSV header on stdout
    "case\tmeasured\tpublished\tdifference\ttolerance\tresult\tquantity\tcitation";

/// How a tolerance is measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToleranceUnit {
    /// Percent of the published value.
    Percent,
    /// Degrees of angle, an absolute difference.
    Degree,
}

/// One case of the library.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryCase {
    pub id: String,
    /// Which writer and measurement of `validation_cases` the entry uses.
    pub kind: String,
    pub name: String,
    pub solver: String,
    pub quantity: String,
    pub published: f64,
    pub tolerance: f64,
    pub tolerance_unit: ToleranceUnit,
    pub tolerance_basis: String,
    pub source: String,
    pub citation: String,
}

#[derive(Deserialize)]
struct Library {
    case: Vec<LibraryCase>,
}

/// Parses a library manifest.
pub fn parse_library(text: &str) -> Result<Vec<LibraryCase>, String> {
    toml::from_str::<Library>(text)
        .map(|l| l.case)
        .map_err(|e| ui_text::tr!("validation.the_validation_library_could_not_be", e = e))
}

/// The library built into ORION.
pub fn library() -> Result<Vec<LibraryCase>, String> {
    parse_library(LIBRARY_TOML)
}

/// A measured value beside the published one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comparison {
    pub measured: f64,
    /// Signed difference, in the tolerance's unit.
    pub difference: f64,
    pub pass: bool,
}

/// Compares `measured` with the case's published value. A value that is not finite fails.
pub fn compare(case: &LibraryCase, measured: f64) -> Comparison {
    let difference = match case.tolerance_unit {
        ToleranceUnit::Percent => (measured - case.published) / case.published.abs() * 100.0,
        ToleranceUnit::Degree => measured - case.published,
    };
    Comparison {
        measured,
        difference,
        pass: difference.abs() <= case.tolerance,
    }
}

/// One row of the comparison table.
pub fn table_row(case: &LibraryCase, comparison: &Comparison) -> String {
    let unit = match case.tolerance_unit {
        ToleranceUnit::Percent => "%",
        ToleranceUnit::Degree => ui_text::tr!("validation.deg"),
    };
    format!(
        "{}\t{:.6}\t{}\t{:+.2}{unit}\t{}{unit}\t{}\t{}\t{}",
        case.id,
        comparison.measured,
        case.published,
        comparison.difference,
        case.tolerance,
        if comparison.pass { "PASS" } else { "FAIL" },
        case.quantity,
        case.citation
    )
}

/// Runs one program with `-case` in `case` to its end and keeps its output in `log.<program>`.
fn run_program(
    backend: &mut dyn Backend,
    installation: &OpenFoamInstallation,
    case: &Path,
    program: &str,
    args: &[&str],
) -> Result<(), String> {
    let mut argv: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    argv.push("-case".to_string());
    argv.push(wsl2_bridge::windows_to_wsl_path(case).map_err(|e| e.to_string())?);
    backend
        .start(&installation.distribution, program, &argv)
        .map_err(|e| {
            ui_text::tr!(
                "validation.could_not_start",
                program = program,
                describe = e.describe()
            )
        })?;
    let mut log = Vec::new();
    let exit = loop {
        log.extend(backend.poll_output());
        if let Some(exit) = backend.try_wait() {
            log.extend(backend.poll_output());
            break exit;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let _ = std::fs::write(case.join(format!("log.{program}.post")), log.join("\n"));
    match exit {
        Ok(0) => Ok(()),
        _ => Err(ui_text::tr!(
            "validation.failed_after_the_run_open_log",
            program = program
        )),
    }
}

/// Writes, meshes, solves and measures one case in the folder `dir` (new or empty).
pub fn run_case(
    case: &LibraryCase,
    dir: &Path,
    installation: &OpenFoamInstallation,
    make_backend: &dyn Fn() -> Box<dyn Backend + Send>,
) -> Result<f64, String> {
    if std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(ui_text::tr!(
            "validation.the_folder_for_case_is_not",
            id = case.id
        ));
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| ui_text::tr!("validation.the_case_folder_could_not_be", e = e))?;
    cases::write_case(&case.kind, dir)?;
    let cancelled = AtomicBool::new(false);

    eprintln!("{}", ui_text::tr!("validation.meshing", id = case.id));
    let mut mesher = make_backend();
    let mesh =
        meshing::runner::run_block_mesh_sequence(&mut *mesher, installation, dir, &cancelled);
    let _ = std::fs::write(dir.join("mesh.log"), &mesh.log_text);
    if let Some(stage) = mesh.stage_failed {
        return Err(ui_text::tr!(
            "validation.meshing_failed_at_open_mesh_log",
            program = stage.program()
        ));
    }

    eprintln!(
        "{}",
        ui_text::tr!(
            "validation.solving_with",
            id = case.id,
            solver = case.solver
        )
    );
    let mut session = RunSession::start(installation, dir, make_backend(), 1).map_err(|e| {
        ui_text::tr!(
            "validation.the_solver_could_not_start",
            describe = e.describe()
        )
    })?;
    while session.status == RunStatus::Running {
        session.poll();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = std::fs::write(dir.join("run.log"), session.log_text());
    if !matches!(session.status, RunStatus::Converged | RunStatus::Finished) {
        return Err(ui_text::tr!("validation.the_solver_run_failed_open_run").to_string());
    }

    if let Some((program, args)) = cases::post_process(&case.kind) {
        run_program(&mut *make_backend(), installation, dir, program, args)?;
    }
    cases::measure(&case.kind, dir)
}

/// The next free `validation-run-<n>` folder in `parent`.
pub fn next_run_folder(parent: &Path) -> PathBuf {
    (1u32..)
        .map(|n| parent.join(format!("validation-run-{n}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| parent.join("validation-run"))
}

/// What `orion validate` was asked for.
pub enum Selection<'a> {
    One(&'a str),
    All,
    List,
}

/// The chosen cases, or the message for a selection that is not valid.
pub fn select(library: &[LibraryCase], selection: &Selection) -> Result<Vec<LibraryCase>, String> {
    match selection {
        Selection::All | Selection::List => Ok(library.to_vec()),
        Selection::One(id) => library
            .iter()
            .find(|c| c.id == *id)
            .map(|c| vec![c.clone()])
            .ok_or_else(|| {
                let ids: Vec<&str> = library.iter().map(|c| c.id.as_str()).collect();
                ui_text::tr!(
                    "validation.unknown_case_use_one_of",
                    id = id,
                    ids = ids.join(", ")
                )
            }),
    }
}

/// Runs the chosen cases into `into`, printing the table; returns the number that did not pass.
pub fn run_library(
    chosen: &[LibraryCase],
    into: &Path,
    installation: &OpenFoamInstallation,
    make_backend: &dyn Fn() -> Box<dyn Backend + Send>,
) -> usize {
    println!("{TABLE_HEADER}");
    let mut failed = 0;
    for case in chosen {
        match run_case(case, &into.join(&case.id), installation, make_backend) {
            Ok(measured) => {
                let comparison = compare(case, measured);
                failed += usize::from(!comparison.pass);
                println!("{}", table_row(case, &comparison));
            }
            Err(why) => {
                failed += 1;
                println!(
                    // not-ui-text: TSV result row on stdout
                    "{}\t-\t{}\t-\t{}\tERROR\t{}\t{}",
                    case.id, case.published, case.tolerance, case.quantity, case.citation
                );
                eprintln!(
                    "{}",
                    ui_text::tr!("validation.error", id = case.id, why = why)
                );
            }
        }
    }
    eprintln!(
        "{}",
        ui_text::tr!(
            "validation.validate_of_cases_within_tolerance",
            failed = chosen.len() - failed,
            chosen = chosen.len()
        )
    );
    failed
}

/// The library cases are written for this OpenFOAM version only.
pub fn supports(installation: &OpenFoamInstallation) -> bool {
    installation.version == OpenFoamVersion::V2406
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(unit: ToleranceUnit, published: f64, tolerance: f64) -> LibraryCase {
        let mut c = library().unwrap().remove(0);
        c.tolerance_unit = unit;
        c.published = published;
        c.tolerance = tolerance;
        c
    }

    #[test]
    fn test_ver_03_library_has_the_five_cases_fully_defined() {
        let library = library().unwrap();
        let ids: Vec<&str> = library.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "flat-plate",
                "cylinder",
                "airfoil",
                "backward-step",
                "wedge"
            ]
        );
        for c in &library {
            for text in [
                &c.name,
                &c.solver,
                &c.quantity,
                &c.tolerance_basis,
                &c.source,
                &c.citation,
            ] {
                assert!(!text.trim().is_empty(), "{}", c.id);
            }
            assert!(c.published > 0.0 && c.tolerance > 0.0, "{}", c.id);
        }
    }

    #[test]
    fn test_num_13_every_library_case_writes_its_files() {
        let root = tempfile::tempdir().unwrap();
        for c in library().unwrap() {
            let dir = root.path().join(&c.id);
            cases::write_case(&c.kind, &dir).unwrap();
            assert!(dir.join("system/blockMeshDict").is_file(), "{}", c.id);
            let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
            let words: Vec<&str> = control.split_whitespace().collect();
            let at = words.iter().position(|w| *w == "application").unwrap();
            assert_eq!(words[at + 1], format!("{};", c.solver), "{}", c.id);
        }
        assert!(cases::write_case("nothing", root.path()).is_err());
    }

    #[test]
    fn test_num_13_comparison_uses_the_tolerance_and_sign() {
        let percent = case(ToleranceUnit::Percent, 2.0, 1.0);
        assert!(compare(&percent, 2.019).pass);
        assert!(compare(&percent, 1.981).pass);
        assert!(!compare(&percent, 2.021).pass);
        assert!(compare(&percent, 1.9).difference < 0.0);
        assert!(!compare(&percent, f64::NAN).pass);
        let degree = case(ToleranceUnit::Degree, 32.24, 1.0);
        assert!(compare(&degree, 33.2).pass);
        assert!(!compare(&degree, 31.2).pass);
        let row = table_row(&degree, &compare(&degree, 33.5));
        assert_eq!(row.split('\t').count(), TABLE_HEADER.split('\t').count());
        assert!(row.contains("FAIL"));
    }

    #[test]
    fn test_num_13_unknown_case_names_the_choices() {
        let library = library().unwrap();
        let why = select(&library, &Selection::One("sphere")).unwrap_err();
        assert!(why.contains("flat-plate") && why.contains("wedge"), "{why}");
        assert_eq!(select(&library, &Selection::One("wedge")).unwrap().len(), 1);
    }

    #[test]
    fn test_ver_03_measurements_from_written_tables() {
        let raw = "# x y z tx ty tz\n2 0 0 -0.1 0 0\n1.5 0 0 0.1 0 0\n";
        let points = cases::parse_raw_vector_x(raw);
        assert_eq!(cases::reattachment(&points), Some(1.75));
        assert_eq!(cases::interpolate(&points, 1.75), Some(0.0));
        let table = "# Time Cd Cl\n1 0.5 1.0\n2 0.5 1.0\n";
        let cl = cases::parse_coefficient(table, "Cl").unwrap();
        assert_eq!(cases::settled_mean(&cl), Ok(1.0));
        assert!(cases::settled_mean(&[(1.0, 1.0), (2.0, 2.0)]).is_err());
        let sine: Vec<(f64, f64)> = (0..4000)
            .map(|i| {
                let t = f64::from(i) * 0.025;
                (t, (std::f64::consts::TAU * 0.165 * t).sin())
            })
            .collect();
        let st = cases::strouhal(&sine, 20.0).unwrap();
        assert!((st - 0.165).abs() < 1e-5, "{st}");
        assert!(cases::strouhal(&sine, 90.0).is_err());
        let g = cases::grading_for_first_cell(1.0, 10, 0.05);
        let q = g.powf(1.0 / 9.0);
        assert!((0.05 * (q.powi(10) - 1.0) / (q - 1.0) - 1.0).abs() < 1e-6);
    }
}
