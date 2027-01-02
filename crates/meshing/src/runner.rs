//! Drives `blockMesh`, then `decomposePar` → `snappyHexMesh -parallel` → `reconstructParMesh`,
//! then `checkMesh` in sequence over the `Backend` trait (one core: `snappyHexMesh` serially,
//! with no decompose or reconstruct — issue #80), reporting progress and the failing
//! stage, and honoring cancellation. TOR-02-yyvFKQN / TOR-02-eWkXWt8 / TOR-02-8ZWRzWX /
//! TOR-02-beIdTso / TOR-02-u3UOhXx.
//!
//! The case folder is passed to every program as its WSL2 path (`/mnt/<drive>/...`, see
//! `wsl2_bridge::windows_to_wsl_path`), always as its own argument — never inside a shell
//! string. The OpenFOAM environment itself is loaded by the backend (`Wsl2Bridge`).

use crate::layer_coverage::{self, LayerCoverage};
use crate::poly_topology::{self, PolyTopology};
use crate::quality_parser::{self, QualityCheck};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use wsl2_bridge::{Backend, BackendError, OpenFoamInstallation, OpenFoamVersion};

/// Issue #101: how long a cancelled mesher gets to end after SIGTERM before it is killed with
/// everything it started (`Backend::force_stop`), and how long that kill is awaited.
pub const STOP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
pub const FORCE_STOP_GRACE: std::time::Duration =
    std::time::Duration::from_secs(wsl2_bridge::KILL_CONFIRM_LIMIT.as_secs() + 2);

/// Issue #101 review: SIGKILLs the mesher's process tree; an error is reported with its next
/// action (never "ended"), and the caller's grace period then takes the unconfirmed path.
fn force_stop_logged(backend: &mut (impl Backend + ?Sized), log_text: &mut String) -> bool {
    match backend.force_stop() {
        Ok(()) => true,
        Err(e) => {
            log_text.push_str(&ui_text::tr!(
                "meshing.runner.orion_the_mesher_could_not_be",
                describe = e.describe()
            ));
            false
        }
    }
}

/// Issue #101: asks the running program to stop and waits until it has really ended (the
/// bridge's wrapper `exec`s it, so `try_wait` reports the program, `mpirun` ranks included), so
/// the caller never returns — and the next run never starts — while the mesher is still
/// writing the case. One that has not ended within `timeout` is killed; a note in `log_text`
/// says so, and if even that is not confirmed within `grace` the note says it may still run.
fn stop_and_wait(
    backend: &mut (impl Backend + ?Sized),
    log_text: &mut String,
    timeout: std::time::Duration,
    grace: std::time::Duration,
    kill_now: &AtomicBool,
) -> bool {
    let began = std::time::Instant::now();
    let mut killed_at = None;
    if backend.cancel().is_err() {
        force_stop_logged(backend, log_text);
        killed_at = Some(std::time::Instant::now());
    }
    loop {
        for line in backend.poll_output() {
            log_text.push_str(&line);
            log_text.push('\n');
        }
        if backend.try_wait().is_some() {
            return true;
        }
        match killed_at {
            // UX Baseline (anything over 10 s can be cancelled): "Kill now" on S-02.
            None if kill_now.load(Ordering::Relaxed) => {
                let sent = force_stop_logged(backend, log_text);
                killed_at = Some(std::time::Instant::now());
                if sent {
                    log_text.push_str(ui_text::tr!("meshing.runner.orion_kill_now_the_mesher_was"));
                }
            }
            None if began.elapsed() >= timeout => {
                let sent = force_stop_logged(backend, log_text);
                killed_at = Some(std::time::Instant::now());
                if sent {
                    log_text.push_str(&ui_text::tr!(
                        "meshing.runner.orion_the_mesher_did_not_stop",
                        as_secs = timeout.as_secs()
                    ));
                }
            }
            Some(at) if at.elapsed() >= grace => {
                log_text.push_str(ui_text::tr!(
                    "meshing.runner.orion_the_mesher_could_not_be_2"
                ));
                return false;
            }
            _ => std::thread::sleep(POLL_INTERVAL),
        }
    }
}

/// How often a running stage is polled for output, exit, and cancellation. Cancel is honored
/// within one interval of the flag being set (TOR-02-eWkXWt8 allows 3 seconds).
pub const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(20);

/// The program that reconstructs the meshed case in each version (issue #55, seen on the real
/// backend). In OpenFOAM 11, `reconstructParMesh` only prints that it "has been superseded and
/// replaced by the more general reconstructPar" and exits 0 without reconstructing anything. So
/// `constant/polyMesh` kept the blockMesh background, and checkMesh checked a mesh without the
/// body. OpenFOAM 11 runs `reconstructPar -constant`, which reconstructs the mesh there; ESI
/// v2406's `reconstructParMesh -constant` does the work itself.
pub fn reconstruct_program(version: OpenFoamVersion) -> &'static str {
    match version {
        OpenFoamVersion::V2406 => "reconstructParMesh",
        OpenFoamVersion::V11 => "reconstructPar",
    }
}

/// Removes the previous run's mesh output from `case_dir`: `constant/polyMesh` and every
/// `processor<N>` directory. Seen on real v2406 (issue #55 work): `snappyHexMesh -overwrite`
/// leaves `cellLevel`/`pointLevel` in `constant/polyMesh`, and blockMesh does not remove them.
/// The next run's snappyHexMesh then aborts with "Number of cells in mesh … does not equal size
/// of cellLevel", so every re-mesh failed. Only these generated directories under the case
/// folder are touched; the dicts and `constant/triSurface` written by `write_case` stay.
///
/// Deliberate: this also deletes a parallel solve's results that were never reconstructed
/// (time directories inside `processor<N>`). Re-meshing replaces the mesh those results were
/// computed on, so they cannot be continued or post-processed on the new mesh; the app already
/// marks the case unsolved when it re-meshes (Run stays locked until Case Setup's Solve runs
/// again). Reconstructed results in the case's own time directories are not touched. The
/// fixed shared case folder this runs in is issue #51.
pub fn clear_previous_mesh(case_dir: &Path) -> std::io::Result<()> {
    let poly_mesh = case_dir.join("constant").join("polyMesh");
    if poly_mesh.is_dir() {
        std::fs::remove_dir_all(&poly_mesh)?;
    }
    if let Ok(entries) = std::fs::read_dir(case_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let is_processor = name
                .strip_prefix("processor")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            if is_processor && entry.path().is_dir() {
                std::fs::remove_dir_all(entry.path())?;
            }
        }
    }
    // MSH-35: an earlier mesh's ParaView file would no longer match the mesh.
    let vtk = case_dir.join(crate::vtk_mesh::VTK_FOLDER);
    if vtk.is_dir() {
        std::fs::remove_dir_all(&vtk)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MeshStage {
    BlockMesh,
    /// TOR-02-beIdTso: splits the case into `processor0..processor(n-1)` ahead of the parallel
    /// `snappyHexMesh` run.
    DecomposePar,
    SnappyHexMesh,
    /// TOR-02-beIdTso: merges the parallel run's per-processor mesh back into one mesh at the
    /// case root, before `checkMesh` runs against it.
    ReconstructParMesh,
    /// MSH-04: converts the finished mesh to polyhedral cells, before `checkMesh` checks it.
    PolyDualMesh,
    /// MSH-26: makes the rotor's cell zone from `system/topoSetDict`, before `checkMesh`.
    TopoSet,
    /// MSH-28: turns each rotating zone's face zone into its pair of `cyclicAMI` patches
    /// (`system/createBafflesDict`), on the finished mesh, before `checkMesh`.
    CreateBaffles,
    /// MSH-28: splits the points the two sides of each AMI interface share
    /// (`mergeOrSplitBaffles -split`), so the rotating cells do not drag the stationary cells
    /// beside them when the zone turns (seen on real v2406: without it the mesh at a quarter
    /// turn is inside out).
    SplitBaffles,
    /// A multi-region case (`constant/regionProperties`, e.g. a conjugate heat transfer case):
    /// splits the finished mesh into one mesh per cell zone (`splitMeshRegions -cellZones
    /// -overwrite`), before `checkMesh`.
    SplitMeshRegions,
    /// MSH-05: converts an imported Gmsh mesh (`constant/imported.msh`) to OpenFOAM's.
    GmshToFoam,
    /// MSH-05: converts an imported Fluent mesh (`constant/imported.msh`) to OpenFOAM's.
    FluentMeshToFoam,
    CheckMesh,
    /// MSH-35: writes the checked mesh as VTK (`VTK/<case>_0/internal.vtu` and the boundary)
    /// for ParaView, polyhedral cells kept whole, so it has the mesh's cell count.
    FoamToVtk,
}

impl MeshStage {
    pub fn program(&self) -> &'static str {
        match self {
            MeshStage::BlockMesh => "blockMesh",
            MeshStage::DecomposePar => "decomposePar",
            MeshStage::SnappyHexMesh => "snappyHexMesh",
            MeshStage::ReconstructParMesh => "reconstructParMesh",
            MeshStage::PolyDualMesh => "polyDualMesh",
            MeshStage::TopoSet => "topoSet",
            MeshStage::CreateBaffles => "createBaffles",
            MeshStage::SplitBaffles => "mergeOrSplitBaffles",
            MeshStage::SplitMeshRegions => "splitMeshRegions",
            MeshStage::GmshToFoam => "gmshToFoam",
            MeshStage::FluentMeshToFoam => "fluentMeshToFoam",
            MeshStage::CheckMesh => "checkMesh",
            MeshStage::FoamToVtk => "foamToVTK",
        }
    }
}

