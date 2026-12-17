//! MSH-17: refine the mesh between two runs from the first run's result, then restart.
//!
//! After a run finishes, ORION measures how fast a field changes from cell to cell, marks the
//! cells where it changes fastest (the top fraction the user chooses), splits those cells into
//! eight with `refineMesh`, and maps the first run's solution onto the finer mesh with
//! `mapFields -consistent`. The second run starts from that mapped solution, so its first
//! residuals are close to the first run's last ones. [`initial_over_final`] measures how close:
//! MSH-17.1 asks for a ratio below 10.
//!
//! The steps, each an OpenFOAM tool run with the case as its argument (never through a shell):
//!
//! 1. `postProcess -func "mag(grad(<field>))" -latestTime` in the finished case writes the
//!    gradient magnitude beside the result.
//! 2. [`gradient_values`] reads it, [`threshold_for_top_fraction`] finds the value above which
//!    the chosen fraction of cells lie, and [`RefineBetweenRuns::top_set_dict`] writes
//!    `system/topoSetDict`; `topoSet` then writes the cell set `refineCells`.
//! 3. [`prepare_refined_case`] copies the case (mesh, dictionaries, the initial `0` folder and
//!    the cell set) into a new folder and writes `system/refineMeshDict` there; `refineMesh
//!    -overwrite` refines the copy.
//! 4. `mapFields <finished case> -consistent -mapMethod cellPointInterpolate -sourceTime
//!    latestTime` in the copy puts the solution on the finer mesh (`cellPointInterpolate` keeps
//!    the gradients inside a split cell; the default map gives each child its parent's one
//!    value).
//!
//! [`run_refine_between_runs`] runs steps 1 to 4 through the backend.
//!
//! The copy starts from its own `0` folder, whose internal fields must be uniform: the map fills
//! them, and a list written for the old cell count cannot be mapped onto the new one. A serial
//! case is assumed; a decomposed one is reconstructed first.

use std::path::{Path, PathBuf};

pub const HEADER: &str =
    "/*--------------------------------*- C++ -*----------------------------------*\\\n\
  | ORION: written by ORION; edit through the application.                      |\n\
  \\*---------------------------------------------------------------------------*/\n";

/// The name of the cell set the refinement uses.
pub const CELL_SET: &str = "refineCells";

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RefineBetweenRuns {
    /// The field whose gradient magnitude picks the cells: an OpenFOAM word (`U`, `p`, `k`).
    pub field: String,
    /// The fraction of cells to refine, above 0 and at most 1 (0.1 refines the 10 % of cells
    /// where the gradient is largest).
    pub top_fraction: f64,
}

impl Default for RefineBetweenRuns {
    fn default() -> Self {
        Self {
            field: "U".into(),
            top_fraction: 0.1,
        }
    }
}

fn is_word(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic())
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '.')
}

impl RefineBetweenRuns {
    /// The first problem with the settings, with the fix, or `Ok`.
    pub fn validate(&self) -> Result<(), String> {
        if !is_word(&self.field) {
            return Err(
                "The refinement field must start with a letter and use only letters, \
                 digits, dots and underscores, such as U or p."
                    .into(),
            );
        }
        if !(self.top_fraction > 0.0 && self.top_fraction <= 1.0) {
            return Err(
                "The fraction of cells to refine must be above 0 and at most 1. Enter, \
                 for example, 0.1 to refine the 10 % of cells where the field changes most."
                    .into(),
            );
        }
        Ok(())
    }

    /// The `postProcess` function that writes the gradient magnitude of the field.
    pub fn gradient_function(&self) -> String {
        format!("mag(grad({}))", self.field)
    }

    /// The name of the file `postProcess` writes it to, in the latest time folder.
    pub fn gradient_file(&self) -> String {
        self.gradient_function()
    }

    /// `system/topoSetDict`: the cells whose gradient is at least `threshold`, as the set
    /// [`CELL_SET`].
    pub fn top_set_dict(&self, threshold: f64) -> String {
        format!(
            "{HEADER}FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      topoSetDict;\n}}\n\nactions\n(\n    {{\n        name    {set};\n        type    cellSet;\n        action  new;\n        source  fieldToCell;\n        sourceInfo\n        {{\n            field   \"{file}\";\n            min     {threshold:e};\n            max     1e30;\n        }}\n    }}\n);\n",
            set = CELL_SET,
            file = self.gradient_file(),
        )
    }
}

