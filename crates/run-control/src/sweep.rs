//! Headless sweep execution for `run-script --headless`. TOR-04-QSCqMYm / TOR-04-UKZ58Gn /
//! TOR-04-dOtQK8Z.
//!
//! A sweep file is TOML:
//!
//! ```toml
//! project = "Wing Study.orion.json"   # the project whose Run History records the runs
//! base_case = "wing-case"                  # copied once per combination
//! concurrency = 2                          # at most this many cases run at once
//! case_timeout_minutes = 120               # optional: ONE budget for the whole case (mesh plus
//!                                          # solve), counted from when it started (issue #92)
//! cores_per_case = 4                       # optional (RUN-01): each case's solver decomposed
//!                                          # over this many cores; 1 (the default) runs it
//!                                          # single-process
//! memory_cap_gb = 16                       # optional (RUN-11): a case's solver using more
//!                                          # memory than this stops with a final write
//!
//! [[combinations]]
//! end_time = 500
//! kinematic_viscosity = 1.5e-5
//!
//! [[combinations]]                         # PHY-26: turns the inflow and the force axes together
//! alpha_deg = 8.0                          # angle of attack, |value| < 90
//! beta_deg = 2.0                           # optional sideslip, |value| < 90
//! inlet_speed = 55.0                       # optional inflow speed, m/s, > 0
//! ```
//!
//! `alpha_deg`, `beta_deg` and `inlet_speed` (PHY-26) are the flow parameters. A combination that
//! sets any of them recomputes the variant's inflow: the speed is `inlet_speed`, else the base
//! case's current inflow speed; alpha and beta default to the angles of the base case's current
//! inflow vector. The velocity vector `speed * (cos a cos b, sin b, sin a cos b)` is written into
//! `0/U` wherever the base case carries its freestream vector (the internal field and every
//! patch value equal to it), and every `forceCoeffs` function object in `system/controlDict`
//! gets `liftDir`, `dragDir` and `pitchAxis` for the same angles and `magUInf` set to the speed.
//! A base case without a `forceCoeffs` object still gets its `0/U` rewritten (no force axes exist
//! to turn); a base case without a uniform freestream in `0/U` is refused.
//!
//! Relative paths are resolved against the sweep file's own folder. Every parameter a
//! combination sets must be one of `SWEEP_PARAMETERS`, each of which names exactly which
//! dictionary and keyword it rewrites in the case variant.

use crate::session::{RunSession, RunStatus};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use wsl2_bridge::{Backend, BackendError, OpenFoamInstallation};

/// A file or folder named in a message: its own name, never the path to it (issue #151) — the
/// sweep file names the folder, so the name is enough to find it.
fn short_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || "the folder".to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SweepError(pub String);

impl std::fmt::Display for SweepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// TOR-04-QSCqMYm: one sweepable parameter — its name in a `[[combinations]]` row, and every
/// `(dictionary, top-level keyword)` it sets in a case variant. A parameter with several targets
/// (viscosity: ESI's `transportProperties` and OpenFOAM 11's `physicalProperties`) sets each one
/// the base case has; at least one must exist.
#[derive(Clone, Copy, Debug)]
pub struct SweepParameter {
    pub name: &'static str,
    pub targets: &'static [(&'static str, &'static str)],
}

/// Every parameter a sweep may vary. Values must be positive numbers.
pub const SWEEP_PARAMETERS: &[SweepParameter] = &[
    SweepParameter {
        name: "end_time",
        targets: &[("system/controlDict", "endTime")],
    },
    SweepParameter {
        name: "delta_t",
        targets: &[("system/controlDict", "deltaT")],
    },
    SweepParameter {
        name: "write_interval",
        targets: &[("system/controlDict", "writeInterval")],
    },
    SweepParameter {
        name: "kinematic_viscosity",
        targets: &[
            ("constant/transportProperties", "nu"),
            ("constant/physicalProperties", "nu"),
        ],
    },
];

/// PHY-26: the flow parameters. Each turns the case variant's inflow vector and force axes
/// (see the module doc); `alpha_deg` and `beta_deg` are degrees with |value| < 90, `inlet_speed`
/// is m/s and positive.
pub const FLOW_PARAMETERS: &[&str] = &["alpha_deg", "beta_deg", "inlet_speed"];

fn is_flow_parameter(name: &str) -> bool {
    FLOW_PARAMETERS.contains(&name)
}

/// PHY-26: a flow parameter's value — finite; angles strictly inside (-90, 90) degrees, speed
/// greater than 0. `Err` holds the "what is wrong and what to do" text.
fn flow_value(name: &str, value: &toml::Value) -> Result<f64, String> {
    let number = match value {
        toml::Value::Integer(i) => *i as f64,
        toml::Value::Float(f) => *f,
        _ => f64::NAN,
    };
    let ok = number.is_finite()
        && if name == "inlet_speed" {
            number > 0.0
        } else {
            number.abs() < case_writer::wizard_state::MAX_FLOW_ANGLE_DEG
        };
    if ok {
        return Ok(number);
    }
    let fix = if name == "inlet_speed" {
        "Give it a speed in m/s greater than 0"
    } else {
        "Give it an angle in degrees between -90 and 90 (exclusive)"
    };
    Err(format!(
        "sets '{name}' to {value}, which is not valid. {fix}"
    ))
}

fn parameter_names() -> String {
    SWEEP_PARAMETERS
        .iter()
        .map(|p| p.name)
        .chain(FLOW_PARAMETERS.iter().copied())
        .collect::<Vec<_>>()
        .join(", ")
}

/// TOR-04-QSCqMYm: the sweep script lists its combinations explicitly — one TOML
/// `[[combinations]]` row per case, not a cartesian-product grid.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepFile {
    /// The project whose Run History (`<project_dir>/<project_name>.runs.json`, the file the
    /// GUI's Run & Monitoring screen reads) records every case of the sweep.
    pub project_dir: PathBuf,
    pub project_name: String,
    /// Resolved against the sweep file's folder when written as a relative path.
    pub base_case: PathBuf,
    pub concurrency: usize,
    /// Issue #92: `case_timeout_minutes` — a case still meshing or solving this long after it
    /// started is stopped and fails as timed out. `None` (the key left out) sets no limit; a
    /// running sweep can then still be stopped with Ctrl+C.
    pub case_timeout: Option<Duration>,
    /// RUN-01: `cores_per_case` — each case's solver runs decomposed over this many cores
    /// (`decomposePar`, `mpirun -np`, `reconstructPar`), the same pipeline the GUI's Solve runs.
    /// 1, the default, runs every case single-process.
    pub cores_per_case: u32,
    /// RUN-11: `memory_cap_gb` in bytes — a case's solver using more stops with a final write.
    pub memory_cap: Option<u64>,
    pub combinations: Vec<toml::Table>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSweepFile {
    project: PathBuf,
    base_case: PathBuf,
    concurrency: usize,
    case_timeout_minutes: Option<toml::Value>,
    cores_per_case: Option<toml::Value>,
    memory_cap_gb: Option<toml::Value>,
    combinations: Vec<toml::Table>,
}

/// RUN-01: the largest `cores_per_case` a sweep file may ask for.
pub const MAX_CORES_PER_CASE: i64 = 1024;

/// The project file suffix, shared with the GUI's project files.
pub const PROJECT_FILE_SUFFIX: &str = project_store::project_file::PROJECT_FILE_SUFFIX;

/// Parses and validates a sweep file. Every error here is an invocation error (the CLI exits 2)
/// and names the problem and the next action.
pub fn parse_sweep_file(path: &Path) -> Result<SweepFile, SweepError> {
    let text = std::fs::read_to_string(path).map_err(|_| {
        SweepError("sweep file not found. Check the path and try again.".to_string())
    })?;
    let raw: RawSweepFile = toml::from_str(&text).map_err(|e| {
        SweepError(format!(
            "sweep file is invalid: {}. Fix the sweep file and try again.",
            e.message().trim_end_matches('.')
        ))
    })?;
    if raw.concurrency == 0 {
        return Err(SweepError(
            "sweep file is invalid: concurrency must be at least 1. Set concurrency to 1 or \
             more and try again."
                .to_string(),
        ));
    }
    let case_timeout = match &raw.case_timeout_minutes {
        None => None,
        Some(value) => {
            let minutes = match value {
                toml::Value::Integer(i) => Some(*i as f64),
                toml::Value::Float(f) => Some(*f),
                _ => None,
            }
            .filter(|m| m.is_finite() && *m > 0.0)
            .and_then(|m| Duration::try_from_secs_f64(m * 60.0).ok())
            .filter(|d| !d.is_zero());
            Some(minutes.ok_or_else(|| {
                SweepError(format!(
                    "sweep file is invalid: case_timeout_minutes is {value}, which is not a \
                     positive number of minutes. Give it a number greater than 0, or remove it \
                     for no time limit, then try again."
                ))
            })?)
        }
    };
    let memory_cap = match &raw.memory_cap_gb {
        None => None,
        Some(value) => {
            let gb = match value {
                toml::Value::Integer(i) => Some(*i as f64),
                toml::Value::Float(f) => Some(*f),
                _ => None,
            }
            .filter(|g| g.is_finite() && (0.1..=100_000.0).contains(g));
            Some(gb.map(|g| (g * 1_000_000_000.0) as u64).ok_or_else(|| {
                SweepError(format!(
                    "sweep file is invalid: memory_cap_gb is {value}, which is not a number of \
                     GB of 0.1 or more. Give it the memory each case's solver may use, or \
                     remove it for no cap, then try again."
                ))
            })?)
        }
    };
    let cores_per_case = match &raw.cores_per_case {
        None => 1,
        Some(value) => match value {
            toml::Value::Integer(i) if *i >= 1 && *i <= MAX_CORES_PER_CASE => *i as u32,
            _ => {
                return Err(SweepError(format!(
                    "sweep file is invalid: cores_per_case is {value}, which is not a whole \
                     number from 1 to {MAX_CORES_PER_CASE}. Give it the number of cores each \
                     case should use, or remove it to run each case on one core, then try again."
                )))
            }
        },
    };
    if raw.combinations.is_empty() {
        return Err(SweepError(
            "sweep file is invalid: it lists no [[combinations]]. Add at least one combination \
             and try again."
                .to_string(),
        ));
    }
    for (i, combination) in raw.combinations.iter().enumerate() {
        for (name, value) in combination {
            if !SWEEP_PARAMETERS.iter().any(|p| p.name == name) && !is_flow_parameter(name) {
                return Err(SweepError(format!(
                    "sweep file is invalid: combination {} sets unknown parameter '{name}'. Use \
                     only {}, then try again.",
                    i + 1,
                    parameter_names()
                )));
            }
            if is_flow_parameter(name) {
                if let Err(problem) = flow_value(name, value) {
                    return Err(SweepError(format!(
                        "sweep file is invalid: combination {} {problem}, then try again.",
                        i + 1
                    )));
                }
            } else if parameter_value(value).is_none() {
                return Err(SweepError(format!(
                    "sweep file is invalid: combination {} sets '{name}' to {value}, which is \
                     not a positive number. Give it a number greater than 0, then try again.",
                    i + 1
                )));
            }
        }
    }

    // A sweep file named by its bare file name (`orion --headless sweep.toml` run in its own
    // folder) has an empty parent: that is the current folder, not a missing one.
    let sweep_dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let resolve = |p: PathBuf| {
        if p.is_absolute() {
            p
        } else {
            sweep_dir.join(p)
        }
    };
    let project = resolve(raw.project);
    let project_name = project
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(project_store::project_file::project_name_from_file_name)
        .ok_or_else(|| {
            SweepError(format!(
                "sweep file is invalid: project '{}' is not a ORION project file. Set \
                 project to the project's {PROJECT_FILE_SUFFIX} file, then try again.",
                short_name(&project)
            ))
        })?
        .to_string();
    let project_dir = project.parent().map(Path::to_path_buf).unwrap_or_default();
    if !project_dir.is_dir() {
        return Err(SweepError(format!(
            "sweep file is invalid: the project folder '{}' does not exist. Set project to an \
             existing project's {PROJECT_FILE_SUFFIX} file, then try again.",
            short_name(&project_dir)
        )));
    }
    Ok(SweepFile {
        project_dir,
        project_name,
        base_case: resolve(raw.base_case),
        concurrency: raw.concurrency,
        case_timeout,
        cores_per_case,
        memory_cap,
        combinations: raw.combinations,
    })
}

