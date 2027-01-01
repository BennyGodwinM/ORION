//! A three-mesh convergence study: two refined copies of a case, a queue of three runs (mesh
//! where needed, then solve), and the GCI for each chosen output quantity once all three
//! complete. TOR-07-NFsnsuB / TOR-07-m4G4lEn / TOR-07-oj6yD5f.

use crate::gci::{compute_gci, GciError, GciInput, GciResult, SAFETY_FACTOR_THREE_GRID};
use crate::verdict::{asymptotic_range_check, verdict, AsymptoticCheck, Verdict};
use run_control::force_coeffs::{find_force_coeffs_file, read_force_coeffs_samples};
use run_control::session::{RunSession, RunStatus};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use wsl2_bridge::Backend;

/// A study's folder is `convergence-study-<id>` beside its base case (S-06 names it so).
pub const STUDY_FOLDER_PREFIX: &str = "convergence-study-";

/// How long `run_study` waits between polls of a running solver.
const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(20);

/// The refinement ratio between consecutive meshes of a study.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefinementRatio {
    Sqrt2,
    Two,
}

impl RefinementRatio {
    pub const ALL: [RefinementRatio; 2] = [RefinementRatio::Sqrt2, RefinementRatio::Two];

    pub fn value(self) -> f64 {
        match self {
            RefinementRatio::Sqrt2 => std::f64::consts::SQRT_2,
            RefinementRatio::Two => 2.0,
        }
    }

    /// The S-06 wireframe's option text.
    pub fn label(self) -> &'static str {
        match self {
            RefinementRatio::Sqrt2 => "√2 (1.41)",
            RefinementRatio::Two => "2.0",
        }
    }
}

/// An output quantity the study computes a GCI for — the force coefficients the solver's
/// `forceCoeffs` function object writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputQuantity {
    Cd,
    Cl,
    Cm,
}

impl OutputQuantity {
    pub const ALL: [OutputQuantity; 3] =
        [OutputQuantity::Cd, OutputQuantity::Cl, OutputQuantity::Cm];

    pub fn label(self) -> &'static str {
        match self {
            // not-ui-text: coefficient symbol
            OutputQuantity::Cd => "Cd",
            // not-ui-text: coefficient symbol
            OutputQuantity::Cl => "Cl",
            // not-ui-text: coefficient symbol
            OutputQuantity::Cm => "Cm",
        }
    }

    pub fn value(self, v: &ForceValues) -> f64 {
        match self {
            OutputQuantity::Cd => v.cd,
            OutputQuantity::Cl => v.cl,
            OutputQuantity::Cm => v.cm,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForceValues {
    pub cd: f64,
    pub cl: f64,
    pub cm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CaseStatus {
    Queued,
    Meshing,
    Solving,
    Done,
    Failed(String),
}

impl CaseStatus {
    pub fn label(&self) -> String {
        match self {
            CaseStatus::Queued => ui_text::tr!("numerical_trust.study.queued").to_string(),
            CaseStatus::Meshing => ui_text::tr!("numerical_trust.study.meshing").to_string(),
            CaseStatus::Solving => ui_text::tr!("numerical_trust.study.solving").to_string(),
            CaseStatus::Done => ui_text::tr!("numerical_trust.study.done").to_string(),
            CaseStatus::Failed(why) => ui_text::tr!("numerical_trust.study.failed", why = why),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudyCase {
    /// `mesh-0` (the original, coarsest), `mesh-1`, `mesh-2` (finest).
    pub name: String,
    pub dir: PathBuf,
    pub status: CaseStatus,
    pub cell_count: Option<usize>,
    pub final_values: Option<ForceValues>,
    /// MSH-44: the version of the mesh that produced `final_values` — the SHA-256 over the
    /// case's `polyMesh` point, face, owner and neighbour files (`mesh_version`), recorded
    /// when the solve starts. `None` for a case not solved yet and for studies saved before
    /// this field existed.
    #[serde(default)]
    pub mesh_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuantityResult {
    pub quantity: OutputQuantity,
    pub gci: GciResult,
    pub verdict: Verdict,
    pub asymptotic: AsymptoticCheck,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConvergenceStudy {
    pub id: u32,
    pub base_case: PathBuf,
    pub ratio: RefinementRatio,
    pub quantities: Vec<OutputQuantity>,
    pub tolerance_percent: f64,
    /// 2 or 3 — sets the representative cell size `h = N^(-1/d)`.
    pub dimension: u8,
    /// Ordered coarse → fine: the original case, then one and two refinement steps.
    pub cases: Vec<StudyCase>,
    pub results: Vec<QuantityResult>,
    /// Why the study stopped, if it did not complete.
    pub failure: Option<String>,
    /// Issue #40: the id of the run this study covers — the latest run of `base_case` when the
    /// study started, whose case and mesh `mesh-0` copies as they are. The credibility record
    /// counts the study's mesh convergence for that run only. `None` when the case had no run
    /// yet, and for studies saved before this field existed: they cover no run.
    #[serde(default)]
    pub run_id: Option<String>,
}

impl ConvergenceStudy {
    /// TOR-07-NFsnsuB: a study over the three case directories `prepare_study` produced, with
    /// every run queued.
    pub fn new(
        id: u32,
        base_case: &Path,
        case_dirs: [PathBuf; 3],
        ratio: RefinementRatio,
        quantities: Vec<OutputQuantity>,
        tolerance_percent: f64,
    ) -> Self {
        let cases = case_dirs
            .into_iter()
            .enumerate()
            .map(|(i, dir)| StudyCase {
                name: format!("mesh-{i}"),
                dir,
                status: CaseStatus::Queued,
                cell_count: None,
                final_values: None,
                mesh_version: None,
            })
            .collect();
        Self {
            id,
            base_case: base_case.to_path_buf(),
            ratio,
            quantities,
            tolerance_percent,
            dimension: 3,
            cases,
            results: Vec::new(),
            failure: None,
            run_id: None,
        }
    }

    /// Issue #40: the study, recorded as covering run `run_id` (see `covered_run`).
    pub fn covering(mut self, run_id: Option<String>) -> Self {
        self.run_id = run_id;
        self
    }

    pub fn is_complete(&self) -> bool {
        self.failure.is_none() && !self.results.is_empty()
    }

    pub fn is_running(&self) -> bool {
        self.failure.is_none() && self.results.is_empty()
    }

    /// MSH-44: for each case, in order, whether its mesh on disk is the one that made its result.
    pub fn mesh_links(&self) -> Vec<MeshLink> {
        self.cases
            .iter()
            .map(|case| {
                let Some(recorded) = &case.mesh_version else {
                    return MeshLink::NotRecorded;
                };
                match mesh_version(&case.dir) {
                    Ok(now) if &now == recorded => MeshLink::Matches,
                    Ok(_) => MeshLink::Changed,
                    Err(_) => MeshLink::Missing,
                }
            })
            .collect()
    }

    /// MSH-44: how many of the study's items — its three meshes and its results — are gone
    /// after the project is reopened. A mesh that exists but was changed counts: it is no
    /// longer the mesh of its result. A completed study counts one result per chosen quantity;
    /// a running or failed study has none to miss.
    pub fn missing_items(&self) -> usize {
        let meshes = self
            .mesh_links()
            .into_iter()
            .filter(|l| matches!(l, MeshLink::Missing | MeshLink::Changed))
            .count();
        let results = if self.is_running() || self.failure.is_some() {
            0
        } else {
            self.quantities.len().saturating_sub(self.results.len())
        };
        let case_values = self
            .cases
            .iter()
            .filter(|c| c.status == CaseStatus::Done)
            .filter(|c| c.cell_count.is_none() || c.final_values.is_none())
            .count();
        meshes + results + case_values
    }

    /// The finest mesh's GCI for the first chosen quantity, as a percent — what the
    /// credibility record's mesh-convergence item reports.
    pub fn headline_gci_percent(&self) -> Option<f64> {
        self.results.first().map(|r| r.gci.gci_fine21 * 100.0)
    }
}

/// Issue #40: which study, if any, the credibility record of a run cites for mesh convergence
/// — and, when none, why not (`StudyStore::mesh_study_for_run`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeshStudy<'a> {
    /// The latest completed study that covers the run.
    Covers(&'a ConvergenceStudy),
    /// No completed study of the run's case.
    NoStudy,
    /// The case's latest completed study covers another run (named).
    OtherRun(&'a str),
    /// The case's latest completed study was saved before studies recorded their run.
    Unbound,
}

/// Every study recorded for a project, in `<project>.convergence.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StudyStore {
    pub studies: Vec<ConvergenceStudy>,
}

impl StudyStore {
    pub fn path(project_dir: &Path, project_name: &str) -> PathBuf {
        project_dir.join(format!("{project_name}.convergence.json"))
    }

    /// A missing file means no study has been run yet; a file that exists but cannot be read
    /// or parsed is an error.
    pub fn load(project_dir: &Path, project_name: &str) -> io::Result<Self> {
        let path = Self::path(project_dir, project_name);
        if !path.exists() {
            return Ok(Self::default());
        }
        project_store::atomic_write::load_json(&path)
    }

    pub fn save(&self, project_dir: &Path, project_name: &str) -> io::Result<()> {
        project_store::atomic_write::save_json(&Self::path(project_dir, project_name), self)
    }

    pub fn next_id(&self) -> u32 {
        self.studies.iter().map(|s| s.id).max().unwrap_or(0) + 1
    }

    /// Replaces the study with the same id, or appends it.
    pub fn upsert(&mut self, study: ConvergenceStudy) {
        match self.studies.iter_mut().find(|s| s.id == study.id) {
            Some(existing) => *existing = study,
            None => self.studies.push(study),
        }
    }

    /// Issue #40: what the credibility record of run `run_id` (a run of `base_case`) cites for
    /// mesh convergence — the latest completed study covering it, else why there is none.
    pub fn mesh_study_for_run(&self, base_case: &Path, run_id: &str) -> MeshStudy<'_> {
        if let Some(study) = self.latest_completed_for_run(base_case, run_id) {
            return MeshStudy::Covers(study);
        }
        match self
            .studies
            .iter()
            .rev()
            .find(|s| s.base_case == base_case && s.is_complete())
        {
            Some(s) => match &s.run_id {
                Some(other) => MeshStudy::OtherRun(other),
                None => MeshStudy::Unbound,
            },
            None => MeshStudy::NoStudy,
        }
    }

    /// Issue #40: the latest completed study of `base_case` that covers run `run_id` — the one
    /// the credibility record of that run cites.
    pub fn latest_completed_for_run(
        &self,
        base_case: &Path,
        run_id: &str,
    ) -> Option<&ConvergenceStudy> {
        self.studies.iter().rev().find(|s| {
            s.base_case == base_case && s.is_complete() && s.run_id.as_deref() == Some(run_id)
        })
    }

    pub fn latest(&self) -> Option<&ConvergenceStudy> {
        self.studies.last()
    }
}

/// Issue #40: why a convergence study cannot be bound to a run of its base case — each names
/// the problem; `next_action` names what the user does about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoverRefusal {
    /// No recorded run solved the base case.
    NoRun,
    /// The latest run of the base case did not finish successfully.
    RunNotFinished { run_id: String, status: String },
    /// The base case has no mesh (`constant/polyMesh`).
    NoMesh,
    /// The base case was meshed again after its latest run started.
    ReMeshed { run_id: String },
}

impl std::fmt::Display for CoverRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CoverRefusal::NoRun => write!(
                f,
                "{}",
                ui_text::tr!("numerical_trust.study.this_case_has_not_been_run")
            ),
            CoverRefusal::RunNotFinished { run_id, status } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "numerical_trust.study.the_latest_run_of_this_case",
                    run_id = run_id,
                    status = status
                )
            ),
            CoverRefusal::NoMesh => write!(
                f,
                "{}",
                ui_text::tr!("numerical_trust.study.this_case_has_no_mesh_constant")
            ),
            CoverRefusal::ReMeshed { run_id } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "numerical_trust.study.this_case_was_re_meshed_after",
                    run_id = run_id
                )
            ),
        }
    }
}