/// `system/refineMeshDict`: split every cell of [`CELL_SET`] in all directions of the global
/// axes; a two-dimensional case (`two_d`: the mesh has `empty` patches) is split in the plane
/// only, because splitting through the empty direction would break it.
pub fn refine_mesh_dict(two_d: bool) -> String {
    let directions = if two_d {
        "(tan1 tan2)"
    } else {
        "(tan1 tan2 normal)"
    };
    format!(
        "{HEADER}FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      refineMeshDict;\n}}\n\nset             {set};\n\ncoordinateSystem global;\n\nglobalCoeffs\n{{\n    tan1 (1 0 0);\n    tan2 (0 1 0);\n}}\n\ndirections      {directions};\n\nuseHexTopology  yes;\n\ngeometricCut    no;\n\nwriteMesh       no;\n",
        set = CELL_SET,
        directions = directions
    )
}

/// The values of a scalar volume field's `internalField`, from the text of the field file. A
/// `uniform` field gives one value per cell of `cells`.
pub fn gradient_values(text: &str, cells: usize) -> Result<Vec<f64>, String> {
    let bad = || {
        "The gradient file could not be read. Run the post-processing step again and check that \
         the field is a scalar written in ascii."
            .to_string()
    };
    let start = text.find("internalField").ok_or_else(bad)?;
    let rest = &text[start + "internalField".len()..];
    let rest = rest.trim_start();
    if let Some(r) = rest.strip_prefix("uniform") {
        let v: f64 = r
            .trim_start()
            .split(|c: char| c == ';' || c.is_whitespace())
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(bad)?;
        return Ok(vec![v; cells]);
    }
    let r = rest.strip_prefix("nonuniform").ok_or_else(bad)?;
    let open = r.find('(').ok_or_else(bad)?;
    let close = r[open..].find(')').ok_or_else(bad)? + open;
    let values: Vec<f64> = r[open + 1..close]
        .split_whitespace()
        .map(|s| s.parse::<f64>())
        .collect::<Result<_, _>>()
        .map_err(|_| bad())?;
    if values.is_empty() {
        return Err(bad());
    }
    Ok(values)
}

/// The value at or above which the top `fraction` of `values` lie (at least one value is
/// kept). Fails on an empty list or a fraction outside (0, 1].
pub fn threshold_for_top_fraction(values: &[f64], fraction: f64) -> Result<f64, String> {
    if values.is_empty() {
        return Err("The result has no cells to choose from. Check the case and run again.".into());
    }
    if !(fraction > 0.0 && fraction <= 1.0) {
        return Err(
            "The fraction of cells to refine must be above 0 and at most 1. Enter, for \
             example, 0.1."
                .into(),
        );
    }
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return Err("The gradient values are not numbers. Check the result and run again.".into());
    }
    sorted.sort_by(|a, b| b.total_cmp(a));
    let keep = ((sorted.len() as f64 * fraction).ceil() as usize).clamp(1, sorted.len());
    Ok(sorted[keep - 1])
}

