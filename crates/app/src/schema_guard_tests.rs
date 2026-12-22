//! Issue #118: the guard behind the golden files. The golden files prove that files written by
//! earlier versions still open; this guard makes the next change that would break them fail
//! *here*, naming what changed:
//!
//! * **Fields.** Fully populated current `ProjectState` (one fixture per enum data variant),
//!   run history, change-history entry and `PersistedState` values are serialized and their
//!   recursive key tree, with the kind of each value, compared with a recorded snapshot
//!   (`tests/golden/schema/*.keys.txt`). A key added, removed, renamed or changed in kind
//!   (number, string, bool, array, object) fails the test with the key's path.
//! * **Variants (#187).** Every enum variant that carries a payload must be set in a fixture, so
//!   its payload fields and their kinds are in the snapshot.
//! * **Enums.** Every `Serialize` enum reachable from those persisted types is found by scanning
//!   the workspace sources, and must be in the variant manifests; every recorded variant must still
//!   exist (or be kept as a serde alias).
//!
//! Setting `ORION_BLESS_SCHEMA=1` rewrites the snapshots (and adds new enums to
//! `enum-variants-current.json`; recorded variants are never removed). Do that only after the
//! change is migrated: a `#[serde(default)]` or alias, and a golden file from the old format.

use super::tests::non_trivial_state;
use super::*;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn blessing() -> bool {
    std::env::var_os("ORION_BLESS_SCHEMA")
        .or_else(|| std::env::var_os("STOKESFOAM_BLESS_SCHEMA"))
        .is_some()
}

const WHAT_TO_DO: &str = "Old project files do not have this key. Make the new field optional \
for them (`#[serde(default)]`, or a migration), keep a renamed one readable (`#[serde(alias)]`), \
add a golden file from the old format under crates/app/tests/golden/ that proves it, then update \
the snapshot with ORION_BLESS_SCHEMA=1 cargo test.";

// ---- field guard ------------------------------------------------------------------------------

/// The kind of a serialized value. Integers and floats are told apart: `f64` -> `u32` (or the
/// reverse) breaks old files even though both are "a number". `null` is only used for a leaf that
/// is `null` everywhere (see `key_tree`).
fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// path -> the kinds seen there.
type KeyTree = BTreeMap<String, BTreeSet<&'static str>>;

/// Every key path in `values` with the kind of the value there: `a.b` for object keys, `a[]` for
/// the elements of the array `a` (so `a[].b` is a key of those elements). Several values (the
/// fixtures of one root) are merged. A `null` is dropped where any value has a real kind (an
/// `Option` that is `None` in one fixture and `Some` in another), so a leaf recorded as `null` was
/// never populated.
fn key_tree(values: &[Value]) -> KeyTree {
    fn walk(prefix: &str, value: &Value, out: &mut KeyTree) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    let path = if prefix.is_empty() {
                        key.clone()
                    } else {
                        format!("{prefix}.{key}")
                    };
                    out.entry(path.clone()).or_default().insert(kind(child));
                    walk(&path, child, out);
                }
            }
            Value::Array(items) => {
                let path = format!("{prefix}[]");
                for item in items {
                    out.entry(path.clone()).or_default().insert(kind(item));
                    walk(&path, item, out);
                }
            }
            _ => {}
        }
    }
    let mut out = KeyTree::new();
    for value in values {
        walk("", value, &mut out);
    }
    for kinds in out.values_mut() {
        if kinds.len() > 1 {
            kinds.remove("null");
        }
    }
    out
}

fn render_key_tree(tree: &KeyTree) -> String {
    tree.iter()
        .map(|(path, kinds)| {
            format!(
                "{path}: {}\n",
                kinds.iter().copied().collect::<Vec<_>>().join("|")
            )
        })
        .collect()
}

const WHAT_TO_DO_TYPE: &str = "A field whose type changed no longer reads old files that hold \
the old type. Accept both (a custom `deserialize_with`, or an untagged helper enum) or migrate \
the value, add a golden file from the old format under crates/app/tests/golden/ that proves it, \
then update the snapshot with ORION_BLESS_SCHEMA=1 cargo test.";

/// Compares `current` with the recorded snapshot text; the error names every key added, removed or
/// changed in kind.
fn compare_key_tree(name: &str, recorded: &str, current: &KeyTree) -> Result<(), String> {
    let recorded: BTreeMap<&str, &str> = recorded
        .lines()
        .map(|l| l.rsplit_once(": ").unwrap_or((l, "")))
        .collect();
    let current: BTreeMap<&str, String> = current
        .iter()
        .map(|(p, k)| (p.as_str(), k.iter().copied().collect::<Vec<_>>().join("|")))
        .collect();
    let mut message = String::new();
    let mut type_changed = false;
    for (path, kinds) in &current {
        match recorded.get(path) {
            None => message += &format!("  ADDED   `{path}` ({kinds})\n"),
            Some(old) if old != kinds => {
                type_changed = true;
                message += &format!("  CHANGED `{path}`: was {old}, now {kinds}\n");
            }
            Some(_) => {}
        }
    }
    for (path, old) in &recorded {
        if !current.contains_key(path) {
            message += &format!("  REMOVED `{path}` ({old}; removed or renamed)\n");
        }
    }
    if message.is_empty() {
        return Ok(());
    }
    let advice = if type_changed {
        format!("{WHAT_TO_DO} {WHAT_TO_DO_TYPE}")
    } else {
        WHAT_TO_DO.to_string()
    };
    Err(format!(
        "the persisted {name} changed shape.\n{message}{advice}"
    ))
}