/// Why a run stopped at `MeshRunOutcome::stage_failed` — kept so the screen can name the real
/// cause and the next action instead of always saying the program "exited with an error".
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FailureCause {
    /// The stage's program ran and exited non-zero (see the log).
    ExitedWithError,
    /// Epic 5VCJdAl / issue #48: the chosen OpenFOAM installation's environment file is gone
    /// (`wsl2_bridge::OPENFOAM_ENV_MISSING_EXIT_CODE`).
    OpenFoamMissing,
    /// The environment loaded but the stage's program is not in it — an incomplete
    /// installation (`wsl2_bridge::OPENFOAM_PROGRAM_MISSING_EXIT_CODE`).
    ProgramMissing,
    /// The stage's program could not be started because the WSL2 distribution was not found.
    DistributionUnreachable { distribution: String },
    /// The stage's program could not be started for another reason (the backend's message).
    CouldNotStart(String),
    /// The run could not be set up (case path not reachable from WSL2, a dict not writable):
    /// a full problem-and-next-action sentence.
    Setup(String),
    /// `checkMesh` ran, but its quality report could not be read (see
    /// `quality_parser::QualityParseError`).
    QualityReportUnreadable(String),
}

/// TOR-02-8ZWRzWX: the log, sliced to start at `stage`'s own `=== <program> ===` marker — so
/// opening this (rather than the full combined log) really does open the log *at* the failing
/// stage, not just somewhere in a file that happens to mention it. Falls back to the whole text
/// if the marker isn't found (should not happen for a stage that actually ran).
pub fn log_from_stage(log_text: &str, stage: MeshStage) -> &str {
    let marker = format!("=== {} ===", stage.program());
    log_text
        .find(&marker)
        .map(|i| &log_text[i..])
        .unwrap_or(log_text)
}

/// Only `stage`'s own part of the combined log: from its `=== <program> ===` marker up to the
/// next stage's marker. Empty when the stage never ran.
pub fn stage_log(log_text: &str, stage: MeshStage) -> &str {
    let marker = format!("=== {} ===", stage.program());
    let Some(start) = log_text.find(&marker) else {
        return "";
    };
    let rest = &log_text[start + marker.len()..];
    let end = rest.find("\n=== ").map(|i| i + 1).unwrap_or(rest.len());
    &log_text[start..start + marker.len() + end]
}

/// TOR-02-beIdTso: the `nProcs` snappyHexMesh's own banner printed, if it ran.
fn snappy_processes(log_text: &str) -> Option<u32> {
    layer_coverage::parse_nprocs(stage_log(log_text, MeshStage::SnappyHexMesh))
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MeshRunOutcome {
    /// `None` on success (every stage exited 0 and the quality report was read). `Some(stage)`
    /// names the first stage that failed; later stages never run.
    pub stage_failed: Option<MeshStage>,
    /// Why `stage_failed` is set. `None` alongside a `Some` stage (an outcome saved before this
    /// field existed) means `FailureCause::ExitedWithError`.
    #[serde(default)]
    pub failure_cause: Option<FailureCause>,
    /// Combined output from every stage that ran, with a marker line before each stage so a
    /// viewer can scroll to the failing one.
    pub log_text: String,
    /// Parsed from `checkMesh`'s output, with each failed check's `failed_cells` read from the
    /// set checkMesh wrote for it — empty if `checkMesh` never ran or its report was unreadable.
    pub checks: Vec<QualityCheck>,
    /// TOR-02-u3UOhXx: parsed from the layer-addition log — empty if layer addition never ran or
    /// produced no named rows. An outcome saved before this field existed (pre-#24 projects)
    /// reads as "no coverage rows" rather than failing to load.
    #[serde(default)]
    pub layer_coverage: Vec<LayerCoverage>,
    /// TOR-02-beIdTso: the process count snappyHexMesh's own banner reported (`nProcs : N`) —
    /// read from its log, not assumed from the count it was asked to run on.
    #[serde(default)]
    pub snappy_processes: Option<u32>,
    pub cancelled: bool,
}

impl MeshRunOutcome {
    /// MSH-14: the share of wall faces that got layers, read from this run's snappyHexMesh log
    /// (its last `Extruding N out of M faces (P%)` line). `None` if layer addition never ran.
    pub fn wall_face_coverage(&self) -> Option<layer_coverage::WallFaceCoverage> {
        layer_coverage::parse_wall_face_coverage(stage_log(
            &self.log_text,
            MeshStage::SnappyHexMesh,
        ))
    }

    fn failed(
        stage: MeshStage,
        cause: FailureCause,
        log_text: String,
        checks: Vec<QualityCheck>,
    ) -> Self {
        let layer_coverage = layer_coverage::parse_layer_addition_log(stage_log(
            &log_text,
            MeshStage::SnappyHexMesh,
        ));
        let snappy_processes = snappy_processes(&log_text);
        Self {
            stage_failed: Some(stage),
            failure_cause: Some(cause),
            log_text,
            checks,
            layer_coverage,
            snappy_processes,
            cancelled: false,
        }
    }

    /// The failure cause, treating an outcome saved before `failure_cause` existed as
    /// `ExitedWithError`. `None` when the run succeeded.
    pub fn cause(&self) -> Option<FailureCause> {
        self.stage_failed?;
        Some(
            self.failure_cause
                .clone()
                .unwrap_or(FailureCause::ExitedWithError),
        )
    }

    /// The mesh quality gate (TOR-02-O3QQncJ / TOR-02-hE7TqDN), shared by the Mesh Workspace and
    /// headless runs: every stage ran, checkMesh's report was read, and every check passed.
    pub fn passes_quality_gate(&self) -> bool {
        self.stage_failed.is_none()
            && !self.checks.is_empty()
            && self.checks.iter().all(|c| c.passed)
    }

    /// The first check that failed the gate, if one did.
    pub fn first_failed_check(&self) -> Option<&QualityCheck> {
        self.checks.iter().find(|c| !c.passed)
    }
}

/// Reads each failed check's cells from the set `checkMesh` wrote for it. A set that can't be
/// read is recorded on the check (`failed_cells_problem`) and in the log — never silently
/// treated as "no failed cells".
fn attach_failed_cells(case_dir: &Path, checks: &mut [QualityCheck], log_text: &mut String) {
    if checks.iter().all(|c| c.passed) {
        return;
    }
    let topology = PolyTopology::load(case_dir);
    for check in checks.iter_mut().filter(|c| !c.passed) {
        if quality_parser::set_for_check(&check.name).is_none() {
            continue;
        }
        let result = topology
            .as_ref()
            .map_err(|e| e.clone())
            .and_then(|t| poly_topology::failed_cells_for_check(case_dir, t, check));
        match result {
            Ok(cells) => check.failed_cells = cells,
            Err(e) => {
                log_text.push_str(&ui_text::tr!(
                    "meshing.runner.orion_could_not_read_the_failed",
                    check = check.name,
                    e = e
                ));
                check.failed_cells_problem = Some(e);
            }
        }
    }
}

/// MSH-03.2: `checkMesh` flags every face with skewness above 4, but snappyHexMesh is told
/// (`maxInternalSkewness 4`, `maxBoundarySkewness 20`) to accept a boundary face up to 20, and
/// the OpenFOAM motorBike tutorial's own v2406 mesh has 14 such faces. A Skewness row that
/// failed only because of boundary faces, none above `BOUNDARY_SKEWNESS_LIMIT`, therefore
/// passes, with the two limits in its Limit column. A failing set that holds an internal face,
/// or one that cannot be read, leaves the row failed.
fn accept_boundary_skewness(case_dir: &Path, checks: &mut [QualityCheck]) {
    let Some(check) = checks
        .iter_mut()
        .find(|c| c.name == quality_parser::SKEWNESS && !c.passed)
    else {
        return;
    };
    if check.value > quality_parser::BOUNDARY_SKEWNESS_LIMIT {
        return;
    }
    let Ok(topology) = PolyTopology::load(case_dir) else {
        return;
    };
    if poly_topology::failed_faces_all_boundary(case_dir, &topology, check) == Ok(true) {
        check.passed = true;
        check.limit = quality_parser::SKEWNESS_SPLIT_LIMIT_TEXT.to_string();
        check.failed_cells.clear();
        check.failed_cells_problem = None;
    }
}

/// Runs `blockMesh`, then (TOR-02-beIdTso) `decomposePar` → `snappyHexMesh -parallel` on
/// `num_cores` processes → `reconstructParMesh`, then `checkMesh -allGeometry`, in `case_dir`, in
/// sequence, polling `backend` until each exits before starting the next. Checks `cancelled`
/// between polls so a long-running stage is stopped promptly (TOR-02-eWkXWt8) rather than only
/// at stage boundaries. A `num_cores` of 1 runs serially instead (issue #80): blockMesh →
/// `snappyHexMesh -overwrite` → checkMesh, with no decomposePar, mpirun, `-parallel` or
/// reconstruct, because real v2406 aborts a one-process `mpirun … -parallel` run.
/// (MSH-31: checkMesh runs after every mesh generation.)
pub fn run_mesh_sequence(
    backend: &mut (impl Backend + ?Sized),
    installation: &OpenFoamInstallation,
    case_dir: &Path,
    num_cores: u32,
    cancelled: &AtomicBool,
) -> MeshRunOutcome {
    run_mesh_sequence_with_progress(
        backend,
        installation,
        case_dir,
        num_cores,
        cancelled,
        &|_| {},
    )
}

/// `run_mesh_sequence`, calling `on_stage` as each stage starts — what drives the Mesh
/// Workspace's "Running <program>" progress text (TOR-02-yyvFKQN).
pub fn run_mesh_sequence_with_progress(
    backend: &mut (impl Backend + ?Sized),
    installation: &OpenFoamInstallation,
    case_dir: &Path,
    num_cores: u32,
    cancelled: &AtomicBool,
    on_stage: &dyn Fn(MeshStage),
) -> MeshRunOutcome {
    run_mesh_sequence_with_kill(
        backend,
        installation,
        case_dir,
        num_cores,
        cancelled,
        &AtomicBool::new(false),
        on_stage,
    )
}

/// `run_mesh_sequence_with_progress` plus a `kill_now` flag (issue #101 review, UX Baseline: an
/// operation over 10 s can be cancelled): once `cancelled` is set the mesher is asked to stop and
/// waited for, which can take up to `STOP_TIMEOUT`; setting `kill_now` meanwhile ends it and
/// everything it started at once (`Backend::force_stop`).
pub fn run_mesh_sequence_with_kill(
    backend: &mut (impl Backend + ?Sized),
    installation: &OpenFoamInstallation,
    case_dir: &Path,
    num_cores: u32,
    cancelled: &AtomicBool,
    kill_now: &AtomicBool,
    on_stage: &dyn Fn(MeshStage),
) -> MeshRunOutcome {
    run_sequence(
        backend,
        installation,
        case_dir,
        num_cores,
        SequenceMode::Full,
        MeshRunOptions::default(),
        cancelled,
        kill_now,
        on_stage,
    )
}

/// MSH-04: `polyDualMesh`'s feature angle, degrees: edges whose faces meet more sharply stay
/// as edges of the dual (polyhedral) mesh. 80 is the value OpenFOAM's own examples use.
/// (MSH-01: the polyhedral mesh type.)
pub const POLY_DUAL_FEATURE_ANGLE_DEG: u32 = 80;

/// Optional stages of a full mesh run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeshRunOptions {
    /// MSH-04: run `polyDualMesh` on the finished mesh before `checkMesh`.
    pub polyhedral: bool,
    /// MSH-26: run `topoSet` on the finished mesh (from `system/topoSetDict`, which the caller
    /// has written: `RotorZone::write_files`) to make the rotor's cell zone.
    pub topo_set: bool,
    /// MSH-28: run `createBaffles -overwrite` on the finished mesh (from
    /// `system/createBafflesDict`, which the caller has written: `ami::write_files`) to make
    /// the rotating zones' AMI patches.
    pub create_baffles: bool,
    /// MSH-35: run `foamToVTK` on the checked mesh, after `checkMesh`.
    pub export_vtk: bool,
}