/// A combination value as the text written into a dictionary — only positive, finite numbers.
fn parameter_value(value: &toml::Value) -> Option<String> {
    let number = match value {
        toml::Value::Integer(i) => *i as f64,
        toml::Value::Float(f) => *f,
        _ => return None,
    };
    (number.is_finite() && number > 0.0).then(|| match value {
        toml::Value::Integer(i) => i.to_string(),
        _ => format!("{number:?}"),
    })
}

/// Sets the top-level `keyword` entry of an OpenFOAM dictionary's text to `value`, keeping the
/// keyword's own spacing and any dimension set (`nu [0 2 -1 0 0 0 0] 1e-05;`). `None` when the
/// dictionary has no such top-level entry — never silently appended.
pub fn set_top_level_entry(text: &str, keyword: &str, value: &str) -> Option<String> {
    let mut found = false;
    let mut out = String::with_capacity(text.len() + 16);
    for line in text.split_inclusive('\n') {
        let Some(rest) = line.strip_prefix(keyword) else {
            out.push_str(line);
            continue;
        };
        if !rest.starts_with([' ', '\t']) {
            out.push_str(line);
            continue;
        }
        found = true;
        let padding_len = rest.len() - rest.trim_start().len();
        let body = rest.trim_start();
        let dimensions = if body.starts_with('[') {
            body.find(']').map(|end| format!("{} ", &body[..=end]))
        } else {
            None
        };
        let newline = if line.ends_with("\r\n") {
            "\r\n"
        } else if line.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        out.push_str(keyword);
        out.push_str(&rest[..padding_len]);
        out.push_str(dimensions.as_deref().unwrap_or(""));
        out.push_str(value);
        out.push(';');
        out.push_str(newline);
    }
    found.then_some(out)
}

fn read_vector(text: &str) -> Option<[f64; 3]> {
    let inner = text.trim().strip_prefix('(')?.strip_suffix(')')?;
    let v: Vec<f64> = inner
        .split_whitespace()
        .map(|t| t.parse().ok())
        .collect::<Option<_>>()?;
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

/// The `uniform (x y z)` vectors in a `0/U` line, as `(start, end, vector)` byte ranges of the
/// `(x y z)` text.
fn uniform_vectors(line: &str) -> Vec<(usize, usize, [f64; 3])> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = line[from..].find("uniform") {
        let after = from + at + "uniform".len();
        let rest = &line[after..];
        let open = after + (rest.len() - rest.trim_start().len());
        if let Some(len) = line[open..].find(')') {
            if let Some(v) = read_vector(&line[open..=open + len]) {
                found.push((open, open + len + 1, v));
            }
        }
        from = after;
    }
    found
}

fn same_vector(a: [f64; 3], b: [f64; 3]) -> bool {
    let scale = b.iter().fold(0.0_f64, |m, c| m.max(c.abs())).max(1e-300);
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 1e-9 * scale)
}

/// Replaces `key value;` lines (indented) of `body` — `value` is the text between the key and `;`.
fn set_indented_entry(body: &str, key: &str, value: &str) -> Option<String> {
    let mut found = false;
    let mut out = String::with_capacity(body.len());
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let indent = &line[..line.len() - trimmed.len()];
        if let Some(rest) = trimmed.strip_prefix(key) {
            if rest.starts_with([' ', '\t']) {
                found = true;
                let padding = &rest[..rest.len() - rest.trim_start().len()];
                let newline = &line[line.trim_end_matches(['\r', '\n']).len()..];
                out.push_str(&format!("{indent}{key}{padding}{value};{newline}"));
                continue;
            }
        }
        out.push_str(line);
    }
    found.then_some(out)
}

/// PHY-26: applies `alpha_deg`, `beta_deg` and `inlet_speed` — the inflow vector in `0/U` and
/// the force axes and `magUInf` of every `forceCoeffs` object in `system/controlDict` — to the
/// variant. Does nothing when the combination sets none of them.
fn apply_flow_parameters(variant_dir: &Path, combination: &toml::Table) -> Result<(), SweepError> {
    let get = |name: &str| {
        combination
            .get(name)
            .map(|v| flow_value(name, v))
            .transpose()
            .map_err(|problem| {
                SweepError(format!(
                    "the sweep {problem}. Fix the sweep file and try again."
                ))
            })
    };
    let (alpha, beta, speed) = (get("alpha_deg")?, get("beta_deg")?, get("inlet_speed")?);
    if alpha.is_none() && beta.is_none() && speed.is_none() {
        return Ok(());
    }
    let write_error = |file: &str, e: std::io::Error| {
        SweepError(format!(
            "could not write {file} in '{}' ({e}). Check the folder is writable and try again.",
            short_name(variant_dir)
        ))
    };
    let u_path = variant_dir.join("0/U");
    let missing_u = || {
        SweepError(
            "the base case's 0/U has no uniform inflow velocity (internalField uniform (x y z)) \
             for the sweep parameters alpha_deg, beta_deg and inlet_speed. Write the base case \
             from Case Setup first, then try again."
                .to_string(),
        )
    };
    let u_text = std::fs::read_to_string(&u_path).map_err(|_| missing_u())?;
    let base = u_text
        .lines()
        .find(|l| l.trim_start().starts_with("internalField"))
        .and_then(|l| uniform_vectors(l).first().map(|v| v.2))
        .ok_or_else(missing_u)?;
    let base_speed = base.iter().map(|c| c * c).sum::<f64>().sqrt();
    if !base.iter().all(|c| c.is_finite()) || base_speed <= 0.0 {
        return Err(SweepError(
            "the base case's 0/U has a zero inflow velocity, so the sweep cannot tell its angles \
             or speed. Set the inlet speed in Case Setup and write the base case again, or give \
             the combination both alpha_deg and inlet_speed."
                .to_string(),
        ));
    }
    let base_alpha = base[2].atan2(base[0]).to_degrees();
    let base_beta = (base[1] / base_speed).clamp(-1.0, 1.0).asin().to_degrees();
    let alpha = alpha.unwrap_or(base_alpha);
    let beta = beta.unwrap_or(base_beta);
    let speed = speed.unwrap_or(base_speed);
    let axes = study::bindings::WindAxes::new(alpha, beta);
    let velocity = case_writer::dict_writer::foam_vector(axes.flow.map(|c| speed * c));

    // Every vector in 0/U equal to the base freestream: the internal field and the patch values.
    let mut new_u = String::with_capacity(u_text.len());
    for line in u_text.split_inclusive('\n') {
        let mut line = line.to_string();
        for (start, end, v) in uniform_vectors(&line).into_iter().rev() {
            if same_vector(v, base) {
                line.replace_range(start..end, &velocity);
            }
        }
        new_u.push_str(&line);
    }
    std::fs::write(&u_path, new_u).map_err(|e| write_error("0/U", e))?;

    // Every forceCoeffs function object turns with the inflow. None is fine: no axes exist.
    let control_path = variant_dir.join("system/controlDict");
    let Ok(mut control) = std::fs::read_to_string(&control_path) else {
        return Ok(());
    };
    let v = case_writer::forces_function_object::vector_text;
    for name in case_writer::functions_entry_names(&control.clone()) {
        let Some(body) = case_writer::functions_entry_body(&control, &name) else {
            continue;
        };
        if !body.lines().any(|l| {
            l.trim()
                .trim_end_matches(';')
                .split_whitespace()
                .eq(["type", "forceCoeffs"])
        }) {
            continue;
        }
        let missing = |key: &str| {
            SweepError(format!(
                "the base case's forceCoeffs object '{name}' has no '{key}' entry for the sweep \
                 parameters alpha_deg, beta_deg and inlet_speed. Write the base case from Case \
                 Setup first (with force and moment monitoring on), then try again."
            ))
        };
        let mut new_body = body.to_string();
        for (key, value) in [
            ("liftDir", v(axes.lift)),
            ("dragDir", v(axes.drag)),
            ("pitchAxis", v(axes.pitch)),
            ("magUInf", speed.to_string()),
        ] {
            new_body = set_indented_entry(&new_body, key, &value).ok_or_else(|| missing(key))?;
        }
        let start = body.as_ptr() as usize - control.as_ptr() as usize;
        control.replace_range(start..start + body.len(), &new_body);
    }
    std::fs::write(&control_path, control).map_err(|e| write_error("system/controlDict", e))?;
    Ok(())
}

/// Applies one combination's parameters to the case variant at `variant_dir` (also used by the
/// GUI's Run study, PHY-29, for the flow parameters of each study case).
pub fn apply_combination(variant_dir: &Path, combination: &toml::Table) -> Result<(), SweepError> {
    apply_flow_parameters(variant_dir, combination)?;
    for (name, value) in combination {
        if is_flow_parameter(name) {
            continue;
        }
        let parameter = SWEEP_PARAMETERS
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| {
                SweepError(format!(
                    "unknown sweep parameter '{name}'. Use only {}, then try again.",
                    parameter_names()
                ))
            })?;
        let value = parameter_value(value).ok_or_else(|| {
            SweepError(format!(
                "sweep parameter '{name}' is not a positive number. Fix the sweep file and try \
                 again."
            ))
        })?;
        let mut applied = false;
        for (dictionary, keyword) in parameter.targets {
            let path = variant_dir.join(dictionary);
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let updated = set_top_level_entry(&text, keyword, &value).ok_or_else(|| {
                SweepError(format!(
                    "the base case's {dictionary} has no '{keyword}' entry for sweep parameter \
                     '{name}'. Add '{keyword}' to the base case's {dictionary}, then try again."
                ))
            })?;
            std::fs::write(&path, updated).map_err(|e| {
                SweepError(format!(
                    "could not write {dictionary} in '{}' ({e}). Check the folder is writable \
                     and try again.",
                    short_name(variant_dir)
                ))
            })?;
            applied = true;
        }
        if !applied {
            let files: Vec<&str> = parameter.targets.iter().map(|(d, _)| *d).collect();
            return Err(SweepError(format!(
                "the base case has no {} for sweep parameter '{name}'. Write the base case from \
                 Case Setup first, then try again.",
                files.join(" or ")
            )));
        }
    }
    Ok(())
}

