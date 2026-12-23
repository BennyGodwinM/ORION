//! Issue #118: golden project files saved by earlier formats must keep opening on the current
//! code, with every field intact. The files under `tests/golden/` are real output of the app's own
//! serializers at the named commits (see `tests/golden/README.md`) — never edited by hand. A new
//! field without `#[serde(default)]`, a field that changes shape, or a renamed enum variant
//! breaks one of these loads, and so fails here.

use app::project::Units;
use app::project_state::{HistoryFiles, ProjectState, Screens, ScreensMut};
use app::screens::case_setup_wizard::CaseSetupWizard;
use app::screens::geometry_workspace::GeometryWorkspace;
use app::screens::mesh_workspace::MeshWorkspace;
use app::screens::run_monitoring::RunMonitoring;
use case_writer::wizard_state::{PatchRole, SolverFamily};
use meshing::runner::{FailureCause, MeshStage};
use run_control::history::{RunHistory, RunSource, RunStatusRecord};
use std::path::PathBuf;

fn golden_dir(commit: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(commit)
}

/// Loads `<name>.stokesfoam.json` (the project file name before the ORION rename) exactly as
/// the app opens a project file.
fn load_project(commit: &str, name: &str) -> ProjectState {
    let path = golden_dir(commit).join(format!("{name}.stokesfoam.json"));
    let (state, _saved_at) = project_store::autosave::load_stamped::<ProjectState>(&path)
        .unwrap_or_else(|e| panic!("golden project {commit}/{name} no longer loads: {e}"));
    state
        .validate()
        .unwrap_or_else(|e| panic!("golden project {commit}/{name} no longer validates: {e}"));
    state
}

/// Applies `state` to fresh screens (what opening a project does) and returns them.
fn open(
    state: &ProjectState,
) -> (
    GeometryWorkspace,
    MeshWorkspace,
    CaseSetupWizard,
    RunMonitoring,
) {
    let mut geometry = GeometryWorkspace::default();
    let mut mesh = MeshWorkspace::default();
    let mut case_setup = CaseSetupWizard::default();
    let mut run = RunMonitoring::default();
    state.apply(ScreensMut {
        geometry: &mut geometry,
        mesh: &mut mesh,
        case_setup: &mut case_setup,
        run: &mut run,
    });
    // Capturing what was applied must not panic either (save after open).
    let _ = ProjectState::capture(Screens {
        geometry: &geometry,
        mesh: &mesh,
        case_setup: &case_setup,
        run: &run,
    });
    (geometry, mesh, case_setup, run)
}