/// `run_mesh_sequence_with_kill` with optional stages (MSH-04: `polyDualMesh`).
#[allow(clippy::too_many_arguments)]
pub fn run_mesh_sequence_with_options(
    backend: &mut (impl Backend + ?Sized),
    installation: &OpenFoamInstallation,
    case_dir: &Path,
    num_cores: u32,
    options: MeshRunOptions,
    cancelled: &AtomicBool,
    kill_now: &AtomicBool,
    on_stage: &dyn Fn(MeshStage),
) -> MeshRunOutcome {
    run_sequence(
        backend,
        installation,
        case_dir,
        num_cores,
        SequenceMode::Full,
        options,
        cancelled,
        kill_now,
        on_stage,
    )
}

/// RUN-02: checks the mesh already in `constant/polyMesh` without meshing again —
/// `checkMesh -allGeometry` alone, with the same quality report (and failed-cell sets) a mesh
/// run ends with. Nothing is cleared, decomposed or rewritten. A case with no mesh fails at the
/// checkMesh stage with a named setup problem.
pub fn run_check_only_sequence(
    backend: &mut (impl Backend + ?Sized),
    installation: &OpenFoamInstallation,
    case_dir: &Path,
    cancelled: &AtomicBool,
    kill_now: &AtomicBool,
    on_stage: &dyn Fn(MeshStage),
) -> MeshRunOutcome {
    if !case_dir.join("constant/polyMesh/faces").is_file() {
        return MeshRunOutcome::failed(
            MeshStage::CheckMesh,
            FailureCause::Setup(
                ui_text::tr!("meshing.runner.the_mesh_could_not_be_checked").to_string(),
            ),
            String::new(),
            Vec::new(),
        );
    }
    run_sequence(
        backend,
        installation,
        case_dir,
        1,
        SequenceMode::CheckOnly,
        MeshRunOptions::default(),
        cancelled,
        kill_now,
        on_stage,
    )
}

/// Which stages `run_sequence` runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SequenceMode {
    /// blockMesh, (decompose), snappyHexMesh, (reconstruct), checkMesh.
    Full,
    /// Issue #94: blockMesh, checkMesh.
    BlockMeshOnly,
    /// RUN-02: checkMesh on the existing mesh.
    CheckOnly,
    /// MSH-05: convert `constant/imported.msh`, then checkMesh.
    Import(MeshImportFormat),
}

/// MSH-05: where an imported mesh file is copied in the case before it is converted.
pub const IMPORTED_MESH_FILE: &str = "imported.msh";

/// MSH-05: the external mesh formats ORION imports, each with its OpenFOAM converter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshImportFormat {
    /// Gmsh `.msh` (`$MeshFormat` header), converted by `gmshToFoam`.
    Gmsh,
    /// Fluent/ANSYS `.msh` (Scheme-style `(` sections), converted by `fluentMeshToFoam`.
    Fluent,
}

impl MeshImportFormat {
    /// The format of a mesh file from its first bytes: Gmsh files start with `$MeshFormat`,
    /// Fluent mesh files with a `(` section. Both use `.msh`, so the extension cannot tell.
    pub fn detect(head: &[u8]) -> Result<Self, String> {
        let text = String::from_utf8_lossy(&head[..head.len().min(256)]);
        let start = text.trim_start();
        if start.starts_with("$MeshFormat") {
            Ok(MeshImportFormat::Gmsh)
        } else if start.starts_with('(') {
            Ok(MeshImportFormat::Fluent)
        } else {
            Err(ui_text::tr!("meshing.runner.the_file_is_not_a_gmsh").to_string())
        }
    }

    fn stage(self) -> MeshStage {
        match self {
            MeshImportFormat::Gmsh => MeshStage::GmshToFoam,
            MeshImportFormat::Fluent => MeshStage::FluentMeshToFoam,
        }
    }
}

/// MSH-05: imports an external mesh into `case_dir`: copies `mesh_file` to
/// `constant/imported.msh` (replacing the case's mesh), converts it with the converter its
/// format needs, then `checkMesh -allGeometry`, with the same quality report as a mesh run.
/// A file that cannot be read, or is not a Gmsh or Fluent mesh, fails before anything runs.
#[allow(clippy::too_many_arguments)]
pub fn run_import_sequence(
    backend: &mut (impl Backend + ?Sized),
    installation: &OpenFoamInstallation,
    case_dir: &Path,
    mesh_file: &Path,
    cancelled: &AtomicBool,
    kill_now: &AtomicBool,
    on_stage: &dyn Fn(MeshStage),
) -> MeshRunOutcome {
    let fail = |why: String| {
        MeshRunOutcome::failed(
            MeshStage::GmshToFoam,
            FailureCause::Setup(why),
            String::new(),
            Vec::new(),
        )
    };
    let format = match std::fs::read(mesh_file) {
        Ok(bytes) => match MeshImportFormat::detect(&bytes) {
            Ok(f) => f,
            Err(why) => {
                return fail(ui_text::tr!(
                    "meshing.runner.the_mesh_could_not_be_imported",
                    why = why
                ))
            }
        },
        Err(e) => {
            return fail(ui_text::tr!(
                "meshing.runner.the_mesh_could_not_be_imported_2",
                kind = e.kind()
            ))
        }
    };
    let target = case_dir.join("constant").join(IMPORTED_MESH_FILE);
    if let Err(e) = std::fs::create_dir_all(case_dir.join("constant"))
        .and_then(|()| std::fs::copy(mesh_file, &target).map(|_| ()))
    {
        return fail(ui_text::tr!(
            "meshing.runner.the_mesh_could_not_be_imported_3",
            kind = e.kind()
        ));
    }
    if let Err(e) = crate::case_writer::write_mesh_system_files_if_missing(case_dir) {
        return fail(ui_text::tr!(
            "meshing.runner.the_mesh_could_not_be_imported_4",
            kind = e.kind()
        ));
    }
    run_sequence(
        backend,
        installation,
        case_dir,
        1,
        SequenceMode::Import(format),
        MeshRunOptions::default(),
        cancelled,
        kill_now,
        on_stage,
    )
}

/// Patch names that are also OpenFOAM constraint patch types.
pub const CONSTRAINT_PATCH_NAMES: [&str; 4] = ["empty", "symmetry", "symmetryPlane", "wedge"];

/// The type a patch gets from its name after an import. A mesh converter (`gmshToFoam`,
/// `fluentMeshToFoam`) writes every patch as `type patch`, so a surface named `symmetry` would
/// be solved as an ordinary boundary and a surface meant as a wall could not take wall
/// functions. Exactly `empty`, `symmetry`, `symmetryPlane` and `wedge` give that type. `wall`,
/// `walls`, and names that start with `wall_` or end with `_wall` or `_walls` give `wall`. Any
/// other name stays `patch`.
pub fn patch_type_from_name(name: &str) -> Option<&'static str> {
    if let Some(t) = CONSTRAINT_PATCH_NAMES.iter().find(|t| **t == name) {
        return Some(t);
    }
    let lower = name.to_ascii_lowercase();
    let is_wall = lower == "wall"
        || lower == "walls"
        || lower.starts_with("wall_")
        || lower.ends_with("_wall")
        || lower.ends_with("_walls");
    is_wall.then_some("wall")
}

/// Rewrites `type` and `physicalType` of the patches in `boundary_text` whose name gives a type
/// ([`patch_type_from_name`]) and that are still `patch`. Returns the new text and the
/// `(name, type)` pairs changed (empty when the text is unchanged).
pub fn constraint_patch_names_applied(boundary_text: &str) -> (String, Vec<(String, String)>) {
    let mut out = String::with_capacity(boundary_text.len());
    let mut changed = Vec::new();
    let mut depth = 0usize;
    let mut name = String::new();
    for line in boundary_text.split_inclusive('\n') {
        let trimmed = line.trim();
        let mut text = line.to_string();
        if depth == 0
            && trimmed.starts_with(|c: char| c.is_ascii_alphabetic())
            && !trimmed.contains(char::is_whitespace)
        {
            name = trimmed.to_string();
        } else if depth == 1 {
            if let Some(patch_type) = patch_type_from_name(&name) {
                let mut words = trimmed.trim_end_matches(';').split_whitespace();
                let key = words.next().unwrap_or("");
                if (key == "type" || key == "physicalType") && words.next() == Some("patch") {
                    let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
                    text = format!("{indent}{key:<15} {patch_type};\n");
                    if key == "type" {
                        changed.push((name.clone(), patch_type.to_string()));
                    }
                }
            }
        }
        for c in trimmed.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        out.push_str(&text);
    }
    (out, changed)
}