impl CoverRefusal {
    pub fn next_action(&self) -> &'static str {
        match self {
            CoverRefusal::NoMesh => {
                ui_text::tr!("numerical_trust.study.generate_the_mesh_on_the_mesh")
            }
            CoverRefusal::NoRun => {
                ui_text::tr!("numerical_trust.study.run_the_base_case_on_run")
            }
            CoverRefusal::RunNotFinished { .. } | CoverRefusal::ReMeshed { .. } => {
                ui_text::tr!("numerical_trust.study.run_the_base_case_again_on")
            }
        }
    }
}

/// The mesh files only mesh generation writes (`blockMesh`, `snappyHexMesh`, and the
/// `reconstructPar -constant` of a parallel mesh). A parallel solve's own `reconstructPar`
/// leaves them alone — though OpenFOAM 11's adds `constant/polyMesh/cellProc`, so the whole
/// folder's newest file is not a mesh time.
const MESH_FILES: [&str; 5] = ["points", "faces", "owner", "neighbour", "boundary"];

/// When the base case's current mesh was written: its newest `MESH_FILES` modification time,
/// as the same fixed-format UTC RFC 3339 text runs record (`YYYY-MM-DDTHH:MM:SSZ`, ordered as
/// text). `None` when the case has no mesh.
fn mesh_written_at(case_dir: &Path) -> Option<String> {
    let mesh = case_dir.join("constant").join("polyMesh");
    MESH_FILES
        .iter()
        .filter_map(|f| std::fs::metadata(mesh.join(f)).ok()?.modified().ok())
        .max()
        .map(change_history::rfc3339_from_system_time)
}

/// Issue #40: the run a study of `base_case` started now covers — the latest run in `runs` that
/// solved `base_case`, whose case and current mesh `mesh-0` copies as they are. Refused (named,
/// with the next action) when no run solved it, when that latest run did not finish
/// successfully (Converged, or Finished: exited 0 without meeting its criteria), when the case
/// has no mesh, or when the case was meshed again after that run started — a study must never be
/// bound to a run of another mesh.
pub fn covered_run(
    runs: &run_control::history::RunHistory,
    base_case: &Path,
) -> Result<String, CoverRefusal> {
    use run_control::history::RunStatusRecord;
    let run = runs
        .records
        .iter()
        .rev()
        .find(|r| r.case_dir.as_deref() == Some(base_case))
        .ok_or(CoverRefusal::NoRun)?;
    if !matches!(
        run.status,
        RunStatusRecord::Converged | RunStatusRecord::Finished
    ) {
        return Err(CoverRefusal::RunNotFinished {
            run_id: run.id.clone(),
            status: run.status.label().to_string(),
        });
    }
    let meshed_at = mesh_written_at(base_case).ok_or(CoverRefusal::NoMesh)?;
    // Same second counts as before the run: the mesh is always written before the run starts.
    if meshed_at > run.started_at {
        return Err(CoverRefusal::ReMeshed {
            run_id: run.id.clone(),
        });
    }
    Ok(run.id.clone())
}

fn contains_shell_metacharacters(s: &str) -> bool {
    s.contains([';', '&', '|', '$', '`', '"', '\'', '<', '>', '\n'])
}

/// The three case directories a study in `study_dir` uses, coarse → fine. Known before any
/// file is copied, so a study can be queued (and shown) while its meshes are still being
/// prepared on a background thread.
pub fn planned_case_dirs(study_dir: &Path) -> [PathBuf; 3] {
    [
        study_dir.join("mesh-0"),
        study_dir.join("mesh-1"),
        study_dir.join("mesh-2"),
    ]
}

fn cancelled_error() -> io::Error {
    io::Error::new(
        io::ErrorKind::Interrupted,
        ui_text::tr!("numerical_trust.study.the_study_was_cancelled"),
    )
}

fn check(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Ordering::Relaxed) {
        Err(cancelled_error())
    } else {
        Ok(())
    }
}

/// TOR-07-NFsnsuB: copies `original_case` into `study_dir/mesh-0` (as-is, keeping its mesh)
/// and into `study_dir/mesh-1` / `mesh-2` with `system/blockMeshDict` refined by `ratio` and
/// `ratio²` and without `constant/polyMesh`, so the two copies must be meshed again. Solver
/// output (`postProcessing`, `processor*`, time directories other than `0`) is never copied.
pub fn prepare_study(
    original_case: &Path,
    study_dir: &Path,
    ratio: RefinementRatio,
) -> io::Result<[PathBuf; 3]> {
    prepare_study_cancellable(original_case, study_dir, ratio, &AtomicBool::new(false))
}

/// Issue #41: a study's case geometry — `dimension` 2 or 3, which sets the representative cell
/// size `h = N^(-1/d)`, and for a 2D case the hex blocks' local axis that is one cell thick in
/// every block (the direction the study must not refine).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StudyGeometry {
    pub dimension: u8,
    pub one_cell_axis: Option<usize>,
}

/// Issue #41: reads the geometry of the case in `case_dir`. It is 2D when its mesh
/// (`constant/polyMesh/boundary`) has an `empty` patch (planar 2D) or a `wedge` patch, with faces,
/// (axisymmetric) — one cell thick, the front and back not solved — and 3D otherwise. A 2D
/// case's one-cell direction is the local hex axis whose cell count is 1 in every block of its
/// `system/blockMeshDict`; a 2D case without exactly one such axis is an error naming the
/// problem, since refining it would add cells through the thickness.
pub fn study_geometry(case_dir: &Path) -> io::Result<StudyGeometry> {
    let invalid = |msg: String| io::Error::new(io::ErrorKind::InvalidData, msg);
    let boundary_text =
        std::fs::read_to_string(case_dir.join("constant").join("polyMesh").join("boundary"))
            .map_err(|e| {
                io::Error::new(
                    e.kind(),
                    ui_text::tr!("numerical_trust.study.the_case_has_no_readable_mesh", e = e),
                )
            })?;
    let patches = post_processing::poly_mesh::parse_boundary(&boundary_text).map_err(|_| {
        invalid(
            ui_text::tr!("numerical_trust.study.the_case_s_constant_polymesh_boundary").to_string(),
        )
    })?;
    // Only a patch that has faces makes the case 2D: an `empty` or `wedge` patch with no faces
    // (e.g. a leftover default patch) is in a 3D mesh too (PR #119 review).
    let two_d = patches
        .iter()
        .any(|p| p.n_faces > 0 && (p.patch_type == "empty" || p.patch_type == "wedge"));
    if !two_d {
        return Ok(StudyGeometry {
            dimension: 3,
            one_cell_axis: None,
        });
    }
    let dict =
        std::fs::read_to_string(case_dir.join("system").join("blockMeshDict")).map_err(|e| {
            io::Error::new(
                e.kind(),
                ui_text::tr!(
                    "numerical_trust.study.the_case_has_no_readable_system",
                    e = e
                ),
            )
        })?;
    // Scaling by a tiny factor sets every count to 1; keeping axis k changes nothing exactly
    // when axis k is already 1 in every block — so no cell-count parsing is duplicated here.
    let rescale = |keep| meshing::case_writer::rescale_block_mesh_cells_except(&dict, 1e-9, keep);
    let all_ones = rescale(None)?;
    let one_cell_axes: Vec<usize> = (0..3)
        .filter(|&k| rescale(Some(k)).is_ok_and(|t| t == all_ones))
        .collect();
    match one_cell_axes.as_slice() {
        [axis] => Ok(StudyGeometry {
            dimension: 2,
            one_cell_axis: Some(*axis),
        }),
        _ => Err(invalid(
            ui_text::tr!("numerical_trust.study.the_case_is_2d_it_has").to_string(),
        )),
    }
}

/// `prepare_study`, checking `cancelled` before every file it copies — copying a large mesh
/// can take a long time, and the UX Baseline requires anything over 10 s to be cancellable.
/// A cancel returns an `Interrupted` error ("the study was cancelled").
pub fn prepare_study_cancellable(
    original_case: &Path,
    study_dir: &Path,
    ratio: RefinementRatio,
    cancelled: &AtomicBool,
) -> io::Result<[PathBuf; 3]> {
    // Issue #101 review: a stopped process of the original case that could not be confirmed
    // ended may still be writing to it, so it is not copied.
    if let Some(reason) = wsl2_bridge::unconfirmed_refusal(original_case) {
        return Err(io::Error::other(reason));
    }
    // Issue #42: logged by the study's id — the `N` of its `convergence-study-N` folder, the
    // same identifier `run_study` logs — never by its path (another folder name as it is).
    let folder = study_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let folder = folder
        .strip_prefix(STUDY_FOLDER_PREFIX)
        .map(str::to_string)
        .unwrap_or(folder);
    tracing::info!(
        "Convergence study {folder}: preparing the meshes — copying the case and refining \
         its blockMeshDict cell counts by {:.4} and {:.4}",
        ratio.value(),
        ratio.value().powi(2)
    );
    let result = prepare_study_files(original_case, study_dir, ratio, cancelled);
    match &result {
        Ok(_) => tracing::info!("Convergence study {folder}: the three case copies are ready"),
        Err(e) if e.kind() == io::ErrorKind::Interrupted => {
            tracing::warn!("Convergence study {folder}: stopped while preparing — {e}")
        }
        Err(e) => {
            tracing::error!("Convergence study {folder}: could not prepare the meshes — {e}")
        }
    }
    result
}

/// MSH-37: how far each mesh's refinement ratio may be from the chosen one (5 %).
pub const CELL_RATIO_TOLERANCE: f64 = 0.05;

/// MSH-37: the refinement ratio per refined direction between consecutive meshes, from their
/// cell counts: `(N_fine / N_coarse)^(1/d)` with `d` the case's dimension (2 for a case one
/// cell thick, whose thickness is kept).
pub fn achieved_ratios(counts: &[u64], dimension: u8) -> Vec<f64> {
    let d = f64::from(dimension.max(1));
    counts
        .windows(2)
        .map(|w| (w[1] as f64 / w[0].max(1) as f64).powf(1.0 / d))
        .collect()
}