/// TOR-04-QSCqMYm: copies `base_case` into `output_dir/case-NNNN/` once per combination, sets
/// that combination's parameters in the variant's own dictionaries (see `SWEEP_PARAMETERS`),
/// and records the row as `sweep_params.json` beside them. `output_dir` must not exist yet — a
/// leftover variant from an earlier sweep would otherwise resume from that sweep's results.
pub fn generate_case_variants(
    sweep: &SweepFile,
    output_dir: &Path,
) -> Result<Vec<PathBuf>, SweepError> {
    // Issue #101 review: a stopped process of the base case that could not be confirmed ended
    // may still be writing to it, so it is not copied.
    if let Some(reason) = wsl2_bridge::unconfirmed_refusal(&sweep.base_case) {
        return Err(SweepError(reason));
    }
    if !sweep.base_case.is_dir() {
        return Err(SweepError(format!(
            "the base case folder '{}' does not exist. Check the base case path and try again.",
            short_name(&sweep.base_case)
        )));
    }
    if output_dir.exists() {
        return Err(SweepError(format!(
            "the case variants folder '{}' already exists from an earlier sweep. Move or delete \
             it, then run the sweep again.",
            short_name(output_dir)
        )));
    }
    let io_error = |e: std::io::Error| {
        SweepError(format!(
            "could not create the case variants in '{}' ({e}). Check the folder is writable \
             and try again.",
            short_name(output_dir)
        ))
    };
    std::fs::create_dir_all(output_dir).map_err(io_error)?;
    // The variants folder can sit inside the base case (a sweep file kept in the case folder
    // with `base_case = "."`); copying the base case must then skip it, or every copy would
    // copy the copies until the path is too long.
    let skip = std::fs::canonicalize(output_dir).map_err(io_error)?;
    let mut variants = Vec::new();
    for (i, combination) in sweep.combinations.iter().enumerate() {
        let variant_dir = output_dir.join(format!("case-{:04}", i + 1));
        copy_dir_recursive(&sweep.base_case, &variant_dir, &skip).map_err(io_error)?;
        apply_combination(&variant_dir, combination)?;
        let params_json = serde_json::to_vec_pretty(combination)
            .map_err(|e| io_error(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))?;
        std::fs::write(variant_dir.join("sweep_params.json"), params_json).map_err(io_error)?;
        variants.push(variant_dir);
    }
    Ok(variants)
}

/// Copies `src` into `dst`, leaving out the folder `skip` (canonical) wherever it appears.
fn copy_dir_recursive(src: &Path, dst: &Path, skip: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let dst_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            if std::fs::canonicalize(entry.path()).is_ok_and(|p| p == skip) {
                continue;
            }
            copy_dir_recursive(&entry.path(), &dst_path, skip)?;
        } else {
            std::fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaseOutcome {
    pub index: usize,
    pub dir: PathBuf,
    pub failed: bool,
    pub converged: bool,
    /// When this case's solver was started (TOR-04-5XAwmFI: each case's own start time, not
    /// the sweep's end).
    pub started_at: SystemTime,
    /// Why the case failed (problem text), when it did.
    pub failure: Option<String>,
    /// Where this case's solver log was written (`<dir>/run.log`) — `None` only if the backend
    /// never started (e.g. an unreachable distribution) or the log could not be written.
    pub log_path: Option<PathBuf>,
    /// TOR-04-MVwrYN1: where this case's meshing log was written (`<dir>/mesh.log`), when the
    /// case was meshed before its solve.
    pub mesh_log_path: Option<PathBuf>,
    /// Issue #92: why the case was stopped before it finished — `None` when it was not.
    pub stopped: Option<CaseStop>,
    /// PHY-39: the inputs the case's solver started from, when stored.
    pub inputs: Option<crate::run_inputs::RunInputs>,
}

/// PHY-23: the pre-run check's first problem as a case failure (with how many more follow),
/// or `None` when the case can run.
pub fn preflight_failure(case_dir: &Path) -> Option<String> {
    let problems = case_writer::preflight::check_case(case_dir);
    let first = problems.first()?;
    let more = match problems.len() {
        1 => String::new(),
        n => format!(" ({} more problem(s) after this one)", n - 1),
    };
    Some(format!(
        "the case cannot run yet: {}{more}. Fix it, then run the case again.",
        first.message.trim_end_matches('.')
    ))
}

/// Issue #92: why a headless case was stopped before it finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseStop {
    /// It was still meshing or solving `case_timeout_minutes` after it started.
    TimedOut,
    /// The sweep was cancelled (Ctrl+C) while it was meshing or solving.
    Cancelled,
    /// The sweep was cancelled before this case started; nothing of it ran.
    NotStarted,
}

/// Issue #92: how a running sweep is stopped. `cancel` set (Ctrl+C) stops every running case
/// and starts no more; `case_timeout` stops a case still meshing or solving that long after it
/// started. Stopping a case stops its OpenFOAM process (`Backend::cancel`), and the sweep moves on.
#[derive(Clone, Debug, Default)]
pub struct SweepControl {
    pub cancel: Arc<AtomicBool>,
    pub case_timeout: Option<Duration>,
    /// RUN-01: the cores each case's solver runs on (0 and 1 both mean single-process).
    pub cores: u32,
    /// PHY-39: the project (folder, name) whose snapshot store keeps each case's inputs as its
    /// solver starts; `None` records none.
    pub inputs_store: Option<(PathBuf, String)>,
    /// RUN-13: the divergence guard each case's solver runs under; `None` runs without one.
    pub divergence_guard: Option<crate::divergence::DivergenceGuard>,
    /// RUN-11: each case's solver is stopped, with a final write, once it has solved this long.
    pub wall_time_limit: Option<Duration>,
    /// RUN-11: each case's solver is stopped, with a final write, above this memory (bytes).
    pub memory_limit: Option<u64>,
}

/// How often a case's watchdog checks for Ctrl+C and its timeout.
const WATCHDOG_INTERVAL: Duration = Duration::from_millis(50);

/// `case_timeout_minutes` as the failure text names it.
fn minutes_text(timeout: Option<Duration>) -> String {
    let minutes = timeout.map(|t| t.as_secs_f64() / 60.0).unwrap_or_default();
    if minutes == 1.0 {
        "1 minute".to_string()
    } else {
        format!("{minutes} minutes")
    }
}

/// The meshing stage a case was in when it was stopped: the program named by the last
/// `=== <program> ===` marker of its mesh.log (blockMesh, snappyHexMesh or checkMesh).
fn meshing_stage(mesh_log: &Path) -> Option<String> {
    let text = std::fs::read_to_string(mesh_log).ok()?;
    text.lines()
        .rev()
        .find_map(|l| l.strip_prefix("=== ")?.strip_suffix(" ==="))
        .map(str::to_string)
}

/// The failure text of a stopped case: the cause, what it was doing, and the next action.
fn stop_text(stop: CaseStop, doing: &str, timeout: Option<Duration>) -> String {
    match stop {
        CaseStop::TimedOut => format!(
            "timed out after {} {doing} and was stopped; check the case, or raise \
             case_timeout_minutes in the sweep file, then run it again",
            minutes_text(timeout)
        ),
        CaseStop::Cancelled => {
            format!("cancelled by Ctrl+C {doing} and was stopped; run the sweep again to finish it")
        }
        CaseStop::NotStarted => "not started: the sweep was cancelled by Ctrl+C; run the sweep \
                                 again to finish it"
            .to_string(),
    }
}