/// e6505f1 (2026-11-18, epic l44GpCB wrapup): geometry, a mesh run with checks, case setup and run
/// settings — every field the file holds comes back.
#[test]
fn test_issue_118_e6505f1_project_loads_with_every_field_intact() {
    let state = load_project("e6505f1", "Wing Study");

    let project = state.project.as_ref().expect("the project");
    assert_eq!(project.name, "Wing Study");
    assert_eq!(project.units, Units::Meters);

    let g = &state.geometry;
    let mesh = g.imported_mesh.as_ref().expect("the imported mesh");
    assert_eq!(
        mesh.vertices,
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
    );
    assert_eq!(mesh.triangles, [[0, 1, 2]]);
    assert_eq!(g.imported_file_name.as_deref(), Some("wing.stl"));
    assert_eq!(g.watertight_loop_count, 2);
    let repair = g.repair_report.expect("the repair report");
    assert_eq!(repair.loops_fixed, 2);
    assert_eq!(repair.volume_before, 1.0);
    assert_eq!(repair.volume_after, 1.001);
    assert_eq!(repair.remaining_open_loops, 0);
    assert_eq!(g.patches.patches.len(), 1);
    assert_eq!(g.patches.patches[0].name, "inlet");
    assert_eq!(g.patches.patches[0].face_indices, [0]);
    assert_eq!(g.domain.upstream_chords, 10.0);
    assert_eq!(g.domain.downstream_chords, 20.0);
    assert_eq!(g.refinement_boxes.len(), 1);
    assert_eq!(g.refinement_boxes[0].center, [0.5, 0.5, 0.0]);
    assert_eq!(g.refinement_boxes[0].half_extents, [0.5, 0.5, 0.1]);
    assert_eq!(g.material_point, [0.25, 0.5, 0.0]);
    assert!(
        g.wrap_report.is_none(),
        "no wrap in a file from before wraps"
    );

    let m = &state.mesh;
    let outcome = m.last_outcome.as_ref().expect("the mesh run");
    assert_eq!(outcome.stage_failed, None);
    assert_eq!(outcome.failure_cause, None);
    assert!(
        outcome
            .log_text
            .starts_with("=== blockMesh ===\n=== decomposePar ===\n=== snappyHexMesh ===\n"),
        "the real stub run's log"
    );
    assert!(outcome.log_text.contains("=== checkMesh ===\n"));
    assert!(!outcome.cancelled);
    assert!(outcome.layer_coverage.is_empty());
    // The five checks the run parsed from checkMesh, with every per-check field.
    let checks: Vec<_> = outcome
        .checks
        .iter()
        .map(|c| {
            (
                c.name.as_str(),
                c.value,
                c.value_text.as_str(),
                c.limit.as_str(),
            )
        })
        .collect();
    assert_eq!(
        checks,
        [
            ("Non-orthogonality", 0.0, "0", "max 70"),
            ("Skewness", 1.2e-16, "1.2e-16", "max 4"),
            ("Aspect ratio", 1.0, "1", "max 1000"),
            ("Min volume", 1.0, "1", "> 0"),
            ("Volume ratio", 1.0, "1", "min 0.01"),
        ]
    );
    for check in &outcome.checks {
        assert!(check.passed, "{}", check.name);
        assert!(check.failed_cells.is_empty(), "{}", check.name);
        assert_eq!(check.failed_cells_problem, None, "{}", check.name);
    }
    assert!(!m.override_recorded);
    // The file predates the resolution fields: only the old single level pair is there.
    assert_eq!(m.mesh_settings.legacy_levels(), Some((2, 4)));
    assert_eq!(m.mesh_settings.base_cell_size, None);
    assert!(m.mesh_settings.surface_levels.is_empty());
    // MSH-04: a project saved before the polyhedral switch existed loads with it off.
    assert!(!m.mesh_settings.polyhedral);
    // MSH-26: and with no rotating zone.
    assert!(m.mesh_settings.rotor_zone.is_none());
    assert_eq!(m.material_point, [0.25, 0.5, 0.0]);
    assert_eq!(m.num_cores, Some(3));
    assert_eq!(m.disk_stamp, None);

    let c = &state.case_setup;
    assert_eq!(
        c.wizard.solver_family,
        Some(SolverFamily::SteadyIncompressibleRans)
    );
    assert_eq!(c.wizard.patch_roles.len(), 1);
    assert_eq!(c.wizard.patch_roles[0].patch_name, "inlet");
    assert_eq!(
        c.wizard.patch_roles[0].mesh_patch_type.as_deref(),
        Some("wall")
    );
    assert_eq!(c.wizard.patch_roles[0].role, Some(PatchRole::Inlet));
    assert_eq!(c.wizard.inlet_velocity_text, "25");
    assert_eq!(c.wizard.turbulence_intensity_text, "1");
    assert_eq!(c.wizard.turbulence_length_scale_text, "0.07");
    assert_eq!(c.wizard.kinematic_viscosity_text, "1.5e-5");
    assert_eq!(
        c.wizard.schemes.turbulence_model,
        case_writer::wizard_state::TurbulenceModel::KEpsilon
    );
    assert_eq!(c.wizard.schemes.div_scheme, "Gauss upwind");
    assert_eq!(c.wizard.schemes.grad_scheme, "Gauss linear");
    assert_eq!(c.wizard.schemes.laplacian_scheme, "Gauss linear corrected");
    assert_eq!(c.step_index, 2);
    assert!(!c.solved);
    assert_eq!(c.chord_m, Some(1.0));
    assert_eq!(c.written_stamp, None);
    assert_eq!(state.run.num_cores, Some(5));
    assert_eq!(
        state.history_files,
        Some(HistoryFiles::for_project("Wing Study"))
    );

    // Opening it puts the same values on the screens.
    let (geometry, mesh_screen, case_setup, _run) = open(&state);
    assert_eq!(geometry.imported_file_name.as_deref(), Some("wing.stl"));
    assert_eq!(
        geometry.project.as_ref().map(|p| p.units),
        Some(Units::Meters)
    );
    assert_eq!(mesh_screen.cores.value, Some(3));
    assert_eq!(
        case_setup.wizard.solver_family,
        Some(SolverFamily::SteadyIncompressibleRans)
    );
}