/// Applies [`constraint_patch_names_applied`] to the case's `constant/polyMesh/boundary`.
pub fn apply_constraint_patch_names(case_dir: &Path) -> std::io::Result<Vec<(String, String)>> {
    let path = case_dir.join("constant/polyMesh/boundary");
    let text = std::fs::read_to_string(&path)?;
    let (new_text, changed) = constraint_patch_names_applied(&text);
    if !changed.is_empty() {
        std::fs::write(&path, new_text)?;
    }
    Ok(changed)
}

/// Issue #94: meshes a blockMesh-only case (a `system/blockMeshDict` and no
/// `system/snappyHexMeshDict`, such as the pitzDaily tutorial): `blockMesh`, then
/// `checkMesh -allGeometry` — the same quality report the full sequence ends with. Nothing is
/// decomposed, snapped or reconstructed.
pub fn run_block_mesh_sequence(
    backend: &mut (impl Backend + ?Sized),
    installation: &OpenFoamInstallation,
    case_dir: &Path,
    cancelled: &AtomicBool,
) -> MeshRunOutcome {
    run_sequence(
        backend,
        installation,
        case_dir,
        1,
        SequenceMode::BlockMeshOnly,
        // A blockMesh-only case that ships a topoSetDict (an actuator line's cell zone) makes
        // its sets on the mesh before checkMesh checks it.
        MeshRunOptions {
            topo_set: case_dir.join("system/topoSetDict").is_file(),
            ..MeshRunOptions::default()
        },
        cancelled,
        &AtomicBool::new(false),
        &|_| {},
    )
}

/// Whether the case is split into regions (`constant/regionProperties`, as a conjugate heat
/// transfer case has).
pub fn is_multi_region(case_dir: &Path) -> bool {
    case_dir.join("constant/regionProperties").is_file()
}