/// Sets a case's stop flag when the sweep is cancelled or the case's time is up, and records
/// why. Stops watching when dropped (the case is done).
struct Watchdog {
    done: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Watchdog {
    fn start(
        control: &SweepControl,
        stop: Arc<AtomicBool>,
        cause: Arc<Mutex<Option<CaseStop>>>,
    ) -> Self {
        let done = Arc::new(AtomicBool::new(false));
        let watching = Arc::clone(&done);
        let cancel = Arc::clone(&control.cancel);
        let deadline = control.case_timeout.map(|t| std::time::Instant::now() + t);
        let handle = std::thread::spawn(move || loop {
            if watching.load(Ordering::SeqCst) {
                return;
            }
            let why = if cancel.load(Ordering::SeqCst) {
                Some(CaseStop::Cancelled)
            } else if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
                Some(CaseStop::TimedOut)
            } else {
                None
            };
            if let Some(why) = why {
                *cause.lock().unwrap() = Some(why);
                stop.store(true, Ordering::SeqCst);
                return;
            }
            std::thread::sleep(WATCHDOG_INTERVAL);
        });
        Self {
            done,
            handle: Some(handle),
        }
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SweepReport {
    pub total: usize,
    pub completed: usize,
    pub failed: usize,
    pub converged: usize,
    /// One entry per case, in no particular order — TOR-01-wCJb3Tc's one-stdout-line-per-case
    /// needs each case's own pass/fail, not just the aggregate counts above.
    pub cases: Vec<CaseOutcome>,
}

/// TOR-01-wCJb3Tc: what a sweep reports as it goes (the CLI writes these to stderr).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SweepProgress {
    Started { index: usize, dir: PathBuf },
    Finished(CaseOutcome),
}

/// How long a headless worker waits between polls when nothing new arrived — the solver
/// writes an iteration at most every few milliseconds, so this costs no responsiveness and
/// keeps an idle worker off the CPU.
pub const SWEEP_POLL_INTERVAL: Duration = Duration::from_millis(20);

fn start_error_text(error: &BackendError) -> String {
    match error {
        BackendError::Unreachable { distribution } => {
            format!("WSL2 distribution '{distribution}' could not be reached")
        }
        BackendError::ProcessError(message) => message.clone(),
    }
}

/// What runs before a case's solver, on the case's own backend: `Ok(Some(log))` when it
/// meshed the case (the log it wrote), `Ok(None)` when there was nothing to do, `Err(why)` to
/// fail the case without starting its solver. The app supplies the headless one (meshing an
/// unmeshed case with the shared mesher and quality gate — `app::cli::headless_mesh`). The
/// `&AtomicBool` is the case's stop flag (issue #92): once it is set the step stops its
/// process (`Backend::cancel`) and returns.
pub type PreSolve = Arc<
    dyn Fn(
            &Path,
            &OpenFoamInstallation,
            &mut dyn Backend,
            &AtomicBool,
        ) -> Result<Option<PathBuf>, String>
        + Send
        + Sync,
>;

/// Runs one case to completion on the calling worker thread, stopping it (issue #92) when
/// `control` says so.
pub(crate) fn run_one_case(
    index: usize,
    dir: PathBuf,
    installation: &OpenFoamInstallation,
    mut backend: Box<dyn Backend + Send>,
    pre_solve: &PreSolve,
    control: &SweepControl,
) -> CaseOutcome {
    let started_at = SystemTime::now();
    let mut outcome = CaseOutcome {
        index,
        dir,
        failed: true,
        converged: false,
        started_at,
        failure: None,
        log_path: None,
        mesh_log_path: None,
        stopped: None,
        inputs: None,
    };
    let stop = Arc::new(AtomicBool::new(false));
    let cause = Arc::new(Mutex::new(None));
    let _watchdog = Watchdog::start(control, Arc::clone(&stop), Arc::clone(&cause));
    // Why the case was stopped, if it was. A Ctrl+C in the console also reaches the WSL2
    // processes themselves, which can end before the watchdog sees the flag: a case that fails
    // while the sweep is cancelled was cancelled.
    let stopped = || -> Option<CaseStop> {
        let recorded = *cause.lock().unwrap();
        recorded.or_else(|| {
            control
                .cancel
                .load(Ordering::SeqCst)
                .then_some(CaseStop::Cancelled)
        })
    };

    // PHY-33: a rerun is not complete until it ends again.
    crate::warm_start::clear_complete(&outcome.dir);
    let meshed = pre_solve(&outcome.dir, installation, &mut *backend, &stop);
    let mesh_log = Some(outcome.dir.join("mesh.log")).filter(|p| p.is_file());
    if let Some(why) = stopped() {
        let doing = match &mesh_log {
            Some(path) => match meshing_stage(path) {
                Some(stage) => format!("while meshing with {stage} (see mesh.log)"),
                None => "while meshing (see mesh.log)".to_string(),
            },
            None => "before its solver started".to_string(),
        };
        outcome.mesh_log_path = mesh_log;
        outcome.stopped = Some(why);
        outcome.failure = Some(stop_text(why, &doing, control.case_timeout));
        return outcome;
    }
    match meshed {
        Ok(mesh_log) => outcome.mesh_log_path = mesh_log,
        Err(why) => {
            outcome.mesh_log_path = mesh_log;
            outcome.failure = Some(why);
            return outcome;
        }
    }
    // PHY-23: the same pre-run check the GUI makes before every start — initial values for
    // each field, a condition for every patch in every field, complete schemes — so a headless
    // or queued case that cannot run fails with the reason instead of starting the solver.
    if let Some(reason) = preflight_failure(&outcome.dir) {
        outcome.failure = Some(reason);
        return outcome;
    }
    // PHY-39: the exact inputs this case's solver starts from. A failure to store them is
    // logged and does not stop the case.
    if let Some((project_dir, name)) = &control.inputs_store {
        let captured = project_store::snapshots::SnapshotStore::open(project_dir, name)
            .map_err(|e| format!("the project's store could not be opened ({e})"))
            .and_then(|store| crate::run_inputs::capture(&store, &outcome.dir, None));
        match captured {
            Ok(inputs) => outcome.inputs = Some(inputs),
            Err(e) => tracing::warn!("case inputs could not be stored: {e}"),
        }
    }
    // RUN-01: a case runs single-process unless the sweep asks for `cores_per_case`; then
    // RunSession decomposes it, runs the solver under mpirun and reconstructs the result, as
    // the GUI's Solve does. The sweep's `concurrency` still limits how many cases run at once.
    let mut session =
        match RunSession::start(installation, &outcome.dir, backend, control.cores.max(1)) {
            Ok(session) => session,
            Err(e) => {
                outcome.failure = Some(start_error_text(&e));
                return outcome;
            }
        };
    // RUN-13 / RUN-11: the same guard and wall-time limit a GUI Solve runs under.
    session.divergence_guard = control.divergence_guard;
    session.wall_time_limit = control.wall_time_limit;
    session.memory_limit = control.memory_limit;
    let mut stop_problem = None;
    while session.status == RunStatus::Running {
        if stop.load(Ordering::SeqCst) {
            // Issue #92: stop the solver process; its time directories stay on disk.
            stop_problem = session.cancel().err();
            // Issue #101: the case is not over until the solver has really ended (bounded by
            // the session's own stop timeout), so the next case never starts on top of it.
            while session.status == RunStatus::Running {
                session.poll();
                std::thread::sleep(SWEEP_POLL_INTERVAL);
            }
            if let Some(note) = &session.stop_note {
                stop_problem = Some(match stop_problem {
                    Some(problem) => format!("{problem}; {note}"),
                    None => note.clone(),
                });
            }
            break;
        }
        // Item 9: block between polls instead of spinning a core at 100%.
        if session.poll() == crate::session::RunEvent::NoChange {
            std::thread::sleep(SWEEP_POLL_INTERVAL);
        }
    }
    let path = outcome.dir.join("run.log");
    if std::fs::write(&path, session.log_text()).is_ok() {
        outcome.log_path = Some(path);
    }
    match session.status {
        RunStatus::Converged => {
            outcome.failed = false;
            outcome.converged = true;
        }
        RunStatus::Finished => outcome.failed = false,
        _ => match stopped() {
            Some(why) => {
                let mut text = stop_text(why, "while solving (see run.log)", control.case_timeout);
                if let Some(problem) = stop_problem {
                    text.push_str(&format!("; {problem}"));
                }
                outcome.stopped = Some(why);
                outcome.failure = Some(text);
            }
            None => {
                outcome.failure = Some(match (&session.diverged, &session.wall_time_reached) {
                    // RUN-13: the guard's reason, and what was kept (the session's stop note).
                    (Some(reason), _) => match &session.stop_note {
                        Some(note) => note.clone(),
                        None => format!(
                            "stopped by the divergence guard: {reason}; change the case \
                             (smaller time step, more robust schemes), then run it again"
                        ),
                    },
                    // RUN-11: stopped with a final write at the wall-time limit.
                    (None, Some(limit)) => format!(
                        "reached its wall-time limit of {limit} and was stopped with a final \
                         write (see run.log); raise the limit, then run it again to continue"
                    ),
                    (None, None) if session.memory_limit_reached.is_some() => format!(
                        "reached its memory cap ({}) and was stopped with a final write (see \
                         run.log); raise the cap or use more cores, then run it again",
                        session.memory_limit_reached.clone().unwrap_or_default()
                    ),
                    (None, None) => session
                        .failure
                        .as_ref()
                        .map(|f| f.to_string())
                        .unwrap_or_else(|| "the run stopped".to_string()),
                });
            }
        },
    }
    // PHY-33: a case that ran to convergence or to its end time can seed a warm start.
    if !outcome.failed {
        if let Err(e) = crate::warm_start::mark_complete(&outcome.dir) {
            tracing::warn!("the case's completion could not be recorded: {e}");
        }
    }
    outcome
}

/// TOR-04-UKZ58Gn: at most `concurrency` cases run at once, and one case failing never stops
/// the rest. Each of `concurrency` worker threads runs one case to completion (via
/// `RunSession`) before pulling the next from the shared queue. `on_progress` is called (from
/// the worker threads) as each case starts and finishes.
pub fn run_sweep(
    variant_dirs: &[PathBuf],
    concurrency: usize,
    installation: &OpenFoamInstallation,
    make_backend: impl Fn(usize) -> Box<dyn Backend + Send> + Send + Sync + 'static,
    on_progress: impl Fn(SweepProgress) + Send + Sync + 'static,
) -> SweepReport {
    run_sweep_with(
        variant_dirs,
        concurrency,
        installation,
        make_backend,
        on_progress,
        Arc::new(|_, _, _, _| Ok(None)),
    )
}

/// `run_sweep`, running `pre_solve` on each case before its solver (headless meshing).
pub fn run_sweep_with(
    variant_dirs: &[PathBuf],
    concurrency: usize,
    installation: &OpenFoamInstallation,
    make_backend: impl Fn(usize) -> Box<dyn Backend + Send> + Send + Sync + 'static,
    on_progress: impl Fn(SweepProgress) + Send + Sync + 'static,
    pre_solve: PreSolve,
) -> SweepReport {
    run_sweep_controlled(
        variant_dirs,
        concurrency,
        installation,
        make_backend,
        on_progress,
        pre_solve,
        &SweepControl::default(),
    )
}

/// `run_sweep_with`, stopped as `control` says (issue #92): a case still meshing or solving
/// `control.case_timeout` after it started is stopped and fails as timed out, and the sweep
/// moves on; once `control.cancel` is set (Ctrl+C) every running case is stopped and no other
/// starts (each fails as not started).
pub fn run_sweep_controlled(
    variant_dirs: &[PathBuf],
    concurrency: usize,
    installation: &OpenFoamInstallation,
    make_backend: impl Fn(usize) -> Box<dyn Backend + Send> + Send + Sync + 'static,
    on_progress: impl Fn(SweepProgress) + Send + Sync + 'static,
    pre_solve: PreSolve,
    control: &SweepControl,
) -> SweepReport {
    let queue: VecDeque<(usize, PathBuf)> = variant_dirs.iter().cloned().enumerate().collect();
    let queue = Arc::new(Mutex::new(queue));
    let make_backend = Arc::new(make_backend);
    let on_progress = Arc::new(on_progress);
    let installation = installation.clone();

    let completed = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicUsize::new(0));
    let converged = Arc::new(AtomicUsize::new(0));
    let cases = Arc::new(Mutex::new(Vec::new()));
    let total = variant_dirs.len();

    let workers = concurrency.min(total.max(1));
    let mut handles = Vec::new();
    for _ in 0..workers {
        let queue = Arc::clone(&queue);
        let make_backend = Arc::clone(&make_backend);
        let on_progress = Arc::clone(&on_progress);
        let pre_solve = Arc::clone(&pre_solve);
        let installation = installation.clone();
        let control = control.clone();
        let completed = Arc::clone(&completed);
        let failed = Arc::clone(&failed);
        let converged = Arc::clone(&converged);
        let cases = Arc::clone(&cases);
        handles.push(std::thread::spawn(move || loop {
            let next = queue.lock().unwrap().pop_front();
            let Some((index, dir)) = next else { break };
            let outcome = if control.cancel.load(Ordering::SeqCst) {
                // Issue #92: the sweep was cancelled — nothing of this case runs.
                CaseOutcome {
                    index,
                    dir,
                    failed: true,
                    converged: false,
                    started_at: SystemTime::now(),
                    failure: Some(stop_text(CaseStop::NotStarted, "", None)),
                    log_path: None,
                    mesh_log_path: None,
                    stopped: Some(CaseStop::NotStarted),
                    inputs: None,
                }
            } else {
                on_progress(SweepProgress::Started {
                    index,
                    dir: dir.clone(),
                });
                let backend = make_backend(index);
                run_one_case(index, dir, &installation, backend, &pre_solve, &control)
            };
            if outcome.failed {
                failed.fetch_add(1, Ordering::Relaxed);
            } else {
                completed.fetch_add(1, Ordering::Relaxed);
                if outcome.converged {
                    converged.fetch_add(1, Ordering::Relaxed);
                }
            }
            on_progress(SweepProgress::Finished(outcome.clone()));
            cases.lock().unwrap().push(outcome);
        }));
    }
    for handle in handles {
        let _ = handle.join();
    }