/// Copies `source` into `target` (created) for the refined run: `constant`, `system` and the
/// initial `0` folder, plus the cell set `refineCells` that `topoSet` wrote, and writes
/// `system/refineMeshDict`. Fails with the next action when a field in `0` is not uniform.
pub fn prepare_refined_case(source: &Path, target: &Path) -> Result<(), String> {
    let io = |what: &str, e: std::io::Error| {
        format!(
            "The refined case could not be prepared ({what}: {}). Check that the folder is \
             writable and try again.",
            e.kind()
        )
    };
    if target.exists() && std::fs::read_dir(target).is_ok_and(|mut d| d.next().is_some()) {
        return Err(
            "The refined case folder already has files in it. Choose an empty folder or \
             remove the old refined case first."
                .into(),
        );
    }
    for dir in ["constant", "system", "0"] {
        let from = source.join(dir);
        if from.is_dir() {
            copy_dir(&from, &target.join(dir)).map_err(|e| io(dir, e))?;
        }
    }
    let initial = target.join("0");
    if let Ok(entries) = std::fs::read_dir(&initial) {
        for entry in entries.flatten() {
            let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
            if text.contains("nonuniform") && text.contains("internalField") {
                let name = entry.file_name().to_string_lossy().into_owned();
                return Err(format!(
                    "The initial field {name} in 0 is not uniform, so it cannot be mapped onto \
                     the finer mesh. Set its internalField to a uniform value and try again."
                ));
            }
        }
    }
    let two_d = std::fs::read_to_string(source.join("constant/polyMesh/boundary")).is_ok_and(|b| {
        b.lines()
            .any(|l| l.split_whitespace().eq(["type", "empty;"]))
    });
    std::fs::write(
        target.join("system/refineMeshDict"),
        refine_mesh_dict(two_d),
    )
    .map_err(|e| io("system/refineMeshDict", e))?;
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest: PathBuf = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

/// What [`run_refine_between_runs`] did.
#[derive(Clone, Debug, PartialEq)]
pub struct RefineOutcome {
    /// The cells of the finished case and of the refined copy.
    pub cells_before: usize,
    pub cells_after: usize,
    /// The cells chosen for splitting and the gradient value they start at.
    pub selected: usize,
    pub threshold: f64,
    /// Everything the tools printed, each tool under a `=== program ===` line.
    pub log: String,
}

/// How a tool of the refinement ended.
enum ToolEnd {
    Done,
    Cancelled,
    Failed(String),
}

fn run_tool(
    backend: &mut (impl wsl2_bridge::Backend + ?Sized),
    distribution: &str,
    program: &str,
    args: &[String],
    cancelled: &std::sync::atomic::AtomicBool,
    log: &mut String,
) -> ToolEnd {
    use std::sync::atomic::Ordering;
    log.push_str(&format!("=== {program} ===\n"));
    if let Err(e) = backend.start(distribution, program, args) {
        return ToolEnd::Failed(format!("{program} could not start ({e:?})"));
    }
    let code = loop {
        if cancelled.load(Ordering::Relaxed) {
            return match backend.cancel() {
                Ok(()) => ToolEnd::Cancelled,
                Err(e) => ToolEnd::Failed(format!(
                    "{program} could not be stopped ({e:?}); end it in Task Manager before refining again"
                )),
            };
        }
        for line in backend.poll_output() {
            log.push_str(&line);
            log.push('\n');
        }
        match backend.try_wait() {
            Some(Ok(code)) => break code,
            Some(Err(_)) => break -1,
            None => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    };
    for line in backend.poll_output() {
        log.push_str(&line);
        log.push('\n');
    }
    if code == 0 {
        ToolEnd::Done
    } else {
        ToolEnd::Failed(format!(
            "{program} stopped with an error (see the refinement log)"
        ))
    }
}

/// The cell count a mesh's `owner` file header states (`nCells:`), or `None`.
pub fn cell_count(case: &Path) -> Option<usize> {
    let text = std::fs::read_to_string(case.join("constant/polyMesh/owner")).ok()?;
    let note = text.lines().find(|l| l.contains("nCells:"))?;
    note.split("nCells:")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// MSH-17: refines the mesh of the finished case `source` from its latest result into the new
/// folder `target` and maps the result onto it (steps 1 to 4 in the module text). `source`
/// keeps its mesh and results; `target` is ready to run again from the mapped solution (set its
/// `startFrom latestTime` and end time, then run it). The error names the problem and the
/// next action.
pub fn run_refine_between_runs<B: wsl2_bridge::Backend + ?Sized>(
    backend: &mut B,
    installation: &wsl2_bridge::OpenFoamInstallation,
    source: &Path,
    target: &Path,
    settings: &RefineBetweenRuns,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<RefineOutcome, String> {
    settings.validate()?;
    let cells_before = cell_count(source).ok_or_else(|| {
        "The finished case has no mesh in constant/polyMesh. Mesh and run the case first, \
         then refine it from its result."
            .to_string()
    })?;
    let latest = latest_time_dir(source).ok_or_else(|| {
        "The finished case has no result time folder yet. Run the case until it writes a \
         result, then refine it."
            .to_string()
    })?;
    let arg = |p: &Path| {
        wsl2_bridge::windows_to_wsl_path(p)
            .map_err(|e| format!("The case folder is not usable: {e}"))
    };
    let source_arg = arg(source)?;
    let distribution = installation.distribution.as_str();
    let mut log = String::new();
    let case_arg = |a: &str| vec!["-case".to_string(), a.to_string()];
    let mut step = |backend: &mut B, program: &str, args: Vec<String>| -> Result<(), String> {
        match run_tool(backend, distribution, program, &args, cancelled, &mut log) {
            ToolEnd::Done => Ok(()),
            ToolEnd::Cancelled => {
                Err("The refinement was stopped. Press Refine again to restart it.".into())
            }
            ToolEnd::Failed(why) => Err(format!(
                "Refining the mesh failed: {why}. Refinement splits the cells of a serial, \
                 hexahedral mesh (blockMesh): check the case has one and ran to a result, \
                 then try again."
            )),
        }
    };
    // 1. The gradient magnitude beside the result (v2406 needs grad first).
    for func in [
        format!("grad({})", settings.field),
        settings.gradient_function(),
    ] {
        let mut args = case_arg(&source_arg);
        args.extend(["-func".into(), func, "-latestTime".into()]);
        step(backend, "postProcess", args)?;
    }
    // 2. The cells whose gradient is in the top fraction.
    let grad_text =
        std::fs::read_to_string(latest.join(settings.gradient_file())).map_err(|e| {
            format!(
                "The gradient field could not be read ({}). Run the case again.",
                e.kind()
            )
        })?;
    let values = gradient_values(&grad_text, cells_before)?;
    let threshold = threshold_for_top_fraction(&values, settings.top_fraction)?;
    let selected = values.iter().filter(|v| **v >= threshold).count();
    std::fs::write(
        source.join("system/topoSetDict"),
        settings.top_set_dict(threshold),
    )
    .map_err(|e| {
        format!(
            "system/topoSetDict could not be written ({}). Check that the case folder is \
             writable.",
            e.kind()
        )
    })?;
    step(backend, "topoSet", case_arg(&source_arg))?;
    // 3. The refined copy.
    prepare_refined_case(source, target)?;
    let target_arg = arg(target)?;
    let mut args = case_arg(&target_arg);
    args.extend([
        "-dict".into(),
        "system/refineMeshDict".into(),
        "-overwrite".into(),
    ]);
    step(backend, "refineMesh", args)?;
    let cells_after = cell_count(target).ok_or("The refined mesh could not be read. Try again.")?;
    // 4. The solution onto the finer mesh (`cellPointInterpolate` keeps the gradients: a split
    // cell gets a smooth field, not its parent's one value).
    let mut args = case_arg(&target_arg);
    args.extend([
        "-consistent".into(),
        "-mapMethod".into(),
        "cellPointInterpolate".into(),
        "-sourceTime".into(),
        "latestTime".into(),
        source_arg,
    ]);
    step(backend, "mapFields", args)?;
    Ok(RefineOutcome {
        cells_before,
        cells_after,
        selected,
        threshold,
        log,
    })
}

/// The latest time folder of a case with a result (a numeric name above 0).
fn latest_time_dir(case: &Path) -> Option<PathBuf> {
    std::fs::read_dir(case)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let t: f64 = e.file_name().to_string_lossy().parse().ok()?;
            (t > 0.0).then(|| (t, e.path()))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

/// One residual a solver log reports for a field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Residual {
    pub initial: f64,
    pub final_: f64,
}

/// `(field, residuals)` of one `Solving for <field>, Initial residual = a, Final residual = b,`
/// line.
fn parse_solving(line: &str) -> Option<(String, Residual)> {
    let at = line.find("Solving for ")?;
    let rest = &line[at + "Solving for ".len()..];
    let (name, rest) = rest.split_once(',')?;
    let rest = rest.trim().strip_prefix("Initial residual = ")?;
    let (initial, rest) = rest.split_once(',')?;
    let rest = rest.trim().strip_prefix("Final residual = ")?;
    let final_ = rest.split(',').next()?;
    Some((
        name.trim().to_string(),
        Residual {
            initial: initial.trim().parse().ok()?,
            final_: final_.trim().parse().ok()?,
        },
    ))
}

/// The first residuals of each field in `log`, in the order the fields first appear.
pub fn first_residuals(log: &str) -> Vec<(String, Residual)> {
    let mut out: Vec<(String, Residual)> = Vec::new();
    for (name, r) in log.lines().filter_map(parse_solving) {
        if !out.iter().any(|(n, _)| *n == name) {
            out.push((name, r));
        }
    }
    out
}

/// The last residuals of each field in `log`, in the order the fields first appear.
pub fn last_residuals(log: &str) -> Vec<(String, Residual)> {
    let mut out: Vec<(String, Residual)> = Vec::new();
    for (name, r) in log.lines().filter_map(parse_solving) {
        match out.iter_mut().find(|(n, _)| *n == name) {
            Some(entry) => entry.1 = r,
            None => out.push((name, r)),
        }
    }
    out
}

/// One field's MSH-17.1 check.
#[derive(Clone, Debug, PartialEq)]
pub struct RestartCheck {
    pub field: String,
    /// The final residual of the previous run's last step.
    pub previous_final: f64,
    /// The initial residual of the new run's first step.
    pub next_initial: f64,
}

impl RestartCheck {
    /// Initial over final; infinite when the previous final residual is 0 and the new one is
    /// not.
    pub fn ratio(&self) -> f64 {
        if self.previous_final > 0.0 {
            self.next_initial / self.previous_final
        } else if self.next_initial > 0.0 {
            f64::INFINITY
        } else {
            0.0
        }
    }

    /// MSH-17.1: the new run starts within a factor 10 of where the previous one ended.
    pub fn passes(&self) -> bool {
        self.ratio() < 10.0
    }
}

/// The checks of every field both logs report: the new run's first initial residual against the
/// previous run's last final residual.
pub fn restart_checks(previous_log: &str, next_log: &str) -> Vec<RestartCheck> {
    let last = last_residuals(previous_log);
    first_residuals(next_log)
        .into_iter()
        .filter_map(|(field, first)| {
            let prev = last.iter().find(|(n, _)| *n == field)?.1;
            Some(RestartCheck {
                field,
                previous_final: prev.final_,
                next_initial: first.initial,
            })
        })
        .collect()
}

/// The worst ratio over all fields, or `None` when the logs share no field.
pub fn initial_over_final(previous_log: &str, next_log: &str) -> Option<f64> {
    restart_checks(previous_log, next_log)
        .iter()
        .map(RestartCheck::ratio)
        .fold(None, |worst, r| Some(worst.map_or(r, |w: f64| w.max(r))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_settings_with_the_fix() {
        let bad_field = RefineBetweenRuns {
            field: "1x".into(),
            ..Default::default()
        };
        assert!(bad_field.validate().unwrap_err().contains("such as U or p"));
        let bad_fraction = RefineBetweenRuns {
            top_fraction: 0.0,
            ..Default::default()
        };
        assert!(bad_fraction.validate().unwrap_err().contains("0.1"));
        assert!(RefineBetweenRuns::default().validate().is_ok());
    }

    #[test]
    fn top_set_dict_names_the_gradient_file_and_threshold() {
        let dict = RefineBetweenRuns::default().top_set_dict(0.25);
        assert!(dict.contains("field   \"mag(grad(U))\""));
        assert!(dict.contains("min     2.5e-1"));
        assert!(dict.contains("name    refineCells"));
        assert!(dict.contains("fieldToCell"));
    }

    #[test]
    fn reads_nonuniform_and_uniform_fields() {
        let text = "FoamFile{}\ninternalField   nonuniform List<scalar> \n3\n(\n1.5\n0.5\n2e-1\n)\n;\nboundaryField{}";
        assert_eq!(gradient_values(text, 3).unwrap(), vec![1.5, 0.5, 0.2]);
        assert_eq!(
            gradient_values("internalField uniform 2;", 2).unwrap(),
            vec![2.0, 2.0]
        );
        assert!(gradient_values("nothing here", 2)
            .unwrap_err()
            .contains("could not be read"));
    }

    #[test]
    fn threshold_keeps_the_top_fraction() {
        let values: Vec<f64> = (1..=10).map(f64::from).collect();
        // Top 30 % of ten cells: 10, 9, 8.
        assert_eq!(threshold_for_top_fraction(&values, 0.3).unwrap(), 8.0);
        // A tiny fraction keeps at least one cell.
        assert_eq!(threshold_for_top_fraction(&values, 0.001).unwrap(), 10.0);
        assert_eq!(threshold_for_top_fraction(&values, 1.0).unwrap(), 1.0);
        assert!(threshold_for_top_fraction(&[], 0.5).is_err());
        assert!(threshold_for_top_fraction(&values, 1.5).is_err());
    }

    const PREV: &str = "Time = 99\nSolving for Ux, Initial residual = 1e-05, Final residual = 1e-07, No Iterations 3\n\
Solving for p, Initial residual = 2e-05, Final residual = 4e-07, No Iterations 9\n\
Time = 100\nSolving for Ux, Initial residual = 9e-06, Final residual = 5e-08, No Iterations 3\n\
Solving for p, Initial residual = 1e-05, Final residual = 2e-07, No Iterations 9\n";
    const NEXT: &str = "Time = 101\nSolving for Ux, Initial residual = 2e-07, Final residual = 1e-09, No Iterations 2\n\
Solving for p, Initial residual = 1e-06, Final residual = 3e-08, No Iterations 4\n";

    #[test]
    fn compares_first_initial_with_last_final() {
        let checks = restart_checks(PREV, NEXT);
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[0].field, "Ux");
        assert_eq!(checks[0].previous_final, 5e-8);
        assert_eq!(checks[0].next_initial, 2e-7);
        assert!((checks[0].ratio() - 4.0).abs() < 1e-9);
        assert!(checks[0].passes());
        // p: 1e-6 / 2e-7 = 5.
        assert!((initial_over_final(PREV, NEXT).unwrap() - 5.0).abs() < 1e-9);
    }

    #[test]
    fn a_big_jump_fails_the_check() {
        let next =
            "Solving for Ux, Initial residual = 1e-3, Final residual = 1e-5, No Iterations 2\n";
        let r = initial_over_final(PREV, next).unwrap();
        assert!(r > 10.0);
        assert!(!restart_checks(PREV, next)[0].passes());
        assert_eq!(initial_over_final(PREV, "no solver lines"), None);
    }

    #[test]
    fn reads_solver_prefixed_lines() {
        let log = "smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 1e-7, No Iterations 2\nDICPCG:  Solving for p, Initial residual = 0.25, Final residual = 1e-7, No Iterations 2\n";
        let first = first_residuals(log);
        assert_eq!(first[0].0, "Ux");
        assert_eq!(first[0].1.initial, 0.5);
        assert_eq!(first[1].0, "p");
    }

    #[test]
    fn a_two_dimensional_case_is_split_in_the_plane_only() {
        assert!(refine_mesh_dict(true).contains("directions      (tan1 tan2);"));
        assert!(refine_mesh_dict(false).contains("(tan1 tan2 normal)"));
    }

    #[test]
    fn prepares_a_refined_copy_and_refuses_nonuniform_initial_fields() {
        let dir = std::env::temp_dir().join(format!("orion-remesh-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = dir.join("src");
        std::fs::create_dir_all(src.join("0")).unwrap();
        std::fs::create_dir_all(src.join("system")).unwrap();
        std::fs::create_dir_all(src.join("constant/polyMesh/sets")).unwrap();
        std::fs::write(src.join("0/p"), "internalField uniform 0;\n").unwrap();
        std::fs::write(src.join("system/controlDict"), "x\n").unwrap();
        std::fs::write(src.join("constant/polyMesh/sets/refineCells"), "set\n").unwrap();
        let out = dir.join("out");
        prepare_refined_case(&src, &out).unwrap();
        assert!(out.join("system/refineMeshDict").is_file());
        assert!(out.join("constant/polyMesh/sets/refineCells").is_file());
        assert!(out.join("0/p").is_file());
        // A second call into a folder that has files is refused.
        assert!(prepare_refined_case(&src, &out)
            .unwrap_err()
            .contains("already has files"));
        std::fs::write(
            src.join("0/U"),
            "internalField nonuniform List<vector> 1((0 0 0));\n",
        )
        .unwrap();
        let err = prepare_refined_case(&src, &dir.join("out2")).unwrap_err();
        assert!(err.contains("not uniform"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