/// Compares the key tree of the populated `values` of one root with
/// `tests/golden/schema/<name>.keys.txt`.
pub(crate) fn assert_key_tree(name: &str, values: &[Value]) {
    let path = golden_dir().join("schema").join(format!("{name}.keys.txt"));
    let current = key_tree(values);
    if blessing() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, render_key_tree(&current)).unwrap();
        return;
    }
    let recorded = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("the {name} key snapshot is missing ({e})"));
    if let Err(message) = compare_key_tree(name, &recorded, &current) {
        panic!("{message}");
    }
}

/// A current `ProjectState` with every `Option` set and every `Vec` filled, so each nested
/// struct (and one value of each nested enum shape) is serialized.
fn populated_project_state() -> ProjectState {
    use meshing::layer_coverage::LayerCoverage;
    use meshing::refinement_zone::{RefinementZone, ZoneShape};
    let mut state = non_trivial_state();
    // PHY-33: the study's warm-start switch (not written while off).
    state.parameters.warm_start = true;
    let mesh = &mut state.mesh;
    let outcome = mesh.last_outcome.as_mut().unwrap();
    outcome.stage_failed = Some(meshing::runner::MeshStage::SnappyHexMesh);
    outcome.failure_cause = Some(meshing::runner::FailureCause::DistributionUnreachable {
        distribution: "Ubuntu".to_string(),
    });
    outcome.layer_coverage = vec![LayerCoverage {
        patch: "wing".to_string(),
        percent: 91.5,
        faces: 120,
        average_layers: 2.7,
        thickness_m: 0.004,
    }];
    let check = &mut outcome.checks[0];
    check.failed_cells = vec![3, 5];
    check.failed_cells_problem = Some("could not read the set".to_string());
    check.overridable_blocked = true;
    check.problem = Some("a problem".to_string());
    check.advisory = Some(true);
    let settings = &mut mesh.mesh_settings;
    settings.base_cell_size_derived = true;
    settings.geometry_box_levels = vec![Some(2), None];
    settings.shells = Some(meshing::refinement_shells::ShellSettings {
        inner_distance: 100.0,
        growth_ratio: 5.0,
        count: 3,
    });
    // MSH-26 / MSH-27: the rotating zone (rpm; `variant_states` holds the rad/s variant).
    settings.rotor_zone = Some(meshing::rotor_zone::RotorZone {
        name: "rotor".to_string(),
        origin: [0.0, 0.0, 0.5],
        axis: [0.0, 0.0, 1.0],
        radius: 0.3,
        extent: 0.4,
        rotation: meshing::rotor_zone::Rotation::Rpm(600.0),
        non_rotating_patches: vec!["shroud".to_string()],
    });
    // MSH-28 / MSH-29: a rotating AMI zone (the `rotor_zone` above is the steady MRF one; the
    // two never run together, which only the case writer checks).
    settings.adaptive = Some(meshing::adaptive::AdaptiveRefinement {
        unrefine_below: Some(0.01),
        ..Default::default()
    });
    settings.ami_zones = vec![meshing::ami::AmiZone {
        zone: meshing::rotor_zone::RotorZone {
            name: "rotor2".to_string(),
            origin: [0.5, 0.0, 0.5],
            axis: [0.0, 0.0, 1.0],
            radius: 0.2,
            extent: 0.4,
            rotation: meshing::rotor_zone::Rotation::RadPerSecond(-15.7),
            non_rotating_patches: vec!["hub".to_string()],
        },
        interface_level: 3,
    }];
    settings.zones = vec![
        RefinementZone {
            shape: ZoneShape::Box {
                min: [0.0; 3],
                max: [1.0; 3],
            },
            level: 2,
        },
        RefinementZone {
            shape: ZoneShape::Sphere {
                centre: [0.0; 3],
                radius: 1.0,
            },
            level: 3,
        },
        RefinementZone {
            shape: ZoneShape::Cylinder {
                point1: [0.0; 3],
                point2: [0.0, 0.0, 1.0],
                radius: 0.5,
            },
            level: 3,
        },
        RefinementZone {
            shape: ZoneShape::ClosedSurface {
                source: PathBuf::from("zone.stl"),
            },
            level: 4,
        },
    ];
    state
}

fn populated_run_history() -> run_control::history::RunHistory {
    use run_control::history::{RunHistory, RunRecord, RunSource, RunStatusRecord};
    let mut history = RunHistory::default();
    history.push(RunRecord {
        inputs: Some(run_control::run_inputs::RunInputs {
            manifest: "m".repeat(64),
            inputs_sha256: "s".repeat(64),
            files: 12,
            history_entry: Some(7),
        }),
        id: "run-1".to_string(),
        started_at: "2026-11-17T09:14:00Z".to_string(),
        status: RunStatusRecord::Converged,
        source: RunSource::Headless("sweep.toml".to_string()),
        log_path: Some(PathBuf::from("case/run-1.log")),
        locked: true,
        case_dir: Some(PathBuf::from("case")),
        final_iteration: Some(420),
        solver_process: Some(run_control::history::SolverProcessRecord {
            pid: 4242,
            program: "mpirun".to_string(),
            log: "/mnt/c/case/log.simpleFoam".to_string(),
            exit_file: "/mnt/c/case/.orion-solver-exit".to_string(),
            num_cores: 4,
        }),
        summary: run_control::history::RunSummary {
            solver: Some("simpleFoam".to_string()),
            mesh_cells: Some(12225),
            duration_s: Some(95),
            final_residuals: [("Ux".to_string(), 1e-5)].into_iter().collect(),
            orion_version: None,
        },
    });
    history
}