fn prepare_study_files(
    original_case: &Path,
    study_dir: &Path,
    ratio: RefinementRatio,
    cancelled: &AtomicBool,
) -> io::Result<[PathBuf; 3]> {
    check(cancelled)?;
    // path-ok: a character check on the text; the message names no path
    if contains_shell_metacharacters(&study_dir.to_string_lossy()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            ui_text::tr!("numerical_trust.study.the_study_folder_path_contains_characters"),
        ));
    }
    let block_mesh = original_case.join("system").join("blockMeshDict");
    let block_mesh_text = std::fs::read_to_string(&block_mesh).map_err(|e| {
        io::Error::new(
            e.kind(),
            ui_text::tr!(
                "numerical_trust.study.the_case_has_no_readable_system",
                e = e
            ),
        )
    })?;
    // Fail before copying anything if the dict cannot be refined. Issue #41: a 2D case keeps
    // its one-cell direction one cell thick; only the in-plane directions are refined.
    let geometry = study_geometry(original_case)?;
    let refined: Vec<String> = [ratio.value(), ratio.value().powi(2)]
        .iter()
        .map(|f| {
            meshing::case_writer::rescale_block_mesh_cells_except(
                &block_mesh_text,
                *f,
                geometry.one_cell_axis,
            )
        })
        .collect::<io::Result<_>>()?;
    // MSH-37: each step's cell count must grow by the ratio (per refined direction) within
    // 5 %. Rounding a coarse block's cell counts can miss it (3 cells × √2 → 4), so a study
    // that would not have the chosen ratio is refused before anything is copied.
    let counts = std::iter::once(block_mesh_text.as_str())
        .chain(refined.iter().map(String::as_str))
        .map(meshing::case_writer::block_mesh_cell_count)
        .collect::<io::Result<Vec<u64>>>()?;
    let achieved = achieved_ratios(&counts, geometry.dimension);
    if let Some(worst) = achieved
        .iter()
        .copied()
        .find(|r| (r / ratio.value() - 1.0).abs() > CELL_RATIO_TOLERANCE)
    {
        let cells = counts
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            ui_text::tr!(
                "numerical_trust.study.the_background_mesh_is_too_coarse",
                label = ratio.label(),
                cells = cells,
                worst = format!("{:.3}", worst)
            ),
        ));
    }

    std::fs::create_dir_all(study_dir)?;
    let dirs = planned_case_dirs(study_dir);
    copy_case(original_case, &dirs[0], true, cancelled)?;
    for (dir, text) in dirs[1..].iter().zip(refined) {
        copy_case(original_case, dir, false, cancelled)?;
        std::fs::write(dir.join("system").join("blockMeshDict"), text)?;
    }
    Ok(dirs)
}

fn is_solver_output_dir(name: &str) -> bool {
    name.starts_with("processor")
        || name == "postProcessing"
        || name.starts_with(STUDY_FOLDER_PREFIX)
        || name.starts_with(crate::time_step_study::TIME_STEP_STUDY_PREFIX)
        || name.parse::<f64>().map(|t| t != 0.0).unwrap_or(false)
}

pub fn copy_case(
    src: &Path,
    dst: &Path,
    keep_mesh: bool,
    cancelled: &AtomicBool,
) -> io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        check(cancelled)?;
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if entry.file_type()?.is_dir() {
            if is_solver_output_dir(&name) {
                continue;
            }
            if name == "constant" {
                copy_constant(&entry.path(), &dst.join("constant"), keep_mesh, cancelled)?;
            } else {
                copy_dir_all(&entry.path(), &dst.join(&*name), cancelled)?;
            }
        } else {
            std::fs::copy(entry.path(), dst.join(&*name))?;
        }
    }
    Ok(())
}

fn copy_constant(
    src: &Path,
    dst: &Path,
    keep_mesh: bool,
    cancelled: &AtomicBool,
) -> io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        check(cancelled)?;
        let entry = entry?;
        let name = entry.file_name();
        if entry.file_type()?.is_dir() {
            if !keep_mesh && name == "polyMesh" {
                continue;
            }
            copy_dir_all(&entry.path(), &dst.join(&name), cancelled)?;
        } else {
            std::fs::copy(entry.path(), dst.join(&name))?;
        }
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path, cancelled: &AtomicBool) -> io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        check(cancelled)?;
        let entry = entry?;
        let path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&entry.path(), &path, cancelled)?;
        } else {
            std::fs::copy(entry.path(), path)?;
        }
    }
    Ok(())
}

/// The mesh's cell count: the largest cell index in `constant/polyMesh/owner` or `neighbour`,
/// plus one. Read with the format-aware `foam_files::read_labels`, so a case written with
/// `writeFormat binary` works too. `neighbour` matters: OpenFOAM orders internal faces with the
/// lower-numbered cell as owner, so the highest-numbered cell owns a face only if it touches
/// the boundary — an interior last cell appears only in `neighbour`, and `max(owner) + 1`
/// would undercount the mesh (and skew the GCI refinement ratios).
pub fn read_cell_count(case_dir: &Path) -> Result<usize, String> {
    let mesh_dir = case_dir.join("constant").join("polyMesh");
    let owner_path = mesh_dir.join("owner");
    if !owner_path.is_file() {
        return Err(
            ui_text::tr!("numerical_trust.study.has_no_mesh_constant_polymesh_owner").to_string(),
        );
    }
    let owner = read_mesh_labels(&owner_path).ok_or_else(|| {
        ui_text::tr!("numerical_trust.study.has_an_unreadable_mesh_owner_file").to_string()
    })?;
    // A mesh with a single cell (or no internal faces) may have no neighbour file entries.
    let neighbour_path = mesh_dir.join("neighbour");
    let neighbour = if neighbour_path.is_file() {
        read_mesh_labels(&neighbour_path).ok_or_else(|| {
            ui_text::tr!("numerical_trust.study.has_an_unreadable_mesh_neighbour_file").to_string()
        })?
    } else {
        Vec::new()
    };
    let max = *owner
        .iter()
        .chain(neighbour.iter())
        .max()
        .ok_or_else(|| ui_text::tr!("numerical_trust.study.has_an_empty_mesh").to_string())?;
    // A valid mesh never has more cells than faces. A larger index means a corrupt (or
    // hostile) mesh file — rejected rather than trusted, which also rules out `max + 1`
    // overflowing.
    if max >= owner.len() {
        return Err(ui_text::tr!(
            "numerical_trust.study.has_a_corrupt_mesh_owner_file",
            max = max,
            owner = owner.len()
        ));
    }
    Ok(max + 1)
}

/// The files of `constant/polyMesh` that define a mesh, in the order they are hashed.
const HASHED_MESH_FILES: [&str; 4] = ["points", "faces", "owner", "neighbour"];

/// MSH-44: the version of the case's mesh — the SHA-256 (hex) over the name and content of each
/// of `constant/polyMesh`'s `points`, `faces`, `owner` and `neighbour` files that exists (a
/// `.gz` copy counts as the file). Two cases with the same version have the same mesh; a
/// remeshed case gets another. Fails if the case has no `owner` file (no mesh).
pub fn mesh_version(case_dir: &Path) -> io::Result<String> {
    let mesh_dir = case_dir.join("constant").join("polyMesh");
    let mut digest = String::new();
    let mut has_owner = false;
    for name in HASHED_MESH_FILES {
        for file in [name.to_string(), format!("{name}.gz")] {
            let path = mesh_dir.join(&file);
            if path.is_file() {
                let bytes = std::fs::read(&path)?;
                digest.push_str(&format!(
                    "{name}:{}\n",
                    project_store::snapshots::sha256_hex(&bytes)
                ));
                has_owner |= name == "owner";
                break;
            }
        }
    }
    if !has_owner {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            ui_text::tr!("numerical_trust.study.the_case_has_no_mesh_constant"),
        ));
    }
    Ok(project_store::snapshots::sha256_hex(digest.as_bytes()))
}

/// MSH-44: whether a study mesh, on reopening the project, is still the one its results came
/// from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshLink {
    /// The mesh on disk has the recorded version.
    Matches,
    /// The mesh folder is gone, or has no mesh.
    Missing,
    /// The mesh on disk is not the one that made the results — it was remeshed or edited.
    Changed,
    /// The study did not record a version (saved before versions existed, or the case never ran).
    NotRecorded,
}

impl MeshLink {
    pub fn label(self) -> &'static str {
        match self {
            MeshLink::Matches => ui_text::tr!("numerical_trust.study.matches"),
            MeshLink::Missing => ui_text::tr!("numerical_trust.study.missing"),
            MeshLink::Changed => ui_text::tr!("numerical_trust.study.changed_since_the_run"),
            MeshLink::NotRecorded => ui_text::tr!("numerical_trust.study.not_recorded"),
        }
    }
}

/// An `owner`/`neighbour` label list: through the header-aware (ascii or binary) reader first,
/// then as a bare ascii list for a file with no `FoamFile` header.
fn read_mesh_labels(path: &Path) -> Option<Vec<usize>> {
    if let Ok(labels) = post_processing::foam_files::read_labels(path) {
        return Some(labels);
    }
    let text = std::fs::read_to_string(path).ok()?;
    post_processing::poly_mesh::parse_owner_or_neighbour(&text).ok()
}

/// (MSH-38: the quantities collected for each study mesh, exactly as the case wrote them.)
pub(crate) fn read_final_values(case_dir: &Path) -> Result<ForceValues, String> {
    let path = find_force_coeffs_file(case_dir).ok_or_else(|| {
        ui_text::tr!("numerical_trust.study.wrote_no_forcecoeffs_file").to_string()
    })?;
    let samples = read_force_coeffs_samples(&path).ok_or_else(|| {
        ui_text::tr!("numerical_trust.study.has_an_unreadable_forcecoeffs_file").to_string()
    })?;
    let last = samples.last().ok_or_else(|| {
        ui_text::tr!("numerical_trust.study.wrote_an_empty_forcecoeffs_file").to_string()
    })?;
    Ok(ForceValues {
        cd: last.cd,
        cl: last.cl,
        cm: last.cm,
    })
}

/// TOR-07-m4G4lEn / TOR-07-oj6yD5f: the GCI, verdict, and asymptotic-range check for every
/// chosen quantity, from three completed cases. Any failure names the quantity.
pub fn compute_results(study: &ConvergenceStudy) -> Result<Vec<QuantityResult>, String> {
    if study.cases.len() != 3 {
        return Err(
            ui_text::tr!("numerical_trust.study.a_convergence_study_needs_exactly_three")
                .to_string(),
        );
    }
    // Celik's numbering is fine → coarse; the study's cases are coarse → fine.
    let ordered = [&study.cases[2], &study.cases[1], &study.cases[0]];
    let mut cell_counts = [0usize; 3];
    let mut values = [ForceValues {
        cd: 0.0,
        cl: 0.0,
        cm: 0.0,
    }; 3];
    for (i, case) in ordered.iter().enumerate() {
        cell_counts[i] = case.cell_count.ok_or_else(|| {
            ui_text::tr!("numerical_trust.study.has_no_cell_count", case = case.name)
        })?;
        values[i] = case.final_values.ok_or_else(|| {
            ui_text::tr!(
                "numerical_trust.study.has_no_final_force_coefficients",
                case = case.name
            )
        })?;
    }
    if study.quantities.is_empty() {
        return Err(
            ui_text::tr!("numerical_trust.study.no_output_quantity_was_chosen").to_string(),
        );
    }
    study
        .quantities
        .iter()
        .map(|&q| {
            let input = GciInput {
                cell_counts,
                values: [
                    q.value(&values[0]),
                    q.value(&values[1]),
                    q.value(&values[2]),
                ],
                dimension: study.dimension,
            };
            let gci = compute_gci(&input, SAFETY_FACTOR_THREE_GRID)
                .map_err(|e: GciError| format!("{}: {e}", q.label()))?;
            let verdict = verdict(gci.gci_fine21, study.tolerance_percent)
                .map_err(|e| format!("{}: {e}", q.label()))?;
            Ok(QuantityResult {
                quantity: q,
                gci,
                verdict,
                asymptotic: asymptotic_range_check(gci.asymptotic_ratio),
            })
        })
        .collect()
}