#[allow(clippy::too_many_arguments)]
fn run_sequence(
    backend: &mut (impl Backend + ?Sized),
    installation: &OpenFoamInstallation,
    case_dir: &Path,
    num_cores: u32,
    mode: SequenceMode,
    options: MeshRunOptions,
    cancelled: &AtomicBool,
    kill_now: &AtomicBool,
    on_stage: &dyn Fn(MeshStage),
) -> MeshRunOutcome {
    // Issue #101 review: a stopped process of this case that could not be confirmed ended may
    // still be writing to it.
    if let Some(reason) = wsl2_bridge::unconfirmed_refusal(case_dir) {
        return MeshRunOutcome::failed(
            MeshStage::BlockMesh,
            FailureCause::Setup(ui_text::tr!(
                "meshing.runner.mesh_generation_could_not_start",
                reason = reason
            )),
            String::new(),
            Vec::new(),
        );
    }
    let distribution = installation.distribution.as_str();
    let num_cores = num_cores.max(1);
    // Issue #80: one core meshes serially. Real v2406 aborts `mpirun -np 1 snappyHexMesh
    // -parallel` in `UPstream::init`, so a core count of 1 skips decomposeParDict,
    // decomposePar, mpirun, `-parallel` and the reconstruct: snappyHexMesh writes the mesh at
    // the case root itself. A blockMesh-only run decomposes nothing either.
    let block_mesh_only = mode == SequenceMode::BlockMeshOnly;
    let check_only = mode == SequenceMode::CheckOnly;
    let import = matches!(mode, SequenceMode::Import(_));
    let serial = num_cores == 1 || block_mesh_only || check_only || import;
    let case_dir_arg = match wsl2_bridge::windows_to_wsl_path(case_dir) {
        Ok(path) => path,
        Err(e) => {
            return MeshRunOutcome::failed(
                MeshStage::BlockMesh,
                FailureCause::Setup(ui_text::tr!(
                    "meshing.runner.mesh_generation_could_not_start_2",
                    e = e
                )),
                String::new(),
                Vec::new(),
            );
        }
    };
    // Nothing decomposes a serial mesh (the parallel solve writes its own decomposeParDict).
    let decompose_dict = if serial {
        Ok(())
    } else {
        case_writer::dict_writer::write_decompose_par_dict(case_dir, num_cores)
    };
    if let Err(e) = decompose_dict {
        return MeshRunOutcome::failed(
            MeshStage::DecomposePar,
            FailureCause::Setup(ui_text::tr!(
                "meshing.runner.mesh_generation_could_not_start_system",
                e = e
            )),
            ui_text::tr!("meshing.runner.could_not_write_decomposepardict", e = e),
            Vec::new(),
        );
    }
    // RUN-02: a check-only run keeps the mesh it checks.
    let cleared = if check_only {
        // PRJ-03: a mesh shared with another case by hard links is made private before any
        // mesh tool can write into it.
        project_store::case_copy::break_mesh_links(case_dir).map(|_| ())
    } else {
        clear_previous_mesh(case_dir)
    };
    if let Err(e) = cleared {
        return MeshRunOutcome::failed(
            MeshStage::BlockMesh,
            FailureCause::Setup(ui_text::tr!(
                "meshing.runner.mesh_generation_could_not_start_the",
                e = e
            )),
            ui_text::tr!("meshing.runner.could_not_clear_the_previous_mesh", e = e),
            Vec::new(),
        );
    }

    let mut log_text = String::new();
    let mut checks = Vec::new();

    let mut stages: Vec<MeshStage> = if let SequenceMode::Import(format) = mode {
        vec![format.stage(), MeshStage::CheckMesh]
    } else if check_only {
        vec![MeshStage::CheckMesh]
    } else if block_mesh_only {
        vec![MeshStage::BlockMesh, MeshStage::CheckMesh]
    } else if serial {
        vec![
            MeshStage::BlockMesh,
            MeshStage::SnappyHexMesh,
            MeshStage::CheckMesh,
        ]
    } else {
        vec![
            MeshStage::BlockMesh,
            MeshStage::DecomposePar,
            MeshStage::SnappyHexMesh,
            MeshStage::ReconstructParMesh,
            MeshStage::CheckMesh,
        ]
    };
    // MSH-04: the dual mesh replaces the finished mesh, and checkMesh then checks it.
    if options.polyhedral && !check_only {
        stages.insert(stages.len() - 1, MeshStage::PolyDualMesh);
    }
    // MSH-26: the rotor's cell zone is made on the mesh that checkMesh then checks.
    if options.topo_set && !check_only {
        stages.insert(stages.len() - 1, MeshStage::TopoSet);
    }

    // A multi-region case is split into its regions once its cell zones exist.
    if is_multi_region(case_dir) && !check_only && !matches!(mode, SequenceMode::Import(_)) {
        stages.insert(stages.len() - 1, MeshStage::SplitMeshRegions);
    }

    // MSH-28: the AMI patches are made on the mesh that checkMesh then checks.
    if options.create_baffles && !check_only {
        stages.insert(stages.len() - 1, MeshStage::CreateBaffles);
        stages.insert(stages.len() - 1, MeshStage::SplitBaffles);
    }
    // MSH-35: the checked mesh is written for ParaView last.
    if options.export_vtk && !check_only {
        stages.push(MeshStage::FoamToVtk);
    }

    for stage in stages {
        on_stage(stage);
        log_text.push_str(&format!("=== {} ===\n", stage.program()));

        let start_result = match stage {
            MeshStage::SnappyHexMesh if serial => {
                log_text.push_str(ui_text::tr!(
                    "meshing.runner.running_snappyhexmesh_serially_on_1_core"
                ));
                backend.start(
                    distribution,
                    "snappyHexMesh",
                    &[
                        "-overwrite".to_string(),
                        "-case".to_string(),
                        case_dir_arg.clone(),
                    ],
                )
            }
            MeshStage::SnappyHexMesh => {
                log_text.push_str(&ui_text::tr!(
                    "meshing.runner.running_snappyhexmesh_in_parallel_on",
                    num_cores = num_cores
                ));
                backend.start(
                    distribution,
                    "mpirun",
                    &[
                        "-np".to_string(),
                        num_cores.to_string(),
                        "snappyHexMesh".to_string(),
                        "-parallel".to_string(),
                        "-overwrite".to_string(),
                        "-case".to_string(),
                        case_dir_arg.clone(),
                    ],
                )
            }
            // `-force`: a re-mesh (Re-mesh, Apply and Re-mesh, a new core count) finds the last
            // run's processor directories, and without it decomposePar refuses with "Case is
            // already decomposed … use the -force option" (seen on real v2406, issue #55 work).
            MeshStage::DecomposePar => backend.start(
                distribution,
                "decomposePar",
                &[
                    "-force".to_string(),
                    "-case".to_string(),
                    case_dir_arg.clone(),
                ],
            ),
            MeshStage::CheckMesh => backend.start(
                distribution,
                "checkMesh",
                &[
                    "-allGeometry".to_string(),
                    "-case".to_string(),
                    case_dir_arg.clone(),
                ],
            ),
            MeshStage::SplitMeshRegions => backend.start(
                distribution,
                "splitMeshRegions",
                &[
                    "-cellZones".to_string(),
                    "-overwrite".to_string(),
                    "-case".to_string(),
                    case_dir_arg.clone(),
                ],
            ),
            MeshStage::SplitBaffles => backend.start(
                distribution,
                "mergeOrSplitBaffles",
                &[
                    "-split".to_string(),
                    "-overwrite".to_string(),
                    "-case".to_string(),
                    case_dir_arg.clone(),
                ],
            ),
            // `-overwrite`: the baffled mesh replaces constant/polyMesh.
            MeshStage::CreateBaffles => backend.start(
                distribution,
                "createBaffles",
                &[
                    "-overwrite".to_string(),
                    "-case".to_string(),
                    case_dir_arg.clone(),
                ],
            ),
            // `-overwrite`: the dual mesh replaces constant/polyMesh instead of being written
            // as a new time folder.
            MeshStage::PolyDualMesh => backend.start(
                distribution,
                "polyDualMesh",
                &[
                    POLY_DUAL_FEATURE_ANGLE_DEG.to_string(),
                    "-overwrite".to_string(),
                    "-case".to_string(),
                    case_dir_arg.clone(),
                ],
            ),
            // The converters read the file named on their command line; it is in the case.
            MeshStage::GmshToFoam | MeshStage::FluentMeshToFoam => backend.start(
                distribution,
                stage.program(),
                &[
                    format!("{case_dir_arg}/constant/{IMPORTED_MESH_FILE}"),
                    "-case".to_string(),
                    case_dir_arg.clone(),
                ],
            ),
            // MSH-35: the mesh alone (`-time constant`, no fields), polyhedra kept whole.
            MeshStage::FoamToVtk => backend.start(
                distribution,
                "foamToVTK",
                &[
                    "-time".to_string(),
                    "constant".to_string(),
                    "-no-fields".to_string(),
                    "-case".to_string(),
                    case_dir_arg.clone(),
                ],
            ),
            MeshStage::ReconstructParMesh => backend.start(
                distribution,
                reconstruct_program(installation.version),
                &[
                    "-constant".to_string(),
                    "-case".to_string(),
                    case_dir_arg.clone(),
                ],
            ),
            _ => backend.start(
                distribution,
                stage.program(),
                &["-case".to_string(), case_dir_arg.clone()],
            ),
        };
        if let Err(e) = start_result {
            let cause = match e {
                BackendError::Unreachable { distribution } => {
                    FailureCause::DistributionUnreachable { distribution }
                }
                BackendError::ProcessError(message) => FailureCause::CouldNotStart(message),
            };
            log_text.push_str(&ui_text::tr!(
                "meshing.runner.orion_could_not_start",
                program = stage.program()
            ));
            return MeshRunOutcome::failed(stage, cause, log_text, checks);
        }

        let exit_code = loop {
            if cancelled.load(Ordering::Relaxed) {
                if !stop_and_wait(
                    backend,
                    &mut log_text,
                    STOP_TIMEOUT,
                    FORCE_STOP_GRACE,
                    kill_now,
                ) {
                    // Issue #101 review: nothing may start in or copy this case until the user
                    // confirms the mesher is gone.
                    if let Err(e) = wsl2_bridge::mark_unconfirmed(case_dir) {
                        log_text.push_str(&ui_text::tr!(
                            "meshing.runner.orion_the_case_folder_could_not",
                            e = e
                        ));
                    }
                }
                let layer_coverage = layer_coverage::parse_layer_addition_log(stage_log(
                    &log_text,
                    MeshStage::SnappyHexMesh,
                ));
                let snappy_processes = snappy_processes(&log_text);
                return MeshRunOutcome {
                    stage_failed: None,
                    failure_cause: None,
                    log_text,
                    checks,
                    layer_coverage,
                    snappy_processes,
                    cancelled: true,
                };
            }
            for line in backend.poll_output() {
                log_text.push_str(&line);
                log_text.push('\n');
            }
            match backend.try_wait() {
                Some(Ok(code)) => break code,
                Some(Err(_)) => break -1,
                None => std::thread::sleep(POLL_INTERVAL),
            }
        };
        for line in backend.poll_output() {
            log_text.push_str(&line);
            log_text.push('\n');
        }

        if exit_code != 0 {
            // Issue #48 point 3: the bridge wrapper's own exit codes name the real cause.
            let cause = match exit_code {
                wsl2_bridge::OPENFOAM_ENV_MISSING_EXIT_CODE => FailureCause::OpenFoamMissing,
                wsl2_bridge::OPENFOAM_PROGRAM_MISSING_EXIT_CODE => FailureCause::ProgramMissing,
                _ => FailureCause::ExitedWithError,
            };
            return MeshRunOutcome::failed(stage, cause, log_text, checks);
        }

        if matches!(stage, MeshStage::GmshToFoam | MeshStage::FluentMeshToFoam) {
            // The converters write every patch as a plain `patch`; a patch the user named after
            // a constraint type needs that type, or the solver cannot use it.
            match apply_constraint_patch_names(case_dir) {
                Ok(changed) => {
                    for (name, patch_type) in changed {
                        log_text.push_str(&ui_text::tr!(
                            "meshing.runner.orion_patch_set_to_type_because",
                            name = name,
                            patch_type = patch_type
                        ));
                    }
                }
                Err(e) => log_text.push_str(&ui_text::tr!(
                    "meshing.runner.orion_the_patch_types_in_constant",
                    e = e
                )),
            }
        }

        if stage == MeshStage::CheckMesh {
            match quality_parser::parse_checkmesh_output(log_from_stage(&log_text, stage)) {
                Ok(parsed) => checks = parsed,
                Err(e) => {
                    return MeshRunOutcome::failed(
                        stage,
                        FailureCause::QualityReportUnreadable(e.to_string()),
                        log_text,
                        Vec::new(),
                    );
                }
            }
            accept_boundary_skewness(case_dir, &mut checks);
            attach_failed_cells(case_dir, &mut checks, &mut log_text);
        }
    }

    let layer_coverage =
        layer_coverage::parse_layer_addition_log(stage_log(&log_text, MeshStage::SnappyHexMesh));
    let snappy_processes = snappy_processes(&log_text);
    MeshRunOutcome {
        stage_failed: None,
        failure_cause: None,
        log_text,
        checks,
        layer_coverage,
        snappy_processes,
        cancelled: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stub_backend::StubBackend;

    fn v2406() -> OpenFoamInstallation {
        OpenFoamInstallation::new(
            "Ubuntu",
            "/usr/lib/openfoam/openfoam2406",
            OpenFoamVersion::V2406,
        )
    }

    fn v11() -> OpenFoamInstallation {
        OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11)
    }

    /// TOR-02-8ZWRzWX: slicing the combined log at a stage's marker drops everything before it
    /// — a real "open at the failing stage", not just a file that happens to contain it
    /// somewhere.
    #[test]
    fn test_log_from_stage_drops_earlier_stages() {
        let log = "=== blockMesh ===\nblockMesh output\n=== snappyHexMesh ===\nerror here\n";
        let sliced = log_from_stage(log, MeshStage::SnappyHexMesh);
        assert_eq!(sliced, "=== snappyHexMesh ===\nerror here\n");
        assert!(!sliced.contains("blockMesh output"));
    }

    fn unique_case_dir(label: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering as O};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, O::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-runner-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    /// TOR-02-yyvFKQN: a successful run progresses through all five stages and ends with no
    /// failed stage.
    #[test]
    fn test_successful_run_has_no_failed_stage() {
        let dir = unique_case_dir("success");
        std::fs::create_dir_all(&dir).unwrap();
        let mut backend = StubBackend::new().with_exit_code(0);
        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 1, &AtomicBool::new(false));
        assert_eq!(outcome.stage_failed, None);
        assert!(!outcome.cancelled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #94: a blockMesh-only case (a blockMeshDict, no snappyHexMeshDict — the pitzDaily
    /// tutorial) is meshed by blockMesh, then checked by `checkMesh -allGeometry`: no
    /// decomposeParDict, decomposePar, snappyHexMesh or reconstruct.
    #[test]
    fn test_block_mesh_sequence_runs_block_mesh_then_check_mesh_only() {
        let dir = unique_case_dir("block-only");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        let mut backend = StubBackend::new().with_exit_code(0);
        let outcome =
            run_block_mesh_sequence(&mut backend, &v2406(), &dir, &AtomicBool::new(false));
        assert_eq!(outcome.stage_failed, None);
        let programs: Vec<&str> = backend
            .programs_started
            .iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(programs, ["blockMesh", "checkMesh"]);
        assert_eq!(backend.programs_started[1].1[0], "-allGeometry");
        assert!(!dir.join("system/decomposeParDict").exists());
        assert!(
            !outcome.log_text.contains("snappyHexMesh"),
            "{}",
            outcome.log_text
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Full-app test: a blockMesh-only case that ships a topoSetDict (the actuator line) makes
    /// its sets, and a multi-region case (regionProperties, the heated plates) is split into
    /// its regions, both before checkMesh. Without them Run started the solver on a mesh with
    /// no cell zone or no region meshes, and it failed.
    #[test]
    fn test_block_mesh_sequence_runs_topo_set_and_split_regions_when_the_case_needs_them() {
        let dir = unique_case_dir("block-extras");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::create_dir_all(dir.join("constant")).unwrap();
        std::fs::write(dir.join("system/topoSetDict"), "actions ();\n").unwrap();
        std::fs::write(
            dir.join("constant/regionProperties"),
            "regions (fluid (f));\n",
        )
        .unwrap();
        let mut backend = StubBackend::new().with_exit_code(0);
        let outcome =
            run_block_mesh_sequence(&mut backend, &v2406(), &dir, &AtomicBool::new(false));
        assert_eq!(outcome.stage_failed, None);
        let programs: Vec<&str> = backend
            .programs_started
            .iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(
            programs,
            ["blockMesh", "topoSet", "splitMeshRegions", "checkMesh"]
        );
        assert_eq!(
            backend.programs_started[2].1[..2],
            ["-cellZones", "-overwrite"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-05: a Gmsh or Fluent file is told apart by its first bytes; anything else is
    /// refused with the fix.
    #[test]
    fn test_msh_05_mesh_format_is_detected_from_the_file_start() {
        assert_eq!(
            MeshImportFormat::detect(b"$MeshFormat\n2.2 0 8\n"),
            Ok(MeshImportFormat::Gmsh)
        );
        assert_eq!(
            MeshImportFormat::detect(b"(0 \"Fluent mesh\")\n(2 3)\n"),
            Ok(MeshImportFormat::Fluent)
        );
        let err = MeshImportFormat::detect(b"solid stl").unwrap_err();
        assert!(err.contains("Export the mesh from Gmsh or Fluent"), "{err}");
    }

    /// MSH-05: a converter writes every patch as `patch`; one named after a constraint type gets
    /// that type, every other patch and every other line stays as written.
    #[test]
    fn test_msh_05_constraint_named_patches_get_their_type_after_import() {
        let boundary = "FoamFile\n{\n    version     2.0;\n    class       polyBoundaryMesh;\n    \
             object      boundary;\n}\n\n3\n(\n    wing_wall\n    {\n        type            patch;\n        \
             physicalType    patch;\n        nFaces          10;\n        startFace       0;\n    }\n    \
             symmetry\n    {\n        type            patch;\n        physicalType    patch;\n        \
             nFaces          4;\n        startFace       10;\n    }\n    front\n    {\n        \
             type            wall;\n        nFaces          2;\n        startFace       14;\n    }\n)\n";
        let (text, changed) = constraint_patch_names_applied(boundary);
        assert_eq!(
            changed,
            vec![
                ("wing_wall".to_string(), "wall".to_string()),
                ("symmetry".to_string(), "symmetry".to_string())
            ]
        );
        assert_eq!(patch_type_from_name("inlet"), None);
        assert_eq!(patch_type_from_name("Walls"), Some("wall"));
        assert_eq!(patch_type_from_name("wallace"), None);
        assert!(text.contains(
            "symmetry\n    {\n        type            symmetry;\n        physicalType    symmetry;"
        ));
        assert!(text.contains("wing_wall\n    {\n        type            wall;"));
        assert!(text.contains("front\n    {\n        type            wall;"));
        assert_eq!(text.lines().count(), boundary.lines().count());
        // Nothing to change: unchanged text, nothing reported.
        let (again, none) = constraint_patch_names_applied(&text);
        assert!(none.is_empty());
        assert_eq!(again, text);
    }

    /// MSH-05: an import copies the file to constant/imported.msh, runs the converter on it
    /// and then checkMesh; an unreadable format runs nothing.
    #[test]
    fn test_msh_05_import_runs_the_converter_then_check_mesh() {
        let dir = unique_case_dir("import");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        let source = dir.with_extension("msh");
        std::fs::write(&source, "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n").unwrap();
        let mut backend = StubBackend::new().with_exit_code(0);
        let no = AtomicBool::new(false);
        let outcome = run_import_sequence(&mut backend, &v2406(), &dir, &source, &no, &no, &|_| {});
        assert_eq!(outcome.stage_failed, None);
        let programs: Vec<&str> = backend
            .programs_started
            .iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(programs, ["gmshToFoam", "checkMesh"]);
        assert!(backend.programs_started[0].1[0].ends_with("/constant/imported.msh"));
        assert!(dir.join("constant/imported.msh").is_file());
        // A fresh case gets the system files the converter needs; existing ones are kept.
        assert!(dir.join("system/controlDict").is_file());
        assert!(dir.join("system/fvSchemes").is_file());
        std::fs::write(dir.join("system/fvSolution"), "mine").unwrap();
        let mut backend = StubBackend::new().with_exit_code(0);
        run_import_sequence(&mut backend, &v2406(), &dir, &source, &no, &no, &|_| {});
        assert_eq!(
            std::fs::read_to_string(dir.join("system/fvSolution")).unwrap(),
            "mine"
        );

        std::fs::write(&source, "solid x\n").unwrap();
        let mut backend = StubBackend::new().with_exit_code(0);
        let outcome = run_import_sequence(&mut backend, &v2406(), &dir, &source, &no, &no, &|_| {});
        assert!(backend.programs_started.is_empty());
        assert!(matches!(
            outcome.failure_cause,
            Some(FailureCause::Setup(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&source);
    }

    /// MSH-04: with the polyhedral option, `polyDualMesh <angle> -overwrite` runs on the
    /// finished mesh, right before `checkMesh`; without it, it never runs.
    #[test]
    fn test_msh_04_polyhedral_option_runs_poly_dual_mesh_before_check_mesh() {
        let dir = unique_case_dir("poly-dual");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        for polyhedral in [true, false] {
            let mut backend = StubBackend::new().with_exit_code(0);
            let outcome = run_mesh_sequence_with_options(
                &mut backend,
                &v2406(),
                &dir,
                1,
                MeshRunOptions {
                    polyhedral,
                    ..Default::default()
                },
                &AtomicBool::new(false),
                &AtomicBool::new(false),
                &|_| {},
            );
            assert_eq!(outcome.stage_failed, None);
            let programs: Vec<&str> = backend
                .programs_started
                .iter()
                .map(|(p, _)| p.as_str())
                .collect();
            if polyhedral {
                assert_eq!(
                    programs,
                    ["blockMesh", "snappyHexMesh", "polyDualMesh", "checkMesh"]
                );
                assert_eq!(backend.programs_started[2].1[..2], ["80", "-overwrite"]);
            } else {
                assert_eq!(programs, ["blockMesh", "snappyHexMesh", "checkMesh"]);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-26: with the rotor option the sequence runs `topoSet` on the finished mesh before
    /// `checkMesh`, and a check-only run never does.
    #[test]
    fn test_msh_26_topo_set_runs_before_check_mesh() {
        let dir = unique_case_dir("toposet");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        let mut backend = StubBackend::new();
        let outcome = run_mesh_sequence_with_options(
            &mut backend,
            &v2406(),
            &dir,
            1,
            MeshRunOptions {
                topo_set: true,
                ..Default::default()
            },
            &AtomicBool::new(false),
            &AtomicBool::new(false),
            &|_| {},
        );
        assert_eq!(outcome.stage_failed, None);
        let programs: Vec<&str> = backend
            .programs_started
            .iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(
            programs,
            ["blockMesh", "snappyHexMesh", "topoSet", "checkMesh"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-28: with rotating AMI zones the sequence makes the interface patches and splits the
    /// points the two sides share, on the finished mesh before `checkMesh`.
    #[test]
    fn test_msh_28_create_baffles_and_split_run_before_check_mesh() {
        let dir = unique_case_dir("baffles");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        let mut backend = StubBackend::new();
        let outcome = run_mesh_sequence_with_options(
            &mut backend,
            &v2406(),
            &dir,
            1,
            MeshRunOptions {
                create_baffles: true,
                ..Default::default()
            },
            &AtomicBool::new(false),
            &AtomicBool::new(false),
            &|_| {},
        );
        assert_eq!(outcome.stage_failed, None);
        let programs: Vec<&str> = backend
            .programs_started
            .iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(
            programs,
            [
                "blockMesh",
                "snappyHexMesh",
                "createBaffles",
                "mergeOrSplitBaffles",
                "checkMesh"
            ]
        );
        let split = &backend.programs_started[3].1;
        assert_eq!(split[..2], ["-split", "-overwrite"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-yyvFKQN / H2: every program gets the case folder as its WSL2 `/mnt/<drive>/...`
    /// path, as its own argument after `-case` — never the raw Windows path.
    #[test]
    fn test_case_dir_is_passed_as_wsl_path_argument() {
        let dir = unique_case_dir("wslpath");
        std::fs::create_dir_all(&dir).unwrap();
        let expected = wsl2_bridge::windows_to_wsl_path(&dir).unwrap();
        let mut backend = StubBackend::new();
        run_mesh_sequence(&mut backend, &v2406(), &dir, 2, &AtomicBool::new(false));
        assert_eq!(backend.programs_started.len(), 5);
        for (program, args) in &backend.programs_started {
            let i = args.iter().position(|a| a == "-case").expect("-case");
            assert_eq!(args[i + 1], expected, "{program}");
            assert!(
                !args.iter().any(|a| a.contains('\\')),
                "{program}: {args:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #55 (seen on real OpenFOAM 11, where `reconstructParMesh` only prints that it has
    /// been superseded): an OpenFOAM 11 installation reconstructs with `reconstructPar
    /// -constant`, so the mesh the quality check reads is the reconstructed one; v2406 keeps
    /// `reconstructParMesh -constant`. Both re-decompose with `decomposePar -force`.
    #[test]
    fn test_reconstruct_program_follows_the_installation_version() {
        let dir = unique_case_dir("recon11");
        std::fs::create_dir_all(&dir).unwrap();
        for (installation, reconstruct) in
            [(v11(), "reconstructPar"), (v2406(), "reconstructParMesh")]
        {
            let mut backend = StubBackend::new();
            let outcome = run_mesh_sequence(
                &mut backend,
                &installation,
                &dir,
                2,
                &AtomicBool::new(false),
            );
            assert_eq!(outcome.stage_failed, None);
            let programs: Vec<&str> = backend
                .programs_started
                .iter()
                .map(|(p, _)| p.as_str())
                .collect();
            assert_eq!(
                programs,
                [
                    "blockMesh",
                    "decomposePar",
                    "mpirun",
                    reconstruct,
                    "checkMesh"
                ]
            );
            assert_eq!(backend.programs_started[3].1[0], "-constant");
            // A re-mesh finds the last run's processor directories: decomposePar is told to
            // replace them.
            assert_eq!(backend.programs_started[1].1[0], "-force");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Re-mesh (seen on real v2406): the previous run's `constant/polyMesh` (with its stale
    /// `cellLevel`) and `processor<N>` folders are cleared before blockMesh; the dicts, the
    /// surface STL, and any other folder stay.
    #[test]
    fn test_clear_previous_mesh_removes_only_generated_mesh_output() {
        let dir = unique_case_dir("clear");
        for sub in [
            "constant/polyMesh",
            "constant/triSurface",
            "processor0/constant",
            "processor12",
            "processorX",
            "system",
        ] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        std::fs::write(dir.join("constant/polyMesh/cellLevel"), "stale").unwrap();
        std::fs::write(dir.join("constant/triSurface/geometry.stl"), "solid").unwrap();
        std::fs::write(dir.join("system/controlDict"), "dict").unwrap();
        clear_previous_mesh(&dir).unwrap();
        assert!(!dir.join("constant/polyMesh").exists());
        assert!(!dir.join("processor0").exists());
        assert!(!dir.join("processor12").exists());
        assert!(dir.join("processorX").exists(), "not a processor<N> folder");
        assert!(dir.join("constant/triSurface/geometry.stl").exists());
        assert!(dir.join("system/controlDict").exists());
        // Nothing to clear is fine.
        clear_previous_mesh(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H2: a case path WSL2 cannot reach (UNC) or carrying shell metacharacters never reaches
    /// the backend; the outcome names the problem and the next action.
    #[test]
    fn test_unreachable_or_unsafe_case_path_is_rejected_before_any_program_starts() {
        for path in [r"\\server\share\case", r"C:\cases\a;b"] {
            let mut backend = StubBackend::new();
            let outcome = run_mesh_sequence(
                &mut backend,
                &v2406(),
                Path::new(path),
                1,
                &AtomicBool::new(false),
            );
            assert!(backend.programs_started.is_empty(), "{path}");
            match outcome.cause() {
                Some(FailureCause::Setup(message)) => {
                    assert!(message.contains("try again"), "{message}")
                }
                other => panic!("expected a setup failure for {path}, got {other:?}"),
            }
        }
    }

    /// TOR-02-8ZWRzWX: snappyHexMesh exiting with an error (blockMesh before it succeeded)
    /// stops the run at snappyHexMesh, checkMesh never runs, and the log sliced at the failing
    /// stage starts at snappyHexMesh's own marker.
    #[test]
    fn test_snappyhexmesh_failure_names_snappyhexmesh_stage() {
        let dir = unique_case_dir("snappy-fails");
        std::fs::create_dir_all(&dir).unwrap();
        let mut backend = StubBackend::new()
            .with_program_output(
                "snappyHexMesh",
                vec!["--> FOAM FATAL ERROR: cannot find surface geometry.stl".to_string()],
            )
            .with_program_exit_code("snappyHexMesh", 1);
        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 2, &AtomicBool::new(false));

        assert_eq!(outcome.stage_failed, Some(MeshStage::SnappyHexMesh));
        assert_eq!(outcome.cause(), Some(FailureCause::ExitedWithError));
        assert!(!backend
            .programs_started
            .iter()
            .any(|(p, _)| p == "checkMesh"));
        let sliced = log_from_stage(&outcome.log_text, MeshStage::SnappyHexMesh);
        assert!(sliced.starts_with("=== snappyHexMesh ===\n"));
        assert!(sliced.contains("FOAM FATAL ERROR: cannot find surface geometry.stl"));
        assert!(!sliced.contains("=== blockMesh ==="));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #48 point 3 (TOR-01-zunCHHB): the bridge wrapper's own exits name the real cause —
    /// a missing installation (120) or a program missing from it (121) — not "exited with an
    /// error".
    #[test]
    fn test_wrapper_exit_codes_name_the_missing_installation() {
        let dir = unique_case_dir("env-missing");
        std::fs::create_dir_all(&dir).unwrap();
        let mut backend = StubBackend::new()
            .with_program_exit_code("blockMesh", wsl2_bridge::OPENFOAM_ENV_MISSING_EXIT_CODE);
        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 1, &AtomicBool::new(false));
        assert_eq!(outcome.stage_failed, Some(MeshStage::BlockMesh));
        assert_eq!(outcome.cause(), Some(FailureCause::OpenFoamMissing));

        let mut backend = StubBackend::new()
            .with_program_exit_code("blockMesh", wsl2_bridge::OPENFOAM_PROGRAM_MISSING_EXIT_CODE);
        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 1, &AtomicBool::new(false));
        assert_eq!(outcome.cause(), Some(FailureCause::ProgramMissing));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-8ZWRzWX: a stage that could not even start keeps the backend's cause (here, the
    /// distribution was not found) instead of reporting that the program "exited".
    #[test]
    fn test_unreachable_backend_keeps_the_cause() {
        let dir = unique_case_dir("unreachable");
        std::fs::create_dir_all(&dir).unwrap();
        let mut backend = StubBackend::forced_unreachable("Ubuntu");
        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 1, &AtomicBool::new(false));
        assert_eq!(outcome.stage_failed, Some(MeshStage::BlockMesh));
        assert_eq!(
            outcome.cause(),
            Some(FailureCause::DistributionUnreachable {
                distribution: "Ubuntu".to_string()
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-eWkXWt8: setting the shared flag mid-run stops the sequence and reports
    /// `cancelled`, without reaching a later stage.
    #[test]
    fn test_cancelled_flag_stops_the_run() {
        let dir = unique_case_dir("cancel");
        std::fs::create_dir_all(&dir).unwrap();
        let mut backend = StubBackend::new().with_delay_polls(1_000_000);
        let cancelled = AtomicBool::new(true);
        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 1, &cancelled);
        assert!(outcome.cancelled);
        assert_eq!(outcome.stage_failed, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101: a cancelled run returns only once the mesher has ended — a mesher that takes
    /// several polls to end after SIGTERM is waited for.
    #[test]
    fn test_issue_101_cancel_waits_for_the_mesher_to_end() {
        let dir = unique_case_dir("cancel-waits");
        std::fs::create_dir_all(&dir).unwrap();
        let mut backend = StubBackend::new()
            .with_delay_polls(1_000_000)
            .with_exit_after_cancel_polls(5);
        let cancelled = AtomicBool::new(true);
        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 1, &cancelled);
        assert!(outcome.cancelled);
        assert!(
            backend.try_wait().is_some(),
            "the process had ended when the run returned"
        );
        assert!(!outcome.log_text.contains("did not stop"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101: a mesher that ignores SIGTERM is killed after the timeout, the log says so,
    /// and the run still returns only once it has ended.
    #[test]
    fn test_issue_101_a_mesher_that_ignores_the_stop_is_killed_and_the_log_says_so() {
        let mut backend = StubBackend::new()
            .with_delay_polls(1_000_000)
            .with_ignores_cancel();
        backend
            .start("Ubuntu", "snappyHexMesh", &[])
            .expect("starts");
        let mut log = String::new();
        stop_and_wait(
            &mut backend,
            &mut log,
            std::time::Duration::ZERO,
            std::time::Duration::from_secs(5),
            &AtomicBool::new(false),
        );
        assert!(log.contains("did not stop within 0 s"), "{log}");
        assert!(backend.try_wait().is_some());
    }

    /// UX Baseline: "Kill now" cuts a stop short — a mesher that ignores SIGTERM is ended at once
    /// (here the 30 s timeout would still be far off), the log says so, and the call returns only
    /// once it has ended.
    #[test]
    fn test_kill_now_ends_a_stopping_mesher_before_the_timeout() {
        let mut backend = StubBackend::new()
            .with_delay_polls(1_000_000)
            .with_ignores_cancel();
        backend
            .start("Ubuntu", "snappyHexMesh", &[])
            .expect("starts");
        let mut log = String::new();
        let kill_now = AtomicBool::new(true);
        stop_and_wait(
            &mut backend,
            &mut log,
            std::time::Duration::from_secs(600),
            std::time::Duration::from_secs(5),
            &kill_now,
        );
        assert!(log.contains("Kill now"), "{log}");
        assert!(!log.contains("did not stop within"), "{log}");
        assert!(backend.try_wait().is_some());
    }

    /// Issue #101 review: a mesh run in a case with an unconfirmed process is refused with the
    /// reason, and a mesher that could not be confirmed stopped marks its case.
    #[test]
    fn test_issue_101_an_unconfirmed_process_blocks_meshing_the_case() {
        let dir = unique_case_dir("unconfirmed-mesh");
        std::fs::create_dir_all(&dir).unwrap();
        wsl2_bridge::mark_unconfirmed(&dir).unwrap();
        let mut backend = StubBackend::new();
        let outcome = run_mesh_sequence(
            &mut backend,
            &OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
            &dir,
            1,
            &AtomicBool::new(false),
        );
        let Some(FailureCause::Setup(reason)) = outcome.failure_cause else {
            panic!("not refused: {:?}", outcome.failure_cause);
        };
        assert!(reason.contains("wsl --shutdown"), "{reason}");
        assert!(backend.programs_started.is_empty(), "nothing was started");
        wsl2_bridge::clear_unconfirmed(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-eWkXWt8: with a run in progress (a stage that would otherwise never finish),
    /// setting the cancel flag from another thread — as the Cancel button does — stops the
    /// run within the TOR's 3 seconds and kills the running process.
    #[test]
    fn test_cancel_from_another_thread_stops_run_within_3_seconds() {
        let dir = unique_case_dir("cancel-thread");
        std::fs::create_dir_all(&dir).unwrap();
        let cancelled = std::sync::Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let thread_dir = dir.clone();
        let thread_flag = std::sync::Arc::clone(&cancelled);
        std::thread::spawn(move || {
            let mut backend = StubBackend::new().with_delay_polls(usize::MAX);
            let outcome = run_mesh_sequence(&mut backend, &v2406(), &thread_dir, 1, &thread_flag);
            tx.send(outcome).unwrap();
        });
        // The run is genuinely in progress (no outcome yet) before Cancel is clicked.
        assert!(rx
            .recv_timeout(std::time::Duration::from_millis(200))
            .is_err());

        let clicked_at = std::time::Instant::now();
        cancelled.store(true, Ordering::Relaxed);
        let outcome = rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .expect("run must stop within 3 seconds of Cancel");
        assert!(clicked_at.elapsed() < std::time::Duration::from_secs(3));
        assert!(outcome.cancelled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-O3QQncJ / TOR-02-Yo3vqyT: on completion the checks come from checkMesh's real
    /// output format, and each failed check carries exactly the cells from the set checkMesh
    /// wrote for it (face sets mapped to the cells on both sides of each face).
    #[test]
    fn test_checks_and_failed_cells_come_from_real_checkmesh_output_and_sets() {
        use stub_backend::fixtures;
        let dir = unique_case_dir("checks");
        std::fs::create_dir_all(&dir).unwrap();
        let mut checkmesh_files = fixtures::block_row_polymesh_files(6);
        checkmesh_files.push(fixtures::set_file("faceSet", "nonOrthoFaces", &[0]));
        checkmesh_files.push(fixtures::set_file("faceSet", "skewFaces", &[3]));
        checkmesh_files.push(fixtures::set_file("cellSet", "highAspectRatioCells", &[5]));
        let mut backend = StubBackend::new()
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_FAIL_3))
            .with_program_files("checkMesh", checkmesh_files);

        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 1, &AtomicBool::new(false));

        assert_eq!(outcome.stage_failed, None);
        let rows: Vec<(&str, &str, bool, Vec<usize>)> = outcome
            .checks
            .iter()
            // The gating rows; the advisory -allGeometry rows (issue #81) are parser-tested.
            .filter(|c| c.advisory.is_none())
            .map(|c| {
                (
                    c.name.as_str(),
                    c.value_text.as_str(),
                    c.passed,
                    c.failed_cells.clone(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("Non-orthogonality", "82.4", false, vec![0, 1]),
                ("Skewness", "5.1", false, vec![3, 4]),
                ("Aspect ratio", "1.2e+03", false, vec![5]),
                ("Min volume", "1", true, vec![]),
                ("Volume ratio", "0.03", true, vec![]),
                ("Face pyramids", "0", true, vec![]),
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-03.2: a Skewness failure whose faces are all boundary faces (snappyHexMesh accepts
    /// those up to 20) passes the gate; one with an internal face, or above 20, still fails.
    #[test]
    fn test_msh_03_boundary_only_skewness_passes_but_internal_skewness_fails() {
        use stub_backend::fixtures;
        let run = |tag: &str, face: usize, text: String| {
            let dir = unique_case_dir(tag);
            std::fs::create_dir_all(&dir).unwrap();
            let mut files = fixtures::block_row_polymesh_files(6);
            files.push(fixtures::set_file("faceSet", "nonOrthoFaces", &[0]));
            files.push(fixtures::set_file("faceSet", "skewFaces", &[face]));
            files.push(fixtures::set_file("cellSet", "highAspectRatioCells", &[5]));
            let mut backend = StubBackend::new()
                .with_program_output("checkMesh", fixtures::lines(&text))
                .with_program_files("checkMesh", files);
            let outcome =
                run_mesh_sequence(&mut backend, &v2406(), &dir, 1, &AtomicBool::new(false));
            let _ = std::fs::remove_dir_all(&dir);
            outcome
                .checks
                .into_iter()
                .find(|c| c.name == "Skewness")
                .unwrap()
        };
        // Six cells in a row: faces 0-4 are internal, 5 and up are on the boundary.
        let boundary = run("skew-b", 6, fixtures::CHECKMESH_FAIL_3.to_string());
        assert!(boundary.passed, "{boundary:?}");
        assert_eq!(boundary.limit, "max 4 internal, 20 boundary");
        assert!(boundary.failed_cells.is_empty());
        let internal = run("skew-i", 3, fixtures::CHECKMESH_FAIL_3.to_string());
        assert!(!internal.passed);
        let too_skew = run(
            "skew-20",
            6,
            fixtures::CHECKMESH_FAIL_3.replace("Max skewness = 5.1", "Max skewness = 21.5"),
        );
        assert!(!too_skew.passed, "{too_skew:?}");
    }

    /// H1: checkMesh output the parser can't read is a named failure at the checkMesh stage,
    /// never an empty (and so "all passed") check table.
    #[test]
    fn test_unreadable_checkmesh_output_is_a_failure_not_a_pass() {
        let dir = unique_case_dir("unreadable");
        std::fs::create_dir_all(&dir).unwrap();
        let mut backend = StubBackend::new()
            .with_program_output("checkMesh", vec!["Checking geometry...".to_string()]);
        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 1, &AtomicBool::new(false));
        assert_eq!(outcome.stage_failed, Some(MeshStage::CheckMesh));
        assert_eq!(
            outcome.cause(),
            Some(FailureCause::QualityReportUnreadable(
                "checkMesh did not report the Non-orthogonality check".to_string()
            ))
        );
        assert!(outcome.checks.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-beIdTso: with a core count of 4, the case is decomposed into exactly 4 processor
    /// directories before `snappyHexMesh` starts (observed at its start), snappyHexMesh is
    /// launched as `mpirun -np 4 snappyHexMesh -parallel`, its own log banner reports `nProcs :
    /// 4`, and the mesh exists at the case root (`constant/polyMesh`) when `checkMesh` — whose
    /// output fills the Mesh Check table — starts.
    #[test]
    fn test_tor_02_beidtso_parallel_mesh_decomposes_runs_on_4_and_reconstructs_first() {
        let dir = unique_case_dir("parallel");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(4, "constant/polyMesh")
            .with_golden_snappy_log();
        let observations = backend.observations();
        let mut backend = backend;

        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 4, &AtomicBool::new(false));

        assert_eq!(outcome.stage_failed, None);
        let observed = observations.lock().unwrap().clone();
        let programs: Vec<&str> = observed.iter().map(|o| o.program.as_str()).collect();
        assert_eq!(
            programs,
            vec![
                "blockMesh",
                "decomposePar",
                "snappyHexMesh",
                "reconstructParMesh",
                "checkMesh"
            ]
        );
        let snappy = &observed[2];
        assert_eq!(snappy.processor_dirs, 4, "decomposed before snappyHexMesh");
        assert_eq!(snappy.launched, "mpirun");
        assert_eq!(
            &snappy.args[..4],
            ["-np", "4", "snappyHexMesh", "-parallel"]
        );
        assert_eq!(
            outcome.snappy_processes,
            Some(4),
            "snappyHexMesh's own nProcs"
        );
        assert!(stage_log(&outcome.log_text, MeshStage::SnappyHexMesh).contains("\nnProcs : 4\n"));
        assert!(
            observed[4].case_root_poly_mesh,
            "reconstructed before checkMesh"
        );

        let decompose_dict = std::fs::read_to_string(dir.join("system/decomposeParDict")).unwrap();
        assert!(decompose_dict.contains("numberOfSubdomains 4;"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #80 (seen on real v2406, which aborts `mpirun -np 1 snappyHexMesh -parallel` in
    /// `UPstream::init`): a core count of 1 meshes serially — blockMesh → `snappyHexMesh
    /// -overwrite` → checkMesh, with no decomposePar, no mpirun, no `-parallel` and no
    /// reconstruct — on both installation versions, and the mesh is at the case root when
    /// checkMesh starts.
    #[test]
    fn test_issue_80_one_core_meshes_serially_without_mpirun_or_decomposition() {
        for installation in [v2406(), v11()] {
            let dir = unique_case_dir("serial");
            std::fs::create_dir_all(&dir).unwrap();
            let backend = StubBackend::new()
                .with_exit_code(0)
                .with_simulated_decomposition(1, "constant/polyMesh");
            let observations = backend.observations();
            let mut backend = backend;

            let outcome = run_mesh_sequence(
                &mut backend,
                &installation,
                &dir,
                1,
                &AtomicBool::new(false),
            );

            assert_eq!(outcome.stage_failed, None, "{:?}", installation.version);
            let observed = observations.lock().unwrap().clone();
            let launched: Vec<&str> = observed.iter().map(|o| o.launched.as_str()).collect();
            assert_eq!(launched, ["blockMesh", "snappyHexMesh", "checkMesh"]);
            let snappy = &observed[1];
            let case = wsl2_bridge::windows_to_wsl_path(&dir).unwrap();
            assert_eq!(snappy.args, ["-overwrite", "-case", case.as_str()]);
            assert_eq!(snappy.processor_dirs, 0, "never decomposed");
            assert!(
                observed[2].case_root_poly_mesh,
                "the serial mesh is at the case root before checkMesh"
            );
            assert!(outcome.log_text.contains("Running snappyHexMesh serially"));
            assert!(
                !dir.join("system/decomposeParDict").exists(),
                "a serial mesh writes no decomposeParDict"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// TOR-02-u3UOhXx: the golden real-format snappyHexMesh log's layer summary table becomes
    /// one Layer Coverage row per wall patch with the table's own percentage.
    #[test]
    fn test_layer_coverage_rows_are_parsed_from_the_real_snappy_log() {
        let dir = unique_case_dir("layers");
        std::fs::create_dir_all(&dir).unwrap();
        let mut backend = StubBackend::new()
            .with_exit_code(0)
            .with_golden_snappy_log();

        let outcome = run_mesh_sequence(&mut backend, &v2406(), &dir, 2, &AtomicBool::new(false));

        assert_eq!(outcome.stage_failed, None);
        let rows: Vec<(&str, f64)> = outcome
            .layer_coverage
            .iter()
            .map(|r| (r.patch.as_str(), r.percent))
            .collect();
        assert_eq!(rows, vec![("wing", 96.3), ("fuselage", 88.9)]);
        assert_eq!(outcome.snappy_processes, Some(2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `stage_log` keeps exactly one stage's lines.
    #[test]
    fn test_stage_log_is_bounded_by_the_next_marker() {
        let log =
            "=== blockMesh ===\na\n=== snappyHexMesh ===\nb\nnProcs : 3\n=== checkMesh ===\nc\n";
        assert_eq!(
            stage_log(log, MeshStage::SnappyHexMesh),
            "=== snappyHexMesh ===\nb\nnProcs : 3\n"
        );
        assert_eq!(stage_log(log, MeshStage::ReconstructParMesh), "");
    }
}