    SweepReport {
        total,
        completed: completed.load(Ordering::Relaxed),
        failed: failed.load(Ordering::Relaxed),
        converged: converged.load(Ordering::Relaxed),
        cases: Arc::try_unwrap(cases).unwrap().into_inner().unwrap(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use stub_backend::StubBackend;

    fn unique_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-sweep-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    /// A base case with the dictionaries the sweep parameters target.
    fn base_case(label: &str) -> PathBuf {
        let dir = unique_dir(label);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::create_dir_all(dir.join("constant")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "startFrom       latestTime;\nendTime         1000;\ndeltaT          1;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("constant/transportProperties"),
            "transportModel Newtonian;\n\nnu [0 2 -1 0 0 0 0] 1.5e-05;\n",
        )
        .unwrap();
        stub_backend::fixtures::write_runnable_case_files(&dir).unwrap();
        dir
    }

    /// Writes a sweep file in its own folder (with a project folder beside it) and returns its
    /// path. `rows` are the `[[combinations]]` bodies.
    fn write_sweep_file(base_case: &Path, concurrency: usize, rows: &[String]) -> PathBuf {
        let folder = unique_dir("sweep-folder");
        std::fs::create_dir_all(&folder).unwrap();
        let mut text = format!(
            "project = \"Study.orion.json\"\nbase_case = {:?}\nconcurrency = {concurrency}\n",
            base_case.to_string_lossy()
        );
        for row in rows {
            text.push_str(&format!("\n[[combinations]]\n{row}\n"));
        }
        let path = folder.join("sweep.toml");
        std::fs::write(&path, text).unwrap();
        path
    }

    /// TOR-04-QSCqMYm: a sweep script naming 20 combinations produces 20 case-variant
    /// directories, each a copy of the base case whose dictionaries carry that combination's
    /// own parameter values, plus its `sweep_params.json`.
    #[test]
    fn test_generate_case_variants_creates_one_directory_per_combination() {
        let base = base_case("base");
        let rows: Vec<String> = (1..=20).map(|i| format!("end_time = {}", i * 10)).collect();
        let sweep_toml = write_sweep_file(&base, 2, &rows);
        let sweep = parse_sweep_file(&sweep_toml).unwrap();
        assert_eq!(sweep.project_name, "Study");
        assert_eq!(sweep.project_dir, sweep_toml.parent().unwrap());

        let output_dir = unique_dir("variants");
        let variants = generate_case_variants(&sweep, &output_dir).unwrap();

        assert_eq!(variants.len(), 20);
        for (i, variant) in variants.iter().enumerate() {
            assert_eq!(variant, &output_dir.join(format!("case-{:04}", i + 1)));
            assert!(variant.is_dir());
            assert!(variant.join("sweep_params.json").exists());
            let control = std::fs::read_to_string(variant.join("system/controlDict")).unwrap();
            assert!(
                control.contains(&format!("endTime         {};\n", (i + 1) * 10)),
                "{control}"
            );
        }

        // A second sweep into the same folder is refused rather than resuming stale results.
        let err = generate_case_variants(&sweep, &output_dir).unwrap_err();
        assert!(err.0.contains("already exists"), "{err}");
        assert!(err.0.contains("Move or delete it"), "{err}");

        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&output_dir);
        let _ = std::fs::remove_dir_all(sweep_toml.parent().unwrap());
    }

    /// A variants folder inside the base case (sweep file kept in the case folder) is left out
    /// of every copy — each variant is the base case alone, not the earlier variants too.
    #[test]
    fn test_variants_folder_inside_the_base_case_is_not_copied_into_itself() {
        let base = base_case("base-nested");
        let rows: Vec<String> = (1..=3).map(|i| format!("end_time = {}", i * 10)).collect();
        let sweep_toml = write_sweep_file(&base, 1, &rows);
        let sweep = parse_sweep_file(&sweep_toml).unwrap();
        let output_dir = base.join("sweep-variants");

        let variants = generate_case_variants(&sweep, &output_dir).unwrap();
        assert_eq!(variants.len(), 3);
        for variant in &variants {
            assert!(variant.join("system/controlDict").exists());
            assert!(
                !variant.join("sweep-variants").exists(),
                "{} holds a copy of the variants folder",
                variant.display()
            );
        }

        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(sweep_toml.parent().unwrap());
    }

    /// Issue #101 review: a sweep does not copy a base case that has an unconfirmed process.
    #[test]
    fn test_issue_101_a_base_case_with_an_unconfirmed_process_is_not_swept() {
        let base = base_case("base-unconfirmed");
        let sweep_toml = write_sweep_file(&base, 1, &["end_time = 10".to_string()]);
        let sweep = parse_sweep_file(&sweep_toml).unwrap();
        wsl2_bridge::mark_unconfirmed(&base).unwrap();
        let output_dir = unique_dir("variants-unconfirmed");
        let err = generate_case_variants(&sweep, &output_dir).unwrap_err();
        assert!(err.0.contains("wsl --shutdown"), "{err}");
        assert!(!output_dir.exists(), "nothing was copied");
        wsl2_bridge::clear_unconfirmed(&base).unwrap();
        assert!(generate_case_variants(&sweep, &output_dir).is_ok());
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&output_dir);
        let _ = std::fs::remove_dir_all(sweep_toml.parent().unwrap());
    }