/// The same project after a real stub-backend run whose snappyHexMesh exited with an error: the
/// failed stage and its cause load as written.
#[test]
fn test_issue_118_e6505f1_failed_mesh_run_keeps_its_stage_and_cause() {
    let state = load_project("e6505f1", "Failed Mesh");
    let outcome = state.mesh.last_outcome.as_ref().expect("the mesh run");
    assert_eq!(outcome.stage_failed, Some(MeshStage::SnappyHexMesh));
    assert_eq!(outcome.failure_cause, Some(FailureCause::ExitedWithError));
    assert!(outcome.log_text.ends_with("on 1 processes\n"));
    assert!(outcome.checks.is_empty());
    assert!(!outcome.cancelled);
    let _ = open(&state);
}

/// A real run on a distribution that could not be reached: the failure cause with data.
#[test]
fn test_issue_118_e6505f1_unreachable_distribution_keeps_its_cause_data() {
    let state = load_project("e6505f1", "Unreachable Mesh");
    let outcome = state.mesh.last_outcome.as_ref().expect("the mesh run");
    assert_eq!(outcome.stage_failed, Some(MeshStage::BlockMesh));
    assert_eq!(
        outcome.failure_cause,
        Some(FailureCause::DistributionUnreachable {
            distribution: "Ubuntu".to_string()
        })
    );
    let _ = open(&state);
}

/// The run history (`<name>.runs.json`) and change history (`<name>.history.jsonl`) saved with
/// that project: every run with its status, source, log path and lock; every change entry.
#[test]
fn test_issue_118_e6505f1_run_and_change_history_load_intact() {
    let dir = golden_dir("e6505f1");
    let runs = RunHistory::load(&dir.join("Wing Study.runs.json")).expect("the run history");
    assert_eq!(runs.records.len(), 3);
    let r = &runs.records;
    assert_eq!(r[0].id, "run-1");
    assert_eq!(r[0].status, RunStatusRecord::Converged);
    assert_eq!(r[0].source, RunSource::Interactive);
    assert_eq!(r[0].log_path, Some(PathBuf::from("case/run-1.log")));
    assert!(r[0].locked);
    assert_eq!(r[1].status, RunStatusRecord::Failed);
    assert_eq!(r[1].source, RunSource::Headless("sweep.toml".to_string()));
    assert!(!r[1].locked);
    assert_eq!(r[2].status, RunStatusRecord::Stopped);
    assert_eq!(r[2].log_path, None);
    assert_eq!(r[0].started_at, "2026-11-17T09:14:00Z");
    for record in r {
        assert_eq!(record.case_dir, None, "defaulted");
        assert_eq!(record.final_iteration, None, "defaulted");
    }

    let log = change_history::ChangeLog::load(&dir, "Wing Study").expect("the change history");
    assert_eq!(log.len(), 2);
    // Every entry, every field (the optional ones were unset when written).
    for (entry, kind, description) in [
        (
            &log.entries()[0],
            "mesh_quality_override",
            "Accepted skewness 2 over limit",
        ),
        (&log.entries()[1], "case_setup", "Solver family set"),
    ] {
        assert_eq!(entry.timestamp, "2026-11-17T09:00:00Z");
        assert_eq!(entry.kind, kind);
        assert_eq!(entry.description, description);
        assert_eq!(entry.justification, None);
        assert_eq!(entry.field, None);
        assert_eq!(entry.old_value, None);
        assert_eq!(entry.new_value, None);
        assert_eq!(entry.patch_created, None);
        assert_eq!(entry.patch_referenced, None);
        assert_eq!(entry.suppresses, None);
        assert_eq!(entry.resolves, None);
        assert_eq!(entry.restores, None);
    }
}

