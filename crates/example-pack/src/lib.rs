//! The example pack (UIX-21, UIX-39, VER-20): the manifest of each example, the static checks
//! of the pack, the validation run's records and the release check over them.
//!
//! The pack is `docs/examples/pack/<id>/`: `example.toml` (the manifest), `<id>.orion.json` (the
//! project file ORION opens) and `<id>.case/` (the OpenFOAM case).

pub mod generate;
pub mod run;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The catalogue of solver types and applications (specification appendix A.1).
pub const CATALOGUE: [(&str, &str); 14] = [
    ("icoFoam", "Solver type"),
    ("simpleFoam", "Solver type"),
    ("pimpleFoam", "Solver type"),
    ("rhoPimpleFoam", "Solver type"),
    ("rhoCentralFoam", "Solver type"),
    ("buoyantFoam", "Solver type"),
    ("interFoam", "Solver type"),
    ("reactingFoam", "Solver type"),
    ("Hypersonic and high-speed flow", "Application"),
    ("Subsonic, transonic, and low-speed flow", "Application"),
    ("Rotors, propellers, wind turbines, and fans", "Application"),
    ("Moving bodies and coupled physics", "Application"),
    ("Acoustics, icing, combustion, and particles", "Application"),
    ("Internal flow and pipes", "Application"),
];

/// The minimum number of examples of each catalogue entry.
pub const MINIMUM: usize = 2;
/// The longest an example may run on the reference machine, seconds (UIX-21.3).
pub const MAX_RUN_SECONDS: f64 = 600.0;
/// The OpenFOAM lines a manifest may name.
pub const OPENFOAM_LINES: [&str; 2] = ["v2406", "11"];
pub const MANIFEST: &str = "example.toml";
pub const RESULTS: &str = "validation-results.toml";

/// How the values of a field are reduced to the one number the user checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reduce {
    Max,
    Min,
    Mean,
    MaxMagnitude,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Expected {
    /// The field of the last written time, e.g. `U` or `solid/T`.
    pub field: String,
    pub reduce: Reduce,
    pub value: f64,
    pub tolerance_percent: f64,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub title: String,
    /// One goal, one sentence.
    pub goal: String,
    /// The catalogue entry the example counts for.
    pub catalogue: String,
    /// What to know before running it (its guide shows it after the expected result).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub app_versions: String,
    pub openfoam: Vec<String>,
    /// Ids from `crates/app/options.csv` the example changes from their default.
    pub options: Vec<String>,
    /// The commands run in the case folder, in order.
    pub run: Vec<Vec<String>>,
    pub expected: Expected,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunResult {
    pub id: String,
    pub openfoam: String,
    pub passed: bool,
    pub value: f64,
    pub seconds: f64,
    /// [`digest`] of the example that was run, so a changed example needs a new run.
    pub digest: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Results {
    #[serde(default, rename = "result")]
    pub results: Vec<RunResult>,
}

/// The name of the last part of `path`, for messages (never the full path).
fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|e| format!("could not read {} ({})", name_of(path), e.kind()))
}

/// The examples of the pack folder, sorted by id.
pub fn load(pack: &Path) -> Result<Vec<(PathBuf, Manifest)>, String> {
    let entries = std::fs::read_dir(pack).map_err(|e| {
        format!(
            "could not read the pack folder ({}). Run from the repository root.",
            e.kind()
        )
    })?;
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.into_iter()
        .map(|dir| {
            let text = read(&dir.join(MANIFEST)).map_err(|e| format!("{}: {e}", name_of(&dir)))?;
            let manifest: Manifest = toml::from_str(&text)
                .map_err(|e| format!("{}: {MANIFEST}: {}", name_of(&dir), e.message()))?;
            Ok((dir, manifest))
        })
        .collect()
}

/// The option ids of `options.csv` with their flag (`basic` or `advanced`).
pub fn option_flags(csv: &str) -> BTreeMap<String, String> {
    csv.lines()
        .skip(1)
        .filter_map(|line| {
            let id = line.split(',').next()?;
            let flag = line.rsplit(',').next()?;
            Some((id.to_string(), flag.trim().to_string()))
        })
        .collect()
}

fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim().split('.').map(|p| p.parse::<u64>().ok());
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

/// Whether `current` is in `range`, a comma-separated list of `>=x.y.z` and `<x.y.z`.
/// `None` when the range cannot be read.
pub fn in_range(range: &str, current: &str) -> Option<bool> {
    let current = version(current)?;
    let mut inside = true;
    for part in range.split(',').map(str::trim) {
        inside &= if let Some(v) = part.strip_prefix(">=") {
            current >= version(v)?
        } else {
            current < version(part.strip_prefix('<')?)?
        };
    }
    Some(inside)
}