fn populated_change_entry() -> change_history::ChangeEntry {
    change_history::ChangeEntry {
        timestamp: "2026-11-17T09:00:00Z".to_string(),
        kind: "field_edit".to_string(),
        description: "d".to_string(),
        justification: Some("j".to_string()),
        field: Some("f".to_string()),
        old_value: Some("o".to_string()),
        new_value: Some("n".to_string()),
        patch_created: Some("p".to_string()),
        patch_referenced: Some("q".to_string()),
        suppresses: Some(1),
        resolves: Some(2),
        restores: Some(3),
        snapshot: Some("s1".to_string()),
        before_snapshot: Some("s0".to_string()),
        category: Some("domain".to_string()),
        touches: vec!["geometry.domain.upstream_chords".to_string()],
        rolls_back_to: Some(4),
        undoes_rollback: Some(5),
        comment_on: Some(6),
        bookmark_at: Some(7),
    }
}

/// Fixtures of `ProjectState` that set the data variants `populated_project_state` leaves out,
/// each a copy of the base with one more enum value. Every data variant of a persisted enum must
/// be set in one of them (`test_issue_187_every_data_variant_of_every_persisted_enum_is_populated`).
fn variant_states() -> Vec<ProjectState> {
    use meshing::runner::FailureCause;
    [
        FailureCause::CouldNotStart("the backend could not start the program".to_string()),
        FailureCause::Setup("the case path is not reachable from WSL2".to_string()),
        FailureCause::QualityReportUnreadable("no mesh quality section".to_string()),
    ]
    .into_iter()
    .map(|cause| {
        let mut state = populated_project_state();
        state.mesh.last_outcome.as_mut().unwrap().failure_cause = Some(cause);
        state
    })
    .chain(std::iter::once({
        let mut state = populated_project_state();
        if let Some(z) = state.mesh.mesh_settings.rotor_zone.as_mut() {
            z.rotation = meshing::rotor_zone::Rotation::RadPerSecond(62.8);
        }
        state
    }))
    .chain(
        [
            study::StudyMatrix::OneAtATime {
                factors: vec![study::Factor::new("alpha", &[0.0, 4.0])],
            },
            study::StudyMatrix::Explicit {
                cases: vec![std::collections::BTreeMap::from([(
                    "alpha".to_string(),
                    4.0,
                )])],
                labels: vec!["A at 0 m, n = 2.5".to_string()],
            },
        ]
        .into_iter()
        .map(|matrix| {
            let mut state = populated_project_state();
            state.study_matrix = Some(matrix);
            state
        }),
    )
    .collect()
}

/// Every persisted root and the populated values that make up its key tree.
fn fixtures() -> Vec<(&'static str, Vec<Value>)> {
    let mut states = vec![populated_project_state()];
    states.extend(variant_states());
    vec![
        (
            "ProjectState",
            states
                .iter()
                .map(|s| serde_json::to_value(s).unwrap())
                .collect(),
        ),
        (
            "PersistedState",
            vec![crate::gui::populated_persisted_state_json()],
        ),
        (
            "RunHistory",
            vec![serde_json::to_value(populated_run_history()).unwrap()],
        ),
        (
            "ChangeEntry",
            vec![serde_json::to_value(populated_change_entry()).unwrap()],
        ),
    ]
}

fn all_fixture_values() -> Vec<Value> {
    fixtures().into_iter().flat_map(|(_, v)| v).collect()
}

#[test]
fn test_issue_118_project_state_keys_match_the_recorded_snapshot() {
    assert_key_tree("ProjectState", &project_state_values());
}

#[test]
fn test_issue_118_run_history_keys_match_the_recorded_snapshot() {
    assert_key_tree(
        "RunHistory",
        &[serde_json::to_value(populated_run_history()).unwrap()],
    );
}

#[test]
fn test_issue_118_change_entry_keys_match_the_recorded_snapshot() {
    assert_key_tree(
        "ChangeEntry",
        &[serde_json::to_value(populated_change_entry()).unwrap()],
    );
}

/// The populated state is really populated: its tree reaches every struct the snapshot is meant
/// to cover (a populated field going back to `None` would silently shrink the guard).
#[test]
fn test_issue_118_the_populated_fixture_reaches_the_nested_structs() {
    let tree = key_tree(&project_state_values());
    for must in [
        "geometry.wrap_report",
        "geometry.repair_report.loops_fixed",
        "geometry.refinement_boxes[].center",
        "geometry.patches.patches[].face_indices[]",
        "mesh.last_outcome.layer_coverage[].percent",
        "mesh.last_outcome.checks[].failed_cells[]",
        "mesh.last_outcome.failure_cause.DistributionUnreachable.distribution",
        "mesh.mesh_settings.shells.growth_ratio",
        "mesh.mesh_settings.zones[].shape.Box.min",
        "mesh.mesh_settings.zones[].shape.Sphere.radius",
        "mesh.mesh_settings.zones[].shape.Cylinder.point1",
        "mesh.mesh_settings.zones[].shape.ClosedSurface.source",
        "mesh.mesh_settings.layers.n_surface_layers",
        "mesh.mesh_settings.layers.first_layer_thickness_m",
        "mesh.mesh_settings.surface_levels[].patch",
        "case_setup.wizard.schemes.div_scheme",
        "case_setup.wizard.patch_roles[].role",
        "case_setup.wizard.patch_roles[].velocity_condition",
        "case_setup.wizard.patch_roles[].pressure_condition",
    ] {
        assert!(
            tree.contains_key(must),
            "the populated fixture lost `{must}`"
        );
    }
}