/// Every variant of every persisted enum the golden files were written with still deserializes
/// (a renamed or removed variant needs a migration first).
#[test]
fn test_issue_118_every_recorded_enum_variant_still_deserializes() {
    let manifest: serde_json::Map<String, serde_json::Value> = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/enum-variants.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut checked = 0;
    macro_rules! check {
        ($name:literal, $ty:ty) => {{
            let variants = manifest[$name].as_array().expect($name);
            assert!(!variants.is_empty(), "{} has recorded variants", $name);
            for v in variants {
                if let Err(e) = serde_json::from_value::<$ty>(v.clone()) {
                    panic!(
                        "{}: the recorded variant {v} no longer deserializes ({e}); a renamed or \
                         removed variant needs a migration",
                        $name
                    );
                }
                checked += 1;
            }
        }};
    }
    check!("MeshStage", MeshStage);
    check!("FailureCause", FailureCause);
    check!("SolverFamily", SolverFamily);
    check!("PatchRole", PatchRole);
    check!(
        "TurbulenceModel",
        case_writer::wizard_state::TurbulenceModel
    );
    check!("Units", Units);
    check!("RunStatusRecord", RunStatusRecord);
    check!("RunSource", RunSource);
    // Every enum named in the manifest has a check above.
    let named = manifest.keys().filter(|k| !k.starts_with('_')).count();
    assert_eq!(named, 8, "a recorded enum has no check in this test");
    assert!(checked >= 25);
}

/// 7c0afdb (2026-11-17, the first project-state format): a bare (unstamped) project file with
/// geometry and a mesh run, and none of what came later — no `layer_coverage`, no
/// `failure_cause`, no case setup, no run settings, no resolution settings, no histories. Every
/// later field must default, and what the file holds comes back.
#[test]
fn test_issue_118_7c0afdb_first_format_project_loads_with_every_field_intact() {
    let state = load_project("7c0afdb", "Wing Study");
    assert_eq!(state.project.as_ref().unwrap().name, "Wing Study");
    assert_eq!(state.project.as_ref().unwrap().units, Units::Meters);
    let g = &state.geometry;
    assert_eq!(g.imported_mesh.as_ref().unwrap().triangles, [[0, 1, 2]]);
    assert_eq!(g.imported_file_name.as_deref(), Some("wing.stl"));
    assert_eq!(g.watertight_loop_count, 2);
    assert_eq!(g.repair_report.unwrap().volume_after, 1.001);
    assert_eq!(g.patches.patches[0].name, "inlet");
    assert_eq!(g.domain.upstream_chords, 10.0);
    assert_eq!(g.domain.downstream_chords, 20.0);
    assert_eq!(g.refinement_boxes.len(), 1);
    assert_eq!(g.material_point, [0.0, 0.0, 0.0], "defaulted");
    let outcome = state.mesh.last_outcome.as_ref().unwrap();
    assert_eq!(outcome.stage_failed, None);
    assert_eq!(outcome.failure_cause, None, "defaulted");
    assert!(
        outcome.layer_coverage.is_empty(),
        "defaulted: the file has no layer_coverage"
    );
    assert_eq!(outcome.checks.len(), 1);
    assert_eq!(outcome.checks[0].name, "Skewness");
    assert_eq!(outcome.checks[0].limit, "4");
    assert_eq!(outcome.checks[0].value_text, "", "defaulted");
    assert!(outcome.checks[0].passed);
    assert!(outcome.checks[0].failed_cells.is_empty(), "defaulted");
    assert_eq!(outcome.checks[0].failed_cells_problem, None, "defaulted");
    assert_eq!(outcome.checks[0].advisory, None, "defaulted");
    assert!(!outcome.checks[0].overridable_blocked, "defaulted");
    assert_eq!(outcome.checks[0].problem, None, "defaulted");
    assert_eq!(outcome.snappy_processes, None, "defaulted");
    assert!(!state.mesh.override_recorded);
    assert_eq!(state.mesh.num_cores, None);
    assert_eq!(state.case_setup.wizard.solver_family, None);
    assert_eq!(state.case_setup.step_index, 0);
    assert_eq!(state.run.num_cores, None);
    assert_eq!(state.history_files, None);
    let _ = open(&state);
}