/// TOR-07-NFsnsuB / TOR-07-m4G4lEn: works through the queue in order — meshes each case that
/// has no `constant/polyMesh` yet, runs the solver, reads its cell count and final force
/// coefficients — then computes the results. `on_update` is called after every state change
/// so a caller on another thread can show progress. One failed case stops the study with a
/// named reason; no partial GCI is ever reported.
#[allow(clippy::too_many_arguments)]
pub fn run_study(
    study: &mut ConvergenceStudy,
    installation: &wsl2_bridge::OpenFoamInstallation,
    num_cores: u32,
    make_backend: &dyn Fn() -> Box<dyn Backend + Send>,
    cancelled: &AtomicBool,
    on_update: &mut dyn FnMut(&ConvergenceStudy),
) {
    // Issue #42: the study's progress in the application log — named by study and case, never
    // by a full path (Security Baseline).
    let quantities: Vec<&str> = study.quantities.iter().map(|q| q.label()).collect();
    tracing::info!(
        "Convergence study {}: started — {} meshes, refinement ratio {}, quantities {}, \
         tolerance {}%, {}D, {} core(s), OpenFOAM {}",
        study.id,
        study.cases.len(),
        study.ratio.label(),
        quantities.join(", "),
        study.tolerance_percent,
        study.dimension,
        num_cores,
        installation.version.label()
    );
    for i in 0..study.cases.len() {
        let dir = study.cases[i].dir.clone();
        let name = study.cases[i].name.clone();

        if !dir.join("constant").join("polyMesh").join("owner").exists() {
            tracing::info!("Convergence study {}: {name}: meshing", study.id);
            study.cases[i].status = CaseStatus::Meshing;
            on_update(study);
            let mut backend = make_backend();
            // A case with no `system/snappyHexMeshDict` is meshed by blockMesh alone (such as
            // the pitzDaily tutorial or an O-grid airfoil): running snappyHexMesh on it fails.
            let outcome = if dir.join("system").join("snappyHexMeshDict").is_file() {
                meshing::runner::run_mesh_sequence(
                    &mut *backend,
                    installation,
                    &dir,
                    num_cores,
                    cancelled,
                )
            } else {
                meshing::runner::run_block_mesh_sequence(
                    &mut *backend,
                    installation,
                    &dir,
                    cancelled,
                )
            };
            if outcome.cancelled || cancelled.load(Ordering::Relaxed) {
                return fail(
                    study,
                    i,
                    ui_text::tr!("numerical_trust.study.the_study_was_cancelled").to_string(),
                    StopLog::Cancelled,
                    on_update,
                );
            }
            if let Some(stage) = outcome.stage_failed {
                let why = ui_text::tr!(
                    "numerical_trust.study.failed_2",
                    name = name,
                    program = stage.program()
                );
                return fail(study, i, why.clone(), StopLog::Failed(why), on_update);
            }
        }

        // MSH-44: the result this case produces is linked to this exact mesh.
        study.cases[i].mesh_version = mesh_version(&dir).ok();
        tracing::info!("Convergence study {}: {name}: solving", study.id);
        study.cases[i].status = CaseStatus::Solving;
        on_update(study);
        let mut session = match RunSession::start(installation, &dir, make_backend(), num_cores) {
            Ok(s) => s,
            Err(e) => {
                // The message a process error carries can hold the case path (an unsafe
                // character, a path off a Windows drive): S-06 shows it; the log names only the
                // case and the kind of error.
                let (why, logged) = match e {
                    wsl2_bridge::BackendError::Unreachable { distribution } => {
                        let why = ui_text::tr!(
                            "numerical_trust.study.the_solver_could_not_start_wsl2",
                            name = name,
                            distribution = distribution
                        );
                        (why.clone(), why)
                    }
                    wsl2_bridge::BackendError::ProcessError(msg) => (
                        ui_text::tr!(
                            "numerical_trust.study.the_solver_could_not_start",
                            name = name,
                            msg = msg
                        ),
                        ui_text::tr!(
                            "numerical_trust.study.the_solver_could_not_start_process",
                            name = name
                        ),
                    ),
                };
                return fail(study, i, why, StopLog::Failed(logged), on_update);
            }
        };
        while session.status == RunStatus::Running {
            if cancelled.load(Ordering::Relaxed) {
                // A solver that could not be stopped cleanly is still named in the failure, so
                // the user knows to end it by hand before running anything else on the case —
                // and it is an ERROR in the log: a solver may still be running.
                let (mut why, mut log) = match session.cancel() {
                    Ok(()) => (
                        ui_text::tr!("numerical_trust.study.the_study_was_cancelled").to_string(),
                        StopLog::Cancelled,
                    ),
                    Err(e) => (
                        ui_text::tr!("numerical_trust.study.the_study_was_cancelled_but", e = e),
                        StopLog::Failed(ui_text::tr!(
                            "numerical_trust.study.the_study_was_cancelled_but_the",
                            name = name
                        )),
                    ),
                };
                // Issue #101: the study ends only once the stopped solver has really ended (bounded by
                // the session's own stop timeout), so nothing runs on top of it.
                while session.status == RunStatus::Running {
                    session.poll();
                    std::thread::sleep(POLL_INTERVAL);
                }
                if let Some(note) = &session.stop_note {
                    why = format!("{why}; {note}");
                    log = StopLog::Failed(ui_text::tr!(
                        "numerical_trust.study.the_study_was_cancelled_but_2",
                        name = name,
                        note = note
                    ));
                }
                return fail(study, i, why, log, on_update);
            }
            session.poll();
            // Wait between polls, as the meshing runner does, rather than spinning a core for
            // the whole solve (each poll drains every line the solver wrote meanwhile).
            std::thread::sleep(POLL_INTERVAL);
        }
        let _ = std::fs::write(dir.join("run.log"), session.log_text());
        if !matches!(session.status, RunStatus::Converged | RunStatus::Finished) {
            let why = ui_text::tr!("numerical_trust.study.the_solver_run_failed", name = name);
            return fail(study, i, why.clone(), StopLog::Failed(why), on_update);
        }

        // `read_cell_count` and `read_final_values` name the file, never its path.
        let cell_count = match read_cell_count(&dir) {
            Ok(n) => n,
            Err(why) => {
                let why = format!("{name} {why}");
                return fail(study, i, why.clone(), StopLog::Failed(why), on_update);
            }
        };
        let values = match read_final_values(&dir) {
            Ok(v) => v,
            Err(why) => {
                let why = format!("{name} {why}");
                return fail(study, i, why.clone(), StopLog::Failed(why), on_update);
            }
        };
        study.cases[i].cell_count = Some(cell_count);
        study.cases[i].final_values = Some(values);
        study.cases[i].status = CaseStatus::Done;
        tracing::info!(
            "Convergence study {}: {name}: done ({cell_count} cells)",
            study.id
        );
        on_update(study);
    }

    match compute_results(study) {
        Ok(results) => {
            for r in &results {
                let line = ui_text::tr!(
                    "numerical_trust.study.convergence_study_finished_gci_fine",
                    id = study.id,
                    label = r.quantity.label(),
                    gci_fine21 = format!("{:.3}", r.gci.gci_fine21 * 100.0),
                    p = format!("{:.3}", r.gci.p),
                    tr = if r.verdict.pass {
                        ui_text::tr!("numerical_trust.study.pass")
                    } else {
                        ui_text::tr!("numerical_trust.study.fail")
                    },
                    tolerance_percent = r.verdict.tolerance_percent,
                    tr2 = if r.asymptotic.pass {
                        "met"
                    } else {
                        ui_text::tr!("numerical_trust.study.not_met")
                    },
                    ratio = format!("{:.4}", r.asymptotic.ratio)
                );
                if r.verdict.pass {
                    tracing::info!("{line}");
                } else {
                    tracing::warn!("{line}");
                }
            }
            study.results = results;
        }
        Err(why) => {
            tracing::error!(
                "Convergence study {}: failed — the GCI could not be computed: {why}",
                study.id
            );
            study.failure = Some(why);
        }
    }
    on_update(study);
}

/// Issue #42: how a stopped study is logged — chosen by what happened, never by matching the
/// message, and always with text that holds no path (Security Baseline). The study's own
/// `failure`, shown to the user, may say more.
enum StopLog {
    /// The user cancelled and everything stopped: WARN.
    Cancelled,
    /// Anything else — a failed stage, or a cancel that left the solver running: ERROR, with
    /// this path-free reason.
    Failed(String),
}