// ---- enum guard -------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Enum,
    Struct,
    /// `type A = B;` or `use path::B as A;` — a second name for another type.
    Alias,
}

struct TypeDef {
    kind: Kind,
    /// The text between the outer braces/parens (an alias: the aliased type), comments removed.
    body: String,
    /// The `#[...]` attributes between the derive and the declaration.
    attributes: String,
}

/// What the scan of the sources found.
#[derive(Default)]
struct Scan {
    /// Every `struct`/`enum` that derives `Serialize`, and every alias, by name.
    types: BTreeMap<String, Vec<TypeDef>>,
    /// Types with a hand-written `impl Serialize`.
    hand_written: BTreeSet<String>,
}

/// Types with a hand-written `impl Serialize` that are known to be fine: each needs a reason that
/// says how its serialized shape is guarded. Empty today: every persisted type derives.
const HAND_WRITTEN_SERIALIZE: &[&str] = &[];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn leading_ident(text: &str) -> String {
    text.trim_start()
        .chars()
        .take_while(|c| is_ident(*c))
        .collect()
}

fn trailing_ident(text: &str) -> String {
    let rev: String = text
        .trim_end()
        .chars()
        .rev()
        .take_while(|c| is_ident(*c))
        .collect();
    rev.chars().rev().collect()
}

/// The text from `text`'s first opening bracket to its match (exclusive of the brackets), and what
/// follows.
fn bracketed(text: &str) -> Option<(&str, &str)> {
    let start = text.find(['{', '('])?;
    let mut depth = 0i32;
    for (i, c) in text[start..].char_indices() {
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&text[start + 1..start + i], &text[start + i + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn strip_visibility(decl: &str) -> &str {
    decl.strip_prefix("pub(crate) ")
        .or_else(|| decl.strip_prefix("pub(super) "))
        .or_else(|| decl.strip_prefix("pub "))
        .unwrap_or(decl)
}

/// Reads one source file's text into `scan`.
fn scan_text(text: &str, scan: &mut Scan) {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();

        // `impl Serialize for X`, `impl<T> serde::Serialize for X<T>`.
        if line.starts_with("impl") {
            if let Some(at) = line.find("Serialize for ") {
                let name =
                    leading_ident(line[at + "Serialize for ".len()..].trim_start_matches('&'));
                if !name.is_empty() {
                    scan.hand_written.insert(name);
                }
            }
        }

        // `type A = B;` (the right-hand side may continue over several lines).
        let decl = strip_visibility(line);
        if let Some(rest) = decl.strip_prefix("type ") {
            if let Some((name, rhs)) = rest.split_once('=') {
                let mut rhs = rhs.to_string();
                let mut j = i;
                while !rhs.contains(';') && j + 1 < lines.len() {
                    j += 1;
                    rhs += lines[j];
                }
                scan.types
                    .entry(leading_ident(name))
                    .or_default()
                    .push(TypeDef {
                        kind: Kind::Alias,
                        body: rhs,
                        attributes: String::new(),
                    });
            }
        }

        // `use path::B as A;` or an `B as A,` line of a grouped use.
        let is_use = decl.starts_with("use ");
        let is_group_item =
            line.ends_with(',') && line.split_whitespace().count() == 3 && line.contains(" as ");
        if (is_use || is_group_item) && line.contains(" as ") {
            let trimmed = line.trim_end_matches([';', ',']);
            if let Some((left, right)) = trimmed.split_once(" as ") {
                let (original, alias) = (trailing_ident(left), leading_ident(right));
                if !original.is_empty() && !alias.is_empty() && alias != "_" {
                    scan.types.entry(alias).or_default().push(TypeDef {
                        kind: Kind::Alias,
                        body: original,
                        attributes: String::new(),
                    });
                }
            }
        }

        if !line.starts_with("#[derive(") {
            i += 1;
            continue;
        }
        // The derive (possibly over several lines), then other attributes and docs.
        let mut derive = String::new();
        while i < lines.len() {
            derive += lines[i];
            i += 1;
            if derive.contains(")]") {
                break;
            }
        }
        let mut attributes = String::new();
        while i < lines.len() {
            let l = lines[i].trim();
            if l.starts_with("#[") {
                attributes += l;
            } else if !(l.starts_with("//") || l.is_empty()) {
                break;
            }
            i += 1;
        }
        let Some(&declaration) = lines.get(i) else {
            break;
        };
        let decl = strip_visibility(declaration.trim());
        let (kind, rest) = if let Some(r) = decl.strip_prefix("enum ") {
            (Kind::Enum, r)
        } else if let Some(r) = decl.strip_prefix("struct ") {
            (Kind::Struct, r)
        } else {
            continue;
        };
        if !derive.contains("Serialize") {
            continue;
        }
        let name: String = rest.chars().take_while(|c| is_ident(*c)).collect();
        let from_here = lines[i..].join("\n");
        let after_name = &from_here[from_here.find(&name).unwrap() + name.len()..];
        // A unit struct ends at `;` before any bracket.
        let body = match (after_name.find(';'), after_name.find(['{', '('])) {
            (Some(semi), Some(open)) if semi < open => String::new(),
            (Some(_), None) => String::new(),
            _ => bracketed(after_name)
                .map(|(body, _)| body.to_string())
                .unwrap_or_default(),
        };
        let body: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        scan.types.entry(name).or_default().push(TypeDef {
            kind,
            body,
            attributes,
        });
    }
}

/// The scan of every crate's `src/` in the workspace.
fn scan_workspace() -> Scan {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    let mut scan = Scan::default();
    for file in files {
        scan_text(&std::fs::read_to_string(&file).unwrap(), &mut scan);
    }
    scan
}

/// The names of the persisted types (aliases included), found from `roots` by following every
/// type name that appears in a field or variant. Refuses what the scan cannot see through: a
/// hand-written `impl Serialize` on a reached type, an enum with a non-default tagging, a type
/// serialized through another (`into`, `remote`) or by a custom function (`with`,
/// `serialize_with`).
fn reachable_types(scan: &Scan, roots: &[&str]) -> Result<BTreeSet<String>, String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = roots.iter().map(|r| r.to_string()).collect();
    for root in &queue {
        if !scan.types.contains_key(root) {
            return Err(format!("persisted root `{root}` not found"));
        }
    }
    while let Some(name) = queue.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        if scan.hand_written.contains(&name) && !HAND_WRITTEN_SERIALIZE.contains(&name.as_str()) {
            return Err(format!(
                "`{name}` is reachable from the persisted types and has a hand-written \
                 `impl Serialize`, so the guard cannot read its shape from a derive. Derive it, \
                 or add it to HAND_WRITTEN_SERIALIZE with a populated fixture and a note on how \
                 its shape is guarded."
            ));
        }
        for def in scan.types.get(&name).into_iter().flatten() {
            let hidden = [
                ("into =", "is serialized as another type (`into`)"),
                ("remote =", "is a `remote` derive"),
                ("serialize_with", "uses `serialize_with`"),
                ("with =", "uses `with`"),
            ];
            let tagging = [
                ("untagged", "is `untagged`"),
                ("tag =", "uses an internal or adjacent `tag`"),
                ("content =", "uses an adjacent `content`"),
            ];
            let refuse = |what: &str| {
                Err(format!(
                    "`{name}` is reachable from the persisted types and {what}, which the \
                     guard does not model. Keep the persisted shape plain (derived, externally \
                     tagged), or extend the guard for it."
                ))
            };
            for (needle, what) in hidden {
                let body = def.body.replace("deserialize_with", "");
                if def.attributes.contains(needle) || body.contains(needle) {
                    return refuse(what);
                }
            }
            if def.kind == Kind::Enum {
                for (needle, what) in tagging {
                    if def.attributes.contains(needle) {
                        return refuse(what);
                    }
                }
                if def.attributes.contains("rename_all") {
                    return refuse("uses `rename_all`");
                }
            }
            for token in def.body.split(|c: char| !is_ident(c)) {
                if (scan.types.contains_key(token) || scan.hand_written.contains(token))
                    && !seen.contains(token)
                {
                    queue.push(token.to_string());
                }
            }
        }
    }
    Ok(seen)
}