/// Every leaf of `old` (by JSON path) that is missing from `new` or has another value there.
fn lost_values(
    old: &serde_json::Value,
    new: &serde_json::Value,
    path: &str,
    out: &mut Vec<String>,
) {
    match (old, new) {
        (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
            for (key, value) in a {
                let at = format!("{path}.{key}");
                match b.get(key) {
                    Some(other) => lost_values(value, other, &at, out),
                    None if value.is_null() => {}
                    None => out.push(format!("{at} is gone")),
                }
            }
        }
        (serde_json::Value::Array(a), serde_json::Value::Array(b)) if a.len() == b.len() => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                lost_values(x, y, &format!("{path}[{i}]"), out);
            }
        }
        (serde_json::Value::Number(a), serde_json::Value::Number(b)) => {
            // An `f32` field is written through `serde_json::Value`, which widens it to `f64`:
            // "0.1" comes back as 0.10000000149011612, the exact value of 0.1_f32. That is the
            // same stored value, so it counts as kept; any other change is a loss.
            let (x, y) = (a.as_f64(), b.as_f64());
            let same_f32 = matches!((x, y), (Some(x), Some(y)) if f64::from(x as f32) == y);
            if x != y && !same_f32 {
                out.push(format!("{path}: {a} became {b}"));
            }
        }
        (a, b) if a == b => {}
        (a, b) => out.push(format!("{path}: {a} became {b}")),
    }
}

/// ARC-08.2: a project file written by format version N (here 0, every golden project file)
/// opens in version N+1 (the current build), is saved by it, and opens again with no data
/// lost: every value of the old file's state is in the new file, unchanged, and the new file
/// says it is the current format version.
#[test]
fn test_arc_08_version_n_files_open_and_save_in_n_plus_1_with_no_data_loss() {
    let current = project_store::format_backup::CURRENT_FORMAT_VERSION;
    let scratch = std::env::temp_dir().join(format!("orion-arc08-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let mut checked = 0;
    for (commit, name) in [
        ("7c0afdb", "Wing Study"),
        ("e6505f1", "Wing Study"),
        ("e6505f1", "Failed Mesh"),
        ("e6505f1", "Unreachable Mesh"),
    ] {
        let old_path = golden_dir(commit).join(format!("{name}.stokesfoam.json"));
        let old_version = project_store::format_backup::file_format_version(&old_path).unwrap();
        assert!(
            old_version < current,
            "{commit}/{name} is version {old_version}"
        );
        let old: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&old_path).unwrap()).unwrap();
        let old_state = old.get("state").unwrap_or(&old).clone();

        // Open (what the app does), then save with this build's writer.
        let state = load_project(commit, name);
        let (geometry, mesh, case_setup, run) = open(&state);
        let saved = ProjectState::capture(Screens {
            geometry: &geometry,
            mesh: &mesh,
            case_setup: &case_setup,
            run: &run,
        });
        let new_path = scratch.join(format!("{commit}-{name}.orion.json"));
        project_store::autosave::save_stamped(&new_path, &saved, 1).unwrap();
        assert_eq!(
            project_store::format_backup::file_format_version(&new_path).unwrap(),
            current
        );

        let new: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&new_path).unwrap()).unwrap();
        let mut lost = Vec::new();
        lost_values(&old_state, &new["state"], "state", &mut lost);
        assert!(lost.is_empty(), "{commit}/{name} lost data: {lost:#?}");

        // And the saved file opens again to the same state.
        let (again, _) = project_store::autosave::load_stamped::<ProjectState>(&new_path).unwrap();
        assert_eq!(again, saved, "{commit}/{name}");
        checked += 1;
    }
    assert_eq!(checked, 4);
    let _ = std::fs::remove_dir_all(&scratch);
}

/// ARC-08.1: the published format specification (`docs/project-file-format.md`) names the
/// current format version and every key of the project state (the recorded key tree).
#[test]
fn test_arc_08_the_published_format_spec_names_the_version_and_every_key() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let spec = std::fs::read_to_string(root.join("docs/project-file-format.md"))
        .expect("the format specification is in docs/");
    let version = project_store::format_backup::CURRENT_FORMAT_VERSION;
    assert!(
        spec.contains(&format!("The current format version is **{version}**")),
        "the spec does not state format version {version}"
    );
    let keys = std::fs::read_to_string(golden_dir("schema").join("ProjectState.keys.txt")).unwrap();
    let missing: Vec<&str> = keys
        .lines()
        .filter_map(|l| l.split(':').next())
        .map(str::trim)
        .filter(|p| !p.is_empty() && !spec.contains(p))
        .collect();
    assert!(
        missing.is_empty(),
        "keys missing from the spec: {missing:?}"
    );
}