/// Records why the study stopped at case `index` (`why`, shown on S-06) and logs it as `log`
/// says (issue #42).
fn fail(
    study: &mut ConvergenceStudy,
    index: usize,
    why: String,
    log: StopLog,
    on_update: &mut dyn FnMut(&ConvergenceStudy),
) {
    match log {
        StopLog::Cancelled => tracing::warn!(
            "Convergence study {}: stopped — the study was cancelled",
            study.id
        ),
        StopLog::Failed(reason) => {
            tracing::error!("Convergence study {}: failed — {reason}", study.id)
        }
    }
    study.cases[index].status = CaseStatus::Failed(why.clone());
    study.failure = Some(why);
    on_update(study);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use std::sync::{Arc, Mutex};
    use stub_backend::StubBackend;
    use wsl2_bridge::BackendError;

    /// What the fake solver writes for a case, by case name: its cell count and final values.
    pub type PerCase = Arc<dyn Fn(&str) -> (usize, ForceValues) + Send + Sync>;

    pub fn unique_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "orion-numerical-trust-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Writes an OpenFOAM `owner` file for a mesh of `cells` cells (one face per cell).
    pub fn write_owner(case_dir: &Path, cells: usize) {
        let dir = case_dir.join("constant").join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        let mut text = format!("{cells}\n(\n");
        for i in 0..cells {
            text.push_str(&format!("{i}\n"));
        }
        text.push_str(")\n");
        std::fs::write(dir.join("owner"), text).unwrap();
    }

    /// Writes an OpenFOAM 11 `forceCoeffs.dat` whose last row carries `cd`/`cl`/`cm`.
    pub fn write_force_coeffs(case_dir: &Path, cd: f64, cl: f64, cm: f64) {
        let dir = case_dir
            .join("postProcessing")
            .join("forceCoeffs")
            .join("0");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("forceCoeffs.dat"),
            format!("# Time Cm Cd Cl Cl(f) Cl(r)\n1 0 1 1 0 0\n2 {cm} {cd} {cl} 0 0\n"),
        )
        .unwrap();
    }

    /// A minimal case: a 20³ background block, an initial-conditions `0/` directory, and a
    /// solver output directory that must not be copied.
    pub fn write_base_case(case_dir: &Path, cells: usize) {
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        std::fs::create_dir_all(case_dir.join("0")).unwrap();
        std::fs::create_dir_all(case_dir.join("100")).unwrap();
        std::fs::write(
            case_dir.join("0").join("U"),
            "internalField uniform (1 0 0);\n",
        )
        .unwrap();
        std::fs::write(
            case_dir.join("system").join("blockMeshDict"),
            "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (20 20 20) simpleGrading (1 1 1)\n);\n",
        )
        .unwrap();
        std::fs::write(
            case_dir.join("system").join("controlDict"),
            "endTime 1000;\n",
        )
        .unwrap();
        write_owner(case_dir, cells);
        write_boundary(
            case_dir,
            &[("inlet", "patch"), ("outlet", "patch"), ("walls", "wall")],
        );
    }

    /// Writes `constant/polyMesh/boundary` in OpenFOAM's format with the given `(name, type)`
    /// patches.
    pub fn write_boundary(case_dir: &Path, patches: &[(&str, &str)]) {
        let dir = case_dir.join("constant").join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        let mut text = format!(
            "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       \
             polyBoundaryMesh;\n    object      boundary;\n}}\n\n{}\n(\n",
            patches.len()
        );
        for (i, (name, kind)) in patches.iter().enumerate() {
            text.push_str(&format!(
                "    {name}\n    {{\n        type            {kind};\n        nFaces          \
                 10;\n        startFace       {};\n    }}\n",
                100 + 10 * i
            ));
        }
        text.push_str(")\n");
        std::fs::write(dir.join("boundary"), text).unwrap();
    }

    /// The solver a fake backend stands in for: on `blockMesh` it writes a mesh with the cell
    /// count for that case, and on its solver (`simpleFoam` or `foamRun`) it writes that case's final force
    /// coefficients — as the real utilities would write to the same files. Every
    /// `(program, case)` started is recorded so a test can see what was queued and run.
    pub struct FakeSolver {
        pub inner: StubBackend,
        pub started: Arc<Mutex<Vec<(String, String)>>>,
        pub per_case: PerCase,
    }

    impl Backend for FakeSolver {
        fn start(
            &mut self,
            distribution: &str,
            program: &str,
            args: &[String],
        ) -> Result<(), BackendError> {
            let case = args
                .iter()
                .position(|a| a == "-case")
                .and_then(|i| args.get(i + 1))
                .cloned()
                .unwrap_or_default();
            // The mesher and solver pass the case as a WSL path (`/mnt/<drive>/…`, via
            // `windows_to_wsl_path`); the files the real utilities would write land in the
            // Windows case folder that path names.
            let case = wsl2_bridge::wsl_to_windows_path(&case)
                .unwrap_or_else(|| std::path::PathBuf::from(&case));
            let case_name = Path::new(&case)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let (cells, values) = (self.per_case)(&case_name);
            if program == "blockMesh" {
                write_owner(Path::new(&case), cells);
            }
            // Either version's solver (Epic 5VCJdAl): v2406 `simpleFoam`, OpenFOAM 11 `foamRun`.
            if program == "simpleFoam" || program == "foamRun" {
                write_force_coeffs(Path::new(&case), values.cd, values.cl, values.cm);
            }
            self.started
                .lock()
                .unwrap()
                .push((program.to_string(), case_name));
            self.inner.start(distribution, program, args)
        }
        fn poll_output(&mut self) -> Vec<String> {
            self.inner.poll_output()
        }
        fn try_wait(&mut self) -> Option<Result<i32, BackendError>> {
            self.inner.try_wait()
        }
        fn cancel(&mut self) -> Result<(), BackendError> {
            self.inner.cancel()
        }
    }

    /// A 2:1 manufactured solution φ(h) = φ∞ + C·h², with mesh-0 = 1 000, mesh-1 = 8 000 and
    /// mesh-2 = 64 000 cells.
    pub fn manufactured(case_name: &str) -> (usize, ForceValues) {
        let cells = match case_name {
            "mesh-0" => 1_000,
            "mesh-1" => 8_000,
            _ => 64_000,
        };
        let h2 = (cells as f64).powf(-2.0 / 3.0);
        (
            cells,
            ForceValues {
                cd: 0.30 + 4.0 * h2,
                cl: 0.80 - 6.0 * h2,
                cm: -0.05 + 1.0 * h2,
            },
        )
    }

    pub fn fake_factory(
        started: Arc<Mutex<Vec<(String, String)>>>,
        per_case: PerCase,
    ) -> impl Fn() -> Box<dyn Backend + Send> {
        move || {
            Box::new(FakeSolver {
                inner: StubBackend::new().with_exit_code(0),
                started: Arc::clone(&started),
                per_case: Arc::clone(&per_case),
            })
        }
    }

    pub fn v2406() -> wsl2_bridge::OpenFoamInstallation {
        wsl2_bridge::OpenFoamInstallation::new(
            "Ubuntu",
            "/usr/lib/openfoam/openfoam2406",
            wsl2_bridge::OpenFoamVersion::V2406,
        )
    }

    pub fn v11() -> wsl2_bridge::OpenFoamInstallation {
        wsl2_bridge::OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            wsl2_bridge::OpenFoamVersion::V11,
        )
    }

    /// TOR-04-YpbpMsh: every study mesh and every study run uses the chosen installation — with
    /// OpenFOAM 11 chosen, each run is `foamRun -solver incompressibleFluid` in its
    /// distribution; with v2406 chosen (the NFsnsuB test below), `simpleFoam`.
    #[test]
    fn test_tor_04_ypbpmsh_study_runs_use_the_chosen_installation() {
        let root = unique_dir("ypbpmsh");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        let dirs = prepare_study(
            &base,
            &root.join("convergence-study-1"),
            RefinementRatio::Sqrt2,
        )
        .unwrap();
        let mut study = ConvergenceStudy::new(
            1,
            &base,
            dirs,
            RefinementRatio::Sqrt2,
            vec![OutputQuantity::Cd],
            3.0,
        );
        let started = Arc::new(Mutex::new(Vec::new()));
        let factory = fake_factory(Arc::clone(&started), Arc::new(manufactured));
        run_study(
            &mut study,
            &v11(),
            1,
            &factory,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let started = started.lock().unwrap().clone();
        for case in ["mesh-0", "mesh-1", "mesh-2"] {
            assert!(
                started.iter().any(|(p, c)| p == "foamRun" && c == case),
                "{case}: {started:?}"
            );
        }
        assert!(!started.iter().any(|(p, _)| p == "simpleFoam"));
        assert!(study.cases.iter().all(|c| c.status == CaseStatus::Done));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// TOR-07-NFsnsuB: Given a case and a chosen refinement ratio of √2, When the study is
    /// confirmed, Then two additional meshes are generated at that ratio (28³ and 40³
    /// background blocks from the 20³ original, each meshed by blockMesh) And all three runs
    /// (original plus two) are queued — and then run by the solver.
    #[test]
    fn test_tor_07_nfsnsub_root2_ratio_generates_two_meshes_and_queues_three_runs() {
        let root = unique_dir("nfsnsub");
        let base = root.join("case");
        write_base_case(&base, 1_000);

        let dirs = prepare_study(
            &base,
            &root.join("convergence-study-1"),
            RefinementRatio::Sqrt2,
        )
        .unwrap();
        let block = |d: &Path| std::fs::read_to_string(d.join("system/blockMeshDict")).unwrap();
        assert!(block(&dirs[0]).contains("(20 20 20)"));
        assert!(
            block(&dirs[1]).contains("(28 28 28)"),
            "{}",
            block(&dirs[1])
        );
        assert!(
            block(&dirs[2]).contains("(40 40 40)"),
            "{}",
            block(&dirs[2])
        );
        // The original keeps its mesh; the refined copies must be meshed again.
        assert!(dirs[0].join("constant/polyMesh/owner").exists());
        assert!(!dirs[1].join("constant/polyMesh").exists());
        assert!(!dirs[2].join("constant/polyMesh").exists());
        // Initial conditions copied, solver output not.
        assert!(dirs[1].join("0/U").exists());
        assert!(!dirs[1].join("100").exists());

        let mut study = ConvergenceStudy::new(
            1,
            &base,
            dirs,
            RefinementRatio::Sqrt2,
            vec![OutputQuantity::Cd],
            3.0,
        );
        assert_eq!(study.cases.len(), 3);
        assert!(study.cases.iter().all(|c| c.status == CaseStatus::Queued));

        let started = Arc::new(Mutex::new(Vec::new()));
        let factory = fake_factory(Arc::clone(&started), Arc::new(manufactured));
        let mut updates = 0;
        run_study(
            &mut study,
            &v2406(),
            1,
            &factory,
            &AtomicBool::new(false),
            &mut |_| updates += 1,
        );
        let started = started.lock().unwrap().clone();
        let ran =
            |program: &str, case: &str| started.iter().any(|(p, c)| p == program && c == case);
        assert!(!ran("blockMesh", "mesh-0"), "the original is not re-meshed");
        assert!(ran("blockMesh", "mesh-1"));
        assert!(ran("blockMesh", "mesh-2"));
        // The base case has no snappyHexMeshDict, so its refined copies are meshed by blockMesh
        // alone (running snappyHexMesh on them fails; real v2406 airfoil study).
        assert!(!ran("snappyHexMesh", "mesh-1"), "{started:?}");
        assert!(!ran("snappyHexMesh", "mesh-2"), "{started:?}");
        for case in ["mesh-0", "mesh-1", "mesh-2"] {
            assert!(
                ran("simpleFoam", case),
                "{case} was not solved: {started:?}"
            );
        }
        assert!(updates >= 6);
        assert!(
            study.cases.iter().all(|c| c.status == CaseStatus::Done),
            "{:?}",
            study.cases
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A solver that keeps running and cannot be stopped cleanly.
    struct UnstoppableSolver(StubBackend);

    impl Backend for UnstoppableSolver {
        fn start(
            &mut self,
            distribution: &str,
            program: &str,
            args: &[String],
        ) -> Result<(), BackendError> {
            self.0.start(distribution, program, args)
        }
        fn poll_output(&mut self) -> Vec<String> {
            self.0.poll_output()
        }
        fn try_wait(&mut self) -> Option<Result<i32, BackendError>> {
            self.0.try_wait()
        }
        fn cancel(&mut self) -> Result<(), BackendError> {
            Err(BackendError::ProcessError(
                "the process did not exit".to_string(),
            ))
        }
        fn force_stop(&mut self) -> Result<(), BackendError> {
            self.0.force_stop()
        }
    }

    /// Cancelling a study mid-solve stops the run; when the solver cannot be stopped cleanly,
    /// the study's failure says so (with the next action) instead of dropping the error.
    #[test]
    fn test_cancel_during_solve_names_a_solver_that_could_not_be_stopped() {
        let root = unique_dir("cancel-unstoppable");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        let dirs = prepare_study(
            &base,
            &root.join("convergence-study-1"),
            RefinementRatio::Two,
        )
        .unwrap();
        let mut study = ConvergenceStudy::new(
            1,
            &base,
            dirs,
            RefinementRatio::Two,
            vec![OutputQuantity::Cd],
            3.0,
        );
        let cancelled = AtomicBool::new(false);
        let factory = || -> Box<dyn Backend + Send> {
            Box::new(UnstoppableSolver(StubBackend::new().with_keeps_running()))
        };
        run_study(&mut study, &v2406(), 1, &factory, &cancelled, &mut |s| {
            if s.cases[0].status == CaseStatus::Solving {
                cancelled.store(true, Ordering::Relaxed);
            }
        });
        let failure = study.failure.clone().unwrap_or_default();
        assert!(failure.contains("the study was cancelled"), "{failure}");
        assert!(
            failure.contains("the solver could not be stopped cleanly"),
            "{failure}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Runs `f` with a plain-text `tracing` subscriber (no time, no colour) collecting every
    /// event this thread logs at DEBUG or above; returns the log text.
    ///
    /// One process-wide subscriber (installed once, the way the app installs its own) writes
    /// each event into the emitting thread's capture buffer — so whether a callsite is enabled
    /// never depends on which tests ran first on other threads (a thread-local `with_default`
    /// subscriber raced tracing's callsite-interest cache and made these tests flaky). Events
    /// on a thread that is not capturing are dropped.
    fn captured_log(f: impl FnOnce()) -> String {
        use std::cell::RefCell;
        thread_local! {
            static CAPTURE: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
        }
        struct ThreadCapture;
        impl std::io::Write for ThreadCapture {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                CAPTURE.with(|c| {
                    if let Some(out) = c.borrow_mut().as_mut() {
                        out.extend_from_slice(buf);
                    }
                });
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        static INSTALL: std::sync::Once = std::sync::Once::new();
        INSTALL.call_once(|| {
            let subscriber = tracing_subscriber::fmt()
                .with_writer(|| ThreadCapture)
                .with_ansi(false)
                .without_time()
                .with_target(false)
                .with_max_level(tracing::Level::DEBUG)
                .finish();
            tracing::subscriber::set_global_default(subscriber)
                .expect("no other global subscriber in this test binary");
        });
        CAPTURE.with(|c| *c.borrow_mut() = Some(Vec::new()));
        f();
        let bytes = CAPTURE.with(|c| c.borrow_mut().take()).unwrap_or_default();
        String::from_utf8(bytes).unwrap()
    }

    /// The log line containing `text`, which must be logged at `level`.
    fn logged<'a>(log: &'a str, level: &str, text: &str) -> &'a str {
        let line = log
            .lines()
            .find(|l| l.contains(text))
            .unwrap_or_else(|| panic!("no log line with {text:?}:\n{log}"));
        assert!(
            line.trim_start().starts_with(level),
            "{text:?} logged at the wrong level: {line}"
        );
        line
    }

    /// Issue #42: a study that completes logs, at INFO, its start (settings), the preparation,
    /// each case's mesh and solve stages and cell count, and the final GCI and verdict of every
    /// quantity — naming the study and the case, never a full path (Security Baseline).
    #[test]
    fn test_issue_42_completed_study_is_logged() {
        let root = unique_dir("log-complete");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        let log = captured_log(|| {
            let dirs = prepare_study(
                &base,
                &root.join("convergence-study-1"),
                RefinementRatio::Two,
            )
            .unwrap();
            let mut study = ConvergenceStudy::new(
                1,
                &base,
                dirs,
                RefinementRatio::Two,
                vec![OutputQuantity::Cd, OutputQuantity::Cl],
                3.0,
            );
            let factory = fake_factory(Arc::new(Mutex::new(Vec::new())), Arc::new(manufactured));
            run_study(
                &mut study,
                &v2406(),
                1,
                &factory,
                &AtomicBool::new(false),
                &mut |_| {},
            );
            assert!(study.is_complete(), "{:?}", study.failure);
        });
        logged(&log, "INFO", "Convergence study 1: preparing the meshes");
        logged(
            &log,
            "INFO",
            "Convergence study 1: the three case copies are ready",
        );
        let start = logged(&log, "INFO", "Convergence study 1: started");
        for part in [
            "3 meshes",
            "refinement ratio 2.0",
            "quantities Cd, Cl",
            "tolerance 3%",
            "3D",
            "1 core(s)",
        ] {
            assert!(start.contains(part), "{part:?} missing: {start}");
        }
        // mesh-0 keeps the original mesh; the two refined copies are meshed.
        assert!(!log.contains("mesh-0: meshing"), "{log}");
        for case in ["mesh-1", "mesh-2"] {
            logged(
                &log,
                "INFO",
                &format!("Convergence study 1: {case}: meshing"),
            );
        }
        for case in ["mesh-0", "mesh-1", "mesh-2"] {
            logged(
                &log,
                "INFO",
                &format!("Convergence study 1: {case}: solving"),
            );
            logged(
                &log,
                "INFO",
                &format!("Convergence study 1: {case}: done ("),
            );
        }
        for q in ["Cd", "Cl"] {
            let line = logged(
                &log,
                "INFO",
                &format!("Convergence study 1: finished — {q}: GCI"),
            );
            assert!(line.contains("verdict Pass (tolerance 3%)"), "{line}");
            assert!(line.contains("observed order p = 2.000"), "{line}");
        }
        let root_text = root.to_string_lossy();
        assert!(
            !log.contains(root_text.as_ref()),
            "a full path was logged:\n{log}"
        );
        assert!(!log.contains("orion-numerical-trust"), "{log}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Issue #42: a study that fails logs the named reason at ERROR; one the user cancels logs
    /// it at WARN; a case that cannot be prepared logs why at ERROR — none with a full path.
    #[test]
    fn test_issue_42_failed_cancelled_and_unprepared_studies_are_logged() {
        let root = unique_dir("log-fail");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        let dirs = prepare_study(
            &base,
            &root.join("convergence-study-1"),
            RefinementRatio::Two,
        )
        .unwrap();
        let study = ConvergenceStudy::new(
            1,
            &base,
            dirs,
            RefinementRatio::Two,
            vec![OutputQuantity::Cd],
            3.0,
        );

        // A solver that never writes force coefficients.
        let log = captured_log(|| {
            let mut s = study.clone();
            let factory =
                || -> Box<dyn Backend + Send> { Box::new(StubBackend::new().with_exit_code(0)) };
            run_study(
                &mut s,
                &v2406(),
                1,
                &factory,
                &AtomicBool::new(false),
                &mut |_| {},
            );
        });
        logged(
            &log,
            "ERROR",
            "Convergence study 1: failed — mesh-0 wrote no forceCoeffs file",
        );

        // Cancelled while mesh-0 solves.
        let log = captured_log(|| {
            let mut s = study.clone();
            let cancelled = AtomicBool::new(false);
            let factory =
                || -> Box<dyn Backend + Send> { Box::new(StubBackend::new().with_keeps_running()) };
            run_study(&mut s, &v2406(), 1, &factory, &cancelled, &mut |s| {
                if s.cases[0].status == CaseStatus::Solving {
                    cancelled.store(true, Ordering::Relaxed);
                }
            });
        });
        logged(
            &log,
            "WARN",
            "Convergence study 1: stopped — the study was cancelled",
        );

        // A case with no blockMeshDict cannot be prepared.
        let bare = root.join("bare");
        std::fs::create_dir_all(&bare).unwrap();
        let log = captured_log(|| {
            assert!(prepare_study(
                &bare,
                &root.join("convergence-study-2"),
                RefinementRatio::Two
            )
            .is_err());
        });
        logged(
            &log,
            "ERROR",
            "Convergence study 2: could not prepare the meshes — the case has \
             no readable system/blockMeshDict",
        );

        // Cancelled, but the solver could not be stopped: it may still be running — ERROR.
        let log = captured_log(|| {
            let mut s = study.clone();
            let cancelled = AtomicBool::new(false);
            let factory = || -> Box<dyn Backend + Send> {
                Box::new(UnstoppableSolver(StubBackend::new().with_keeps_running()))
            };
            run_study(&mut s, &v2406(), 1, &factory, &cancelled, &mut |s| {
                if s.cases[0].status == CaseStatus::Solving {
                    cancelled.store(true, Ordering::Relaxed);
                }
            });
        });
        logged(
            &log,
            "ERROR",
            "Convergence study 1: failed — mesh-0: the study was cancelled, but the solver could \
             not be stopped cleanly and may still be running",
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Issue #42 (review): a solver start error whose message holds the case path — here a
    /// path with a shell metacharacter, refused by `RunSession::start` — logs the case and the
    /// kind of error only; the study's failure (shown on S-06) keeps the full message.
    #[test]
    fn test_issue_42_start_error_with_a_path_logs_no_path() {
        let root = unique_dir("log-path");
        let unsafe_dir = root.join("proj&co");
        let cases: [PathBuf; 3] = ["mesh-0", "mesh-1", "mesh-2"].map(|n| unsafe_dir.join(n));
        for case in &cases {
            write_base_case(case, 1_000);
        }
        let mut study = ConvergenceStudy::new(
            7,
            &unsafe_dir.join("case"),
            cases,
            RefinementRatio::Two,
            vec![OutputQuantity::Cd],
            3.0,
        );
        let log = captured_log(|| {
            let factory =
                || -> Box<dyn Backend + Send> { Box::new(StubBackend::new().with_exit_code(0)) };
            run_study(
                &mut study,
                &v2406(),
                1,
                &factory,
                &AtomicBool::new(false),
                &mut |_| {},
            );
        });
        logged(
            &log,
            "ERROR",
            "Convergence study 7: failed — mesh-0: the solver could not start (process error)",
        );
        assert!(!log.contains("proj&co"), "a path was logged:\n{log}");
        assert!(!log.contains(root.to_string_lossy().as_ref()), "{log}");
        let failure = study.failure.clone().unwrap_or_default();
        assert!(
            failure.contains("proj&co"),
            "S-06 still names it: {failure}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// TOR-07-m4G4lEn: Given three completed runs at three mesh refinements in a 2:1 ratio
    /// sequence, When the convergence study completes, Then a GCI is computed for each chosen
    /// output quantity (Cd and Cl), and the manufactured solution's order (2) is recovered.
    #[test]
    fn test_tor_07_m4g4len_study_completes_with_gci_per_chosen_quantity() {
        let root = unique_dir("m4g4len");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        let dirs = prepare_study(
            &base,
            &root.join("convergence-study-1"),
            RefinementRatio::Two,
        )
        .unwrap();
        let mut study = ConvergenceStudy::new(
            1,
            &base,
            dirs,
            RefinementRatio::Two,
            vec![OutputQuantity::Cd, OutputQuantity::Cl],
            3.0,
        );
        let factory = fake_factory(Arc::new(Mutex::new(Vec::new())), Arc::new(manufactured));
        run_study(
            &mut study,
            &v2406(),
            1,
            &factory,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(study.is_complete(), "{:?}", study.failure);
        assert_eq!(study.results.len(), 2);
        assert_eq!(study.results[0].quantity, OutputQuantity::Cd);
        assert_eq!(study.results[1].quantity, OutputQuantity::Cl);
        for r in &study.results {
            assert!((r.gci.p - 2.0).abs() < 1e-9, "p = {}", r.gci.p);
            assert!((r.gci.r21 - 2.0).abs() < 1e-9);
            assert!(r.gci.gci_fine21 > 0.0);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_run_study_case_failure_marks_study_failed_with_named_case() {
        let root = unique_dir("fail");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        let dirs = prepare_study(
            &base,
            &root.join("convergence-study-1"),
            RefinementRatio::Two,
        )
        .unwrap();
        let mut study = ConvergenceStudy::new(
            1,
            &base,
            dirs,
            RefinementRatio::Two,
            vec![OutputQuantity::Cd],
            3.0,
        );
        // A solver that never writes force coefficients (no forces function object).
        let factory =
            || -> Box<dyn Backend + Send> { Box::new(StubBackend::new().with_exit_code(0)) };
        // mesh-0 already has a mesh, so the first failure is its missing forceCoeffs file.
        run_study(
            &mut study,
            &v2406(),
            1,
            &factory,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert_eq!(
            study.failure.as_deref(),
            Some("mesh-0 wrote no forceCoeffs file")
        );
        assert!(matches!(study.cases[0].status, CaseStatus::Failed(_)));
        assert_eq!(study.cases[1].status, CaseStatus::Queued);
        assert!(study.results.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// UX Baseline (operations over 10 s are cancellable): a cancel stops the copy with a
    /// named `Interrupted` error and copies no mesh files, and the planned directories match
    /// the ones a full preparation produces.
    #[test]
    fn test_prepare_study_cancelled_stops_copy_with_named_error() {
        let root = unique_dir("prep-cancel");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        let study_dir = root.join("convergence-study-1");

        let err = prepare_study_cancellable(
            &base,
            &study_dir,
            RefinementRatio::Two,
            &AtomicBool::new(true),
        )
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        assert_eq!(err.to_string(), "the study was cancelled");
        assert!(!study_dir.join("mesh-0/constant/polyMesh/owner").exists());

        let dirs = prepare_study(&base, &study_dir, RefinementRatio::Two).unwrap();
        assert_eq!(dirs, planned_case_dirs(&study_dir));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Issue #101 review: a study does not copy an original case that has an unconfirmed
    /// process.
    #[test]
    fn test_issue_101_an_original_case_with_an_unconfirmed_process_is_not_copied() {
        let root = unique_dir("prep-unconfirmed");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        wsl2_bridge::mark_unconfirmed(&base).unwrap();
        let study_dir = root.join("convergence-study-1");
        let err = prepare_study(&base, &study_dir, RefinementRatio::Two).unwrap_err();
        assert!(err.to_string().contains("wsl --shutdown"), "{err}");
        assert!(!study_dir.exists(), "nothing was copied");
        wsl2_bridge::clear_unconfirmed(&base).unwrap();
        assert!(prepare_study(&base, &study_dir, RefinementRatio::Two).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A corrupt owner file naming a cell index beyond the face count (here `usize::MAX`,
    /// whose `+ 1` would overflow) is a named error, never a cell count.
    #[test]
    fn test_read_cell_count_rejects_out_of_range_owner_index() {
        let root = unique_dir("owner-corrupt");
        let dir = root.join("constant").join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("owner"), format!("2\n(\n0\n{}\n)\n", usize::MAX)).unwrap();
        let err = read_cell_count(&root).unwrap_err();
        assert!(err.contains("corrupt mesh owner file"), "{err}");
        write_owner(&root, 5);
        assert_eq!(read_cell_count(&root), Ok(5));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The highest-numbered cell owns a face only if it touches the boundary; an interior last
    /// cell appears only in `neighbour`, so it must count too. Here 3 cells in a row, the last
    /// face list ordered so cell 2 never owns a face: owner max is 1, but there are 3 cells.
    #[test]
    fn test_read_cell_count_counts_a_cell_that_appears_only_as_neighbour() {
        let root = unique_dir("owner-neighbour");
        let dir = root.join("constant").join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("owner"), "4\n(\n0\n1\n0\n1\n)\n").unwrap();
        std::fs::write(dir.join("neighbour"), "2\n(\n1\n2\n)\n").unwrap();
        assert_eq!(read_cell_count(&root), Ok(3));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MSH-37: a study makes three meshes whose cell counts grow by the chosen ratio within
    /// 5 % per direction: a three-block background mesh refined by √2 and by 2. A background
    /// too coarse to refine evenly by √2 (3 cells → 4) is refused before anything is copied,
    /// naming the fix, and the same case refines by 2 exactly.
    #[test]
    fn test_msh_37_three_meshes_have_the_refinement_ratio_within_5_percent() {
        let root = unique_dir("msh37");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        std::fs::write(
            base.join("system/blockMeshDict"),
            "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (40 16 12) simpleGrading (1 1 1)\n    \
             hex (1 8 9 2 5 10 11 6) (60 16 12) simpleGrading (4 1 1)\n    \
             hex (8 12 13 9 10 14 15 11) (25 16 12) simpleGrading (1 1 1)\n);\n",
        )
        .unwrap();
        for (n, ratio) in RefinementRatio::ALL.iter().enumerate() {
            let study_dir = root.join(format!("convergence-study-{n}"));
            let dirs = prepare_study(&base, &study_dir, *ratio).unwrap();
            assert_eq!(dirs.len(), 3);
            let counts: Vec<u64> = std::iter::once(base.join("system/blockMeshDict"))
                .chain(dirs[1..].iter().map(|d| d.join("system/blockMeshDict")))
                .map(|p| {
                    meshing::case_writer::block_mesh_cell_count(
                        &std::fs::read_to_string(p).unwrap(),
                    )
                    .unwrap()
                })
                .collect();
            assert_eq!(counts[0], (40 + 60 + 25) * 16 * 12);
            for r in achieved_ratios(&counts, 3) {
                assert!(
                    (r / ratio.value() - 1.0).abs() <= CELL_RATIO_TOLERANCE,
                    "{ratio:?}: {counts:?} gives {r}"
                );
            }
        }

        std::fs::write(
            base.join("system/blockMeshDict"),
            "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (3 3 3) simpleGrading (1 1 1)\n);\n",
        )
        .unwrap();
        let refused = root.join("convergence-study-coarse");
        let err = prepare_study(&base, &refused, RefinementRatio::Sqrt2).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let text = err.to_string();
        assert!(
            text.contains("too coarse to refine by √2 (1.41) evenly"),
            "{text}"
        );
        assert!(text.contains("Choose the ratio 2.0"), "{text}");
        assert!(!refused.exists(), "nothing is copied");
        prepare_study(&base, &refused, RefinementRatio::Two).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_prepare_study_without_block_mesh_dict_is_named_error() {
        let root = unique_dir("nodict");
        std::fs::create_dir_all(root.join("case")).unwrap();
        let err =
            prepare_study(&root.join("case"), &root.join("s"), RefinementRatio::Two).unwrap_err();
        assert!(err.to_string().contains("system/blockMeshDict"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Issue #40: a study started now covers the latest run that solved its base case on its
    /// current mesh — never a run of another case or with no recorded case — and is refused,
    /// named, when there is no such run, when that run failed, was stopped or is still running,
    /// when the case has no mesh, or when the case was re-meshed after the run started. A file
    /// the run's own parallel reconstruct adds to `constant/polyMesh` (OpenFOAM 11's `cellProc`)
    /// is not a re-mesh.
    #[test]
    fn test_issue_40_covered_run_is_the_latest_finished_run_on_the_current_mesh() {
        use run_control::history::{RunHistory, RunRecord, RunSource, RunStatusRecord};
        use std::time::{Duration, SystemTime};
        let root = unique_dir("covered-run");
        let base = root.join("case");
        let mesh = base.join("constant").join("polyMesh");
        std::fs::create_dir_all(&mesh).unwrap();
        let now = SystemTime::now();
        let hour_ago = now - Duration::from_secs(3600);
        let set_time = |file: &str, time: SystemTime| {
            let path = mesh.join(file);
            if !path.exists() {
                std::fs::write(&path, "x").unwrap();
            }
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(time)
                .unwrap();
        };
        for file in MESH_FILES {
            set_time(file, hour_ago);
        }
        let at = |t: SystemTime| change_history::rfc3339_from_system_time(t);
        let run = |id: &str, case: Option<&Path>, status: RunStatusRecord| RunRecord {
            inputs: None,
            id: id.to_string(),
            started_at: at(now - Duration::from_secs(1800)),
            status,
            source: RunSource::Interactive,
            log_path: None,
            locked: false,
            case_dir: case.map(Path::to_path_buf),
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        };
        let other = root.join("other");
        let mut runs = RunHistory {
            records: vec![
                run("run-1", Some(&base), RunStatusRecord::Converged),
                run("run-2", Some(&base), RunStatusRecord::Converged),
                run("run-3", Some(&other), RunStatusRecord::Failed),
                run("run-4", None, RunStatusRecord::Failed),
            ],
        };
        assert_eq!(covered_run(&runs, &base), Ok("run-2".to_string()));
        // OpenFOAM 11's reconstructPar of a parallel run writes cellProc after the run started.
        set_time("cellProc", now);
        assert_eq!(covered_run(&runs, &base), Ok("run-2".to_string()));
        // Exited 0 without meeting its criteria still used this mesh.
        runs.records[1].status = RunStatusRecord::Finished;
        assert_eq!(covered_run(&runs, &base), Ok("run-2".to_string()));

        for (status, label) in [
            (RunStatusRecord::Failed, "Failed"),
            (RunStatusRecord::Stopped, "Stopped"),
            (RunStatusRecord::Running, "Running"),
        ] {
            runs.records[1].status = status;
            let refusal = covered_run(&runs, &base).unwrap_err();
            assert_eq!(
                refusal,
                CoverRefusal::RunNotFinished {
                    run_id: "run-2".to_string(),
                    status: runs.records[1].status.label().to_string(),
                }
            );
            assert!(refusal.to_string().contains("(run-2)"), "{refusal}");
            assert!(refusal.to_string().contains(label), "{refusal}");
            assert!(refusal.next_action().contains("Run & Monitoring"));
        }
        runs.records[1].status = RunStatusRecord::Converged;

        // Re-meshed after the run: refused, even though the run converged.
        set_time("points", now);
        let refusal = covered_run(&runs, &base).unwrap_err();
        assert_eq!(
            refusal,
            CoverRefusal::ReMeshed {
                run_id: "run-2".to_string()
            }
        );
        assert!(refusal.to_string().contains("re-meshed"), "{refusal}");

        std::fs::remove_dir_all(&mesh).unwrap();
        assert_eq!(covered_run(&runs, &base), Err(CoverRefusal::NoMesh));
        runs.records
            .retain(|r| r.case_dir.as_deref() != Some(base.as_path()));
        assert_eq!(covered_run(&runs, &base), Err(CoverRefusal::NoRun));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Issue #40: the store finds the latest completed study of the case covering a given run;
    /// a study without a run (one saved before studies recorded it) covers no run, and reads
    /// back from an older study file as such.
    #[test]
    fn test_issue_40_latest_completed_study_for_a_run() {
        let base = Path::new("case");
        let study = |id: u32, run: Option<&str>| {
            let mut s = crate::credibility::tests::completed_study(base).covering(None);
            s.id = id;
            s.covering(run.map(str::to_string))
        };
        let store = StudyStore {
            studies: vec![
                study(1, Some("run-1")),
                study(2, Some("run-2")),
                study(3, Some("run-1")),
                study(4, None),
            ],
        };
        assert_eq!(
            store.latest_completed_for_run(base, "run-1").map(|s| s.id),
            Some(3)
        );
        assert_eq!(
            store.latest_completed_for_run(base, "run-2").map(|s| s.id),
            Some(2)
        );
        assert!(store.latest_completed_for_run(base, "run-9").is_none());
        assert!(store
            .latest_completed_for_run(Path::new("other"), "run-1")
            .is_none());
        // A study file written before `run_id` existed.
        let mut json = serde_json::to_value(study(5, None)).unwrap();
        json.as_object_mut().unwrap().remove("run_id");
        let old: ConvergenceStudy = serde_json::from_value(json).unwrap();
        assert_eq!(old.run_id, None);
    }

    /// A pitzDaily-like 2D blockMeshDict: two blocks, one cell thick along the local x3 axis.
    const TWO_D_DICT: &str =
        "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (18 30 1) simpleGrading (1 1 1)\n    \
         hex (1 8 9 2 5 10 11 6) (180 30 1) simpleGrading (1 1 1)\n);\n";

    fn write_2d_case(case_dir: &Path, back: &str) {
        write_base_case(case_dir, 1_000);
        std::fs::write(case_dir.join("system").join("blockMeshDict"), TWO_D_DICT).unwrap();
        write_boundary(
            case_dir,
            &[
                ("inlet", "patch"),
                ("walls", "wall"),
                ("frontAndBack", back),
            ],
        );
    }

    /// Issue #41: a case with an `empty` (planar) or `wedge` (axisymmetric) patch is 2D, with
    /// the blocks' shared one-cell axis; any other case is 3D. A 2D case whose blocks share no
    /// single one-cell axis is a named error.
    #[test]
    fn test_issue_41_study_geometry_detects_2d_cases() {
        let root = unique_dir("geometry");
        let three_d = root.join("3d");
        write_base_case(&three_d, 1_000);
        assert_eq!(
            study_geometry(&three_d).unwrap(),
            StudyGeometry {
                dimension: 3,
                one_cell_axis: None
            }
        );
        for back in ["empty", "wedge"] {
            let case = root.join(back);
            write_2d_case(&case, back);
            assert_eq!(
                study_geometry(&case).unwrap(),
                StudyGeometry {
                    dimension: 2,
                    one_cell_axis: Some(2)
                },
                "{back}"
            );
        }
        // One cell thick along x1 in one block and x3 in the other: no single axis.
        let mixed = root.join("mixed");
        write_2d_case(&mixed, "empty");
        std::fs::write(
            mixed.join("system/blockMeshDict"),
            TWO_D_DICT.replace("(180 30 1)", "(1 30 18)"),
        )
        .unwrap();
        let err = study_geometry(&mixed).unwrap_err();
        assert!(
            err.to_string()
                .contains("one direction that is one cell thick"),
            "{err}"
        );
        // PR #119 review: a 3D case whose mesh lists an `empty` or `wedge` patch with no faces
        // (e.g. a leftover default patch) is still 3D — refined in every direction.
        let zero_face = root.join("zero-face-empty");
        write_base_case(&zero_face, 1_000);
        write_boundary(
            &zero_face,
            &[
                ("inlet", "patch"),
                ("walls", "wall"),
                ("defaultFaces", "empty"),
            ],
        );
        let boundary = zero_face.join("constant/polyMesh/boundary");
        let text = std::fs::read_to_string(&boundary).unwrap();
        let at = text.find("defaultFaces").unwrap();
        let text = format!(
            "{}{}",
            &text[..at],
            text[at..].replacen("nFaces          10;", "nFaces          0;", 1)
        );
        std::fs::write(&boundary, text).unwrap();
        assert_eq!(
            study_geometry(&zero_face).unwrap(),
            StudyGeometry {
                dimension: 3,
                one_cell_axis: None
            }
        );
        // No mesh at all.
        let bare = root.join("bare");
        std::fs::create_dir_all(&bare).unwrap();
        assert!(study_geometry(&bare)
            .unwrap_err()
            .to_string()
            .contains("constant/polyMesh/boundary"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Issue #41: preparing a 2D case's study refines only the in-plane directions — the
    /// one-cell direction stays one cell thick in both refined copies.
    #[test]
    fn test_issue_41_2d_study_refines_in_plane_only() {
        let root = unique_dir("prepare-2d");
        let base = root.join("case");
        write_2d_case(&base, "empty");
        let dirs = prepare_study(&base, &root.join("s"), RefinementRatio::Two).unwrap();
        let dict = |i: usize| {
            std::fs::read_to_string(dirs[i].join("system").join("blockMeshDict")).unwrap()
        };
        assert_eq!(dict(0), TWO_D_DICT);
        assert!(dict(1).contains("(36 60 1)") && dict(1).contains("(360 60 1)"));
        assert!(dict(2).contains("(72 120 1)") && dict(2).contains("(720 120 1)"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Issue #41: a 2D study (d = 2) on a manufactured solution φ = φ∞ + C·h², h = N^(-1/2),
    /// with 2:1 in-plane refinement (cell counts ×4 per step), recovers order p = 2 and the
    /// 2:1 ratio — with d = 3 it would report p = 3 and r = 4^(1/3).
    #[test]
    fn test_issue_41_2d_study_uses_d_2() {
        let root = unique_dir("study-2d");
        let base = root.join("case");
        write_2d_case(&base, "empty");
        let dirs = prepare_study(&base, &root.join("s"), RefinementRatio::Two).unwrap();
        let mut study = ConvergenceStudy::new(
            1,
            &base,
            dirs,
            RefinementRatio::Two,
            vec![OutputQuantity::Cd],
            3.0,
        );
        study.dimension = study_geometry(&base).unwrap().dimension;
        assert_eq!(study.dimension, 2);
        let two_d = |case: &str| {
            let cells = match case {
                "mesh-0" => 1_000,
                "mesh-1" => 4_000,
                _ => 16_000,
            };
            let h2 = 1.0 / cells as f64;
            (
                cells,
                ForceValues {
                    cd: 0.30 + 4.0 * h2,
                    cl: 0.80,
                    cm: 0.0,
                },
            )
        };
        let factory = fake_factory(Arc::new(Mutex::new(Vec::new())), Arc::new(two_d));
        run_study(
            &mut study,
            &v2406(),
            1,
            &factory,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(study.is_complete(), "{:?}", study.failure);
        let gci = study.results[0].gci;
        assert!((gci.p - 2.0).abs() < 1e-9, "p = {}", gci.p);
        assert!((gci.r21 - 2.0).abs() < 1e-9, "r21 = {}", gci.r21);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_study_store_round_trips_and_missing_file_is_empty() {
        let root = unique_dir("store");
        std::fs::create_dir_all(&root).unwrap();
        let empty = StudyStore::load(&root, "proj").unwrap();
        assert!(empty.studies.is_empty());
        let mut store = StudyStore::default();
        let study = ConvergenceStudy::new(
            store.next_id(),
            &root,
            [root.join("a"), root.join("b"), root.join("c")],
            RefinementRatio::Sqrt2,
            vec![OutputQuantity::Cl],
            3.0,
        );
        store.upsert(study);
        store.save(&root, "proj").unwrap();
        assert_eq!(StudyStore::load(&root, "proj").unwrap(), store);
        std::fs::write(StudyStore::path(&root, "proj"), "not json").unwrap();
        assert!(StudyStore::load(&root, "proj").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MSH-44 — Given a completed three-mesh study saved in a project, When the project is
    /// reopened, Then all three meshes and every result are there, each result's case linked to
    /// the version of the mesh that made it, and nothing is missing; a deleted or remeshed mesh
    /// is reported.
    #[test]
    fn test_msh_44_reopened_study_has_every_mesh_and_result_linked_to_its_mesh_version() {
        let root = unique_dir("msh44");
        let base = root.join("case");
        write_base_case(&base, 1_000);
        let dirs = prepare_study(
            &base,
            &root.join("convergence-study-1"),
            RefinementRatio::Two,
        )
        .unwrap();
        let mut study = ConvergenceStudy::new(
            1,
            &base,
            dirs,
            RefinementRatio::Two,
            vec![OutputQuantity::Cd, OutputQuantity::Cl],
            3.0,
        );
        let factory = fake_factory(Arc::new(Mutex::new(Vec::new())), Arc::new(manufactured));
        run_study(
            &mut study,
            &v2406(),
            1,
            &factory,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(study.is_complete(), "{:?}", study.failure);
        let versions: Vec<_> = study
            .cases
            .iter()
            .map(|c| c.mesh_version.clone().expect("a mesh version"))
            .collect();
        assert_eq!(versions.len(), 3);
        assert!(versions[0] != versions[1] && versions[1] != versions[2]);
        assert!(versions.iter().all(|v| v.len() == 64));

        let mut store = StudyStore::default();
        store.upsert(study.clone());
        store.save(&root, "proj").unwrap();
        let reopened = StudyStore::load(&root, "proj").unwrap();
        let again = &reopened.studies[0];
        assert_eq!(again, &study, "the reopened study is the saved study");
        assert_eq!(again.cases.len(), 3);
        assert_eq!(again.results.len(), 2);
        assert_eq!(again.mesh_links(), vec![MeshLink::Matches; 3]);
        assert_eq!(again.missing_items(), 0);

        // A mesh deleted from disk, and one remeshed: both are found, none is silent.
        std::fs::remove_dir_all(again.cases[0].dir.join("constant").join("polyMesh")).unwrap();
        write_owner(&again.cases[1].dir, 123);
        assert_eq!(
            again.mesh_links(),
            vec![MeshLink::Missing, MeshLink::Changed, MeshLink::Matches]
        );
        assert_eq!(again.missing_items(), 2);

        // A study saved before versions existed shows its meshes as not recorded.
        let mut old = again.clone();
        for case in &mut old.cases {
            case.mesh_version = None;
        }
        assert_eq!(old.mesh_links(), vec![MeshLink::NotRecorded; 3]);
        let json = serde_json::to_string(&old)
            .unwrap()
            .replace("\"mesh_version\":null,", "");
        let parsed: ConvergenceStudy = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, old);
        // Results lost from the file count as missing.
        let mut cut = study.clone();
        cut.results.truncate(1);
        // The two damaged meshes above plus the one chosen quantity with no result.
        assert_eq!(cut.missing_items(), 3);
        let _ = std::fs::remove_dir_all(&root);
    }
}