    /// TOR-04-QSCqMYm: two variants' dictionaries differ exactly as their parameters say —
    /// controlDict's `endTime`/`deltaT` and the dimensioned `nu` in transportProperties.
    #[test]
    fn test_each_variant_carries_its_own_parameter_values() {
        let base = base_case("base-params");
        let rows = vec![
            "end_time = 200\ndelta_t = 0.5\nkinematic_viscosity = 1e-5".to_string(),
            "end_time = 400\ndelta_t = 0.25\nkinematic_viscosity = 2e-5".to_string(),
        ];
        let sweep = parse_sweep_file(&write_sweep_file(&base, 1, &rows)).unwrap();
        let output_dir = unique_dir("variants-params");
        let variants = generate_case_variants(&sweep, &output_dir).unwrap();
        let read = |v: &Path, f: &str| std::fs::read_to_string(v.join(f)).unwrap();

        assert_eq!(
            read(&variants[0], "system/controlDict"),
            "startFrom       latestTime;\nendTime         200;\ndeltaT          0.5;\n"
        );
        assert_eq!(
            read(&variants[1], "system/controlDict"),
            "startFrom       latestTime;\nendTime         400;\ndeltaT          0.25;\n"
        );
        assert_eq!(
            read(&variants[0], "constant/transportProperties"),
            "transportModel Newtonian;\n\nnu [0 2 -1 0 0 0 0] 1e-5;\n"
        );
        assert_eq!(
            read(&variants[1], "constant/transportProperties"),
            "transportModel Newtonian;\n\nnu [0 2 -1 0 0 0 0] 2e-5;\n"
        );
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&output_dir);
    }

    /// TOR-04-QSCqMYm (validation): an unknown parameter, a non-numeric value, and a missing
    /// project are each refused with a named problem and the next action.
    #[test]
    fn test_parse_refuses_unknown_parameters_and_bad_values_with_next_action() {
        let base = base_case("base-invalid");
        let err = parse_sweep_file(&write_sweep_file(
            &base,
            1,
            &["inlet_velocity = 3.0".to_string()],
        ))
        .unwrap_err();
        assert_eq!(
            err.0,
            "sweep file is invalid: combination 1 sets unknown parameter 'inlet_velocity'. Use \
             only end_time, delta_t, write_interval, kinematic_viscosity, alpha_deg, beta_deg, \
             inlet_speed, then try again."
        );

        let err = parse_sweep_file(&write_sweep_file(
            &base,
            1,
            &["end_time = \"long\"".to_string()],
        ))
        .unwrap_err();
        assert!(err.0.contains("not a positive number"), "{err}");
        assert!(err.0.ends_with("then try again."), "{err}");

        let folder = unique_dir("no-project");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("sweep.toml"),
            "base_case = \"b\"\nconcurrency = 1\n[[combinations]]\nend_time = 1\n",
        )
        .unwrap();
        let err = parse_sweep_file(&folder.join("sweep.toml")).unwrap_err();
        assert!(err.0.contains("missing field `project`"), "{err}");
        assert!(
            err.0.ends_with("Fix the sweep file and try again."),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Issue #151 review: every sweep message that names a file or folder names it by its own
    /// name — the base case, the variants folder, the project file and its folder — and never by
    /// a whole path, whatever folders it sits in.
    #[test]
    fn test_issue_151_sweep_messages_name_folders_not_paths() {
        let base = base_case("issue-151-names");
        let sweep_path = write_sweep_file(&base, 1, &["end_time = 5".to_string()]);
        let mut sweep = parse_sweep_file(&sweep_path).unwrap();
        let temp = std::env::temp_dir().to_string_lossy().into_owned();

        // The variants folder already exists.
        let variants = unique_dir("issue-151-variants");
        std::fs::create_dir_all(&variants).unwrap();
        let name = variants.file_name().unwrap().to_string_lossy().into_owned();
        let err = generate_case_variants(&sweep, &variants).unwrap_err();
        assert!(
            err.0.contains(&format!("folder '{name}' already exists")),
            "{err}"
        );
        assert!(!err.0.contains(&temp), "no absolute path: {err}");

        // The base case is gone.
        let gone = unique_dir("issue-151-gone");
        let gone_name = gone.file_name().unwrap().to_string_lossy().into_owned();
        sweep.base_case = gone;
        let err = generate_case_variants(&sweep, &unique_dir("issue-151-out")).unwrap_err();
        assert!(
            err.0
                .contains(&format!("base case folder '{gone_name}' does not exist")),
            "{err}"
        );
        assert!(!err.0.contains(&temp), "no absolute path: {err}");

        // The project line names something that is not a project file, then a missing folder.
        let folder = sweep_path.parent().unwrap();
        let original = std::fs::read_to_string(&sweep_path).unwrap();
        for (project, expected) in [
            (
                "notes.txt",
                "project 'notes.txt' is not a ORION project file",
            ),
            (
                "elsewhere/Study.orion.json",
                "the project folder 'elsewhere' does not exist",
            ),
        ] {
            let text = original.replace("Study.orion.json", project);
            std::fs::write(folder.join("sweep.toml"), text).unwrap();
            let err = parse_sweep_file(&sweep_path).unwrap_err();
            assert!(err.0.contains(expected), "{err}");
            assert!(!err.0.contains(&temp), "no absolute path: {err}");
        }
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&variants);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Item 12: a relative `base_case` resolves against the sweep file's own folder, not the
    /// current directory.
    #[test]
    fn test_relative_base_case_resolves_against_the_sweep_folder() {
        let folder = unique_dir("relative");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("sweep.toml"),
            "project = \"P.orion.json\"\nbase_case = \"cases/wing\"\nconcurrency = 1\n\
             [[combinations]]\nend_time = 1\n",
        )
        .unwrap();
        let sweep = parse_sweep_file(&folder.join("sweep.toml")).unwrap();
        assert_eq!(sweep.base_case, folder.join("cases/wing"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn test_set_top_level_entry_keeps_spacing_and_dimensions_and_refuses_missing_keys() {
        assert_eq!(
            set_top_level_entry(
                "endTime         1000;\nfunctions\n{\n    endTime 3;\n}\n",
                "endTime",
                "5"
            )
            .unwrap(),
            "endTime         5;\nfunctions\n{\n    endTime 3;\n}\n",
            "only the top-level entry changes"
        );
        assert_eq!(
            set_top_level_entry("nu [0 2 -1 0 0 0 0] 1e-05;\r\n", "nu", "2e-5").unwrap(),
            "nu [0 2 -1 0 0 0 0] 2e-5;\r\n"
        );
        assert_eq!(set_top_level_entry("endTimeX 1;\n", "endTime", "5"), None);
    }

    /// TOR-04-UKZ58Gn: a concurrency limit of 2 over 20 cases (one of which fails) never runs
    /// more than 2 at once, and the other 19 still complete.
    #[test]
    fn test_concurrency_limit_is_respected_and_one_failure_does_not_stop_the_rest() {
        let variants: Vec<PathBuf> = (0..20)
            .map(|i| unique_dir(&format!("case-{i:04}")))
            .collect();
        for dir in &variants {
            stub_backend::fixtures::write_runnable_case_files(dir).unwrap();
        }

        let concurrent_now = Arc::new(AtomicUsize::new(0));
        let max_concurrent = Arc::new(AtomicUsize::new(0));
        let concurrent_now_clone = Arc::clone(&concurrent_now);
        let max_concurrent_clone = Arc::clone(&max_concurrent);
        let progress = Arc::new(Mutex::new(Vec::new()));
        let progress_clone = Arc::clone(&progress);

        let report = run_sweep(
            &variants,
            2,
            &wsl2_bridge::OpenFoamInstallation::new(
                "Ubuntu",
                "/usr/lib/openfoam/openfoam2406",
                wsl2_bridge::OpenFoamVersion::V2406,
            ),
            move |index| {
                let now = concurrent_now_clone.fetch_add(1, Ordering::SeqCst) + 1;
                max_concurrent_clone.fetch_max(now, Ordering::SeqCst);
                let decrementer = Arc::clone(&concurrent_now_clone);
                let backend: Box<dyn Backend + Send> = if index == 0 {
                    Box::new(TrackedBackend::new(
                        StubBackend::forced_unreachable("Ubuntu"),
                        decrementer,
                    ))
                } else {
                    Box::new(TrackedBackend::new(
                        StubBackend::new().with_delay_polls(3).with_exit_code(0),
                        decrementer,
                    ))
                };
                backend
            },
            move |event| progress_clone.lock().unwrap().push(event),
        );

        assert!(
            max_concurrent.load(Ordering::SeqCst) <= 2,
            "never more than 2 cases should run at once"
        );
        assert_eq!(report.total, 20);
        assert_eq!(
            report.completed, 19,
            "the 19 non-failing cases should still complete"
        );
        assert_eq!(report.failed, 1);

        // Every case reported its start and its finish; the failure names its cause, and each
        // case carries its own start time.
        let progress = progress.lock().unwrap();
        assert_eq!(
            progress
                .iter()
                .filter(|e| matches!(e, SweepProgress::Started { .. }))
                .count(),
            20
        );
        let failed: Vec<&CaseOutcome> = progress
            .iter()
            .filter_map(|e| match e {
                SweepProgress::Finished(o) if o.failed => Some(o),
                _ => None,
            })
            .collect();
        assert_eq!(failed.len(), 1);
        assert_eq!(
            failed[0].failure.as_deref(),
            Some("WSL2 distribution 'Ubuntu' could not be reached")
        );
        let earliest = report.cases.iter().map(|c| c.started_at).min().unwrap();
        let latest = report.cases.iter().map(|c| c.started_at).max().unwrap();
        assert!(
            latest > earliest,
            "later cases start later than earlier ones"
        );
    }

    /// Wraps a `Backend`, decrementing the shared concurrency counter as soon as this case's
    /// backend reports it is done (so the counter reflects cases actually in flight).
    struct TrackedBackend<B: Backend> {
        inner: B,
        concurrent_now: Arc<AtomicUsize>,
        decremented: bool,
    }

    impl<B: Backend> TrackedBackend<B> {
        fn new(inner: B, concurrent_now: Arc<AtomicUsize>) -> Self {
            Self {
                inner,
                concurrent_now,
                decremented: false,
            }
        }

        fn maybe_decrement(&mut self) {
            if !self.decremented {
                self.concurrent_now.fetch_sub(1, Ordering::SeqCst);
                self.decremented = true;
            }
        }
    }

    impl<B: Backend> Backend for TrackedBackend<B> {
        fn start(
            &mut self,
            distribution: &str,
            program: &str,
            args: &[String],
        ) -> Result<(), wsl2_bridge::BackendError> {
            let result = self.inner.start(distribution, program, args);
            if result.is_err() {
                self.maybe_decrement();
            }
            result
        }

        fn poll_output(&mut self) -> Vec<String> {
            self.inner.poll_output()
        }

        fn try_wait(&mut self) -> Option<Result<i32, wsl2_bridge::BackendError>> {
            let result = self.inner.try_wait();
            if result.is_some() {
                self.maybe_decrement();
            }
            result
        }

        fn cancel(&mut self) -> Result<(), wsl2_bridge::BackendError> {
            self.inner.cancel()
        }

        fn force_stop(&mut self) -> Result<(), wsl2_bridge::BackendError> {
            self.inner.force_stop()
        }
    }

    // ---- PHY-26: alpha, beta and inlet speed ----

    /// A real base case: `case_writer::dict_writer::write_case` over a meshed case folder, 20 m/s
    /// at alpha = beta = 0 with force monitoring on (or off).
    fn written_base_case(label: &str, force_monitoring: bool) -> PathBuf {
        use case_writer::units::LengthUnit;
        use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};
        let dir = unique_dir(label);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "startFrom       latestTime;\nstopAt          endTime;\nendTime         1000;\n",
        )
        .unwrap();
        let mut state = WizardState {
            solver_family: Some(SolverFamily::SteadyIncompressibleRans),
            inlet_velocity_text: "20".to_string(),
            turbulence_intensity_text: "5".to_string(),
            turbulence_length_scale_text: "0.01".to_string(),
            kinematic_viscosity_text: "1.5e-5".to_string(),
            reference_length_text: "0.5".to_string(),
            reference_area_text: "0.25".to_string(),
            force_monitoring,
            moment_centre_text: ["0".into(), "0".into(), "0".into()],
            freestream_density_text: "1.225".to_string(),
            drag_direction_text: "(1, 0, 0)".to_string(),
            lift_direction_text: "(0, 0, 1)".to_string(),
            reference_lengths_in_project_unit: true,
            ..WizardState::default()
        };
        let mesh = [
            ("inlet", "patch", Some(PatchRole::Inlet)),
            ("outlet", "patch", Some(PatchRole::Outlet)),
            ("walls", "wall", Some(PatchRole::Wall)),
            ("domain", "patch", Some(PatchRole::Freestream)),
            ("frontAndBack", "empty", None),
        ];
        let patches: Vec<MeshPatch> = mesh
            .iter()
            .map(|(name, t, _)| MeshPatch {
                name: name.to_string(),
                patch_type: Some(t.to_string()),
            })
            .collect();
        state.seed_patch_roles(&patches);
        for (assignment, (_, _, role)) in state.patch_roles.iter_mut().zip(mesh) {
            assignment.role = role;
        }
        case_writer::dict_writer::write_case(&dir, &state, Some(LengthUnit::Metre))
            .expect("the base case writes");
        dir
    }

    fn variant_of(base: &Path, row: &str) -> PathBuf {
        let sweep = parse_sweep_file(&write_sweep_file(base, 1, &[row.to_string()])).unwrap();
        let out = unique_dir("flow-variants");
        generate_case_variants(&sweep, &out).unwrap().remove(0)
    }

    fn vector_after(text: &str, key: &str) -> Vec<[f64; 3]> {
        text.lines()
            .filter(|l| l.trim_start().starts_with(key))
            .filter_map(|l| {
                uniform_vectors(l).first().map(|v| v.2).or_else(|| {
                    let open = l.find('(')?;
                    read_vector(l[open..].trim_end_matches(';'))
                })
            })
            .collect()
    }

    fn close3(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    /// PHY-26: alpha = 30 degrees at 50 m/s turns the inflow and the force axes together. By hand:
    /// U = 50 (cos 30, 0, sin 30) = (43.30127, 0, 25); drag = (0.866025 0 0.5);
    /// lift = (-sin 30, 0, cos 30) = (-0.5 0 0.866025); pitch = lift x drag = (0 1 0).
    #[test]
    fn test_phy_26_sweep_alpha_turns_inflow_and_force_axes_together() {
        let base = written_base_case("phy26-base", true);
        let variant = variant_of(&base, "alpha_deg = 30\ninlet_speed = 50");
        let u = std::fs::read_to_string(variant.join("0/U")).unwrap();
        let hand = [43.30127, 0.0, 25.0];
        let uniforms: Vec<[f64; 3]> = u
            .lines()
            .flat_map(|l| uniform_vectors(l).into_iter().map(|v| v.2))
            .collect();
        // internalField, inlet, the freestream patch's two entries, and the outlet value.
        assert!(uniforms.len() >= 4, "{u}");
        assert!(uniforms.iter().all(|v| close3(*v, hand)), "{u}");
        let control = std::fs::read_to_string(variant.join("system/controlDict")).unwrap();
        let one = |key: &str| vector_after(&control, key);
        assert!(close3(one("dragDir")[0], [0.866025, 0.0, 0.5]), "{control}");
        assert!(
            close3(one("liftDir")[0], [-0.5, 0.0, 0.866025]),
            "{control}"
        );
        assert!(close3(one("pitchAxis")[0], [0.0, 1.0, 0.0]), "{control}");
        assert!(control.contains("magUInf         50;"), "{control}");
        // The base case itself is untouched.
        let base_u = std::fs::read_to_string(base.join("0/U")).unwrap();
        assert!(
            base_u.contains("internalField uniform (20 0 0);"),
            "{base_u}"
        );
    }

    /// PHY-26: alpha alone keeps the base case's speed (20 m/s) and keeps its sideslip.
    #[test]
    fn test_phy_26_sweep_alpha_alone_keeps_the_base_speed() {
        let base = written_base_case("phy26-alpha-only", true);
        let variant = variant_of(&base, "alpha_deg = 30");
        let u = std::fs::read_to_string(variant.join("0/U")).unwrap();
        let internal = u
            .lines()
            .find(|l| l.starts_with("internalField"))
            .and_then(|l| uniform_vectors(l).first().map(|v| v.2))
            .unwrap();
        assert!(close3(internal, [17.320508, 0.0, 10.0]), "{u}");
        let control = std::fs::read_to_string(variant.join("system/controlDict")).unwrap();
        assert!(control.contains("magUInf         20;"), "{control}");
    }

    /// PHY-26: sideslip turns the inflow towards +y; a second combination derives its defaults
    /// from the base case, not from the first.
    #[test]
    fn test_phy_26_sweep_beta_turns_the_inflow_towards_span() {
        let base = written_base_case("phy26-beta", true);
        let variant = variant_of(&base, "beta_deg = 10");
        let u = std::fs::read_to_string(variant.join("0/U")).unwrap();
        let internal = u
            .lines()
            .find(|l| l.starts_with("internalField"))
            .and_then(|l| uniform_vectors(l).first().map(|v| v.2))
            .unwrap();
        // 20 (cos 10, sin 10, 0)
        assert!(close3(internal, [19.696155, 3.472964, 0.0]), "{u}");
    }

    /// PHY-26: an angle of 95, a speed of -1 and text are each refused, naming the fix.
    #[test]
    fn test_phy_26_sweep_refuses_bad_flow_values_naming_the_fix() {
        let base = written_base_case("phy26-bad", true);
        for (row, fix) in [
            ("alpha_deg = 95", "between -90 and 90"),
            ("beta_deg = -90", "between -90 and 90"),
            ("inlet_speed = -1", "greater than 0"),
            ("alpha_deg = \"steep\"", "between -90 and 90"),
        ] {
            let err =
                parse_sweep_file(&write_sweep_file(&base, 1, &[row.to_string()])).unwrap_err();
            assert!(err.0.contains(fix), "{row}: {err}");
            assert!(err.0.ends_with("then try again."), "{row}: {err}");
        }
        // Angles of either sign inside the limit are accepted, zero included.
        for row in ["alpha_deg = -12.5", "alpha_deg = 0", "beta_deg = 89.9"] {
            parse_sweep_file(&write_sweep_file(&base, 1, &[row.to_string()])).unwrap();
        }
    }

    /// PHY-26: a base case written with force monitoring off has no forceCoeffs object; its 0/U
    /// is still rewritten and its controlDict is left as it was.
    #[test]
    fn test_phy_26_sweep_without_force_coeffs_still_rewrites_the_inflow() {
        let base = written_base_case("phy26-noforce", false);
        let before = std::fs::read_to_string(base.join("system/controlDict")).unwrap();
        assert!(!before.contains("forceCoeffs"));
        let variant = variant_of(&base, "alpha_deg = 30\ninlet_speed = 50");
        let u = std::fs::read_to_string(variant.join("0/U")).unwrap();
        assert!(u.contains("internalField uniform (43.30127"), "{u}");
        let after = std::fs::read_to_string(variant.join("system/controlDict")).unwrap();
        assert_eq!(before, after);
    }

    /// PHY-26: a base case with no written 0/U is refused naming Case Setup as the fix.
    #[test]
    fn test_phy_26_sweep_without_a_written_inflow_names_case_setup() {
        let base = base_case("phy26-no-u");
        let sweep =
            parse_sweep_file(&write_sweep_file(&base, 1, &["alpha_deg = 5".to_string()])).unwrap();
        let err = generate_case_variants(&sweep, &unique_dir("phy26-no-u-out")).unwrap_err();
        assert!(err.0.contains("0/U"), "{err}");
        assert!(
            err.0.contains("Write the base case from Case Setup first"),
            "{err}"
        );
    }
}

#[cfg(test)]
mod pre_solve_tests {
    use super::*;
    use stub_backend::StubBackend;
    use wsl2_bridge::OpenFoamVersion;

    fn case_dir(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-pre-solve-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "endTime 10;\n").unwrap();
        stub_backend::fixtures::write_runnable_case_files(&dir).unwrap();
        dir
    }

    fn v11() -> OpenFoamInstallation {
        OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11)
    }

    /// PHY-23 (headless and queued runs): a case with no initial values for U fails with the
    /// pre-run check's reason, after meshing, and its solver never starts.
    #[test]
    fn test_phy_23_headless_case_without_initial_values_never_starts_its_solver() {
        let dir = case_dir("preflight");
        std::fs::remove_file(dir.join("0/U")).unwrap();
        let observations = Arc::new(Mutex::new(None));
        let keep = Arc::clone(&observations);
        let pre_solve: PreSolve = Arc::new(|_, _, _, _| Ok(None));
        let report = run_sweep_with(
            std::slice::from_ref(&dir),
            1,
            &v11(),
            move |_| {
                let backend = StubBackend::new().with_exit_code(0);
                *keep.lock().unwrap() = Some(backend.observations());
                Box::new(backend) as Box<dyn Backend + Send>
            },
            |_| {},
            pre_solve,
        );
        let case = &report.cases[0];
        assert!(case.failed, "{case:?}");
        let failure = case.failure.clone().unwrap();
        assert!(failure.starts_with("the case cannot run yet:"), "{failure}");
        assert!(failure.contains('U'), "{failure}");
        let obs = observations.lock().unwrap().clone().unwrap();
        assert!(obs.lock().unwrap().is_empty(), "no program started");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-MVwrYN1: the pre-solve step runs on the case's own backend, with the resolved
    /// installation, before the solver; its mesh log is recorded on the case.
    #[test]
    fn test_tor_04_mvwryn1_pre_solve_runs_before_the_solver() {
        let dir = case_dir("before");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        let observations = Arc::new(Mutex::new(None));
        let keep = Arc::clone(&observations);
        let pre_solve: PreSolve = Arc::new(move |case, installation, backend, _stop| {
            record
                .lock()
                .unwrap()
                .push((case.to_path_buf(), installation.key()));
            backend
                .start(&installation.distribution, "blockMesh", &[])
                .map_err(|e| format!("{e:?}"))?;
            while backend.try_wait().is_none() {}
            Ok(Some(case.join("mesh.log")))
        });
        let report = run_sweep_with(
            std::slice::from_ref(&dir),
            1,
            &v11(),
            move |_| {
                let backend = StubBackend::new().with_exit_code(0);
                *keep.lock().unwrap() = Some(backend.observations());
                Box::new(backend) as Box<dyn Backend + Send>
            },
            |_| {},
            pre_solve,
        );
        assert_eq!(
            *seen.lock().unwrap(),
            vec![(dir.clone(), "Ubuntu:11".to_string())]
        );
        let obs = observations.lock().unwrap().clone().unwrap();
        let programs: Vec<String> = obs
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.launched.clone())
            .collect();
        assert_eq!(programs, ["blockMesh", "foamRun"]);
        let case = &report.cases[0];
        assert!(!case.failed, "{:?}", case.failure);
        assert_eq!(case.mesh_log_path, Some(dir.join("mesh.log")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A pre-solve refusal (a failed mesh, a failed quality gate) fails that case with its
    /// reason and starts no solver.
    #[test]
    fn test_pre_solve_refusal_fails_the_case_without_a_solver() {
        let dir = case_dir("refused");
        let observations = Arc::new(Mutex::new(None));
        let keep = Arc::clone(&observations);
        let report = run_sweep_with(
            std::slice::from_ref(&dir),
            1,
            &v11(),
            move |_| {
                let backend = StubBackend::new().with_exit_code(0);
                *keep.lock().unwrap() = Some(backend.observations());
                Box::new(backend) as Box<dyn Backend + Send>
            },
            |_| {},
            Arc::new(|_, _, _, _| Err("the mesh failed the quality check".to_string())),
        );
        let case = &report.cases[0];
        assert!(case.failed);
        assert_eq!(
            case.failure.as_deref(),
            Some("the mesh failed the quality check")
        );
        let obs = observations.lock().unwrap().clone().unwrap();
        assert!(obs.lock().unwrap().is_empty(), "no solver started");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-01: `cores_per_case` is optional (1 when left out); when given it must be a whole
    /// number of cores from 1 to MAX_CORES_PER_CASE.
    #[test]
    fn test_run_01_cores_per_case_is_parsed_and_validated() {
        let folder = case_dir("cores-parse");
        let parse = |extra: &str| {
            std::fs::write(
                folder.join("sweep.toml"),
                format!(
                    "project = \"P.orion.json\"\nbase_case = \"b\"\nconcurrency = 1\n\
                     {extra}\n[[combinations]]\nend_time = 1\n"
                ),
            )
            .unwrap();
            parse_sweep_file(&folder.join("sweep.toml"))
        };
        assert_eq!(parse("").unwrap().cores_per_case, 1);
        assert_eq!(parse("cores_per_case = 4").unwrap().cores_per_case, 4);
        for bad in ["0", "-2", "1.5", "\"four\"", "1025"] {
            let err = parse(&format!("cores_per_case = {bad}")).unwrap_err();
            assert!(
                err.0
                    .starts_with("sweep file is invalid: cores_per_case is "),
                "{bad}: {err}"
            );
            assert!(err.0.ends_with("then try again."), "{bad}: {err}");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// RUN-01: a case run with more than one core is decomposed, solved under mpirun on that
    /// many processes and reconstructed; one core runs the solver alone.
    #[test]
    fn test_run_01_headless_case_runs_on_the_requested_cores() {
        let launched = |cores: u32, label: &str| {
            let dir = case_dir(label);
            let backend = StubBackend::new().with_exit_code(0);
            let obs = backend.observations();
            let pre_solve: PreSolve = Arc::new(|_, _, _, _| Ok(None));
            let control = SweepControl {
                cores,
                ..SweepControl::default()
            };
            let outcome = run_one_case(
                0,
                dir.clone(),
                &v11(),
                Box::new(backend),
                &pre_solve,
                &control,
            );
            let programs: Vec<(String, Vec<String>)> = obs
                .lock()
                .unwrap()
                .iter()
                .map(|o| (o.launched.clone(), o.args.clone()))
                .collect();
            let _ = std::fs::remove_dir_all(&dir);
            (outcome, programs)
        };
        let (single, programs) = launched(1, "cores-1");
        assert!(!single.failed, "{:?}", single.failure);
        let names: Vec<&str> = programs.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(names, ["foamRun"]);

        let (parallel, programs) = launched(2, "cores-2");
        assert!(!parallel.failed, "{:?}", parallel.failure);
        let names: Vec<&str> = programs.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(names.first(), Some(&"decomposePar"), "{programs:?}");
        assert_eq!(names.last(), Some(&"reconstructPar"), "{programs:?}");
        assert!(
            programs
                .iter()
                .any(|(p, args)| p == "mpirun" && args.windows(2).any(|w| w == ["-np", "2"])),
            "{programs:?}"
        );
    }

    /// PHY-39: a headless case's inputs are stored in the project's store as its solver
    /// starts, and the outcome carries the link the run history keeps.
    #[test]
    fn test_phy_39_headless_case_records_its_inputs() {
        let dir = case_dir("phy39");
        let project = case_dir("phy39-project");
        let before = post_processing::provenance::case_inputs_sha256(&dir).unwrap();
        let pre_solve: PreSolve = Arc::new(|_, _, _, _| Ok(None));
        let control = SweepControl {
            inputs_store: Some((project.clone(), "P".to_string())),
            ..SweepControl::default()
        };
        let outcome = run_one_case(
            0,
            dir.clone(),
            &v11(),
            Box::new(StubBackend::new().with_exit_code(0)),
            &pre_solve,
            &control,
        );
        assert!(!outcome.failed, "{:?}", outcome.failure);
        let inputs = outcome.inputs.expect("inputs recorded");
        assert_eq!(inputs.inputs_sha256, before);
        let store = project_store::snapshots::SnapshotStore::open(&project, "P").unwrap();
        let out = project.join("rebuilt");
        crate::run_inputs::rebuild(&store, &inputs, &out).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&project);
    }

    /// RUN-13 (headless and queued runs): a case run under the sweep's divergence guard is
    /// stopped as soon as a residual passes the limit, and fails naming the guard.
    #[test]
    fn test_run_13_headless_case_runs_under_the_divergence_guard() {
        let dir = case_dir("run13-sweep");
        let line = |i: u32, r: &str| {
            vec![
                format!("Time = {i}"),
                format!(
                    "smoothSolver:  Solving for Ux, Initial residual = {r}, Final residual = {r}, No Iterations 2"
                ),
            ]
        };
        let backend = StubBackend::new()
            .with_output_per_poll(vec![line(1, "0.5"), line(2, "3.2e4"), line(3, "nan")])
            .with_keeps_running();
        let pre_solve: PreSolve = Arc::new(|_, _, _, _| Ok(None));
        let control = SweepControl {
            divergence_guard: Some(crate::divergence::DivergenceGuard::default()),
            ..SweepControl::default()
        };
        let outcome = run_one_case(
            0,
            dir.clone(),
            &v11(),
            Box::new(backend),
            &pre_solve,
            &control,
        );
        assert!(outcome.failed);
        let failure = outcome.failure.unwrap_or_default();
        assert!(failure.contains("divergence guard"), "{failure}");
        assert!(failure.contains("3.200e4"), "{failure}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-10 + PHY-39 / RUN-11: a queued case records its inputs in the project's store, and a
    /// queue run under a wall-time limit stops the case and says why.
    #[test]
    fn test_run_10_queued_case_records_inputs_and_honours_the_wall_time_limit() {
        let dir = case_dir("queue-inputs");
        let project = case_dir("queue-inputs-project");
        let before = post_processing::provenance::case_inputs_sha256(&dir).unwrap();
        let queue = crate::queue::RunQueue::new();
        let id = queue.add(dir.clone());
        let settings = SweepControl {
            inputs_store: Some((project.clone(), "P".to_string())),
            wall_time_limit: Some(Duration::from_millis(50)),
            ..SweepControl::default()
        };
        queue.start(
            v11(),
            Arc::new(|| {
                Box::new(
                    StubBackend::new()
                        .with_keeps_running()
                        .with_write_now_final_time("37"),
                ) as Box<dyn Backend + Send>
            }),
            Arc::new(|_, _, _, _| Ok(None)),
            Arc::new(|| {}),
            settings,
        );
        assert!(queue.wait_idle(Duration::from_secs(30)));
        let entry = queue.entries().into_iter().find(|e| e.id == id).unwrap();
        let inputs = entry.inputs.expect("inputs recorded");
        assert_eq!(inputs.inputs_sha256, before);
        match &entry.state {
            crate::queue::QueueState::Failed(why) => {
                assert!(why.to_lowercase().contains("wall"), "{why}")
            }
            other => panic!("expected the wall-time stop, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&project);
    }

    /// Issue #92: `case_timeout_minutes` is optional; when given it must be a positive number.
    #[test]
    fn test_issue_92_case_timeout_minutes_is_parsed_and_validated() {
        let folder = case_dir("timeout-parse");
        let parse = |extra: &str| {
            std::fs::write(
                folder.join("sweep.toml"),
                format!(
                    "project = \"P.orion.json\"\nbase_case = \"b\"\nconcurrency = 1\n\
                     {extra}\n[[combinations]]\nend_time = 1\n"
                ),
            )
            .unwrap();
            parse_sweep_file(&folder.join("sweep.toml"))
        };
        assert_eq!(parse("").unwrap().case_timeout, None);
        assert_eq!(
            parse("case_timeout_minutes = 2").unwrap().case_timeout,
            Some(Duration::from_secs(120))
        );
        assert_eq!(
            parse("case_timeout_minutes = 0.5").unwrap().case_timeout,
            Some(Duration::from_secs(30))
        );
        for bad in ["0", "-1", "\"long\"", "nan"] {
            let err = parse(&format!("case_timeout_minutes = {bad}")).unwrap_err();
            assert!(
                err.0
                    .starts_with("sweep file is invalid: case_timeout_minutes is "),
                "{bad}: {err}"
            );
            assert!(err.0.ends_with("then try again."), "{bad}: {err}");
        }
        // RUN-11: memory_cap_gb is optional; when given it must be 0.1 GB or more.
        assert_eq!(parse("").unwrap().memory_cap, None);
        assert_eq!(
            parse("memory_cap_gb = 16").unwrap().memory_cap,
            Some(16_000_000_000)
        );
        for bad in ["0", "-2", "\"big\""] {
            let err = parse(&format!("memory_cap_gb = {bad}")).unwrap_err();
            assert!(
                err.0
                    .starts_with("sweep file is invalid: memory_cap_gb is "),
                "{bad}: {err}"
            );
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn control(timeout_ms: Option<u64>) -> SweepControl {
        SweepControl {
            cancel: Arc::new(AtomicBool::new(false)),
            case_timeout: timeout_ms.map(Duration::from_millis),
            cores: 1,
            inputs_store: None,
            ..SweepControl::default()
        }
    }

    /// Issue #92: a solver that never exits is stopped at the case timeout — its process is
    /// cancelled, the case fails naming the timeout — and the sweep moves on to the next case.
    #[test]
    fn test_issue_92_hung_solver_times_out_and_the_sweep_moves_on() {
        let dirs = [case_dir("hung-solve-0"), case_dir("hung-solve-1")];
        let running = Arc::new(Mutex::new(None));
        let keep = Arc::clone(&running);
        let report = run_sweep_controlled(
            &dirs,
            1,
            &v11(),
            move |index| {
                if index == 0 {
                    let backend = StubBackend::new().with_keeps_running();
                    *keep.lock().unwrap() = Some(backend.running_flag());
                    Box::new(backend) as Box<dyn Backend + Send>
                } else {
                    Box::new(StubBackend::new().with_exit_code(0))
                }
            },
            |_| {},
            Arc::new(|_, _, _, _| Ok(None)),
            &control(Some(300)),
        );
        let mut cases = report.cases.clone();
        cases.sort_by_key(|c| c.index);
        assert!(cases[0].failed);
        assert_eq!(cases[0].stopped, Some(CaseStop::TimedOut));
        let why = cases[0].failure.as_deref().unwrap_or_default();
        assert!(
            why.starts_with(
                "timed out after 0.005 minutes while solving (see run.log) and was stopped; "
            ),
            "{why}"
        );
        assert!(why.contains("raise case_timeout_minutes"), "{why}");
        assert!(cases[0].log_path.is_some(), "the solver log is kept");
        let flag = running.lock().unwrap().clone().unwrap();
        assert!(
            !flag.load(Ordering::SeqCst),
            "the hung solver process was stopped"
        );
        assert!(!cases[1].failed, "{:?}", cases[1].failure);
        assert_eq!(cases[1].stopped, None);
        for dir in &dirs {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Issue #92: meshing that never finishes is stopped at the case timeout (the pre-solve
    /// step sees the stop flag and cancels its process); the case fails as timed out while
    /// meshing, its mesh log kept, and no solver starts.
    #[test]
    fn test_issue_92_hung_mesher_times_out_and_no_solver_starts() {
        let dir = case_dir("hung-mesh");
        let observations = Arc::new(Mutex::new(None));
        let keep = Arc::clone(&observations);
        let pre_solve: PreSolve = Arc::new(|case, installation, backend, stop| {
            backend
                .start(&installation.distribution, "snappyHexMesh", &[])
                .map_err(|e| format!("{e:?}"))?;
            while !stop.load(Ordering::SeqCst) {
                assert!(backend.try_wait().is_none(), "keeps running");
                std::thread::sleep(Duration::from_millis(5));
            }
            backend.cancel().map_err(|e| format!("{e:?}"))?;
            std::fs::write(case.join("mesh.log"), "=== snappyHexMesh ===\n").unwrap();
            Err("meshing was stopped (see mesh.log)".to_string())
        });
        let report = run_sweep_controlled(
            std::slice::from_ref(&dir),
            1,
            &v11(),
            move |_| {
                let backend = StubBackend::new().with_keeps_running();
                *keep.lock().unwrap() = Some(backend.observations());
                Box::new(backend) as Box<dyn Backend + Send>
            },
            |_| {},
            pre_solve,
            &control(Some(240)),
        );
        let case = &report.cases[0];
        assert_eq!(case.stopped, Some(CaseStop::TimedOut));
        assert!(
            case.failure.as_deref().unwrap_or_default().starts_with(
                "timed out after 0.004 minutes while meshing with snappyHexMesh (see mesh.log)"
            ),
            "{:?}",
            case.failure
        );
        assert_eq!(case.mesh_log_path, Some(dir.join("mesh.log")));
        let obs = observations.lock().unwrap().clone().unwrap();
        let started: Vec<String> = obs
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.launched.clone())
            .collect();
        assert_eq!(started, ["snappyHexMesh"], "no solver started");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #92: Ctrl+C (the cancel flag) stops the running case — named as cancelled — and
    /// no further case starts; each fails as not started, with no backend made for it.
    #[test]
    fn test_issue_92_ctrl_c_stops_the_running_case_and_starts_no_more() {
        let dirs: Vec<PathBuf> = (0..3).map(|i| case_dir(&format!("ctrl-c-{i}"))).collect();
        let sweep_control = control(None);
        let cancel = Arc::clone(&sweep_control.cancel);
        let made = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&made);
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::SeqCst);
        });
        let report = run_sweep_controlled(
            &dirs,
            1,
            &v11(),
            move |_| {
                counted.fetch_add(1, Ordering::SeqCst);
                Box::new(StubBackend::new().with_keeps_running()) as Box<dyn Backend + Send>
            },
            |_| {},
            Arc::new(|_, _, _, _| Ok(None)),
            &sweep_control,
        );
        stopper.join().unwrap();
        let mut cases = report.cases.clone();
        cases.sort_by_key(|c| c.index);
        assert_eq!(cases[0].stopped, Some(CaseStop::Cancelled));
        assert_eq!(
            cases[0].failure.as_deref(),
            Some(
                "cancelled by Ctrl+C while solving (see run.log) and was stopped; run the sweep \
                 again to finish it"
            )
        );
        for case in &cases[1..] {
            assert!(case.failed);
            assert_eq!(case.stopped, Some(CaseStop::NotStarted));
            assert_eq!(
                case.failure.as_deref(),
                Some(
                    "not started: the sweep was cancelled by Ctrl+C; run the sweep again to \
                     finish it"
                )
            );
        }
        assert_eq!(
            made.load(Ordering::SeqCst),
            1,
            "no backend for the cases never started"
        );
        assert_eq!(report.failed, 3);
        for dir in &dirs {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