/// Every file under `dir`, as sorted paths relative to it (with `/`).
pub fn files_under(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if let Ok(rel) = path.strip_prefix(root) {
                // path-ok: a pack-relative file name for the manifest, not a message.
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// A hash of everything a run depends on: the case files, the commands and the number read
/// (FNV-1a, the same on every platform; line endings do not count).
pub fn digest(dir: &Path, manifest: &Manifest) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes.iter().filter(|b| **b != b'\r') {
            hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    let case = dir.join(format!("{}.case", manifest.id));
    for file in files_under(&case) {
        eat(file.as_bytes());
        eat(&std::fs::read(case.join(&file)).unwrap_or_default());
    }
    let e = &manifest.expected;
    eat(format!("{:?}{}{:?}", manifest.run, e.field, e.reduce).as_bytes());
    format!("{hash:016x}")
}

/// The static checks of the pack (UIX-21.1, .2, .4, .6, UIX-39.1): one line per problem.
pub fn check(
    examples: &[(PathBuf, Manifest)],
    options: &BTreeMap<String, String>,
    app_version: &str,
) -> Vec<String> {
    let mut problems = Vec::new();
    for (entry, kind) in CATALOGUE {
        let n = examples
            .iter()
            .filter(|(_, m)| m.catalogue == entry)
            .count();
        if n < MINIMUM {
            problems.push(format!("{kind} '{entry}' has {n} examples; add {MINIMUM}"));
        }
    }
    for (dir, m) in examples {
        let mut problem = |text: String| problems.push(format!("{}: {text}", m.id));
        if m.id != name_of(dir) {
            problem("the id is not the folder name".into());
        }
        if !CATALOGUE.iter().any(|(e, _)| *e == m.catalogue) {
            problem(format!("'{}' is not in the catalogue", m.catalogue));
        }
        let goal = m.goal.trim();
        if goal.is_empty() || goal.matches('.').count() > 1 && goal.contains(". ") {
            problem("give exactly one goal of one sentence".into());
        }
        if goal.contains(';') {
            problem("the goal names more than one goal".into());
        }
        match in_range(&m.app_versions, app_version) {
            None => problem("app_versions must read like '>=0.1.0, <1.0.0'".into()),
            Some(false) => problem(format!("app_versions excludes ORION {app_version}")),
            Some(true) => {}
        }
        if m.openfoam.is_empty()
            || m.openfoam
                .iter()
                .any(|l| !OPENFOAM_LINES.contains(&l.as_str()))
        {
            problem("openfoam must name v2406, 11 or both".into());
        } else if let [only] = m.openfoam.as_slice() {
            if !m.title.contains(&format!("OpenFOAM {only}")) {
                problem(format!("the title must say 'OpenFOAM {only}'"));
            }
        }
        for option in &m.options {
            match options.get(option).map(String::as_str) {
                Some("basic") => {}
                Some(_) => problem(format!("uses the advanced option {option}")),
                None => problem(format!("names the unknown option {option}")),
            }
        }
        let e = &m.expected;
        if !(e.value.is_finite() && e.tolerance_percent > 0.0) {
            problem("needs an expected value and a tolerance above 0".into());
        }
        if m.run.is_empty() || m.run.iter().any(Vec::is_empty) {
            problem("needs the commands to run".into());
        }
        if !dir.join(format!("{}.orion.json", m.id)).is_file() {
            problem("has no project file".into());
        }
        let case = dir.join(format!("{}.case", m.id));
        if !case.join("system/controlDict").is_file() {
            problem("has no case".into());
        }
        // Advanced settings a case could hold without naming an option: user code and mesh motion.
        for file in files_under(&case) {
            let text = std::fs::read_to_string(case.join(&file)).unwrap_or_default();
            if file.ends_with("dynamicMeshDict") {
                problem("uses dynamic mesh motion, an advanced setting".into());
            } else if text.contains("#codeStream") || text.contains("coded") {
                problem(format!("{file} holds user code, an advanced setting"));
            }
        }
    }
    problems
}

/// The release check (VER-20): the listing of each solver type and application with its example
/// results, and the reasons to refuse the release (empty: release).
pub fn release_check(examples: &[(PathBuf, Manifest)], results: &Results) -> (String, Vec<String>) {
    let mut listing = String::new();
    let mut problems = Vec::new();
    for (entry, kind) in CATALOGUE {
        let mut passing = 0;
        listing.push_str(&format!("{kind}: {entry}\n"));
        for (dir, m) in examples.iter().filter(|(_, m)| m.catalogue == entry) {
            let digest = digest(dir, m);
            for line in &m.openfoam {
                let result = results
                    .results
                    .iter()
                    .find(|r| r.id == m.id && r.openfoam == *line);
                let state = match result {
                    None => "not run".to_string(),
                    Some(r) if r.digest != digest => "changed since its run".to_string(),
                    Some(r) if !run::within(r.value, m) => format!("FAILED (got {})", r.value),
                    Some(r) if r.seconds >= MAX_RUN_SECONDS => {
                        format!("FAILED (ran {:.0} s)", r.seconds)
                    }
                    Some(r) => format!(
                        "passed ({} {} in {:.0} s)",
                        r.value, m.expected.unit, r.seconds
                    ),
                };
                listing.push_str(&format!("  {} OpenFOAM {line}: {state}\n", m.id));
                if !state.starts_with("passed") {
                    problems.push(format!("{} (OpenFOAM {line}): {state}", m.id));
                }
            }
            let all = m.openfoam.iter().all(|line| {
                results.results.iter().any(|r| {
                    r.id == m.id
                        && r.openfoam == *line
                        && r.digest == digest
                        && run::within(r.value, m)
                        && r.seconds < MAX_RUN_SECONDS
                })
            });
            passing += usize::from(all && !m.openfoam.is_empty());
        }
        if passing < MINIMUM {
            problems.push(format!(
                "{kind} '{entry}' has {passing} passing examples; it needs {MINIMUM}"
            ));
        }
    }
    (listing, problems)
}

/// The validation records of the pack folder (empty when there are none yet).
pub fn load_results(pack: &Path) -> Result<Results, String> {
    let path = pack.join(RESULTS);
    if !path.exists() {
        return Ok(Results::default());
    }
    toml::from_str(&read(&path)?).map_err(|e| format!("{RESULTS}: {}", e.message()))
}