/// The variants of an enum body.
#[derive(Default, Debug)]
struct Variants {
    /// Serialized names (serde `rename` honoured).
    names: BTreeSet<String>,
    /// Names old files may still hold (`#[serde(alias)]`).
    aliases: BTreeSet<String>,
    /// The names of the variants that carry a payload and are serialized.
    data: BTreeSet<String>,
}

fn parse_variants(body: &str) -> Variants {
    let body: String = body
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut out = Variants::default();
    let chars: Vec<char> = body.chars().collect();
    let (mut i, mut depth, mut expect) = (0, 0i32, true);
    let mut attribute = String::new();
    while i < chars.len() {
        let c = chars[i];
        if depth == 0 && c == '#' {
            // An attribute: up to its closing bracket.
            let mut j = i;
            let mut d = 0;
            while j < chars.len() {
                match chars[j] {
                    '[' => d += 1,
                    ']' => {
                        d -= 1;
                        if d == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            attribute += &chars[i..=j.min(chars.len() - 1)].iter().collect::<String>();
            i = j + 1;
            continue;
        }
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => expect = true,
            c if depth == 0 && expect && (c.is_ascii_alphabetic() || c == '_') => {
                let mut j = i;
                while j < chars.len() && is_ident(chars[j]) {
                    j += 1;
                }
                let mut name: String = chars[i..j].iter().collect();
                if let Some(at) = attribute.find("alias = \"") {
                    let rest = &attribute[at + "alias = \"".len()..];
                    out.aliases
                        .insert(rest.chars().take_while(|c| *c != '"').collect());
                }
                if let Some(at) = attribute.find("rename = \"") {
                    let rest = &attribute[at + "rename = \"".len()..];
                    name = rest.chars().take_while(|c| *c != '"').collect();
                }
                let has_payload = chars[j..]
                    .iter()
                    .find(|c| !c.is_whitespace())
                    .is_some_and(|c| matches!(c, '(' | '{'));
                if has_payload && !attribute.contains("skip") {
                    out.data.insert(name.clone());
                }
                out.names.insert(name);
                attribute.clear();
                expect = false;
                i = j;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// The enums among `reachable`, with their variants (every definition of a name is merged).
fn enums_of(scan: &Scan, reachable: &BTreeSet<String>) -> BTreeMap<String, Variants> {
    let mut out: BTreeMap<String, Variants> = BTreeMap::new();
    for name in reachable {
        for def in scan.types[name].iter().filter(|d| d.kind == Kind::Enum) {
            let parsed = parse_variants(&def.body);
            let entry = out.entry(name.clone()).or_default();
            entry.names.extend(parsed.names);
            entry.aliases.extend(parsed.aliases);
            entry.data.extend(parsed.data);
        }
    }
    out
}

/// Every key (at any depth) that appears in `values` — an externally tagged data variant shows up
/// as a key named after the variant.
fn all_keys(values: &[Value]) -> BTreeSet<String> {
    fn walk(value: &Value, out: &mut BTreeSet<String>) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    out.insert(key.clone());
                    walk(child, out);
                }
            }
            Value::Array(items) => items.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    values.iter().for_each(|v| walk(v, &mut out));
    out
}

/// `Enum::Variant` for each data variant of `enums` that no populated fixture holds.
fn data_variants_not_populated(
    enums: &BTreeMap<String, Variants>,
    populated: &BTreeSet<String>,
) -> Vec<String> {
    enums
        .iter()
        .flat_map(|(name, variants)| variants.data.iter().map(move |v| (name, v)))
        .filter(|(_, variant)| !populated.contains(*variant))
        .map(|(name, variant)| format!("{name}::{variant}"))
        .collect()
}

fn read_map(file: &str) -> serde_json::Map<String, Value> {
    match std::fs::read_to_string(golden_dir().join(file)) {
        Ok(text) => serde_json::from_str(&text).unwrap(),
        Err(_) => serde_json::Map::new(),
    }
}

/// `enum-variants.json`: values serialized by e6505f1's own derives, as variant names.
fn old_manifest() -> BTreeMap<String, BTreeSet<String>> {
    read_map("enum-variants.json")
        .iter()
        .filter(|(k, _)| !k.starts_with('_'))
        .map(|(name, values)| {
            let variants = values.as_array().unwrap().iter().map(|v| match v {
                Value::String(s) => s.clone(),
                Value::Object(map) => map.keys().next().unwrap().clone(),
                other => panic!("unexpected recorded variant {other}"),
            });
            (name.clone(), variants.collect())
        })
        .collect()
}

/// `enum-variants-current.json`: names read from the sources when an enum newer than e6505f1 was
/// first recorded.
fn current_manifest() -> BTreeMap<String, BTreeSet<String>> {
    read_map("enum-variants-current.json")
        .iter()
        .filter(|(k, _)| !k.starts_with('_'))
        .map(|(name, values)| {
            let names = values
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string());
            (name.clone(), names.collect())
        })
        .collect()
}

const ROOTS: [&str; 4] = [
    "ProjectState",
    "PersistedState",
    "RunHistory",
    "ChangeEntry",
];

/// Every enum reachable from the persisted types is in the variant manifests, and every recorded
/// variant still exists (a rename or removal needs a migration: keep the old name as a serde
/// alias, then bless).
#[test]
fn test_issue_118_every_persisted_enum_is_recorded_and_keeps_its_variants() {
    let scan = scan_workspace();
    let reachable = reachable_types(&scan, &ROOTS).unwrap_or_else(|e| panic!("{e}"));
    let enums = enums_of(&scan, &reachable);
    let enums: BTreeMap<&String, BTreeSet<String>> = enums
        .iter()
        .map(|(name, v)| (name, v.names.union(&v.aliases).cloned().collect()))
        .collect();
    for known in ["MeshStage", "FailureCause", "ThemeChoice", "ZoneShape"] {
        assert!(
            enums.keys().any(|k| k.as_str() == known),
            "the scan did not find the persisted enum `{known}`: {:?}",
            enums.keys().collect::<Vec<_>>()
        );
    }

    if blessing() {
        let old = old_manifest();
        let mut out = read_map("enum-variants-current.json");
        out.entry("_source".to_string()).or_insert(Value::String(
            "variant names read from the sources of each enum reachable from the persisted \
             types, recorded when the enum was first seen; recorded variants are never removed \
             (enums that e6505f1 already serialized are in enum-variants.json instead)"
                .to_string(),
        ));
        for (name, variants) in &enums {
            if old.contains_key(*name) {
                continue;
            }
            let list = out
                .entry((*name).clone())
                .or_insert_with(|| Value::Array(vec![]))
                .as_array_mut()
                .unwrap();
            let known: BTreeSet<String> = list
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            for variant in variants.difference(&known) {
                list.push(Value::String(variant.clone()));
            }
        }
        let text = serde_json::to_string_pretty(&Value::Object(out)).unwrap();
        std::fs::write(golden_dir().join("enum-variants-current.json"), text).unwrap();
        return;
    }

    let mut recorded = old_manifest();
    for (name, variants) in current_manifest() {
        recorded.entry(name).or_default().extend(variants);
    }
    for (name, variants) in &enums {
        let Some(known) = recorded.get(*name) else {
            panic!(
                "enum `{name}` is reachable from the persisted types but is in no variant \
                 manifest. Give old files a way to keep reading it, then record it with \
                 ORION_BLESS_SCHEMA=1 cargo test."
            );
        };
        for variant in known {
            assert!(
                variants.contains(variant),
                "enum `{name}`: the recorded variant `{variant}` no longer exists (renamed or \
                 removed). Old project files hold it: keep the old name readable with \
                 `#[serde(alias = \"{variant}\")]` or migrate it, then update the manifest."
            );
        }
    }
    // Every recorded enum still exists in the persisted types.
    for name in recorded.keys() {
        assert!(
            reachable.contains(name),
            "the recorded enum `{name}` is no longer reachable from the persisted types"
        );
    }
}

/// #187: every variant that carries a payload, of every enum reachable from the persisted types,
/// is in a populated fixture — so its payload fields are in the key tree, with their kinds.
#[test]
fn test_issue_187_every_data_variant_of_every_persisted_enum_is_populated() {
    let scan = scan_workspace();
    let reachable = reachable_types(&scan, &ROOTS).unwrap_or_else(|e| panic!("{e}"));
    let enums = enums_of(&scan, &reachable);
    assert!(
        enums.values().any(|v| !v.data.is_empty()),
        "the scan found no data variants at all"
    );
    let populated = all_keys(&all_fixture_values());
    let missing = data_variants_not_populated(&enums, &populated);
    assert!(
        missing.is_empty(),
        "these persisted enum variants carry a payload but no populated fixture holds them, so \
         their fields are not in the key snapshot: {missing:?}. Add a fixture that sets each \
         (see `variant_states` in crates/app/src/schema_guard_tests.rs)."
    );
}

/// #187: the fixtures are fully populated — no leaf is `null` everywhere and no array is empty
/// everywhere — so every field the snapshot lists has a recorded kind.
#[test]
fn test_issue_187_no_persisted_leaf_is_left_unpopulated() {
    for (name, values) in fixtures() {
        let tree = key_tree(&values);
        let unset: Vec<_> = tree
            .iter()
            .filter(|(_, kinds)| kinds.len() == 1 && kinds.contains("null"))
            .map(|(path, _)| path.clone())
            .collect();
        assert!(
            unset.is_empty(),
            "the {name} fixture leaves these `Option`s as None, so their type is not in the \
             snapshot: {unset:?}"
        );
        let empty: Vec<_> = tree
            .iter()
            .filter(|(path, kinds)| {
                kinds.contains("array") && !tree.contains_key(&format!("{path}[]"))
            })
            .map(|(path, _)| path.clone())
            .collect();
        assert!(
            empty.is_empty(),
            "the {name} fixture leaves these arrays empty, so their element type is not in the \
             snapshot: {empty:?}"
        );
    }
}

// ---- mutation proofs: the guard bites ------------------------------------------------------------

/// Applies `change` to every value in the tree for which it returns true (a key rename, a leaf
/// replaced), returning how many it touched.
fn mutate(value: &mut Value, change: &mut dyn FnMut(&mut Value) -> bool) -> usize {
    let mut touched = usize::from(change(value));
    match value {
        Value::Object(map) => {
            for child in map.values_mut() {
                touched += mutate(child, change);
            }
        }
        Value::Array(items) => {
            for child in items {
                touched += mutate(child, change);
            }
        }
        _ => {}
    }
    touched
}

fn recorded(name: &str) -> String {
    std::fs::read_to_string(golden_dir().join("schema").join(format!("{name}.keys.txt"))).unwrap()
}

fn project_state_values() -> Vec<Value> {
    fixtures()
        .into_iter()
        .find(|(name, _)| *name == "ProjectState")
        .unwrap()
        .1
}

/// The unmutated fixtures pass — so the failures below are the mutation's doing.
#[test]
fn test_issue_187_mutation_baseline_passes() {
    compare_key_tree(
        "ProjectState",
        &recorded("ProjectState"),
        &key_tree(&project_state_values()),
    )
    .unwrap();
}

/// Renaming a field inside an enum's data variant (here `FailureCause::DistributionUnreachable`'s
/// `distribution`) fails the guard, naming the path.
#[test]
fn test_issue_187_a_renamed_payload_field_in_an_enum_variant_fails() {
    let mut values = project_state_values();
    let mut touched = 0;
    for value in &mut values {
        touched += mutate(value, &mut |v| {
            let Value::Object(map) = v else { return false };
            let Some(inner) = map.remove("distribution") else {
                return false;
            };
            map.insert("distro".to_string(), inner);
            true
        });
    }
    assert!(touched > 0, "no `distribution` field to mutate");
    let message = compare_key_tree(
        "ProjectState",
        &recorded("ProjectState"),
        &key_tree(&values),
    )
    .unwrap_err();
    assert!(
        message.contains(
            "REMOVED `mesh.last_outcome.failure_cause.DistributionUnreachable.distribution`"
        ) && message
            .contains("ADDED   `mesh.last_outcome.failure_cause.DistributionUnreachable.distro`"),
        "{message}"
    );
}

/// A field whose type changes (here a float becoming a string, and an integer becoming a float)
/// fails the guard with the kinds before and after.
#[test]
fn test_issue_187_a_changed_field_type_fails() {
    let mut values = project_state_values();
    let mut touched = 0;
    for value in &mut values {
        touched += mutate(value, &mut |v| {
            let Value::Object(map) = v else { return false };
            let mut hit = false;
            if let Some(field) = map.get_mut("percent") {
                *field = Value::String("91.5".to_string());
                hit = true;
            }
            if let Some(field) = map.get_mut("faces") {
                *field = serde_json::json!(120.5);
                hit = true;
            }
            hit
        });
    }
    assert!(touched > 0, "no `percent`/`faces` field to mutate");
    let message = compare_key_tree(
        "ProjectState",
        &recorded("ProjectState"),
        &key_tree(&values),
    )
    .unwrap_err();
    assert!(
        message.contains(
            "CHANGED `mesh.last_outcome.layer_coverage[].percent`: was float, now string"
        ) && message
            .contains("CHANGED `mesh.last_outcome.layer_coverage[].faces`: was integer, now float"),
        "{message}"
    );
    assert!(message.contains("type changed"), "{message}");
}

/// Dropping a data variant from the fixtures is caught by the coverage check.
#[test]
fn test_issue_187_an_unpopulated_data_variant_is_named() {
    let scan = scan_workspace();
    let reachable = reachable_types(&scan, &ROOTS).unwrap();
    let enums = enums_of(&scan, &reachable);
    let mut populated = all_keys(&all_fixture_values());
    assert!(data_variants_not_populated(&enums, &populated).is_empty());
    populated.remove("CouldNotStart");
    assert_eq!(
        data_variants_not_populated(&enums, &populated),
        vec!["FailureCause::CouldNotStart".to_string()]
    );
}

#[test]
fn test_issue_118_variant_parser_reads_renames_aliases_and_data_variants() {
    let body = r#"
        /// docs
        A,
        #[serde(rename = "b2")]
        B(String),
        #[serde(alias = "olde")]
        C { x: Vec<(u8, u8)>, y: u8 },
        D = 4,
        #[serde(skip)]
        E(u8),
    "#;
    let variants = parse_variants(body);
    assert_eq!(
        variants.names.into_iter().collect::<Vec<_>>(),
        ["A", "C", "D", "E", "b2"].map(str::to_string)
    );
    assert_eq!(
        variants.aliases.into_iter().collect::<Vec<_>>(),
        ["olde".to_string()]
    );
    assert_eq!(
        variants.data.into_iter().collect::<Vec<_>>(),
        ["C", "b2"].map(str::to_string)
    );
}

// ---- the scanner on sources it cannot read, on synthetic text ------------------------------------

fn scan_of(text: &str) -> Scan {
    let mut scan = Scan::default();
    scan_text(text, &mut scan);
    scan
}

#[test]
fn test_issue_187_a_hand_written_serialize_on_a_reached_type_is_refused() {
    let scan = scan_of(
        r#"
#[derive(Serialize)]
pub struct Root {
    pub inner: Hand,
}
pub struct Hand(u8);
impl serde::Serialize for Hand {
    fn serialize<S>(&self, s: S) -> Result<S::Ok, S::Error> { todo!() }
}
"#,
    );
    let err = reachable_types(&scan, &["Root"]).unwrap_err();
    assert!(
        err.contains("`Hand`") && err.contains("hand-written"),
        "{err}"
    );
    // The same type unreferenced from the roots is not a problem.
    let unreached = scan_of(
        "#[derive(Serialize)]\npub struct Root { pub n: u8 }\nimpl Serialize for Hand {}\n",
    );
    assert!(reachable_types(&unreached, &["Root"]).is_ok());
}

#[test]
fn test_issue_187_enums_reached_through_a_type_alias_or_a_use_rename_are_found() {
    let scan = scan_of(
        r#"
use other::Mode as RenamedMode;

type Shape = Inner;

#[derive(Serialize)]
pub struct Root {
    pub a: Shape,
    pub b: Vec<RenamedMode>,
}

#[derive(Serialize)]
pub enum Inner {
    Unit,
    Data { size: f64 },
}

#[derive(Serialize)]
pub enum Mode {
    Fast(u8),
}
"#,
    );
    let reachable = reachable_types(&scan, &["Root"]).unwrap();
    for name in ["Shape", "Inner", "RenamedMode", "Mode"] {
        assert!(
            reachable.contains(name),
            "{name} not reached: {reachable:?}"
        );
    }
    let enums = enums_of(&scan, &reachable);
    assert_eq!(
        enums["Inner"].data.iter().collect::<Vec<_>>(),
        ["Data"],
        "{enums:?}"
    );
    assert_eq!(enums["Mode"].data.iter().collect::<Vec<_>>(), ["Fast"]);
}

#[test]
fn test_issue_187_tagging_and_custom_serialization_are_refused() {
    for (attribute, field, needle) in [
        ("#[serde(tag = \"type\")]", "", "internal or adjacent"),
        ("#[serde(untagged)]", "", "untagged"),
        ("#[serde(rename_all = \"snake_case\")]", "", "rename_all"),
        ("", "#[serde(with = \"mine\")] pub x: u8,", "uses `with`"),
        (
            "",
            "#[serde(serialize_with = \"mine\")] pub x: u8,",
            "serialize_with",
        ),
        ("#[serde(into = \"Other\")]", "", "another type"),
    ] {
        let text = format!(
            "#[derive(Serialize)]\npub struct Root {{ pub e: E }}\n#[derive(Serialize)]\n{attribute}\npub enum E {{ A {{ {field} }} }}\n"
        );
        let scan = scan_of(&text);
        let err = reachable_types(&scan, &["Root"])
            .expect_err(&format!("{attribute}{field} should be refused"));
        assert!(err.contains(needle), "{attribute}{field}: {err}");
    }
}
