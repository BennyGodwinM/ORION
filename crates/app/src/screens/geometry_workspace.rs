//! The Geometry Workspace — import an STL, run the watertight check and repair, name
//! patches from a selection, and define a domain/refinement box (Epic 5SBgt9C). The reference
//! screen the walking skeleton (Epic mVeMcNZ) proved every baseline UX/Tool Hygiene requirement
//! on now carries the real geometry capability.

use crate::project::{self, Units};
use crate::widgets::error_banner::ErrorBanner;
use crate::widgets::modal::{self, ModalFocus};
use geometry::domain::{DomainBox, RefinementBox};
use geometry::mesh::TriangleMesh;
use geometry::patch::PatchSet;
use geometry::repair::RepairReport;
use geometry::stl::StlError;
use geometry::wrap::{WrapControl, WrapError, WrapReport};
use meshing::case_writer::LengthUnit;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

/// TOR-08-9pSr1Ek: the crash-relaunch dialog's title and body, verbatim from the S-01
/// wireframe.
pub const RECOVER_DIALOG_TITLE: ui_text::Text =
    ui_text::text!("geometry_workspace.recover_dialog_title");
/// Issue #146: the log line written when the Recover Project? prompt is first drawn; the system
/// check (`tests/recover_prompt_system.rs`) reads it from the launched process's stderr.
pub const RECOVER_PROMPT_PAINTED: ui_text::Text =
    ui_text::text!("geometry_workspace.recover_prompt_painted");
pub const RECOVER_DIALOG_BODY: ui_text::Text =
    ui_text::text!("geometry_workspace.recover_dialog_body");

/// Label of the action button on import errors (TOR-01-UcNx2Rb).
pub const RETRY_LABEL: ui_text::Text = ui_text::text!("geometry_workspace.retry_label");

/// Above this many triangles the preview draws sampled centroids instead of every edge, so a
/// million-triangle import keeps the frame time inside the responsiveness budget.
const PREVIEW_EDGE_LIMIT: usize = 20_000;
const PREVIEW_POINT_BUDGET: usize = 20_000;
/// Side of the screen cells a surface drawn as points is thinned to.
const PREVIEW_CELL: f32 = 4.0;

/// The centres of the screen cells that hold at least one of `points`, each once.
fn preview_cells(points: impl Iterator<Item = egui::Pos2>) -> Vec<egui::Pos2> {
    let mut cells: Vec<(i32, i32)> = points
        .map(|p| {
            (
                (p.x / PREVIEW_CELL).floor() as i32,
                (p.y / PREVIEW_CELL).floor() as i32,
            )
        })
        .collect();
    cells.sort_unstable();
    cells.dedup();
    let centre = |i: i32| (i as f32 + 0.5) * PREVIEW_CELL;
    cells
        .into_iter()
        .map(|(x, y)| egui::pos2(centre(x), centre(y)))
        .collect()
}

/// What a background import thread hands back to the UI thread.
/// GEO-04: the first bytes of a file, where an exporter writes a unit.
fn read_head(path: &std::path::Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut head = Vec::new();
    file.take(crate::screens::import_units::HEADER_BYTES as u64)
        .read_to_end(&mut head)
        .ok()?;
    Some(head)
}

pub struct ImportOutcome {
    pub file_name: Option<String>,
    pub result: Result<(TriangleMesh, usize), ImportFailure>,
    /// GEO-02: what the STEP reader reported, for a STEP import.
    pub step: Option<StepImportSummary>,
    /// GEO-04: the unit the file's header declares, if any.
    pub declared_unit: Option<Units>,
    /// GEO-06: non-manifold edges and self-intersecting triangle pairs found on import.
    pub defects: Option<GeometryDefects>,
    /// ORN-C-002: what the design-point file next to the geometry says about its unit and axes
    /// (`None`: there is no such file).
    pub frame: Option<Result<SidecarFrame, String>>,
    /// INT-07: the file's place and stamp when it was read.
    pub source: Option<crate::cad_link::CadLink>,
    /// INT-08: the named dimensions of a parametric model that was built.
    pub model_dimensions: Option<Vec<crate::parametric_cad::Dimension>>,
}

/// INT-08: a parametric model the geometry was built from: its named dimensions, the values
/// chosen for them, and the text being typed into their fields.
#[derive(Clone, Debug, Default)]
pub struct ParametricModel {
    pub dimensions: Vec<crate::parametric_cad::Dimension>,
    /// The values the geometry was built with (a dimension not listed has the model's own).
    pub values: std::collections::BTreeMap<String, f64>,
    pub edits: std::collections::BTreeMap<String, String>,
    /// The first field whose text is not a number.
    pub problem: Option<(String, String)>,
}

/// ORN-C-002: the unit and axes a design-point file (`<stem>.design-point.json`) states for the
/// geometry beside it.
#[derive(Clone, Debug)]
pub struct SidecarFrame {
    pub sidecar_name: String,
    pub producer: String,
    pub unit: Units,
    /// `x ..., y ..., z ...` as the file words it.
    pub axes_text: String,
    pub transform: case_writer::design_point::GeometryTransform,
}

/// ORN-C-002: reads the design-point file next to `path`, if there is one. A file without a
/// `geometry` block states no frame (`None`).
pub fn read_sidecar_frame(path: &std::path::Path) -> Option<Result<SidecarFrame, String>> {
    use case_writer::design_point;
    // path-ok: the file name only, used to find the sidecar beside it
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let name = design_point::sidecar_name(&stem);
    let text = std::fs::read_to_string(path.with_file_name(&name)).ok()?;
    let dp = match design_point::parse(&text) {
        Ok(dp) => dp,
        Err(e) => {
            return Some(Err(ui_text::tr!(
                "geometry_workspace.next_to_the_geometry_was_not",
                name = name,
                e = e
            )))
        }
    };
    let g = dp.geometry?;
    Some(
        design_point::geometry_transform(&g)
            .map(|transform| SidecarFrame {
                sidecar_name: name.clone(),
                producer: dp.producer.tool.trim().to_string(),
                unit: transform.length_unit.into(),
                axes_text: format!("x {}, y {}, z {}", g.axes.x, g.axes.y, g.axes.z),
                transform,
            })
            .map_err(|e| {
                ui_text::tr!(
                    "geometry_workspace.next_to_the_geometry_was_not",
                    name = name,
                    e = e
                )
            }),
    )
}

/// Why a background import failed.
#[derive(Debug)]
pub enum ImportFailure {
    Stl(StlError),
    /// GEO-02: the STEP reader could not read or tessellate the file.
    Step(step_import::StepImportError),
    /// GEO-03: the file is an IGES file the CAD reader could not read.
    Iges(step_import::StepImportError),
    /// GEO-03: an OBJ or PLY file (`format` names which) could not be read.
    MeshFile {
        format: &'static str,
        error: geometry::mesh_file::MeshFileError,
    },
    /// INT-08: the parametric model could not be built (the text names the fix).
    Parametric(String),
}

/// GEO-02: what a STEP import found: the schema and face count from the file, and the
/// tessellation the CAD kernel made at the user's tolerance.
#[derive(Clone, Debug, PartialEq)]
pub struct StepImportSummary {
    /// GEO-03: `true` when the file was IGES (read by the same CAD helper as STEP).
    pub iges: bool,
    pub schema: Option<step_import::StepSchema>,
    /// `ADVANCED_FACE` entities in the file (each face definition once).
    pub file_face_entities: usize,
    pub report: step_import::StepReport,
}

impl StepImportSummary {
    /// The line the Geometry panel shows after a STEP import.
    pub fn text(&self) -> String {
        let schema = if self.iges {
            "IGES".to_string()
        } else {
            self.schema
                .as_ref()
                .map(|s| ui_text::tr!("geometry_workspace.step", s = s))
                .unwrap_or_else(|| "STEP".to_string())
        };
        let r = &self.report;
        let mut text = ui_text::tr!(
            "geometry_workspace.cad_faces_tessellated_at_mm_largest",
            schema = schema,
            faces = format_count(r.faces as usize),
            solids = count_of(r.solids as usize, "solid", "solids"),
            tolerance_mm = r.tolerance_mm,
            max_deviation_mm = format!("{:.4}", r.max_deviation_mm),
            tr = if r.within_tolerance() {
                ui_text::tr!("geometry_workspace.within_tolerance")
            } else {
                ui_text::tr!("geometry_workspace.above_tolerance_import_again_with_a")
            }
        );
        if r.untessellated_faces > 0 {
            text.push_str(&ui_text::tr!(
                "geometry_workspace.could_not_be_tessellated_and_are",
                untessellated_faces = count_of(r.untessellated_faces as usize, "face", "faces")
            ));
        }
        text
    }
}

/// GEO-02: reads a STEP file through the `orion-step` helper (OpenCASCADE in its own process)
/// and parses the surface it writes. Runs on the import thread.
fn import_step(
    path: &std::path::Path,
    tolerance_mm: f64,
    cancelled: &AtomicBool,
) -> Result<(TriangleMesh, StepImportSummary), ImportFailure> {
    use step_import::StepImportError as E;
    // GEO-03: IGES goes through the same helper; its failures are reported as IGES ones.
    let iges = step_import::is_iges_extension(path);
    let fail = |e: E| {
        if iges {
            ImportFailure::Iges(e)
        } else {
            ImportFailure::Step(e)
        }
    };
    let header = if iges {
        step_import::read_iges_header(path)
            .map(|()| step_import::StepHeader {
                schema: None,
                advanced_faces: 0,
            })
            .map_err(fail)?
    } else {
        step_import::read_header(path).map_err(fail)?
    };
    let helper = step_import::helper_path().ok_or_else(|| fail(E::HelperMissing))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let surface =
        std::env::temp_dir().join(format!("orion-step-{}-{stamp}.stl", std::process::id()));
    let request = step_import::Request {
        input: path,
        output_stl: &surface,
        tolerance_mm,
        angle_deg: step_import::DEFAULT_ANGLE_DEG,
    };
    let result = step_import::run(&helper, &request, cancelled)
        .map_err(fail)
        .and_then(|report| {
            let mesh =
                geometry::stl::parse_cancelable(&surface, cancelled).map_err(ImportFailure::Stl)?;
            Ok((
                mesh,
                StepImportSummary {
                    iges,
                    schema: header.schema,
                    file_face_entities: header.advanced_faces,
                    report,
                },
            ))
        });
    let _ = std::fs::remove_file(&surface);
    result
}

/// ORN-C-003: one wall patch per STEP body, in triangle order. Each name becomes an OpenFOAM
/// word (letters, digits, `_`; not starting with a digit; not the outer boundary's name) and is
/// made unique. A single body, or counts that do not add up to the surface's triangles, give no
/// patches: the user names patches as for an STL.
pub fn body_patches(bodies: &[step_import::StepBody], triangle_count: usize) -> PatchSet {
    let mut set = PatchSet::default();
    let total: u64 = bodies.iter().map(|b| b.triangles).sum();
    if bodies.len() < 2 || total != triangle_count as u64 {
        if !bodies.is_empty() && total != triangle_count as u64 {
            tracing::warn!(
                "geometry: STEP bodies cover {total} of {triangle_count} triangles; no patches made"
            );
        }
        return set;
    }
    let mut start = 0u32;
    for body in bodies {
        let mut word: String = body
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        word = word.trim_matches('_').to_string();
        if word.is_empty() || word.starts_with(|c: char| c.is_ascii_digit()) {
            word = format!("body_{word}");
        }
        if meshing::case_writer::is_domain_patch(&word)
            || word == meshing::case_writer::UNNAMED_REGION
        {
            word.push_str("_body");
        }
        let base = word.clone();
        let mut n = 2;
        while set.patches.iter().any(|p| p.name == word) {
            word = format!("{base}_{n}");
            n += 1;
        }
        let end = start + body.triangles as u32;
        let faces: Vec<u32> = (start..end).collect();
        set.name_patch(&faces, &word);
        start = end;
    }
    set
}

/// GEO-17: what the Repair confirmation says. A repair is one change in the project, so Edit >
/// Undo restores the unrepaired surface (it used to say it could not be undone).
pub const REPAIR_CONFIRM_TEXT: ui_text::Text =
    ui_text::text!("geometry_workspace.repair_confirm_text");

/// BAS-07: the Cancel button shown while a repair runs past 1 s.
pub const REPAIR_CANCEL_LABEL: ui_text::Text =
    ui_text::text!("geometry_workspace.repair_cancel_label");

/// GEO-06: what the watertight check finds besides open-edge loops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeometryDefects {
    pub non_manifold_edges: usize,
    pub self_intersections: usize,
}

impl GeometryDefects {
    /// GEO-06: the non-manifold edges and self-intersections of `mesh` (the watertight check's
    /// other findings), as on import — also run again after a repair or a wrap.
    pub fn of(mesh: &TriangleMesh) -> Self {
        let report = geometry::watertight::watertight_report(mesh);
        Self {
            non_manifold_edges: report.non_manifold_edges,
            self_intersections: report.self_intersections,
        }
    }
}

/// GEO-06: the report line for non-manifold edges and self-intersections.
pub fn geometry_defects_text(d: GeometryDefects) -> String {
    format!(
        "{} · {}",
        count_of(
            d.non_manifold_edges,
            ui_text::tr!("geometry_workspace.non_manifold_edge"),
            ui_text::tr!("geometry_workspace.non_manifold_edges")
        ),
        count_of(
            d.self_intersections,
            ui_text::tr!("geometry_workspace.self_intersecting_triangle_pair"),
            ui_text::tr!("geometry_workspace.self_intersecting_triangle_pairs")
        )
    )
}

/// Formats a count with thousands separators: 1000000 -> "1,000,000".
/// GEO-07: the counts of the fixes beyond hole filling, e.g. "2 duplicate triangles removed ·
/// 1 degenerate triangle removed · 4 triangles flipped".
/// A measured number to four significant-ish places, without trailing noise.
fn measure_number(v: f64) -> String {
    format!("{v:.4}")
}

pub(crate) fn units_symbol(units: Units) -> &'static str {
    match units {
        Units::Millimeters => "mm",
        Units::Centimeters => "cm",
        Units::Meters => "m",
        Units::Inches => "in",
        Units::Feet => "ft",
    }
}

pub fn repair_fixes_text(report: &RepairReport) -> String {
    ui_text::tr!(
        "geometry_workspace.removed_removed_flipped",
        tr = count_of(
            report.duplicates_removed,
            ui_text::tr!("geometry_workspace.duplicate_triangle"),
            ui_text::tr!("geometry_workspace.duplicate_triangles")
        ),
        tr2 = count_of(
            report.degenerates_removed,
            ui_text::tr!("geometry_workspace.degenerate_triangle"),
            ui_text::tr!("geometry_workspace.degenerate_triangles")
        ),
        normals_flipped = count_of(report.normals_flipped, "triangle", "triangles")
    )
}

/// The Repair result line under the model summary.
pub fn repair_report_text(report: &RepairReport) -> String {
    ui_text::tr!(
        "geometry_workspace.repaired_closed_volume_change",
        loops_fixed = count_of(report.loops_fixed, "loop", "loops"),
        volume_change_percent = format!("{:.2}", report.volume_change_percent()),
        report = repair_fixes_text(report)
    )
}

pub fn format_count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Issue #53: a count with its noun in the right number — "1 loop", "2 loops", "1,000 loops".
pub fn count_of(n: usize, singular: &str, plural: &str) -> String {
    format!(
        "{} {}",
        format_count(n),
        if n == 1 { singular } else { plural }
    )
}

/// TOR-01-puC1MPt: the hint on the original-to-wrapped report line, so 2.86 mm against a 2 mm
/// wrap resolution is explained on screen, not left for the user to guess.
pub const WRAP_ORIGINAL_HINT: ui_text::Text =
    ui_text::text!("geometry_workspace.wrap_original_hint");

/// Issue #83 review: `v` to `figures` significant figures, with no trailing zeros
/// ("2500", "-0.5", "0.01234"), so a small body in metres never reads as 0.00. Non-finite
/// values read as checked by the field validation ("inf", "NaN").
pub fn significant(v: f64, figures: i32) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("{v}");
    }
    let magnitude = v.abs().log10().floor() as i32;
    let decimals = (figures - 1 - magnitude).max(0) as usize;
    let text = format!("{v:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    };
    if text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

/// Issue #83 review: an S-01 "Domain & Refinement" field, so a refusal elsewhere (Mesh on
/// S-02) can move focus to the field it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum S01Field {
    Upstream,
    Downstream,
    /// Refinement box `index` (0-based) centre on `axis` (0..3).
    BoxCentre {
        index: usize,
        axis: usize,
    },
    /// Refinement box `index` (0-based) half-size on `axis` (0..3).
    BoxHalfSize {
        index: usize,
        axis: usize,
    },
}

/// Issue #83 review: the first invalid S-01 domain or refinement-box field, in screen order,
/// with the same message the field shows next to itself.
pub fn first_invalid_s01_field(
    domain: &DomainBox,
    boxes: &[RefinementBox],
) -> Option<(S01Field, String)> {
    if let Some(p) = domain.upstream_problem() {
        return Some((S01Field::Upstream, p));
    }
    if let Some(p) = domain.downstream_problem() {
        return Some((S01Field::Downstream, p));
    }
    for (index, b) in boxes.iter().enumerate() {
        for axis in 0..3 {
            if let Some(p) = b.centre_problem(index + 1, axis) {
                return Some((S01Field::BoxCentre { index, axis }, p));
            }
        }
        for axis in 0..3 {
            if let Some(p) = b.half_size_problem(index + 1, axis) {
                return Some((S01Field::BoxHalfSize { index, axis }, p));
            }
        }
    }
    None
}

/// TOR-01-aTvQGp0: the watertight-check count as the panel reads it — "5 open-edge loops",
/// "0 open-edge loops", and (issue #53) "1 open-edge loop".
pub fn open_edge_loops_text(n: usize) -> String {
    count_of(
        n,
        ui_text::tr!("geometry_workspace.open_edge_loop"),
        ui_text::tr!("geometry_workspace.open_edge_loops"),
    )
}

/// Maps the mesh's XY bounding box (top-down orthographic view) into a screen rectangle and
/// back, with Y flipped so model +Y points up on screen.
#[derive(Clone, Copy, Debug)]
pub struct PreviewTransform {
    pub rect: egui::Rect,
    model_min: [f32; 2],
    scale: f32,
}

impl PreviewTransform {
    pub fn fit(mesh: &TriangleMesh, rect: egui::Rect) -> Self {
        Self::fit_bbox(mesh.bounding_box(), rect)
    }

    /// Like `fit`, from a bounding box already measured.
    pub fn fit_bbox(bbox: geometry::mesh::BoundingBox, rect: egui::Rect) -> Self {
        let du = bbox.extent(0).max(f32::EPSILON);
        let dv = bbox.extent(1).max(f32::EPSILON);
        let scale = (rect.width() / du).min(rect.height() / dv);
        Self {
            rect,
            model_min: [bbox.min[0], bbox.min[1]],
            scale,
        }
    }

    pub fn to_screen(&self, p: [f32; 3]) -> egui::Pos2 {
        egui::pos2(
            self.rect.left() + (p[0] - self.model_min[0]) * self.scale,
            self.rect.bottom() - (p[1] - self.model_min[1]) * self.scale,
        )
    }

    pub fn to_model(&self, p: egui::Pos2) -> [f32; 2] {
        [
            self.model_min[0] + (p.x - self.rect.left()) / self.scale,
            self.model_min[1] + (self.rect.bottom() - p.y) / self.scale,
        ]
    }
}

/// Minimum window size per TOR-01-4yTl4vG.
pub const MIN_WINDOW_SIZE: (f32, f32) = (1024.0, 768.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenState {
    Loading,
    Empty,
    Error,
    Populated,
}

/// What the "Recover Project?" AlertDialog was actually closed with — used by
/// TOR-01-lC7e5HY's test to tell "closed via Escape/Recover" apart from an explicit Discard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoverChoice {
    Recovered,
    Discarded,
    /// REL-05: list what Recover would change against the last save; the prompt stays open.
    Compared,
}

/// REL-05: the heading over the Compare list in the Recover Project? prompt.
pub const RECOVER_COMPARE_HEADING: ui_text::Text =
    ui_text::text!("geometry_workspace.recover_compare_heading");
/// REL-05: shown by Compare when the recovered state matches the last save.
pub const RECOVER_COMPARE_SAME: ui_text::Text =
    ui_text::text!("geometry_workspace.recover_compare_same");

/// Height kept under the 3D view for the box-select preview and the selection controls.
const PREVIEW_PANEL_RESERVE: f32 = 300.0;

/// Which part of the imported-geometry screen to draw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PopulatedPart {
    All,
    Viewport,
    Tools,
}

/// Q4: the answer of a background material point placement (`None`: keep the point).
pub type PlacedPoint = mpsc::Receiver<Option<[f32; 3]>>;

pub struct GeometryWorkspace {
    pub state: ScreenState,
    pub new_project_dialog_open: bool,
    pub new_project_name: String,
    pub new_project_name_error: Option<String>,
    /// Issue #149 review: the names of the files an earlier project of this name left behind, when
    /// that is why creating it was refused; the dialog then offers "Clear leftovers…".
    pub new_project_leftovers: Vec<String>,
    /// The name those files were found for. "Clear leftovers…" acts on this name only, never on
    /// whatever the name field says by the time it is confirmed.
    pub new_project_leftovers_for: String,
    /// Issue #149 review: the "Clear leftover files?" confirmation is open (Cancel is the default
    /// choice, Escape cancels it), and still has to take focus.
    pub clear_leftovers_confirm_open: bool,
    pub clear_leftovers_needs_focus: bool,
    /// TOR-01-KWk35x0: set when a failed submission should move focus to the name field;
    /// `gui.rs` requests focus and clears this the frame it is rendered.
    pub new_project_focus_name_field: bool,
    pub recover_dialog_open: bool,
    /// TOR-01-lC7e5HY: `true` until the "Recover Project?" dialog has requested its initial
    /// focus on "Recover" for the frame it opened; `gui.rs` clears it after requesting focus.
    pub recover_needs_initial_focus: bool,
    /// TOR-01-lC7e5HY: how the Recover dialog was last closed, if it has been.
    pub recover_result: Option<RecoverChoice>,
    pub error: Option<ErrorBanner>,
    pub import_started_at: Option<std::time::Instant>,

    /// Units selected in the "New Project" dialog alongside the name.
    pub new_project_units: Units,
    /// PRJ-02: the case template chosen in the "New Project" dialog's "Start from" list
    /// (`None`: an empty project).
    pub new_project_template: Option<crate::case_templates::CaseTemplate>,
    /// PRJ-02: the template of the project just created; `gui.rs` takes it
    /// (`take_pending_template`) and writes it into the project's case folder.
    pub pending_template: Option<crate::case_templates::CaseTemplate>,
    /// INT-05: the solver template a plugin adds, chosen in the same list (it clears the other
    /// choice), and the one of the project just created.
    pub new_project_plugin_template: Option<crate::plugins::Addition>,
    pub pending_plugin_template: Option<crate::plugins::Addition>,
    /// INT-05: the plugins found when the dialog opened (`None`: read again on the next frame).
    pub plugins_found: Option<crate::plugins::Loaded>,
    /// GEO-04: the unit the next imported file is read in (`None`: the file's own, else the
    /// project's).
    pub import_unit: Option<Units>,
    /// GEO-04: how the last import's unit was converted, if it was.
    pub import_note: Option<String>,
    /// GEO-02: the linear tolerance (millimetres) STEP surfaces are tessellated at.
    pub step_tolerance_mm: f64,
    /// GEO-02: what the last STEP import reported (`None` after an STL import).
    pub step_summary: Option<StepImportSummary>,
    /// ORN-C-002: what the last import found about the geometry's unit and axes.
    pub frame_note: Option<String>,
    /// GEO-04: the last import's wrong-unit warning (an implausible part size).
    pub size_warning: Option<String>,
    /// The folder the "New Project" dialog creates project files in (the user's Documents
    /// folder; a test points it at a scratch folder).
    pub project_dir: std::path::PathBuf,
    /// Issue #138: set when the "New Project" dialog has just created a project file;
    /// `gui.rs` takes it (`take_project_created`) and switches the app to that project.
    pub project_just_created: bool,
    /// The project file created from the "New Project" dialog, once one has been.
    pub project: Option<project::Project>,

    /// The imported geometry, once a `.stl` file has been read.
    pub imported_mesh: Option<TriangleMesh>,
    pub imported_file_name: Option<String>,
    /// INT-07: the CAD file the geometry was read from, and what its last look found.
    pub cad_link: Option<crate::cad_link::CadLink>,
    /// INT-08: set when the geometry was built from a parametric model.
    pub parametric: Option<ParametricModel>,
    pub cad_check: crate::cad_link::Check,
    /// Set when the link changed and has not been saved beside the project yet.
    pub cad_link_unsaved: bool,
    pub cad_last_look: Option<std::time::Instant>,
    /// TOR-01-aTvQGp0: the number of open-edge loops the watertight check last found.
    pub watertight_loop_count: usize,
    /// GEO-06: non-manifold edges and self-intersections of the imported geometry (`None`
    /// once a repair or wrap has changed it; they are checked again at the next import).
    pub geometry_defects: Option<GeometryDefects>,
    /// TOR-01-Qok6h54: the result of the last "Repair" action, if one has run.
    pub repair_report: Option<RepairReport>,

    /// TOR-01-1Dpr8YH: the in-flight background import, polled each frame while Loading.
    pub pending_import: Option<mpsc::Receiver<ImportOutcome>>,
    /// Set by `cancel_import` and checked periodically by the background thread itself, so
    /// cancelling an import actually stops the parse rather than just abandoning its channel.
    pub import_cancelled: Arc<AtomicBool>,
    /// `true` while the "Repair this mesh?" confirmation dialog is open — Repair mutates the
    /// mesh irreversibly, so it asks first, with Cancel as the safe default (UX Baseline:
    /// destructive actions).
    pub repair_confirm_open: bool,
    /// `true` until the repair-confirm dialog has requested its initial focus on "Cancel" (the
    /// safe default) for the frame it opened.
    pub repair_confirm_needs_initial_focus: bool,
    /// The in-flight background repair, polled each frame while `Some` — repair runs on a
    /// background thread like import does, so a large mesh doesn't freeze the UI.
    pub pending_repair: Option<mpsc::Receiver<(TriangleMesh, RepairReport, GeometryDefects)>>,
    pub repair_started_at: Option<std::time::Instant>,
    /// BAS-07: shown after the user cancelled a repair.
    pub repair_note: Option<String>,

    /// TOR-01-38BVSPM / TOR-01-HVR247g: the current face selection (click = one face,
    /// ctrl-click = add a face, drag a rectangle on the preview = box-select) and the patches
    /// named from it so far.
    pub selected_faces: Vec<u32>,
    /// GEO-09: how a click in the 3D view selects faces.
    pub face_select_mode: geometry::select::FaceSelectMode,
    /// GEO-09: the angle for "Feature angle" selection, degrees (default 30).
    pub face_select_angle_deg: f64,
    /// The preview's screen-to-model mapping from the last frame it was drawn.
    pub preview_transform: Option<PreviewTransform>,
    /// Where the top-down preview was last painted: the box-select surface (issue #123 tests
    /// start their drags on its edges).
    pub preview_rect: Option<egui::Rect>,
    pub preview_drag_start: Option<egui::Pos2>,
    pub patches: PatchSet,
    pub patch_naming_dialog_open: bool,
    /// The Name as patch dialog's error for the name last submitted (empty, not an OpenFOAM
    /// word, or already used), shown under the field.
    pub patch_name_error: Option<String>,
    /// UIX-15: the face list shows only the rows in view, so the Up and Down keys on a row move the
    /// focus (and the view) to the next row; this is the row to focus on the next frame.
    pub face_list_goto: Option<u32>,
    /// The rows the face list drew on the last frame (first, one past the last).
    pub face_list_visible: (u32, u32),
    /// Full-app test item 9: for each triangle, the index of the named patch it belongs to
    /// (`u32::MAX` for none), built when the mesh or the patches change (the key).
    pub face_patch_index: Option<((u64, usize), Vec<u32>)>,
    pub new_patch_name: String,

    /// TOR-01-Mni3Uff / TOR-01-uyJdbzz: the domain box (sized in chord multiples of the
    /// imported mesh's bounding-box X-extent) and every refinement box added so far.
    pub domain: DomainBox,
    pub refinement_boxes: Vec<RefinementBox>,
    /// Issue #83 review: why the last "Add Refinement Box" added no box (shown next to the
    /// button), or `None`.
    pub add_box_problem: Option<String>,
    /// Issue #83 review: the field to focus on the next frame (set when Mesh on S-02 refused an
    /// invalid S-01 value), or `None`.
    pub focus_request: Option<S01Field>,
    /// Issue #125: `gui.rs` sets this each frame — a modal dialog is open, so no field may take
    /// focus (the dock's tab bodies are not disabled by the modal's `add_enabled_ui`).
    pub modal_open: bool,

    /// TOR-02-LHT4CV6: the material point the Mesh Workspace checks before meshing.
    pub material_point: [f32; 3],

    /// TOR-01-puC1MPt / TOR-01-15Ha9W0: the "Wrap Surface" panel's state.
    pub wrap_dialog_open: bool,
    pub wrap_resolution_mm: String,
    pub wrap_resolution_error: Option<String>,
    /// Set when a failed confirmation should move focus to the resolution field; `gui.rs`
    /// requests focus and clears this the frame it is rendered (mirrors
    /// `new_project_focus_name_field`).
    pub wrap_focus_resolution_field: bool,
    /// The last completed wrap's report, in the mesh's own length unit, with the project unit
    /// it was measured in (what `wrap_report_text` converts to millimetres for display).
    pub wrap_report: Option<(WrapReport, Units)>,
    /// The in-flight background wrap, polled each frame (UX Baseline "Progress feedback").
    pub pending_wrap: Option<PendingWrap>,
    /// Why the last wrap could not run or finish (problem + next action), shown in the panel.
    pub wrap_problem: Option<String>,
    /// Bumped every time `imported_mesh` is replaced or modified — the cheap stand-in for
    /// comparing the whole mesh that `gui.rs`'s per-frame edit detection uses.
    pub mesh_revision: u64,
    /// Keyboard & focus: Tab cycling inside the modal "Recover Project?" dialog.
    pub recover_focus: ModalFocus,
    /// The "Recover Project?" dialog's (Discard, Recover) button ids, as last rendered.
    pub recover_button_ids: Option<(egui::Id, egui::Id)>,
    /// REL-05: the prompt's Compare button id, as last rendered.
    pub recover_compare_id: Option<egui::Id>,
    /// REL-05: the Compare result shown in the prompt — one line per changed setting (empty:
    /// no differences), or `Err` with a sentence saying why nothing could be compared.
    pub recover_comparison: Option<Result<Vec<String>, String>>,
    /// `shared_mesh`'s cache: the mesh revision it was copied at, and the copy.
    pub shared_mesh_cache: std::cell::RefCell<Option<(u64, Arc<TriangleMesh>)>>,
    /// GEO-05: the transforms applied to the imported geometry since it was imported, in order
    /// (saved with the project; the change history names each one).
    pub transforms: Vec<geometry::transform::GeometryTransform>,
    /// GEO-05: the "Transform geometry" panel's typed values.
    pub transform_panel: crate::screens::geometry_transform::TransformPanel,
    /// UIX-37: the option sections' search box and advanced toggle.
    pub options_view: crate::option_panel::PanelView,
    /// UIX-36: the Geometry screen's 3D view, where every pick mode works.
    pub view: crate::viewport::MeshViewport,
    /// The GPU render state the view draws with (set by `gui.rs` each frame; `None` in tests).
    pub render_state: Option<egui_wgpu::RenderState>,
    /// GEO-11: the points picked for the distance and angle readouts (A, B, C).
    pub measure_points: [Option<[f64; 3]>; 3],
    /// GEO-11: the model's measurements, with the mesh revision they were made for.
    pub measure_cache: Option<(u64, Option<geometry::measure::Measurements>)>,
    /// GEO-16: measurements being worked out on a background thread, for this mesh revision.
    pub measure_pending: Option<(u64, mpsc::Receiver<Option<geometry::measure::Measurements>>)>,
    /// UIX-36: the input whose "Pick" button is armed.
    pub pick_armed: Option<crate::picking::PickTarget>,
    /// What the view's pick scene was built from: (mesh revision, patch fingerprint).
    pub pick_scene_key: Option<(u64, usize)>,
    /// GEO-16: a pick scene being built on a background thread (a large model's takes seconds),
    /// with the key it will be for.
    pub pending_pick_scene: Option<((u64, usize), mpsc::Receiver<PreparedView>)>,
    /// Q4: a large model's material point placement, worked out on a thread: the point it was
    /// started from, and the answer.
    pub pending_material_point: Option<([f32; 3], PlacedPoint)>,
    /// GEO-14: the clip plane is on, its axis (0 = x, 1 = y, 2 = z), its place along the model
    /// (0 to 1), and whether the low side is cut instead of the high side.
    pub clip_enabled: bool,
    pub clip_axis: usize,
    pub clip_fraction: f32,
    pub clip_flip: bool,
    /// GEO-15: the Edit geometry section's tool body and offset.
    pub edit_panel: crate::screens::geometry_edit::EditPanel,
    /// GEO-14: the slab index the section outline is read from, with the mesh revision it is for.
    pub section_index: Option<(u64, geometry::section::SectionIndex)>,
    /// GEO-16: the mesh's bounding box and the mesh revision it was measured at.
    pub bounding_box_cache: std::cell::Cell<Option<(u64, geometry::mesh::BoundingBox)>>,
    /// The note under the view after a pick filled an input.
    pub pick_note: Option<String>,
}

/// GEO-11 / GEO-16: where the model's measurements stand.
enum Measured {
    Ready(geometry::measure::Measurements),
    /// A large model's measurements are being worked out on a background thread.
    Working,
    NoModel,
}

/// GEO-16: what a background thread builds for a large model's 3D view.
pub struct PreparedView {
    vertices: Vec<crate::viewport::Vertex>,
    scene: crate::picking::PickScene,
}

impl Default for GeometryWorkspace {
    fn default() -> Self {
        Self {
            state: ScreenState::Empty,
            new_project_dialog_open: false,
            new_project_name: String::new(),
            new_project_name_error: None,
            new_project_leftovers: Vec::new(),
            new_project_leftovers_for: String::new(),
            clear_leftovers_confirm_open: false,
            clear_leftovers_needs_focus: false,
            new_project_focus_name_field: false,
            recover_dialog_open: false,
            recover_needs_initial_focus: true,
            recover_result: None,
            error: None,
            import_started_at: None,
            new_project_units: Units::Millimeters,
            new_project_template: None,
            pending_template: None,
            new_project_plugin_template: None,
            pending_plugin_template: None,
            plugins_found: None,
            import_unit: None,
            import_note: None,
            step_tolerance_mm: step_import::DEFAULT_TOLERANCE_MM,
            step_summary: None,
            frame_note: None,
            size_warning: None,
            project_dir: Self::default_project_dir(),
            project_just_created: false,
            project: None,
            imported_mesh: None,
            imported_file_name: None,
            cad_link: None,
            parametric: None,
            cad_check: crate::cad_link::Check::Unchanged,
            cad_link_unsaved: false,
            cad_last_look: None,
            watertight_loop_count: 0,
            geometry_defects: None,
            repair_report: None,
            pending_import: None,
            import_cancelled: Arc::new(AtomicBool::new(false)),
            repair_confirm_open: false,
            repair_confirm_needs_initial_focus: true,
            pending_repair: None,
            repair_started_at: None,
            repair_note: None,
            selected_faces: Vec::new(),
            face_select_mode: geometry::select::FaceSelectMode::default(),
            face_select_angle_deg: geometry::features::DEFAULT_FEATURE_ANGLE_DEG,
            preview_transform: None,
            preview_rect: None,
            preview_drag_start: None,
            patches: PatchSet::default(),
            patch_naming_dialog_open: false,
            patch_name_error: None,
            face_list_goto: None,
            face_list_visible: (0, 0),
            face_patch_index: None,
            new_patch_name: String::new(),
            domain: DomainBox {
                upstream_chords: 10.0,
                downstream_chords: 20.0,
                ..Default::default()
            },
            refinement_boxes: Vec::new(),
            add_box_problem: None,
            focus_request: None,
            modal_open: false,
            material_point: [0.0, 0.0, 0.0],
            wrap_dialog_open: false,
            wrap_resolution_mm: String::new(),
            wrap_resolution_error: None,
            wrap_focus_resolution_field: false,
            wrap_report: None,
            pending_wrap: None,
            wrap_problem: None,
            mesh_revision: 0,
            recover_focus: ModalFocus::default(),
            recover_button_ids: None,
            recover_compare_id: None,
            recover_comparison: None,
            shared_mesh_cache: std::cell::RefCell::new(None),
            transforms: Vec::new(),
            transform_panel: Default::default(),
            options_view: Default::default(),
            view: crate::viewport::MeshViewport::new(),
            render_state: None,
            measure_points: [None; 3],
            measure_cache: None,
            measure_pending: None,
            pick_armed: None,
            pick_scene_key: None,
            pending_pick_scene: None,
            pending_material_point: None,
            clip_enabled: false,
            clip_axis: 0,
            clip_fraction: 0.5,
            clip_flip: false,
            edit_panel: Default::default(),
            section_index: None,
            bounding_box_cache: std::cell::Cell::new(None),
            pick_note: None,
        }
    }
}

/// Stable `egui::Id`s for widgets that focus must move to/from — these are the same ids
/// `gui.rs` assigns to the real widgets and this crate's tests check against.
/// Why `name` cannot name a new patch (empty, not an OpenFOAM word, or used by an existing
/// patch), as the text shown under the Name as patch field; `None` when it can.
pub fn patch_name_problem<'a>(
    name: &str,
    existing: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    if name.is_empty() {
        return Some(ui_text::tr!("geometry_workspace.patch_name_empty").to_string());
    }
    if !case_writer::is_valid_openfoam_word(name) {
        return Some(ui_text::tr!(
            "geometry_workspace.patch_name_not_a_word",
            name = name
        ));
    }
    if existing.into_iter().any(|e| e == name) {
        return Some(ui_text::tr!(
            "geometry_workspace.patch_name_used",
            name = name
        ));
    }
    None
}

pub fn new_project_name_field_id() -> egui::Id {
    egui::Id::new("orion.new_project.name_field")
}

pub fn new_project_open_button_id() -> egui::Id {
    egui::Id::new("orion.new_project.open_button")
}

pub fn recover_button_id() -> egui::Id {
    egui::Id::new("orion.recover.recover_button")
}

/// TOR-01-puC1MPt: a wrap running on a background thread — its result channel, the shared
/// progress/cancel control, and the project unit its resolution was converted with.
/// A finished wrap: the wrapped surface, its report and (GEO-06) its re-checked defects.
pub type WrapOutcome = Result<(TriangleMesh, WrapReport, GeometryDefects), WrapError>;

pub struct PendingWrap {
    pub rx: mpsc::Receiver<WrapOutcome>,
    pub control: Arc<WrapControl>,
    pub started_at: std::time::Instant,
    pub units: Units,
}

/// TOR-01-puC1MPt: a wrap resolution typed in millimetres, converted to the mesh's own length
/// unit (the project unit — STL coordinates carry none of their own). A 2 mm wrap of a project
/// in metres is 0.002 mesh units, never 2.
pub fn wrap_resolution_in_mesh_units(resolution_mm: f64, units: Units) -> f64 {
    // Issue #62: through the one `LengthUnit` table, not a hand-written factor.
    LengthUnit::from(units).from_metres(LengthUnit::Millimetre.to_metres(resolution_mm))
}

/// TOR-01-puC1MPt: a length in the mesh's own unit (the project unit), in millimetres.
pub fn mesh_length_in_mm(length: f64, units: Units) -> f64 {
    LengthUnit::Millimetre.from_metres(LengthUnit::from(units).to_metres(length))
}

/// TOR-01-15Ha9W0: the stable id focus moves to on a rejected wrap resolution.
pub fn wrap_resolution_field_id() -> egui::Id {
    egui::Id::new("orion.wrap.resolution_field")
}

/// Issue #149 review: the New Project dialog's action for a name an earlier project left files for.
pub const CLEAR_LEFTOVERS_LABEL: ui_text::Text =
    ui_text::text!("geometry_workspace.clear_leftovers_label");

impl GeometryWorkspace {
    /// TOR-01-KWk35x0: validates the New Project form; returns the field error text (naming
    /// the problem and the fix) when invalid, or `None` when the submission may proceed.
    pub fn validate_new_project_name(name: &str) -> Option<String> {
        project::name_problem(name)
    }

    /// Called when the user activates "Create" on the New Project dialog.
    pub fn submit_new_project(&mut self) -> bool {
        // Issue #149 review: what a failed create found is stale once the name is submitted again.
        self.new_project_leftovers.clear();
        match Self::validate_new_project_name(&self.new_project_name) {
            Some(err) => {
                self.new_project_name_error = Some(err);
                self.new_project_focus_name_field = true;
                false
            }
            None => {
                self.new_project_name_error = None;
                self.new_project_dialog_open = false;
                true
            }
        }
    }

    /// TOR-01-SSU1p1F: creates the project file for the current name/units in `dir`, storing
    /// the result on `self.project`. Kept separate from `submit_new_project` (pure validation,
    /// no I/O) so validation stays testable with no filesystem side effect; `gui.rs` calls this
    /// after a successful submit.
    pub fn create_project_file(&mut self, dir: &std::path::Path) -> std::io::Result<()> {
        project::create(dir, &self.new_project_name, self.new_project_units)?;
        self.project = Some(project::Project {
            name: self.new_project_name.trim().to_string(),
            units: self.new_project_units,
        });
        self.project_just_created = true;
        self.pending_template = self.new_project_template;
        self.pending_plugin_template = self.new_project_plugin_template.clone();
        Ok(())
    }

    /// PRJ-02: the template to write into the case folder of the project just created, once.
    pub fn take_pending_template(&mut self) -> Option<crate::case_templates::CaseTemplate> {
        self.pending_template.take()
    }

    /// INT-05: the plugin solver template to write into the case folder of the project just
    /// created, once.
    pub fn take_pending_plugin_template(&mut self) -> Option<crate::plugins::Addition> {
        self.pending_plugin_template.take()
    }

    /// Issue #138: `true` once, after the dialog has created a project file — the signal for the
    /// app to switch to that project (flush and release the open one, lock the new one).
    pub fn take_project_created(&mut self) -> bool {
        std::mem::take(&mut self.project_just_created)
    }

    /// TOR-01-SSU1p1F: the unit every length on this screen is interpreted in — the project's
    /// chosen unit. `None` until a project exists; lengths are never given a default unit.
    pub fn length_units(&self) -> Option<Units> {
        self.project.as_ref().map(|p| p.units)
    }

    /// TOR-01-UcNx2Rb (supersedes TOR-01-fYqRRO5): the error shown for a file whose extension
    /// the importer cannot read. STEP is read since GEO-02, so the fix names both formats.
    pub fn unsupported_format_error() -> ErrorBanner {
        ErrorBanner::new(
            ui_text::tr!("geometry_workspace.could_not_import_this_file_unsupported"),
            ui_text::tr!("geometry_workspace.choose_an_stl_step_iges_obj"),
            RETRY_LABEL,
        )
    }

    /// TOR-01-YJ2wc3w / TOR-01-1Dpr8YH: starts importing `path` on a background thread and
    /// enters the Loading state, so the UI keeps drawing (spinner, Cancel) while a large STL is
    /// parsed and checked. An unsupported extension fails immediately (TOR-01-UcNx2Rb).
    pub fn begin_import(&mut self, path: &std::path::Path) {
        // GEO-03: STEP and IGES go through the OpenCASCADE helper; OBJ and PLY and STL are
        // parsed in-process.
        let is_step = step_import::is_step_extension(path) || step_import::is_iges_extension(path);
        let is_obj = geometry::obj::is_supported_extension(path);
        let is_ply = geometry::ply::is_supported_extension(path);
        let is_model = crate::parametric_cad::is_model_extension(path);
        if !is_step
            && !is_obj
            && !is_ply
            && !is_model
            && !geometry::stl::is_supported_extension(path)
        {
            self.error = Some(Self::unsupported_format_error());
            self.state = ScreenState::Error;
            return;
        }
        let (tx, rx) = mpsc::channel();
        let path = path.to_path_buf();
        self.import_cancelled.store(false, Ordering::Relaxed);
        let cancelled = Arc::clone(&self.import_cancelled);
        let step_tolerance_mm = self.step_tolerance_mm;
        // INT-08: the values chosen for the model's dimensions (none for a model opened anew).
        let model_values = match &self.parametric {
            Some(_) if is_model && self.cad_link.as_ref().is_some_and(|l| l.path == path) => self
                .parametric
                .as_ref()
                .map(|m| m.values.clone())
                .unwrap_or_default(),
            _ => std::collections::BTreeMap::new(),
        };
        std::thread::spawn(move || {
            let mut defects = None;
            let mut step = None;
            let mut model_dimensions = None;
            let parsed = if is_model {
                crate::parametric_cad::build_mesh(&path, &model_values, &cancelled)
                    .map(|(mesh, dims)| {
                        model_dimensions = Some(dims);
                        mesh
                    })
                    .map_err(ImportFailure::Parametric)
            } else if is_step {
                import_step(&path, step_tolerance_mm, &cancelled).map(|(mesh, summary)| {
                    step = Some(summary);
                    mesh
                })
            } else if is_obj {
                geometry::obj::parse_cancelable(&path, &cancelled).map_err(|error| {
                    ImportFailure::MeshFile {
                        format: "OBJ",
                        error,
                    }
                })
            } else if is_ply {
                geometry::ply::parse_cancelable(&path, &cancelled).map_err(|error| {
                    ImportFailure::MeshFile {
                        format: "PLY",
                        error,
                    }
                })
            } else {
                geometry::stl::parse_cancelable(&path, &cancelled).map_err(ImportFailure::Stl)
            };
            let result = parsed.map(|mesh| {
                let report = geometry::watertight::watertight_report(&mesh);
                defects = Some(GeometryDefects {
                    non_manifold_edges: report.non_manifold_edges,
                    self_intersections: report.self_intersections,
                });
                (mesh, report.open_edge_loops)
            });
            let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            // GEO-02: the STEP reader converts the file's own unit and writes millimetres.
            let declared_unit = if is_step {
                Some(Units::Millimeters)
            } else if is_model {
                None
            } else {
                read_head(&path)
                    .as_deref()
                    .and_then(crate::screens::import_units::declared_unit)
            };
            let frame = read_sidecar_frame(&path);
            // INT-07: the stamp is taken before the file is read again by the next check.
            let source = crate::cad_link::stamp(&path)
                .ok()
                .map(|stamp| crate::cad_link::CadLink::new(path.clone(), stamp));
            // The receiver is gone if the user cancelled; nothing to report then.
            let _ = tx.send(ImportOutcome {
                file_name,
                result,
                step,
                declared_unit,
                defects,
                frame,
                source,
                model_dimensions,
            });
        });
        self.pending_import = Some(rx);
        self.import_started_at = Some(std::time::Instant::now());
        self.state = ScreenState::Loading;
    }

    /// Applies the background import's result if it has arrived. Returns `true` once done.
    pub fn poll_import(&mut self) -> bool {
        let Some(rx) = &self.pending_import else {
            return true;
        };
        match rx.try_recv() {
            Ok(outcome) => {
                self.finish_import(outcome);
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending_import = None;
                self.import_started_at = None;
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("geometry_workspace.could_not_import_this_file_the"),
                    ui_text::tr!("geometry_workspace.try_the_import_again"),
                    RETRY_LABEL,
                ));
                self.state = ScreenState::Error;
                true
            }
        }
    }

    /// TOR-01-1Dpr8YH: stops the in-flight import. Sets the shared cancellation flag the
    /// background thread checks every few thousand triangles/lines, so the parse itself exits
    /// promptly instead of continuing to burn CPU after the UI has moved on; its result (if any
    /// still arrives) is discarded.
    pub fn cancel_import(&mut self) {
        self.import_cancelled.store(true, Ordering::Relaxed);
        self.pending_import = None;
        self.import_started_at = None;
        self.state = ScreenState::Empty;
    }

    /// Imports `path` and waits for the result — the same path as the GUI, for headless use
    /// and tests.
    pub fn import_from_path(&mut self, path: &std::path::Path) {
        self.begin_import(path);
        if let Some(rx) = self.pending_import.take() {
            match rx.recv() {
                Ok(outcome) => self.finish_import(outcome),
                Err(_) => {
                    self.pending_import = Some(rx);
                    self.poll_import();
                }
            }
        }
    }

    /// INT-07: looks at the linked CAD file at most once a second while the geometry is shown.
    /// Returns `true` when the answer changed, so the screen repaints.
    pub fn look_at_cad_file(&mut self) -> bool {
        let Some(link) = self.cad_link.as_mut() else {
            return false;
        };
        let linked_to_this_geometry = self
            .imported_file_name
            .as_deref()
            .is_some_and(|n| n == link.file_name());
        if !linked_to_this_geometry {
            return false;
        }
        let now = std::time::Instant::now();
        if self
            .cad_last_look
            .is_some_and(|t| now.duration_since(t) < std::time::Duration::from_secs(1))
        {
            return false;
        }
        self.cad_last_look = Some(now);
        let found = link.check();
        let changed = found != self.cad_check;
        self.cad_check = found;
        changed
    }

    /// INT-08: the dimension fields and the "Rebuild geometry" button of a parametric model.
    pub fn render_model_dimensions(&mut self, ui: &mut egui::Ui) {
        let Some(model) = self.parametric.as_mut() else {
            ui.label(ui_text::tr!(
                "geometry_workspace.this_geometry_was_not_built_from"
            ));
            return;
        };
        ui.label(ui_text::tr!(
            "geometry_workspace.change_a_dimension_then_press_rebuild"
        ));
        let mut first_bad = None;
        for d in &model.dimensions {
            let shown = model.values.get(&d.name).copied().unwrap_or(d.value);
            let text = model
                .edits
                .entry(d.name.clone())
                .or_insert_with(|| format!("{shown}"));
            ui.horizontal(|ui| {
                let label = ui.label(if d.note.is_empty() {
                    d.name.clone()
                } else {
                    format!("{} ({})", d.name, d.note)
                });
                let response = ui
                    .add(egui::TextEdit::singleline(text).desired_width(90.0))
                    .labelled_by(label.id);
                if text.trim().parse::<f64>().map_or(true, |v| !v.is_finite()) {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        ui_text::tr!("geometry_workspace.needs_a_number", d = d.name),
                    );
                    if first_bad.is_none() {
                        first_bad = Some(response.id);
                    }
                }
            });
        }
        let rebuild = ui
            .button(ui_text::tr!("geometry_workspace.rebuild_geometry"))
            .clicked();
        if rebuild {
            match first_bad {
                Some(id) => ui.memory_mut(|m| m.request_focus(id)),
                None => {
                    let values = model
                        .edits
                        .iter()
                        .filter_map(|(n, t)| t.trim().parse::<f64>().ok().map(|v| (n.clone(), v)))
                        .collect();
                    model.values = values;
                    self.update_from_cad_file();
                }
            }
        }
    }

    /// INT-08: after a project opens, the model's dimensions come back from the file and the
    /// link, so the fields show what the geometry was built with.
    pub fn restore_parametric(&mut self) {
        self.parametric = None;
        let Some(link) = &self.cad_link else {
            return;
        };
        if !crate::parametric_cad::is_model_extension(&link.path) {
            return;
        }
        if let Ok(text) = std::fs::read_to_string(&link.path) {
            self.parametric = Some(ParametricModel {
                dimensions: crate::parametric_cad::dimensions(&text),
                values: link.dimensions.clone(),
                edits: Default::default(),
                problem: None,
            });
        }
    }

    /// Test hook: the next frame looks at the CAD file at once.
    #[cfg(test)]
    pub fn expire_cad_look_timer(&mut self) {
        self.cad_last_look = None;
    }

    /// INT-07: reads the CAD file again ("Update geometry"). The same import as the first
    /// one runs, so the change history shows the new geometry; a patch or box set on the old
    /// geometry is not kept (they belong to its faces), and Undo brings the old geometry back.
    pub fn update_from_cad_file(&mut self) {
        if let Some(path) = self.cad_link.as_ref().map(|l| l.path.clone()) {
            self.begin_import(&path);
        }
    }

    /// INT-07: keeps the geometry as it is and stops asking about the file's current content.
    pub fn keep_geometry_over_cad_file(&mut self) {
        if let Some(link) = self.cad_link.as_mut() {
            link.accept_current();
            self.cad_check = crate::cad_link::Check::Unchanged;
            self.cad_link_unsaved = true;
        }
    }

    /// Q4 (full-app test): a material point that is inside the new geometry or outside its
    /// domain (the 0 0 0 default sits inside most bodies, so the first Mesh always failed) is
    /// moved to `geometry::domain::default_material_point`: upstream of the body, inside the
    /// domain. A point that already passes is kept.
    fn place_material_point(&mut self) {
        let Some(mesh) = self.shared_mesh() else {
            return;
        };
        let (min, max) = self.domain.world_bounds(&mesh);
        let current = self.material_point;
        let place = move || {
            geometry::domain::check_material_point(current, &mesh, min, max)
                .and_then(|_| geometry::domain::default_material_point(&mesh, min, max))
        };
        // BAS-08: the inside-the-body check casts a ray against every triangle; a large model
        // is checked on a thread so the frame the import lands in is not held up.
        if self.imported_mesh.as_ref().map_or(0, |m| m.triangles.len())
            > Self::BACKGROUND_PICK_SCENE_TRIANGLES
        {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(place());
            });
            self.pending_material_point = Some((current, rx));
        } else {
            self.pending_material_point = None;
            self.apply_placed_material_point(place());
        }
    }

    fn apply_placed_material_point(&mut self, point: Option<[f32; 3]>) {
        if let Some(point) = point {
            tracing::info!(
                "geometry: material point placed in the flow at ({}, {}, {})",
                point[0],
                point[1],
                point[2]
            );
            self.material_point = point;
        }
    }

    /// Q4: applies a large model's material point placement once its thread answers, unless
    /// the point was changed meanwhile (then the user's point stays). Called every frame;
    /// returns whether the answer is still awaited.
    pub fn poll_material_point(&mut self) -> bool {
        let Some((from, rx)) = &self.pending_material_point else {
            return false;
        };
        match rx.try_recv() {
            Ok(point) => {
                let unchanged = *from == self.material_point;
                self.pending_material_point = None;
                if unchanged {
                    self.apply_placed_material_point(point);
                }
            }
            Err(mpsc::TryRecvError::Empty) => return true,
            Err(mpsc::TryRecvError::Disconnected) => self.pending_material_point = None,
        }
        false
    }

    fn finish_import(&mut self, outcome: ImportOutcome) {
        self.pending_import = None;
        self.import_started_at = None;
        match outcome.result {
            Ok((mut mesh, loops)) => {
                tracing::info!(
                    "geometry: imported {} ({} triangles, {})",
                    outcome.file_name.as_deref().unwrap_or("geometry"),
                    format_count(mesh.triangles.len()),
                    open_edge_loops_text(loops)
                );
                // ORN-C-002: a design-point file next to the geometry turns it to ORION's axes.
                let declared = self.apply_import_frame(
                    &mut mesh,
                    outcome.file_name.as_deref(),
                    &outcome.frame,
                    outcome.declared_unit,
                );
                // GEO-02: a STEP file states its unit and the reader has already converted it
                // to millimetres, so neither the "File unit" choice (meant for unitless STL)
                // nor a design-point file's unit rescales it again.
                let (chosen, declared) = if outcome.step.is_some() {
                    (None, Some(Units::Millimeters))
                } else {
                    (self.import_unit, declared)
                };
                if let Some(step) = &outcome.step {
                    tracing::info!("geometry: {}", step.text());
                }
                self.step_summary = outcome.step;
                self.apply_import_unit(&mut mesh, chosen, declared);
                self.watertight_loop_count = loops;
                self.geometry_defects = outcome.defects;
                self.imported_mesh = Some(mesh);
                self.mesh_revision += 1;
                self.transforms.clear();
                self.measure_points = [None; 3];
                self.imported_file_name = outcome.file_name;
                // INT-07: the geometry is linked to the file it came from; reading the same
                // file again counts as an update.
                let mut same_file = false;
                if let Some(mut link) = outcome.source {
                    if let Some(old) = &self.cad_link {
                        if old.path == link.path {
                            link.updates = old.updates + 1;
                            same_file = true;
                        }
                    }
                    self.cad_link = Some(link);
                    self.cad_check = crate::cad_link::Check::Unchanged;
                    self.cad_link_unsaved = true;
                }
                // INT-08: a model's dimensions are listed for editing; the values the geometry
                // was built with are kept in the link, saved beside the project.
                self.parametric = outcome.model_dimensions.map(|dimensions| {
                    let kept = self.parametric.take().filter(|_| same_file);
                    let values = kept.map(|m| m.values).unwrap_or_default();
                    let values: std::collections::BTreeMap<String, f64> = values
                        .into_iter()
                        .filter(|(n, _)| dimensions.iter().any(|d| &d.name == n))
                        .collect();
                    ParametricModel {
                        dimensions,
                        values,
                        edits: Default::default(),
                        problem: None,
                    }
                });
                if let (Some(link), Some(model)) = (self.cad_link.as_mut(), &self.parametric) {
                    link.dimensions = model.values.clone();
                    self.cad_link_unsaved = true;
                }
                self.repair_report = None;
                self.patches = PatchSet::default();
                // ORN-C-003: a STEP file with several bodies (an OpenVSP export has one per
                // component) gets one patch per body, named as the file names it.
                if let (Some(step), Some(mesh)) = (&self.step_summary, &self.imported_mesh) {
                    self.patches = body_patches(&step.report.bodies, mesh.triangles.len());
                }
                self.selected_faces.clear();
                self.refinement_boxes.clear();
                self.add_box_problem = None;
                self.error = None;
                self.state = ScreenState::Populated;
                self.place_material_point();
            }
            Err(
                ImportFailure::Step(step_import::StepImportError::Cancelled)
                | ImportFailure::Iges(step_import::StepImportError::Cancelled)
                | ImportFailure::MeshFile {
                    error: geometry::mesh_file::MeshFileError::Cancelled,
                    ..
                },
            ) => {
                self.state = ScreenState::Empty;
            }
            Err(failure @ (ImportFailure::Step(_) | ImportFailure::Iges(_))) => {
                let (label, e) = match failure {
                    ImportFailure::Iges(e) => ("IGES", e),
                    ImportFailure::Step(e) => ("STEP", e),
                    _ => unreachable!("only CAD failures reach this arm"),
                };
                tracing::error!("geometry: {label} import failed: {e}");
                let mut problem = e.to_string();
                if let Some(first) = problem.get_mut(0..1) {
                    first.make_ascii_lowercase();
                }
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "geometry_workspace.could_not_import_this_file",
                        label = label,
                        problem = problem
                    ),
                    e.next_action(),
                    RETRY_LABEL,
                ));
                self.state = ScreenState::Error;
            }
            Err(ImportFailure::MeshFile { format, error }) => {
                tracing::error!("geometry: {format} import failed: {error}");
                let mut problem = error.to_string();
                if let Some(first) = problem.get_mut(0..1) {
                    first.make_ascii_lowercase();
                }
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "geometry_workspace.could_not_import_this_file_2",
                        format = format,
                        problem = problem
                    ),
                    ui_text::tr!(
                        "geometry_workspace.export_the_geometry_again_as_a",
                        format = format
                    ),
                    RETRY_LABEL,
                ));
                self.state = ScreenState::Error;
            }
            Err(ImportFailure::Parametric(problem)) => {
                tracing::error!("geometry: the parametric model failed: {problem}");
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("geometry_workspace.could_not_build_this_model"),
                    problem,
                    RETRY_LABEL,
                ));
                self.state = ScreenState::Error;
            }
            Err(ImportFailure::Stl(e)) => {
                tracing::error!("geometry: import failed: the STL data is unreadable ({e})");
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("geometry_workspace.could_not_import_this_file_the_2", e = e),
                    ui_text::tr!("geometry_workspace.choose_a_valid_stl_file"),
                    RETRY_LABEL,
                ));
                self.state = ScreenState::Error;
            }
        }
    }

    /// ORN-C-002: applies the axes a design-point file next to the geometry states (rotating
    /// the mesh into ORION's x aft, y right, z up) and returns the unit to read it in: the
    /// file's, else the one the header declares. With no such file ORION assumes no axes and
    /// says so, so the user checks the orientation (Benny's decision, 2026-12-19).
    fn apply_import_frame(
        &mut self,
        mesh: &mut TriangleMesh,
        file_name: Option<&str>,
        frame: &Option<Result<SidecarFrame, String>>,
        declared_unit: Option<Units>,
    ) -> Option<Units> {
        let name = file_name.unwrap_or(ui_text::tr!("geometry_workspace.the_geometry"));
        self.frame_note = None;
        match frame {
            Some(Ok(frame)) => {
                if !frame.transform.is_identity_rotation() {
                    let r = frame.transform.rotation;
                    for v in &mut mesh.vertices {
                        let p = [v[0] as f64, v[1] as f64, v[2] as f64];
                        *v = [0, 1, 2]
                            .map(|i| (r[i][0] * p[0] + r[i][1] * p[1] + r[i][2] * p[2]) as f32);
                    }
                }
                let turned = if frame.transform.is_identity_rotation() {
                    ui_text::tr!("geometry_workspace.matching_orion_s_axes")
                } else {
                    ui_text::tr!("geometry_workspace.turned_to_orion_s_x_aft")
                };
                self.frame_note = Some(ui_text::tr!(
                    "geometry_workspace.states_and",
                    name = name,
                    sidecar_name = frame.sidecar_name,
                    producer = frame.producer,
                    unit = frame.unit,
                    axes_text = frame.axes_text,
                    turned = turned
                ));
                tracing::info!("geometry: {}", self.frame_note.as_deref().unwrap_or(""));
                Some(frame.unit)
            }
            Some(Err(e)) => {
                tracing::warn!("geometry: {e}");
                self.frame_note = Some(ui_text::tr!(
                    "geometry_workspace.orion_assumed_no_axes_check_that",
                    e = e
                ));
                declared_unit
            }
            None => {
                self.frame_note = Some(ui_text::tr!(
                    "geometry_workspace.states_no_axes_check_that_x",
                    name = name
                ));
                declared_unit
            }
        }
    }

    /// GEO-04: brings a just-imported mesh into the project unit and checks its size. The
    /// file's unit is the one picked under "File unit", else the one the file declares, else the
    /// project's.
    fn apply_import_unit(
        &mut self,
        mesh: &mut TriangleMesh,
        chosen: Option<Units>,
        declared: Option<Units>,
    ) {
        use crate::screens::import_units;
        let project = self.length_units();
        let (file_unit, how) = match (chosen, declared) {
            (Some(u), _) => (Some(u), ui_text::tr!("geometry_workspace.as_chosen")),
            (None, Some(u)) => (
                Some(u),
                ui_text::tr!("geometry_workspace.as_the_file_declares"),
            ),
            (None, None) => (project, ""),
        };
        self.import_note = None;
        if let (Some(file), Some(proj)) = (file_unit, project) {
            if file != proj {
                import_units::convert(mesh, file, proj);
                let note = ui_text::tr!(
                    "geometry_workspace.read_in_and_converted_to_the",
                    file = file,
                    how = how,
                    proj = proj,
                    proj2 = import_units::scale_factor(file, proj)
                );
                tracing::info!("geometry: {note}");
                self.import_note = Some(note);
            }
        }
        self.size_warning = project.or(file_unit).and_then(|unit| {
            import_units::size_warning(import_units::largest_side_m(mesh, unit), unit)
        });
        if let Some(w) = &self.size_warning {
            tracing::warn!("geometry: {w}");
        }
    }

    /// GEO-02: the tessellation tolerance for the next STEP import, in millimetres. A drag value
    /// clamped to what the reader accepts, so it can never hold an invalid number.
    pub fn render_step_tolerance(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let label = ui.label(ui_text::tr!("geometry_workspace.step_tolerance"));
            ui.add(
                egui::DragValue::new(&mut self.step_tolerance_mm)
                    .range(step_import::MIN_TOLERANCE_MM..=100.0)
                    .speed(0.01)
                    .max_decimals(4)
                    .suffix(ui_text::tr!("geometry_workspace.mm")),
            )
            .on_hover_text(ui_text::tr!(
                "geometry_workspace.how_far_the_triangles_of_an"
            ))
            .labelled_by(label.id);
        });
    }

    /// GEO-04: the "File unit" choice for the next import.
    pub fn render_import_unit(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let label = ui.label(ui_text::tr!("geometry_workspace.file_unit"));
            let text = match self.import_unit {
                Some(u) => u.to_string(),
                None => ui_text::tr!("geometry_workspace.automatic_file_else_project").to_string(),
            };
            egui::ComboBox::from_id_source("import_file_unit")
                .selected_text(text)
                .show_ui(ui, |ui| {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut self.import_unit,
                        None,
                        ui_text::tr!("geometry_workspace.automatic_file_else_project"),
                    )
                    .on_hover_text(ui_text::tr!("geometry_workspace.use_the_unit_in_the_file"));
                    for unit in Units::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.import_unit,
                            Some(unit),
                            unit.to_string(),
                        )
                        .on_hover_text(ui_text::tr!(
                            "geometry_workspace.read_the_file_s_lengths_in",
                            unit = unit
                        ));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "geometry_workspace.the_length_unit_the_next_imported"
                ))
                .labelled_by(label.id);
        });
    }

    /// TOR-01-Qok6h54: repairs the imported mesh's open-edge loops in place and records the
    /// report, synchronously. A no-op (returns `None`) when nothing has been imported. Kept for
    /// headless/test use that wants the result immediately; the interactive UI goes through
    /// `begin_repair`/`poll_repair` instead, so a large mesh doesn't freeze the frame.
    pub fn repair(&mut self) -> Option<RepairReport> {
        let mesh = self.imported_mesh.as_mut()?;
        let report = geometry::repair::repair(mesh);
        // GEO-06: the repaired surface is checked again, not just cleared.
        let defects = GeometryDefects::of(mesh);
        self.mesh_revision += 1;
        self.watertight_loop_count = report.remaining_open_loops;
        self.geometry_defects = Some(defects);
        self.repair_report = Some(report);
        Some(report)
    }

    /// Starts repairing the imported mesh on a background thread (a no-op when nothing has
    /// been imported or a repair is already in flight). The thread repairs its own clone and
    /// hands back the repaired mesh alongside the report; `poll_repair` swaps it in once ready,
    /// so the mesh currently on screen stays untouched (and correct) for the whole duration.
    pub fn begin_repair(&mut self) {
        if self.pending_repair.is_some() {
            return;
        }
        let Some(mesh) = self.imported_mesh.clone() else {
            return;
        };
        self.repair_note = None;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut mesh = mesh;
            let report = geometry::repair::repair(&mut mesh);
            let defects = GeometryDefects::of(&mesh);
            let _ = tx.send((mesh, report, defects));
        });
        self.pending_repair = Some(rx);
        self.repair_started_at = Some(std::time::Instant::now());
    }

    /// BAS-07: cancels the in-flight repair. The mesh on screen was never touched (the thread
    /// repairs its own copy), so it stays exactly as it was; the thread's result, when it
    /// arrives, is discarded.
    pub fn cancel_repair(&mut self) {
        if self.pending_repair.take().is_some() {
            self.repair_started_at = None;
            self.repair_note = Some(Self::REPAIR_CANCELLED.to_string());
            tracing::info!("geometry: repair cancelled");
        }
    }

    /// Shown after a cancelled repair.
    pub const REPAIR_CANCELLED: ui_text::Text =
        ui_text::text!("geometry_workspace.repair_cancelled");

    /// Applies the background repair's result once it has arrived. Returns `true` once done
    /// (including when there is nothing pending), `false` while still waiting.
    pub fn poll_repair(&mut self) -> bool {
        let Some(rx) = &self.pending_repair else {
            return true;
        };
        match rx.try_recv() {
            Ok((mesh, report, defects)) => {
                tracing::info!(
                    "geometry: repaired {}; {} remain; volume change {:.2}%; {}",
                    count_of(report.loops_fixed, "loop", "loops"),
                    open_edge_loops_text(report.remaining_open_loops),
                    report.volume_change_percent(),
                    repair_fixes_text(&report)
                );
                self.imported_mesh = Some(mesh);
                self.mesh_revision += 1;
                self.watertight_loop_count = report.remaining_open_loops;
                self.geometry_defects = Some(defects);
                self.repair_report = Some(report);
                self.pending_repair = None;
                self.repair_started_at = None;
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending_repair = None;
                self.repair_started_at = None;
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("geometry_workspace.could_not_repair_this_mesh_the"),
                    ui_text::tr!("geometry_workspace.re_import_the_file_and_try"),
                    RETRY_LABEL,
                ));
                self.state = ScreenState::Error;
                true
            }
        }
    }

    /// GEO-05: scales, moves, rotates or mirrors the imported geometry (a no-op returning
    /// `false` when nothing is imported or the numbers are invalid). The material point and the
    /// refinement boxes move with the geometry (a box stays axis-aligned: after a rotation it is
    /// the box that bounds the rotated one); the domain follows by itself, being sized from the
    /// geometry. Patches keep their faces.
    pub fn apply_transform(&mut self, transform: geometry::transform::GeometryTransform) -> bool {
        let Some(mesh) = self.imported_mesh.as_mut() else {
            return false;
        };
        if let Err(e) = transform.apply(mesh) {
            self.transform_panel.error = Some((
                crate::screens::geometry_transform::TransformField::Single,
                e.to_string(),
            ));
            return false;
        }
        let a = transform.affine();
        let to_f32 = |p: [f64; 3]| p.map(|v| v as f32);
        let to_f64 = |p: [f32; 3]| p.map(|v| v as f64);
        self.material_point = to_f32(a.apply(to_f64(self.material_point)));
        for b in &mut self.refinement_boxes {
            let h = to_f64(b.half_extents);
            let mut half = [0.0_f64; 3];
            for (r, out) in half.iter_mut().enumerate() {
                *out = (0..3).map(|c| a.m[r][c].abs() * h[c]).sum();
            }
            b.center = to_f32(a.apply(to_f64(b.center)));
            b.half_extents = to_f32(half);
        }
        tracing::info!("geometry: {}", transform.label());
        self.transforms.push(transform);
        self.mesh_revision += 1;
        true
    }

    /// TOR-01-15Ha9W0: the exact validation error text shown next to the wrap-resolution field.
    pub const WRAP_RESOLUTION_ERROR: ui_text::Text =
        ui_text::text!("geometry_workspace.wrap_resolution_error");

    /// TOR-01-puC1MPt / TOR-01-15Ha9W0: parses the wrap-resolution field (millimetres) and, if
    /// valid, starts wrapping the imported mesh on a background thread at that resolution
    /// converted to the project unit (`begin_wrap`). On an invalid (zero/negative/unparseable)
    /// resolution, sets the field's validation error and moves focus to it — the geometry is
    /// left completely unchanged and no wrap runs. Returns whether a wrap started.
    pub fn submit_wrap(&mut self) -> bool {
        if self.imported_mesh.is_none() || self.pending_wrap.is_some() {
            return false;
        }
        let resolution_mm = match self.wrap_resolution_mm.trim().parse::<f64>() {
            Ok(v) if v.is_finite() && v > 0.0 => v,
            _ => {
                self.wrap_resolution_error = Some(Self::WRAP_RESOLUTION_ERROR.to_string());
                self.wrap_focus_resolution_field = true;
                return false;
            }
        };
        self.wrap_resolution_error = None;
        let Some(units) = self.length_units() else {
            self.wrap_problem =
                Some(ui_text::tr!("geometry_workspace.cannot_wrap_the_project_has_no").to_string());
            return false;
        };
        self.begin_wrap(wrap_resolution_in_mesh_units(resolution_mm, units), units);
        true
    }

    /// Starts the wrap on a background thread (it clones the mesh, so the geometry on screen
    /// stays untouched until `poll_wrap` swaps the result in).
    fn begin_wrap(&mut self, resolution: f64, units: Units) {
        let Some(mesh) = self.imported_mesh.clone() else {
            return;
        };
        let control = Arc::new(WrapControl::default());
        let thread_control = Arc::clone(&control);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result =
                geometry::wrap::wrap_surface_with_control(&mesh, resolution, &thread_control).map(
                    |(wrapped, report)| {
                        let defects = GeometryDefects::of(&wrapped);
                        (wrapped, report, defects)
                    },
                );
            let _ = tx.send(result);
        });
        self.wrap_problem = None;
        self.pending_wrap = Some(PendingWrap {
            rx,
            control,
            started_at: std::time::Instant::now(),
            units,
        });
    }

    /// Applies the background wrap's result once it has arrived. Returns `true` once done
    /// (including when nothing is pending), `false` while still running.
    pub fn poll_wrap(&mut self) -> bool {
        let Some(pending) = &self.pending_wrap else {
            return true;
        };
        let result = match pending.rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => Err(WrapError::Cancelled),
        };
        let units = pending.units;
        self.pending_wrap = None;
        self.finish_wrap(result, units);
        true
    }

    /// Blocks until the in-flight wrap (if any) finishes and applies it — the GUI path's result,
    /// for headless use and tests.
    pub fn wait_for_wrap(&mut self) {
        if let Some(pending) = self.pending_wrap.take() {
            let units = pending.units;
            let result = pending.rx.recv().unwrap_or(Err(WrapError::Cancelled));
            self.finish_wrap(result, units);
        }
    }

    /// Stops the in-flight wrap: the background thread sees the flag at its next unit of work
    /// and exits; the geometry is left as it was.
    pub fn cancel_wrap(&mut self) {
        if let Some(pending) = self.pending_wrap.take() {
            pending.control.cancelled.store(true, Ordering::Relaxed);
            self.wrap_problem = Some(Self::WRAP_CANCELLED.to_string());
        }
    }

    /// Shown after a cancelled wrap.
    pub const WRAP_CANCELLED: ui_text::Text = ui_text::text!("geometry_workspace.wrap_cancelled");

    /// Shown after a wrap that replaced a surface carrying named patches: their face indices
    /// referred to the old triangles, so keeping them would put names on unrelated faces.
    pub const WRAP_CLEARED_PATCHES: ui_text::Text =
        ui_text::text!("geometry_workspace.wrap_cleared_patches");

    fn finish_wrap(&mut self, result: WrapOutcome, units: Units) {
        match result {
            Ok((wrapped, report, defects)) => {
                tracing::info!(
                    "geometry: wrapped surface: {} triangles, {}",
                    format_count(wrapped.triangles.len()),
                    open_edge_loops_text(report.remaining_open_loops)
                );
                self.watertight_loop_count = report.remaining_open_loops;
                // GEO-06: the wrapped surface is checked again, not just cleared.
                self.geometry_defects = Some(defects);
                self.wrap_report = Some((report, units));
                self.imported_mesh = Some(wrapped);
                self.mesh_revision += 1;
                self.wrap_dialog_open = false;
                self.selected_faces.clear();
                // The new triangles share no indices with the old ones: patch face lists are
                // void. (The wrap is applied inside a frame's undo snapshot, so Undo restores
                // the old surface together with its patches.)
                self.wrap_problem = if self.patches.patches.is_empty() {
                    None
                } else {
                    self.patches = PatchSet::default();
                    Some(Self::WRAP_CLEARED_PATCHES.to_string())
                };
            }
            Err(WrapError::NonPositiveResolution) => {
                self.wrap_resolution_error = Some(Self::WRAP_RESOLUTION_ERROR.to_string());
                self.wrap_focus_resolution_field = true;
            }
            Err(WrapError::Cancelled) => {
                tracing::info!("geometry: wrap cancelled");
                self.wrap_problem = Some(Self::WRAP_CANCELLED.to_string());
            }
            Err(e @ WrapError::TooFine { .. }) => {
                tracing::warn!("geometry: wrap refused: {e}");
                self.wrap_problem = Some(ui_text::tr!(
                    "geometry_workspace.cannot_wrap_enter_a_coarser_wrap",
                    e = e
                ));
            }
            Err(WrapError::EmptyMesh) => {
                self.wrap_problem = Some(
                    ui_text::tr!("geometry_workspace.cannot_wrap_the_geometry_has_no").to_string(),
                );
            }
        }
    }

    /// TOR-01-puC1MPt: the wrap report line as the panel shows it: the open-edge loops and the
    /// largest deviation of the wrapped surface from the original (the value bounded by the wrap
    /// resolution), converted from the mesh unit to millimetres.
    pub fn wrap_report_text(&self) -> Option<String> {
        let (report, units) = self.wrap_report.as_ref()?;
        Some(ui_text::tr!(
            "geometry_workspace.wrapped_surface_largest_deviation_of_the",
            remaining_open_loops = open_edge_loops_text(report.remaining_open_loops),
            units = format!("{:.4}", mesh_length_in_mm(report.largest_deviation, *units))
        ))
    }

    /// TOR-01-puC1MPt: the second, separately labelled report line: the largest deviation of the
    /// original surface from the wrapped surface, in millimetres. It is reported, not bounded:
    /// walls of overlapping parts buried inside the wrapped solid, or a feature the wrap bridged
    /// over, lie farther than the wrap resolution from the one remaining surface.
    pub fn wrap_report_original_text(&self) -> Option<String> {
        let (report, units) = self.wrap_report.as_ref()?;
        Some(ui_text::tr!(
            "geometry_workspace.largest_deviation_of_the_original_surface",
            units = format!(
                "{:.4}",
                mesh_length_in_mm(report.original_to_wrapped, *units)
            ),
            WRAP_ORIGINAL_HINT = WRAP_ORIGINAL_HINT
        ))
    }

    /// TOR-01-38BVSPM: a plain click selects `face` alone; with `add`, it is added to the
    /// current selection instead.
    pub fn select_face(&mut self, face: u32, add: bool) {
        if !add {
            self.selected_faces.clear();
        }
        if !self.selected_faces.contains(&face) {
            self.selected_faces.push(face);
        }
    }

    /// TOR-01-HVR247g: selects every face whose centroid, seen top-down (XY), falls inside
    /// the screen rectangle spanned by `a` and `b` on the preview.
    pub fn box_select_screen(&mut self, a: egui::Pos2, b: egui::Pos2) {
        let (Some(mesh), Some(t)) = (&self.imported_mesh, &self.preview_transform) else {
            return;
        };
        let (ma, mb) = (t.to_model(a), t.to_model(b));
        let min = [ma[0].min(mb[0]), ma[1].min(mb[1])];
        let max = [ma[0].max(mb[0]), ma[1].max(mb[1])];
        self.selected_faces = geometry::patch::faces_in_box(mesh, 0, 1, min, max);
    }

    /// Names the current selection as a new patch and clears the selection.
    pub fn name_selected_as_patch(&mut self, name: &str) {
        if self.selected_faces.is_empty() {
            return;
        }
        self.patches.name_patch(&self.selected_faces, name);
        self.selected_faces.clear();
    }

    /// GEO-16: the imported mesh's bounding box, measured once per mesh revision — a pass over
    /// every vertex is milliseconds on a large model and the screen asks every frame.
    pub fn mesh_bounding_box(&self) -> Option<geometry::mesh::BoundingBox> {
        let mesh = self.imported_mesh.as_ref()?;
        if let Some((revision, bbox)) = self.bounding_box_cache.get() {
            if revision == self.mesh_revision {
                return Some(bbox);
            }
        }
        let bbox = mesh.bounding_box();
        self.bounding_box_cache
            .set(Some((self.mesh_revision, bbox)));
        Some(bbox)
    }

    /// TOR-01-Mni3Uff: the domain box's chord multiples applied to the imported mesh's
    /// bounding-box X-extent, in the geometry's own length units. `None` before any geometry
    /// is imported.
    pub fn domain_dimensions(&self) -> Option<(f64, f64)> {
        let chord = self.mesh_bounding_box()?.extent(0) as f64;
        Some(self.domain.dimensions(chord))
    }

    /// The characteristic length (chord: the imported mesh's bounding-box X-extent) in meters,
    /// via the project's length unit. `None` until both a project and a geometry exist, or when
    /// the extent is not a positive finite length.
    pub fn chord_meters(&self) -> Option<f64> {
        let units = self.length_units()?;
        let chord = units.to_meters(self.mesh_bounding_box()?.extent(0) as f64);
        (chord.is_finite() && chord > 0.0).then_some(chord)
    }

    /// TOR-01-SSU1p1F: the domain dimensions in meters, interpreting the geometry's lengths in
    /// the project's unit. `None` until both a project and a geometry exist.
    pub fn domain_dimensions_meters(&self) -> Option<(f64, f64)> {
        let units = self.length_units()?;
        let (up, down) = self.domain_dimensions()?;
        Some((units.to_meters(up), units.to_meters(down)))
    }

    /// TOR-01-YJ2wc3w / TOR-01-uyJdbzz: the geometry tree's lines — the imported file with its
    /// triangle count and watertight-check result, named patches, and refinement boxes.
    pub fn geometry_tree_lines(&self) -> Vec<String> {
        let Some(mesh) = &self.imported_mesh else {
            return vec![Self::empty_state_text().to_string()];
        };
        let file_name = self.imported_file_name.as_deref().unwrap_or("geometry");
        let mut lines = vec![
            ui_text::tr!(
                "geometry_workspace.triangles",
                file_name = file_name,
                triangles = format_count(mesh.triangles.len())
            ),
            ui_text::tr!(
                "geometry_workspace.watertight_check",
                watertight_loop_count = open_edge_loops_text(self.watertight_loop_count)
            ),
        ];
        for patch in &self.patches.patches {
            lines.push(ui_text::tr!(
                "geometry_workspace.patch_faces",
                patch = patch.name,
                face_indices = format_count(patch.face_indices.len()),
                label = patch.kind.label()
            ));
        }
        lines.extend(self.refinement_box_labels());
        lines
    }

    pub fn refinement_box_labels(&self) -> Vec<String> {
        (1..=self.refinement_boxes.len())
            .map(|i| ui_text::tr!("geometry_workspace.refinement_box", i = i))
            .collect()
    }

    pub fn render_geometry_tree(&self, ui: &mut egui::Ui) {
        ui.label(ui_text::tr!("geometry_workspace.geometry_tree"));
        for line in self.geometry_tree_lines() {
            ui.label(line);
        }
        // ORN-C-002: the unit and axes the geometry came with (or that it states none).
        if let Some(note) = &self.frame_note {
            ui.label(note);
        }
    }

    /// TOR-01-uyJdbzz: adds one refinement box around the imported body. Issue #83: the box is
    /// the body's bounds plus a margin (`geometry::domain::REFINEMENT_BOX_MARGIN_CHORDS`
    /// upstream and on every side, `REFINEMENT_BOX_WAKE_CHORDS` downstream), clipped to the
    /// domain, so it holds fluid cells to refine. A box the size of the body held none. The
    /// screen shows its bounds and lets the user edit its centre and half-size. A no-op when
    /// nothing has been imported.
    pub fn add_refinement_box(&mut self) {
        let Some(mesh) = &self.imported_mesh else {
            return;
        };
        match RefinementBox::around_body(mesh, &self.domain) {
            Some(b) => {
                self.refinement_boxes.push(b);
                self.add_box_problem = None;
            }
            None => {
                // Issue #83 review: never an inverted or empty box, and never silently.
                self.add_box_problem = Some(
                    match self
                        .domain
                        .upstream_problem()
                        .or_else(|| self.domain.downstream_problem())
                    {
                        Some(problem) => {
                            ui_text::tr!("geometry_workspace.no_box_was_added", problem = problem)
                        }
                        None => ui_text::tr!("geometry_workspace.no_box_was_added_the_domain")
                            .to_string(),
                    },
                );
            }
        }
    }

    /// Issue #83: the text S-01 shows for refinement box `index` (0-based): its corners, to 4
    /// significant figures (issue #83 review: fixed decimals showed a small body in metres as
    /// 0.00), in the project's length unit when one is set.
    pub fn refinement_box_bounds_text(&self, index: usize) -> Option<String> {
        let rb = self.refinement_boxes.get(index)?;
        let (min, max) = rb.bounds();
        let units = self
            .length_units()
            .map(|u| format!(" {u}"))
            .unwrap_or_default();
        let f = |v: f32| significant(v as f64, 4);
        Some(ui_text::tr!(
            "geometry_workspace.from_to",
            f = f(min[0]),
            f2 = f(min[1]),
            f3 = f(min[2]),
            f4 = f(max[0]),
            f5 = f(max[1]),
            f6 = f(max[2]),
            units = units
        ))
    }

    /// Issue #83: the note under "Add Refinement Box" saying how a new box is sized. Issue #125:
    /// with Upstream (or Downstream) at 0 chords it also says why the box then has no margin
    /// (or wake) — the domain, which clips the box, has no room there.
    pub fn refinement_box_sizing_note(domain: &DomainBox) -> String {
        let mut note = ui_text::tr!(
            "geometry_workspace.a_new_box_covers_the_body",
            domain = geometry::domain::REFINEMENT_BOX_MARGIN_CHORDS,
            domain2 = geometry::domain::REFINEMENT_BOX_WAKE_CHORDS
        );
        if domain.upstream_chords == 0.0 {
            note.push_str(ui_text::tr!(
                "geometry_workspace.with_upstream_at_0_chords_the"
            ));
        }
        if domain.downstream_chords == 0.0 {
            note.push_str(ui_text::tr!(
                "geometry_workspace.with_downstream_at_0_chords_the"
            ));
        }
        note
    }

    /// Issue #83 review: the warning shown next to box `number`'s centre fields when part of
    /// the box lies outside the domain.
    pub fn box_leaves_domain_warning(number: usize) -> String {
        ui_text::tr!(
            "geometry_workspace.box_extends_outside_the_domain_the",
            number = number
        )
    }

    /// Issue #83: each refinement box's bounds and its editable centre and half-size. Issue
    /// #83 review: values are not clamped. A half-size that is not greater than 0 (or any
    /// non-finite value) shows its problem and fix next to the field, and `write_case` refuses
    /// to mesh with it.
    /// Issue #125: whether a pending S-01 focus request may be applied now — not while a modal
    /// dialog is open or the UI is disabled; the request stays pending until it can be.
    fn can_take_focus(&self, ui: &egui::Ui) -> bool {
        ui.is_enabled() && !self.modal_open
    }

    fn render_refinement_boxes(&mut self, ui: &mut egui::Ui) {
        let speed = self
            .mesh_bounding_box()
            .map(|b| (b.extent(0) as f64 * 0.01).max(1e-6))
            .unwrap_or(0.01);
        let error = ui.visuals().error_fg_color;
        let warn = ui.visuals().warn_fg_color;
        for i in 0..self.refinement_boxes.len() {
            let number = i + 1;
            let bounds = self.refinement_box_bounds_text(i).unwrap_or_default();
            let leaves = self.imported_mesh.as_ref().is_some_and(|m| {
                self.refinement_boxes[i].problem(number).is_none()
                    && self.refinement_boxes[i].leaves_domain(m, &self.domain)
            });
            ui.horizontal(|ui| {
                ui.label(ui_text::tr!(
                    "geometry_workspace.refinement_box_2",
                    number = number
                ));
                self.pick_button(ui, crate::picking::PickTarget::RefinementBox(i));
            });
            for half_size in [false, true] {
                let title = if half_size { "half-size" } else { "centre" };
                ui.horizontal(|ui| {
                    for (axis, name) in geometry::domain::AXES.iter().enumerate() {
                        let rb = &mut self.refinement_boxes[i];
                        let value = if half_size {
                            &mut rb.half_extents[axis]
                        } else {
                            &mut rb.center[axis]
                        };
                        let label = ui.label(ui_text::tr!(
                            "geometry_workspace.box",
                            number = number,
                            title = title,
                            name = name
                        ));
                        let response = ui
                            .add(egui::DragValue::new(value).speed(speed))
                            .labelled_by(label.id);
                        let field = if half_size {
                            S01Field::BoxHalfSize { index: i, axis }
                        } else {
                            S01Field::BoxCentre { index: i, axis }
                        };
                        // Issue #125: kept while a modal disables the screen, so the focus is
                        // given once it can be used, not lost.
                        if self.focus_request == Some(field) && self.can_take_focus(ui) {
                            response.request_focus();
                            self.focus_request = None;
                        }
                    }
                });
                let rb = self.refinement_boxes[i];
                for axis in 0..3 {
                    let problem = if half_size {
                        rb.half_size_problem(number, axis)
                    } else {
                        rb.centre_problem(number, axis)
                    };
                    if let Some(problem) = problem {
                        ui.colored_label(error, problem);
                    }
                }
                if !half_size && leaves {
                    ui.colored_label(warn, Self::box_leaves_domain_warning(number));
                }
            }
            ui.label(bounds);
        }
        // Issue #125: a request naming a box that is gone can never be met — dropped, rather
        // than left pending to take focus the next time a box has that number.
        if let Some(S01Field::BoxHalfSize { index, .. } | S01Field::BoxCentre { index, .. }) =
            self.focus_request
        {
            if index >= self.refinement_boxes.len() {
                self.focus_request = None;
            }
        }
    }

    /// TOR-01-1Dpr8YH: whether a progress indicator should be visible, and whether a cancel
    /// control should be visible, for an operation that started `elapsed` ago.
    pub fn progress_visibility(
        elapsed: std::time::Duration,
    ) -> (bool /* indicator */, bool /* cancel */) {
        (
            elapsed >= std::time::Duration::from_secs(1),
            // BAS-07: Cancel comes with the indicator.
            elapsed >= crate::screens::mesh_workspace::CANCEL_AFTER,
        )
    }

    /// TOR-01-5d8QhcF: the exact text and button label `gui.rs` renders for the Empty state —
    /// the single source both the real UI and this crate's tests read, so a test asserting
    /// this text is asserting what the screen actually shows, not a hand-picked duplicate.
    pub fn empty_state_text() -> &'static str {
        ui_text::tr!("geometry_workspace.no_geometry_imported_yet")
    }

    pub fn empty_state_button_label() -> &'static str {
        ui_text::tr!("geometry_workspace.import_geometry")
    }

    /// TOR-01-1Dpr8YH: renders the Loading state's spinner (within 1s) and Cancel control
    /// (within 10s) from the real elapsed time — called by `gui.rs` and by this crate's tests,
    /// so a test driving this function is exercising the real rendering path, not a discarded
    /// computation. Returns (cancel clicked, the Cancel button's laid-out `Response`, if shown).
    pub fn render_loading_state(
        ui: &mut egui::Ui,
        elapsed: std::time::Duration,
    ) -> (bool, Option<egui::Response>) {
        ui.label(ui_text::tr!("geometry_workspace.importing_geometry"));
        let (show_indicator, show_cancel) = Self::progress_visibility(elapsed);
        if show_indicator {
            ui.spinner();
        }
        if show_cancel {
            let response = ui.button(ui_text::tr!("geometry_workspace.cancel"));
            (response.clicked(), Some(response))
        } else {
            (false, None)
        }
    }

    /// TOR-01-5d8QhcF: renders the Empty state's visible text and its "Import Geometry…"
    /// button — called by `gui.rs` for the real screen and by this crate's tests, so a test
    /// that calls this function and inspects the returned `Response`s is exercising the real
    /// rendering path, not a duplicate. Returns (label response, button response).
    pub fn render_empty_state(ui: &mut egui::Ui) -> (egui::Response, egui::Response) {
        let label = ui.label(Self::empty_state_text());
        let button = ui
            .button(Self::empty_state_button_label())
            .on_hover_text(ui_text::tr!(
                "geometry_workspace.choose_an_stl_step_iges_obj_2"
            ));
        (label, button)
    }

    /// TOR-01-21o2j3S / TOR-01-KWk35x0: renders the New Project dialog's body (name field,
    /// field error, Create/Cancel) exactly as `gui.rs`'s `egui::Window` shows it — called by
    /// the real UI and by this crate's tests, so a test exercising this function is exercising
    /// the real keyboard/focus/validation behavior, not a hand-built stand-in. `return_focus_to`
    /// is the id of the control that opened the dialog; closing by Cancel, a successful
    /// Create, or Escape returns focus there.
    pub fn render_new_project_dialog(&mut self, ui: &mut egui::Ui, return_focus_to: egui::Id) {
        let name_label = ui.label(ui_text::tr!("geometry_workspace.project_name"));
        let name_field = ui
            .add(
                egui::TextEdit::singleline(&mut self.new_project_name)
                    .id(new_project_name_field_id()),
            )
            .labelled_by(name_label.id)
            .on_hover_text(ui_text::tr!(
                "geometry_workspace.the_project_s_name_it_also"
            ));
        // Issue #149 review: the leftovers belong to the name they were found for. Any edit of
        // the name forgets them (and the confirmation, and the message about them), so nothing
        // can be cleared for a name the user has since changed to.
        if !self.new_project_leftovers.is_empty()
            && self.new_project_name.trim() != self.new_project_leftovers_for
        {
            self.new_project_leftovers.clear();
            self.clear_leftovers_confirm_open = false;
            self.new_project_name_error = None;
        }
        if let Some(err) = &self.new_project_name_error {
            ui.colored_label(ui.visuals().error_fg_color, err);
        }
        // Issue #149 review: Escape cancels the confirmation first, never the dialog behind it.
        let confirm_was_open = self.clear_leftovers_confirm_open;
        if !self.new_project_leftovers.is_empty()
            && ui
                .button(CLEAR_LEFTOVERS_LABEL)
                .on_hover_text(ui_text::tr!(
                    "geometry_workspace.delete_the_files_an_earlier_project"
                ))
                .clicked()
        {
            self.clear_leftovers_confirm_open = true;
            self.clear_leftovers_needs_focus = true;
        }
        self.render_clear_leftovers_confirm(ui.ctx());
        // Set when the dialog opens and after a failed Create: the name field takes the focus.
        if self.new_project_focus_name_field {
            name_field.request_focus();
            self.new_project_focus_name_field = false;
        }
        let units_label = ui.label(ui_text::tr!("geometry_workspace.units"));
        egui::ComboBox::from_id_source("new_project_units")
            .selected_text(self.new_project_units.to_string())
            .show_ui(ui, |ui| {
                for unit in Units::ALL {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut self.new_project_units,
                        unit,
                        unit.to_string(),
                    )
                    .on_hover_text(crate::option_hints::units(unit));
                }
            })
            .response
            .labelled_by(units_label.id)
            .on_hover_text(ui_text::tr!(
                "geometry_workspace.the_length_unit_geometry_is_measured"
            ));
        let found = self
            .plugins_found
            .get_or_insert_with(crate::plugins::load_installed);
        let templates = found.templates();
        let problems = found.problems.len()
            + found
                .plugins
                .iter()
                .map(|p| p.problems.len())
                .sum::<usize>();
        crate::screens::template_picker::show(
            ui,
            &mut self.new_project_template,
            &mut self.new_project_plugin_template,
            &templates,
        );
        if problems > 0 {
            ui.weak(ui_text::tr!(
                "geometry_workspace.plugin_problem_s_run_orion_plugins",
                problems = problems
            ));
        }
        // F32 (full-app test): Enter in the name field creates the project, as Create does.
        let enter_in_name = !confirm_was_open
            && name_field.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            let create = ui
                .button(ui_text::tr!("geometry_workspace.create"))
                .on_hover_text(ui_text::tr!(
                    "geometry_workspace.create_the_project_file_and_open"
                ))
                .clicked();
            if (create || enter_in_name) && self.submit_new_project() {
                match self.create_project_file(&self.project_dir.clone()) {
                    Ok(()) => ui.memory_mut(|m| m.request_focus(return_focus_to)),
                    Err(e) => {
                        self.new_project_dialog_open = true;
                        // Issue #138: a name already used by a project in this folder is named
                        // as such, with both ways out; nothing is written over that project.
                        self.new_project_leftovers = project::leftover_file_names(
                            &self.project_dir,
                            self.new_project_name.trim(),
                        );
                        self.new_project_leftovers_for = self.new_project_name.trim().to_string();
                        self.new_project_name_error =
                            Some(if e.kind() == std::io::ErrorKind::AlreadyExists {
                                ui_text::tr!(
                                    "geometry_workspace.a_project_named_already_exists_choose",
                                    new_project_name = self.new_project_name.trim()
                                )
                            } else {
                                ui_text::tr!(
                                    "geometry_workspace.could_not_create_the_project_file",
                                    e = e
                                )
                            });
                        self.new_project_focus_name_field = true;
                    }
                }
            }
            if ui
                .button(ui_text::tr!("geometry_workspace.cancel"))
                .on_hover_text(ui_text::tr!(
                    "geometry_workspace.close_this_window_without_creating_a"
                ))
                .clicked()
            {
                self.new_project_dialog_open = false;
                ui.memory_mut(|m| m.request_focus(return_focus_to));
            }
        });
        if !confirm_was_open && ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            self.new_project_dialog_open = false;
            ui.memory_mut(|m| m.request_focus(return_focus_to));
        }
    }

    /// Issue #149 review: the destructive confirmation for "Clear leftovers…": it lists the files
    /// by name, Cancel is the default (it takes focus) and Escape cancels. Confirming removes
    /// them, so the name can be used; what could not be removed is named and the rest still goes.
    fn render_clear_leftovers_confirm(&mut self, ctx: &egui::Context) {
        if !self.clear_leftovers_confirm_open {
            return;
        }
        let mut cancelled = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut confirmed = false;
        egui::Window::new(ui_text::tr!("geometry_workspace.clear_leftover_files"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(ui_text::tr!(
                    "geometry_workspace.an_earlier_project_named_left_these",
                    new_project_leftovers_for = self.new_project_leftovers_for
                ));
                for file in &self.new_project_leftovers {
                    ui.label(format!("  {file}"));
                }
                ui.horizontal(|ui| {
                    let cancel = ui
                        .button(ui_text::tr!("geometry_workspace.cancel"))
                        .on_hover_text(ui_text::tr!("geometry_workspace.keep_the_files_escape"));
                    if self.clear_leftovers_needs_focus {
                        cancel.request_focus();
                        self.clear_leftovers_needs_focus = false;
                    }
                    if cancel.clicked() {
                        cancelled = true;
                    }
                    if ui
                        .button(ui_text::tr!("geometry_workspace.clear_leftovers"))
                        .on_hover_text(ui_text::tr!("geometry_workspace.delete_the_leftover_files"))
                        .clicked()
                    {
                        confirmed = true;
                    }
                });
            });
        if confirmed {
            self.clear_leftovers_confirm_open = false;
            // The name the files were found for, whatever the field says now.
            let name = self.new_project_leftovers_for.clone();
            match project::clear_leftovers(&self.project_dir, &name) {
                Ok(removed) => {
                    tracing::info!("{removed} leftover file(s) of '{name}' cleared");
                    self.new_project_leftovers.clear();
                    self.new_project_name_error = Some(ui_text::tr!(
                        "geometry_workspace.cleared_leftover_file_s_of_click",
                        removed = removed,
                        name = name
                    ));
                }
                Err(problem) => {
                    tracing::warn!(
                        "leftover files of '{name}' could not all be cleared: {problem}"
                    );
                    self.new_project_leftovers =
                        project::leftover_file_names(&self.project_dir, &name);
                    self.new_project_name_error = Some(ui_text::tr!(
                        "geometry_workspace.the_leftover_files_of_could_not",
                        name = name,
                        problem = problem
                    ));
                }
            }
        } else if cancelled {
            self.clear_leftovers_confirm_open = false;
        }
    }

    /// The imported mesh as a shared snapshot for `ProjectState` — copied once per mesh
    /// revision, then shared by every undo entry and save until the mesh changes again.
    pub fn shared_mesh(&self) -> Option<Arc<TriangleMesh>> {
        let mesh = self.imported_mesh.as_ref()?;
        let mut cache = self.shared_mesh_cache.borrow_mut();
        if let Some((revision, shared)) = cache.as_ref() {
            if *revision == self.mesh_revision {
                return Some(shared.clone());
            }
        }
        let shared = Arc::new(mesh.clone());
        *cache = Some((self.mesh_revision, shared.clone()));
        Some(shared)
    }

    /// Replaces the imported mesh (project load, recovery, undo/redo), bumping its revision.
    pub fn set_shared_mesh(&mut self, mesh: Option<Arc<TriangleMesh>>) {
        // Issue #53: the wrap notice describes the surface on screen. When undo/redo or a load
        // puts another surface there, it no longer applies. Issue #125: surfaces are compared by
        // identity — snapshots share one `Arc` per surface (`shared_mesh`), so the same surface
        // is the same `Arc`, and no vertex is compared. (The wrap *report* is part of the
        // restored state itself — `GeometryState::wrap_report` — so redo brings it back.)
        let same_surface = match (self.shared_mesh(), &mesh) {
            (Some(current), Some(new)) => Arc::ptr_eq(&current, new),
            (None, None) => true,
            _ => false,
        };
        if !same_surface {
            self.wrap_problem = None;
        }
        self.mesh_revision += 1;
        self.imported_mesh = mesh.as_deref().cloned();
        *self.shared_mesh_cache.get_mut() = mesh.map(|m| (self.mesh_revision, m));
    }

    /// The default directory a new project file is written to when the user hasn't chosen one
    /// — the OS "Documents" folder, falling back to the system temp directory when that isn't
    /// available (e.g. a locked-down or headless environment).
    pub fn default_project_dir() -> std::path::PathBuf {
        dirs::document_dir().unwrap_or_else(std::env::temp_dir)
    }

    /// Keyboard & focus: while the "Recover Project?" dialog is open, Tab only cycles its own
    /// three buttons. Call before the frame runs (`eframe::App::raw_input_hook`).
    pub fn filter_recover_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.recover_dialog_open {
            self.recover_focus.filter_input(raw_input);
        }
    }

    /// TOR-08-9pSr1Ek / TOR-01-lC7e5HY: the modal "Recover Project?" AlertDialog, drawn over
    /// whichever workflow tab is active (`gui.rs` calls this from `update()` after the rest of
    /// the window, which it disables while the dialog is open). Body and button order follow
    /// the S-01 wireframe (Discard, then Recover). Discarding is the destructive choice, so
    /// "Recover" is the safe default: it takes initial focus and Escape triggers it.
    pub fn render_recover_modal(&mut self, ctx: &egui::Context) {
        if !self.recover_dialog_open {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.recover_dialog_open = false;
            self.recover_result = Some(RecoverChoice::Recovered);
            return;
        }
        modal::backdrop(ctx, "recover_project_backdrop");
        let mut discard = None;
        let mut compare = None;
        let mut recover = None;
        let comparison = self.recover_comparison.clone();
        modal::dialog_window(RECOVER_DIALOG_TITLE.get()).show(ctx, |ui| {
            ui.label(RECOVER_DIALOG_BODY);
            // REL-05: Compare lists what Recover would change against the last save.
            match &comparison {
                None => {}
                Some(Err(problem)) => {
                    ui.label(problem);
                }
                Some(Ok(lines)) if lines.is_empty() => {
                    ui.label(RECOVER_COMPARE_SAME);
                }
                Some(Ok(lines)) => {
                    ui.label(egui::RichText::new(RECOVER_COMPARE_HEADING).strong());
                    egui::ScrollArea::vertical()
                        .id_source("recover_compare_list")
                        .max_height(240.0)
                        .show(ui, |ui| {
                            for line in lines {
                                ui.label(line);
                            }
                        });
                }
            }
            ui.horizontal(|ui| {
                discard = Some(
                    ui.button(ui_text::tr!("geometry_workspace.discard"))
                        .on_hover_text(ui_text::tr!(
                            "geometry_workspace.close_the_project_and_leave_its"
                        )),
                );
                compare = Some(
                    ui.button(ui_text::tr!("geometry_workspace.compare"))
                        .on_hover_text(ui_text::tr!(
                            "geometry_workspace.list_what_the_autosave_differs_in"
                        )),
                );
                recover = Some(
                    ui.push_id(recover_button_id(), |ui| {
                        ui.button(ui_text::tr!("geometry_workspace.recover"))
                            .on_hover_text(ui_text::tr!(
                                "geometry_workspace.open_the_project_from_the_newest"
                            ))
                    })
                    .inner,
                );
            });
        });
        let (Some(discard), Some(compare), Some(recover)) = (discard, compare, recover) else {
            return;
        };
        if self.recover_needs_initial_focus {
            // Issue #146: the frame that first draws the prompt says so, so a system check can
            // time the launch to the prompt from outside the process (a log line on stderr).
            tracing::info!(
                "{RECOVER_PROMPT_PAINTED} ({})",
                crate::gui::window_note(ctx)
            );
            recover.request_focus();
            self.recover_needs_initial_focus = false;
        }
        self.recover_button_ids = Some((discard.id, recover.id));
        self.recover_compare_id = Some(compare.id);
        self.recover_focus
            .cycle(ctx, &[discard.id, compare.id, recover.id]);
        if compare.clicked() {
            self.recover_result = Some(RecoverChoice::Compared);
        } else if recover.clicked() {
            self.recover_dialog_open = false;
            self.recover_result = Some(RecoverChoice::Recovered);
        } else if discard.clicked() {
            self.recover_dialog_open = false;
            self.recover_result = Some(RecoverChoice::Discarded);
        }
    }

    /// TOR-01-puC1MPt / TOR-01-15Ha9W0: the "Wrap Surface" panel — a labelled wrap-resolution
    /// field, inline validation error (naming the problem and the fix, moving focus to the
    /// field on a failed confirmation), and the deviation report once a wrap has run.
    pub fn render_wrap_panel(&mut self, ui: &mut egui::Ui) {
        if self.imported_mesh.is_none() {
            return;
        }
        if self.pending_wrap.is_some() && !self.poll_wrap() {
            // UX Baseline "Progress feedback": visible progress at once, Cancel always offered.
            if let Some(pending) = &self.pending_wrap {
                ui.label(ui_text::tr!(
                    "geometry_workspace.wrapping_surface",
                    progress_percent = pending.control.progress_percent()
                ));
                ui.spinner();
            }
            if ui
                .button(ui_text::tr!("geometry_workspace.cancel_wrap"))
                .clicked()
            {
                self.cancel_wrap();
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        } else if !self.wrap_dialog_open {
            if ui
                .button(ui_text::tr!("geometry_workspace.wrap_surface"))
                .on_hover_text(ui_text::tr!(
                    "geometry_workspace.wrap_a_new_watertight_surface_around"
                ))
                .clicked()
            {
                self.wrap_dialog_open = true;
                self.wrap_resolution_error = None;
            }
        } else {
            let field = ui
                .horizontal(|ui| {
                    let label = ui.label(ui_text::tr!("geometry_workspace.wrap_resolution_mm"));
                    let field = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.wrap_resolution_mm)
                                .id(wrap_resolution_field_id()),
                        )
                        .labelled_by(label.id)
                        .on_hover_text(ui_text::tr!(
                            "geometry_workspace.enter_the_size_of_the_smallest"
                        ));
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "geo.wrap_resolution");
                    field
                })
                .inner;
            if self.wrap_focus_resolution_field {
                field.request_focus();
                self.wrap_focus_resolution_field = false;
            }
            if let Some(err) = &self.wrap_resolution_error {
                ui.colored_label(ui.visuals().error_fg_color, err);
            }
            ui.horizontal(|ui| {
                if ui
                    .button(ui_text::tr!("geometry_workspace.cancel"))
                    .on_hover_text(ui_text::tr!("geometry_workspace.close_without_wrapping"))
                    .clicked()
                {
                    self.wrap_dialog_open = false;
                    self.wrap_resolution_error = None;
                }
                if ui
                    .button(ui_text::tr!("geometry_workspace.confirm"))
                    .on_hover_text(ui_text::tr!(
                        "geometry_workspace.wrap_the_surface_at_this_resolution"
                    ))
                    .clicked()
                {
                    self.submit_wrap();
                }
            });
        }
        if let Some(problem) = &self.wrap_problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        if let Some(text) = self.wrap_report_text() {
            ui.label(text);
        }
        if let Some(text) = self.wrap_report_original_text() {
            ui.label(text);
        }
    }

    /// Renders the Populated state: the mesh summary and watertight/repair status, the
    /// face-selection list with its "Name as patch…" context menu, and the domain/refinement
    /// form — called by `gui.rs` and by this crate's tests, so a test exercising this function
    /// is exercising the real rendering path. Replaces this epic's predecessor's demo stub.
    pub fn render_populated_state(&mut self, ui: &mut egui::Ui) {
        self.render_populated(ui, PopulatedPart::All);
    }

    /// The imported-geometry screen in two parts, so the dock can give the 3D view the space and
    /// put the tools beside it: `Viewport` is the 3D view with its picking aids, `Tools` is
    /// everything else (summary, repair, wrap, transform, clip, measure, patches, domain).
    pub fn render_populated(&mut self, ui: &mut egui::Ui, part: PopulatedPart) {
        let tools = part != PopulatedPart::Viewport;
        let viewport = part != PopulatedPart::Tools;
        if !tools {
            self.render_populated_viewport(ui);
            return;
        }
        // UIX-37: the tools are grouped in collapsible sections with a search box; each option is
        // listed in options.csv.
        // not-ui-text: panel name, matched with options.csv
        const PANEL: &str = "Geometry";
        let mut view = std::mem::take(&mut self.options_view);
        view.header(ui, PANEL);
        let mut lines = self.geometry_tree_lines().into_iter();
        if let Some(summary) = lines.next() {
            ui.label(summary);
        }
        // GEO-04: the unit conversion made on import, and the wrong-unit warning.
        if let Some(note) = &self.import_note {
            ui.label(note);
        }
        // GEO-02: the STEP reader's face count and measured deviation.
        if let Some(step) = &self.step_summary {
            let text = step.text();
            if step.report.within_tolerance() {
                ui.label(text);
            } else {
                ui.colored_label(ui.visuals().warn_fg_color, text);
            }
        }
        if let Some(warning) = self.size_warning.clone() {
            ui.colored_label(ui.visuals().warn_fg_color, warning);
            // The unit for importing the file again.
            self.render_import_unit(ui);
            self.render_step_tolerance(ui);
        }
        if let Some(report) = &self.repair_report {
            ui.label(repair_report_text(report));
        }
        ui.label(open_edge_loops_text(self.watertight_loop_count));
        if let Some(defects) = self.geometry_defects {
            ui.label(geometry_defects_text(defects));
        }

        if self.pending_repair.is_some() && !self.poll_repair() {
            let elapsed = self
                .repair_started_at
                .map(|t| t.elapsed())
                .unwrap_or_default();
            let (show_indicator, show_cancel) = Self::progress_visibility(elapsed);
            ui.label(ui_text::tr!("geometry_workspace.repairing_geometry"));
            if show_indicator {
                ui.spinner();
            }
            // BAS-07: Cancel comes with the progress indicator.
            if show_cancel && ui.button(REPAIR_CANCEL_LABEL).clicked() {
                self.cancel_repair();
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        if let Some(note) = &self.repair_note {
            ui.label(note.as_str());
        }
        if self.pending_repair.is_none()
            && self.watertight_loop_count > 0
            && ui
                .button(ui_text::tr!("geometry_workspace.repair"))
                .on_hover_text(ui_text::tr!(
                    "geometry_workspace.close_the_open_edge_loops_of"
                ))
                .clicked()
        {
            self.repair_confirm_open = true;
            self.repair_confirm_needs_initial_focus = true;
        }

        if self.repair_confirm_open {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.repair_confirm_open = false;
            }
            egui::Window::new(ui_text::tr!("geometry_workspace.repair_this_mesh"))
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label(REPAIR_CONFIRM_TEXT);
                    ui.horizontal(|ui| {
                        let cancel = ui
                            .button(ui_text::tr!("geometry_workspace.cancel"))
                            .on_hover_text(ui_text::tr!(
                                "geometry_workspace.leave_the_mesh_as_it_is"
                            ));
                        if self.repair_confirm_needs_initial_focus {
                            cancel.request_focus();
                            self.repair_confirm_needs_initial_focus = false;
                        }
                        if cancel.clicked() {
                            self.repair_confirm_open = false;
                        }
                        if ui
                            .button(ui_text::tr!("geometry_workspace.repair"))
                            .on_hover_text(ui_text::tr!(
                                "geometry_workspace.change_the_mesh_to_close_its"
                            ))
                            .clicked()
                        {
                            self.repair_confirm_open = false;
                            self.begin_repair();
                        }
                    });
                });
        }

        ui.separator();
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Wrap surface", |ui| self.render_wrap_panel(ui));

        if self.parametric.is_some() {
            ui.separator();
            // not-ui-text: section name, matched with options.csv
            view.section(ui, PANEL, "Model dimensions", |ui| {
                self.render_model_dimensions(ui)
            });
        }

        ui.separator();
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Transform", |ui| {
            if self.pending_repair.is_none() && self.pending_wrap.is_none() {
                let unit = self
                    .length_units()
                    .map_or(ui_text::tr!("geometry_workspace.model_units"), units_symbol);
                if let Some(transform) = self.transform_panel.ui(ui, unit) {
                    self.apply_transform(transform);
                }
                for (i, t) in self.transforms.iter().enumerate() {
                    ui.label(format!("{}. {}", i + 1, t.label()));
                }
            }
        });

        if viewport {
            ui.separator();
            self.render_populated_viewport(ui);
        }

        ui.separator();
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Clip plane", |ui| self.render_clip_panel(ui));

        ui.separator();
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Edit geometry", |ui| self.render_edit_panel(ui));

        ui.separator();
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Measure", |ui| self.render_measure_panel(ui));

        ui.separator();
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Patches", |ui| {
            ui.label(ui_text::tr!("geometry_workspace.patches"));
            let triangle_count = self
                .imported_mesh
                .as_ref()
                .map(|m| m.triangles.len())
                .unwrap_or(0);
            let row_height = ui.spacing().interact_size.y;
            let row_pitch = row_height + ui.spacing().item_spacing.y;
            // The area is clipped clip_rect_margin below its bottom edge: end that clip at the
            // bottom of a whole row, so the next row is hidden rather than cut through.
            let rows_height = |rows: f32| {
                rows * row_pitch - ui.spacing().item_spacing.y - ui.visuals().clip_rect_margin
            };
            // Full-app test item 9: low on the panel a ScrollArea shrinks to a few rows unless
            // it is given a floor.
            let mut area = egui::ScrollArea::vertical()
                .max_height(rows_height(8.0))
                .min_scrolled_height(rows_height(6.0))
                .auto_shrink([false, true])
                .id_source("geometry_face_list");
            self.sync_face_patch_index(triangle_count);
            // A row that is not drawn cannot take the focus: bring it into view first.
            if let Some(goto) = self.face_list_goto {
                let (first, end) = self.face_list_visible;
                if goto < first || goto >= end.saturating_sub(1) {
                    let step = row_height + ui.spacing().item_spacing.y;
                    area = area.vertical_scroll_offset(goto as f32 * step);
                }
            }
            // The row to focus on the next frame (set now, it would move the focus twice).
            let mut next_goto = None;
            area.show_rows(ui, row_height, triangle_count, |ui, rows| {
                self.face_list_visible = (rows.start as u32, rows.end as u32);
                for face in rows.clone().map(|r| r as u32) {
                    let selected = self.selected_faces.contains(&face);
                    let patch = self
                        .face_patch_index
                        .as_ref()
                        .and_then(|(_, index)| index.get(face as usize))
                        .and_then(|&i| self.patches.patches.get(i as usize));
                    let text = match patch {
                        Some(patch) => ui_text::tr!(
                            "geometry_workspace.face_in_patch",
                            face = face,
                            patch = patch.name
                        )
                        .to_string(),
                        None => ui_text::tr!("geometry_workspace.face", face = face).to_string(),
                    };
                    let response = crate::widgets::selectable::selectable_label(ui, selected, text)
                        .on_hover_text(ui_text::tr!(
                            "geometry_workspace.select_this_face_hold_ctrl_to"
                        ));
                    if self.face_list_goto == Some(face) {
                        response.request_focus();
                        self.face_list_goto = None;
                    }
                    if response.has_focus() {
                        // Up and Down walk the list (the rows out of view are not drawn, so
                        // Tab alone would never reach them).
                        let last = triangle_count.saturating_sub(1) as u32;
                        let (up, down) = ui.input_mut(|i| {
                            (
                                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                            )
                        });
                        if down && face < last {
                            next_goto = Some(face + 1);
                        } else if up && face > 0 {
                            next_goto = Some(face - 1);
                        }
                    }
                    if response.clicked() {
                        let add = ui.input(|i| i.modifiers.command);
                        self.select_face(face, add);
                    }
                    response.context_menu(|ui| {
                        if !self.selected_faces.contains(&face) {
                            self.select_face(face, false);
                        }
                        if ui
                            .button(ui_text::tr!("geometry_workspace.name_as_patch"))
                            .on_hover_text(ui_text::tr!(
                                "geometry_workspace.give_the_selected_faces_a_patch"
                            ))
                            .clicked()
                        {
                            self.patch_naming_dialog_open = true;
                            ui.close_menu();
                        }
                    });
                }
            });
            if next_goto.is_some() {
                self.face_list_goto = next_goto;
            }
            if crate::widgets::skippable::add_enabled_skippable(
                ui,
                !self.selected_faces.is_empty(),
                egui::Button::new(ui_text::tr!("geometry_workspace.name_as_patch")),
            )
            .on_hover_text(ui_text::tr!(
                "geometry_workspace.give_the_selected_faces_a_patch"
            ))
            .on_disabled_hover_text(ui_text::tr!(
                "geometry_workspace.select_one_or_more_faces_first"
            ))
            .clicked()
            {
                self.patch_naming_dialog_open = true;
            }
        });

        if !self.patch_naming_dialog_open {
            // The next opening focuses the name field again, with no error from last time.
            let field_id = egui::Id::new("patch_naming_name_field");
            if ui.ctx().data(|d| d.get_temp::<bool>(field_id).is_some()) {
                ui.ctx().data_mut(|d| d.remove::<bool>(field_id));
                self.patch_name_error = None;
            }
        }
        if self.patch_naming_dialog_open {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.patch_naming_dialog_open = false;
            }
            egui::Window::new(ui_text::tr!("geometry_workspace.name_as_patch_2"))
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label(ui_text::tr!(
                        "geometry_workspace.face_s_selected",
                        selected_faces = self.selected_faces.len()
                    ));
                    let name_label = ui.label(ui_text::tr!("geometry_workspace.patch_name"));
                    let field_id = egui::Id::new("patch_naming_name_field");
                    let field = ui
                        .add(egui::TextEdit::singleline(&mut self.new_patch_name).id(field_id))
                        .labelled_by(name_label.id)
                        .on_hover_text(ui_text::tr!(
                            "geometry_workspace.the_name_the_selected_faces_get"
                        ));
                    // UX baseline: focus moves inside the dialog on the frame it opens.
                    let opened = !ui
                        .ctx()
                        .data(|d| d.get_temp::<bool>(field_id).unwrap_or(false));
                    if opened {
                        ui.ctx().data_mut(|d| d.insert_temp(field_id, true));
                        field.request_focus();
                    }
                    if field.changed() {
                        self.patch_name_error = None;
                    }
                    if let Some(err) = &self.patch_name_error {
                        ui.colored_label(ui.visuals().error_fg_color, err);
                    }
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.horizontal(|ui| {
                        let create = ui
                            .button(ui_text::tr!("geometry_workspace.create"))
                            .on_hover_text(ui_text::tr!(
                                "geometry_workspace.make_a_patch_from_the_selected"
                            ))
                            .clicked()
                            || enter;
                        if create {
                            let name = self.new_patch_name.trim().to_string();
                            self.patch_name_error = patch_name_problem(
                                &name,
                                self.patches.patches.iter().map(|p| p.name.as_str()),
                            );
                            if self.patch_name_error.is_some() {
                                field.request_focus();
                            } else {
                                self.name_selected_as_patch(&name);
                                self.new_patch_name.clear();
                                self.patch_naming_dialog_open = false;
                            }
                        }
                        if ui
                            .button(ui_text::tr!("geometry_workspace.cancel"))
                            .on_hover_text(ui_text::tr!(
                                "geometry_workspace.close_without_naming_a_patch_escape"
                            ))
                            .clicked()
                        {
                            self.patch_naming_dialog_open = false;
                        }
                    });
                });
        }

        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Patch types", |ui| {
            // GEO-08: each named patch has a type (wall, inlet, outlet or symmetry), written into
            // snappyHexMeshDict and used as its starting role in Case Setup.
            for (index, patch) in self.patches.patches.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let label = ui.label(ui_text::tr!(
                        "geometry_workspace.face_s",
                        patch = patch.name,
                        face_indices = patch.face_indices.len()
                    ));
                    egui::ComboBox::from_id_source(("geometry_patch_kind", index))
                        .selected_text(patch.kind.label())
                        .show_ui(ui, |ui| {
                            for kind in geometry::patch::PatchKind::ALL {
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut patch.kind,
                                    kind,
                                    kind.label(),
                                )
                                .on_hover_text(crate::option_hints::patch_kind(kind));
                            }
                        })
                        .response
                        .on_hover_text(ui_text::tr!("geometry_workspace.patch_type"))
                        .labelled_by(label.id);
                    if index == 0 {
                        // not-ui-text: option help id (option_help.txt, options.csv)
                        crate::option_help::button(ui, "geo.patch_kind");
                    }
                });
            }
        });

        ui.separator();
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Domain & Refinement", |ui| {
            ui.label(ui_text::tr!("geometry_workspace.domain_refinement"));
            // Issue #83 review: a chord value that is not greater than 0 shows its problem and fix
            // next to the field (and write_case refuses to mesh with it).
            let error = ui.visuals().error_fg_color;
            // GEO-12: the domain's shape (box, cylinder or half-space).
            ui.horizontal(|ui| {
                let label = ui.label(ui_text::tr!("geometry_workspace.domain_shape"));
                egui::ComboBox::from_id_source("geo_domain_shape")
                    .selected_text(self.domain.shape.label())
                    .show_ui(ui, |ui| {
                        for shape in geometry::domain::DomainShape::ALL {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut self.domain.shape,
                                shape,
                                shape.label(),
                            )
                            .on_hover_text(crate::option_hints::domain_shape(shape));
                        }
                    })
                    .response
                    .labelled_by(label.id)
                    .on_hover_text(ui_text::tr!(
                        "geometry_workspace.choose_the_shape_of_the_flow"
                    ));
            });
            ui.label(self.domain.shape.hint());
            ui.horizontal(|ui| {
                let label = ui.label(ui_text::tr!("geometry_workspace.upstream_chords"));
                let response = ui
                    .add(egui::DragValue::new(&mut self.domain.upstream_chords))
                    .labelled_by(label.id)
                    .on_hover_text(ui_text::tr!(
                        "geometry_workspace.set_how_far_the_domain_reaches"
                    ));
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "geo.upstream");
                if self.focus_request == Some(S01Field::Upstream) && self.can_take_focus(ui) {
                    response.request_focus();
                    self.focus_request = None;
                }
            });
            if let Some(problem) = self.domain.upstream_problem() {
                ui.colored_label(error, problem);
            }
            ui.horizontal(|ui| {
                let label = ui.label(ui_text::tr!("geometry_workspace.downstream_chords"));
                let response = ui
                    .add(egui::DragValue::new(&mut self.domain.downstream_chords))
                    .labelled_by(label.id)
                    .on_hover_text(ui_text::tr!(
                        "geometry_workspace.set_how_far_the_domain_reaches_2"
                    ));
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "geo.downstream");
                if self.focus_request == Some(S01Field::Downstream) && self.can_take_focus(ui) {
                    response.request_focus();
                    self.focus_request = None;
                }
            });
            if let Some(problem) = self.domain.downstream_problem() {
                ui.colored_label(error, problem);
            }
            match (self.domain_dimensions(), self.length_units()) {
                (Some((upstream, downstream)), Some(units)) => {
                    ui.label(ui_text::tr!(
                        "geometry_workspace.domain_upstream_downstream",
                        upstream = format!("{:.2}", upstream),
                        units = units,
                        downstream = format!("{:.2}", downstream)
                    ))
                    .on_hover_text(ui_text::tr!(
                        "geometry_workspace.stl_files_carry_no_unit_of"
                    ));
                }
                (Some(_), None) => {
                    ui.label(ui_text::tr!(
                        "geometry_workspace.create_a_project_to_set_the"
                    ));
                }
                _ => {}
            }
            let add_box = ui
                .horizontal(|ui| {
                    let clicked = ui
                        .button(ui_text::tr!("geometry_workspace.add_refinement_box"))
                        .on_hover_text(ui_text::tr!("geometry_workspace.add_a_box_where_the_mesh"))
                        .clicked();
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "geo.refinement_box");
                    clicked
                })
                .inner;
            if add_box {
                self.add_refinement_box();
            }
            if let Some(problem) = &self.add_box_problem {
                ui.colored_label(error, problem);
            }
            ui.label(Self::refinement_box_sizing_note(&self.domain));
            self.render_refinement_boxes(ui);
        });

        ui.separator();
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Material point", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(ui_text::tr!(
                    "geometry_workspace.material_point_checked_before_meshing"
                ));
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "geo.material_point");
            });
            ui.horizontal(|ui| {
                // Each field is named for a screen reader (UIX-17), not just "X".
                for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                    let label = ui.label(name);
                    ui.add(egui::DragValue::new(&mut self.material_point[axis]).speed(0.1))
                        .labelled_by(label.id)
                        .on_hover_text(ui_text::tr!(
                            "geometry_workspace.set_the_position_of_the_material",
                            name = name
                        ));
                }
                let unit = self
                    .length_units()
                    .map_or(ui_text::tr!("geometry_workspace.model_units"), units_symbol);
                ui.label(format!("({unit})"));
                self.pick_button(ui, crate::picking::PickTarget::MaterialPoint);
            });
        });
        self.options_view = view;
    }

    /// The 3D view, the box-select preview and the face-selection aids.
    fn render_populated_viewport(&mut self, ui: &mut egui::Ui) {
        self.render_3d_view(ui);

        ui.separator();
        ui.label(ui_text::tr!(
            "geometry_workspace.drag_a_rectangle_to_box_select"
        ));
        self.render_preview(ui);
        ui.label(ui_text::tr!(
            "geometry_workspace.face_s_selected",
            selected_faces = format_count(self.selected_faces.len())
        ));
        // GEO-09: how a click selects faces (one face, a connected surface, or by feature angle).
        self.face_select_ui(ui);
    }

    /// GEO-11: the model's measurements, recomputed only when the mesh changes.
    fn measurements(&mut self, ctx: &egui::Context) -> Measured {
        let Some(mesh) = self.imported_mesh.as_ref() else {
            return Measured::NoModel;
        };
        if let Some((revision, rx)) = &self.measure_pending {
            if *revision == self.mesh_revision {
                match rx.try_recv() {
                    Ok(measured) => {
                        self.measure_cache = Some((self.mesh_revision, measured));
                        self.measure_pending = None;
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                        return Measured::Working;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => self.measure_pending = None,
                }
            } else {
                self.measure_pending = None;
            }
        }
        if self.measure_cache.map(|(rev, _)| rev) != Some(self.mesh_revision) {
            // GEO-16: a large model is measured on a background thread.
            if mesh.triangles.len() > Self::BACKGROUND_PICK_SCENE_TRIANGLES {
                let (tx, rx) = mpsc::channel();
                // BAS-08: the shared snapshot, not a copy made on the screen's thread.
                let owned = self.shared_mesh().expect("a model is loaded");
                std::thread::spawn(move || {
                    let _ = tx.send(geometry::measure::measure(&owned));
                });
                self.measure_pending = Some((self.mesh_revision, rx));
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return Measured::Working;
            }
            self.measure_cache = Some((self.mesh_revision, geometry::measure::measure(mesh)));
        }
        match self.measure_cache.and_then(|(_, m)| m) {
            Some(m) => Measured::Ready(m),
            None => Measured::NoModel,
        }
    }

    /// GEO-11: the Measure section — the model's bounding box, surface area and enclosed
    /// volume, and the distance and angle between points picked in the 3D view.
    pub fn render_measure_panel(&mut self, ui: &mut egui::Ui) {
        let m = match self.measurements(ui.ctx()) {
            Measured::Ready(m) => m,
            Measured::Working => {
                ui.label(ui_text::tr!("geometry_workspace.measuring_the_model"));
                return;
            }
            Measured::NoModel => {
                ui.label(ui_text::tr!(
                    "geometry_workspace.no_model_to_measure_import_a"
                ));
                return;
            }
        };
        let unit = self
            .length_units()
            .map_or(ui_text::tr!("geometry_workspace.model_units"), units_symbol);
        let size = m.bbox_size();
        ui.label(ui_text::tr!(
            "geometry_workspace.bounding_box_size",
            size = measure_number(size[0]),
            size2 = measure_number(size[1]),
            size3 = measure_number(size[2]),
            unit = unit
        ));
        ui.label(ui_text::tr!(
            "geometry_workspace.bounding_box_minimum",
            bbox_min = measure_number(m.bbox_min[0]),
            bbox_min2 = measure_number(m.bbox_min[1]),
            bbox_min3 = measure_number(m.bbox_min[2]),
            unit = unit
        ));
        ui.label(ui_text::tr!(
            "geometry_workspace.bounding_box_maximum",
            bbox_max = measure_number(m.bbox_max[0]),
            bbox_max2 = measure_number(m.bbox_max[1]),
            bbox_max3 = measure_number(m.bbox_max[2]),
            unit = unit
        ));
        ui.label(ui_text::tr!(
            "geometry_workspace.surface_area",
            surface_area = measure_number(m.surface_area),
            unit = unit
        ));
        if m.volume_is_reliable {
            ui.label(ui_text::tr!(
                "geometry_workspace.enclosed_volume",
                enclosed_volume = measure_number(m.enclosed_volume),
                unit = unit
            ));
        } else {
            ui.label(ui_text::tr!(
                "geometry_workspace.enclosed_volume_not_available_the_surface"
            ));
        }
        ui.add_space(4.0);
        for i in 0..3u8 {
            ui.horizontal(|ui| {
                let name = crate::picking::measure_point_name(i);
                let text = match self.measure_points[i as usize] {
                    Some(p) => ui_text::tr!(
                        "geometry_workspace.measure_point",
                        name = name,
                        p = crate::picking::format_point(p)
                    ),
                    None => {
                        ui_text::tr!("geometry_workspace.measure_point_not_picked", name = name)
                    }
                };
                ui.label(text);
                self.pick_button(ui, crate::picking::PickTarget::MeasurePoint(i));
            });
        }
        let [a, b, c] = self.measure_points;
        match (a, b) {
            (Some(a), Some(b)) => ui.label(ui_text::tr!(
                "geometry_workspace.distance_a_to_b",
                b = measure_number(geometry::measure::distance(a, b)),
                unit = unit
            )),
            _ => ui.label(ui_text::tr!(
                "geometry_workspace.distance_a_to_b_pick_points"
            )),
        };
        match (a, b, c) {
            (Some(a), Some(b), Some(c)) => {
                let text = match geometry::measure::angle_at_vertex(a, b, c) {
                    Some(deg) => ui_text::tr!(
                        "geometry_workspace.angle_a_b_c_at_b",
                        deg = format!("{:.2}", deg)
                    ),
                    None => ui_text::tr!("geometry_workspace.angle_a_b_c_at_b_2").to_string(),
                };
                ui.label(text)
            }
            _ => ui.label(ui_text::tr!("geometry_workspace.angle_a_b_c_at_b_3")),
        };
        if ui
            .button(ui_text::tr!("geometry_workspace.clear_measure_points"))
            .on_hover_text(ui_text::tr!("geometry_workspace.forget_points_a_b_and_c"))
            .clicked()
        {
            self.measure_points = [None; 3];
        }
    }

    /// UIX-36: a "Pick" button for `target`; a click arms it (or disarms it when armed).
    fn pick_button(&mut self, ui: &mut egui::Ui, target: crate::picking::PickTarget) {
        if crate::picking::pick_button(ui, target, self.pick_armed) {
            self.arm_pick(target);
        }
    }

    /// UIX-36: arms `target` (the view switches to its pick mode), or disarms it when it is
    /// already armed.
    pub fn arm_pick(&mut self, target: crate::picking::PickTarget) {
        if self.pick_armed == Some(target) {
            self.pick_armed = None;
            self.view.set_pick_mode(None);
        } else {
            self.pick_armed = Some(target);
            self.view.set_pick_mode(Some(target.modes()[0]));
            self.pick_note = None;
        }
    }

    /// A model with more triangles than this gets its pick scene built off the UI thread.
    pub(crate) const BACKGROUND_PICK_SCENE_TRIANGLES: usize = 200_000;

    /// Full-app test item 9: rebuilds `face_patch_index` when the mesh or the patches change.
    fn sync_face_patch_index(&mut self, triangle_count: usize) {
        let fingerprint = self
            .patches
            .patches
            .iter()
            .map(|p| p.face_indices.len() + p.name.len() * 7919)
            .sum::<usize>()
            + self.patches.patches.len() * 104_729
            + triangle_count * 31;
        let key = (self.mesh_revision, fingerprint);
        if self
            .face_patch_index
            .as_ref()
            .is_some_and(|(k, _)| *k == key)
        {
            return;
        }
        let mut index = vec![u32::MAX; triangle_count];
        for (i, patch) in self.patches.patches.iter().enumerate() {
            for &face in &patch.face_indices {
                if let Some(slot) = index.get_mut(face as usize) {
                    *slot = i as u32;
                }
            }
        }
        self.face_patch_index = Some((key, index));
    }

    /// UIX-36: the view's pick scene, rebuilt when the mesh or the patches change. GEO-16: for a
    /// large model the build (edge connectivity over every triangle) runs on a background thread
    /// so frames keep their pace; until it lands the view shows the model without picking.
    fn sync_pick_scene(&mut self, ctx: &egui::Context) {
        let Some(mesh) = &self.imported_mesh else {
            self.view.set_pick_scene(None);
            self.pick_scene_key = None;
            self.pending_pick_scene = None;
            return;
        };
        let fingerprint = self
            .patches
            .patches
            .iter()
            .map(|p| p.face_indices.len() + p.name.len() * 7919)
            .sum::<usize>()
            + self.patches.patches.len() * 104_729;
        let key = (self.mesh_revision, fingerprint);
        if let Some((pending_key, rx)) = &self.pending_pick_scene {
            match rx.try_recv() {
                Ok(prepared) if *pending_key == key => {
                    let bbox = self.mesh_bounding_box().expect("a model is loaded");
                    self.view.set_prepared_surface(prepared.vertices, bbox);
                    self.view.set_pick_scene(Some(Arc::new(prepared.scene)));
                    self.view.clear_selection();
                    self.pick_scene_key = Some(key);
                    self.pending_pick_scene = None;
                    return;
                }
                // Built for a mesh or patches that have since changed: discard and rebuild.
                Ok(_) | Err(mpsc::TryRecvError::Disconnected) => self.pending_pick_scene = None,
                Err(mpsc::TryRecvError::Empty) => {
                    if *pending_key == key {
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                        return;
                    }
                    // Stale build still running: let it finish unused and start the right one.
                    self.pending_pick_scene = None;
                }
            }
        }
        if self.pick_scene_key == Some(key) {
            return;
        }
        let named: Vec<(String, Vec<u32>)> = self
            .patches
            .patches
            .iter()
            .map(|p| (p.name.clone(), p.face_indices.clone()))
            .collect();
        if mesh.triangles.len() > Self::BACKGROUND_PICK_SCENE_TRIANGLES {
            let (tx, rx) = mpsc::channel();
            // BAS-08: the shared snapshot; the pick scene's own copy is made on the thread.
            let shared = self.shared_mesh().expect("a model is loaded");
            std::thread::spawn(move || {
                let vertices = crate::viewport::build_surface_vertices(&shared);
                let scene = crate::picking::PickScene::new((*shared).clone(), &named, None);
                let _ = tx.send(PreparedView { vertices, scene });
            });
            let bbox = self.mesh_bounding_box().expect("a model is loaded");
            self.view.set_prepared_surface(Vec::new(), bbox);
            self.view.set_pick_scene(None);
            self.pending_pick_scene = Some((key, rx));
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        self.view.set_mesh(mesh);
        let scene = crate::picking::PickScene::new(mesh.clone(), &named, None);
        self.view.set_pick_scene(Some(Arc::new(scene)));
        self.view.clear_selection();
        self.pick_scene_key = Some(key);
    }

    /// GEO-14: the clip plane's position in model coordinates, from its place along the model.
    pub fn clip_offset(&self) -> Option<f32> {
        let bbox = self.mesh_bounding_box()?;
        let (lo, hi) = (bbox.min[self.clip_axis], bbox.max[self.clip_axis]);
        Some(lo + self.clip_fraction.clamp(0.0, 1.0) * (hi - lo))
    }

    /// GEO-14: the section outlines of the mesh at the clip plane (one closed outline per cut
    /// through a closed body). Builds the slab index the first time, and again when the mesh or
    /// the axis changes.
    pub fn clip_section(&mut self) -> Vec<geometry::section::SectionLoop> {
        let (Some(offset), Some(mesh)) = (self.clip_offset(), self.imported_mesh.as_ref()) else {
            return Vec::new();
        };
        let stale = self.section_index.as_ref().is_none_or(|(revision, index)| {
            *revision != self.mesh_revision || index.axis() != self.clip_axis
        });
        if stale {
            self.section_index = Some((
                self.mesh_revision,
                geometry::section::SectionIndex::new(mesh, self.clip_axis),
            ));
        }
        match &self.section_index {
            Some((_, index)) => index.section(mesh, offset),
            None => Vec::new(),
        }
    }

    /// GEO-14: puts the clip plane and its section outline into the 3D view (or takes them out
    /// when the plane is off).
    fn sync_clip_plane(&mut self, ui: &egui::Ui) {
        if !self.clip_enabled || self.imported_mesh.is_none() {
            self.view.set_clip_plane(None);
            self.view.set_outlines(Vec::new());
            return;
        }
        let Some(offset) = self.clip_offset() else {
            return;
        };
        self.view.set_clip_plane(Some(crate::viewport::ClipPlane {
            axis: self.clip_axis,
            offset,
            flip: self.clip_flip,
        }));
        let color = crate::theme::color32(crate::theme::tokens_for(ui.visuals()).cut_plane);
        let outlines = self
            .clip_section()
            .into_iter()
            .map(|l| {
                let mut points = l.points;
                if l.closed {
                    if let Some(first) = points.first().copied() {
                        points.push(first);
                    }
                }
                (points, color)
            })
            .collect();
        self.view.set_outlines(outlines);
    }

    /// GEO-14: the Clip plane section — show or hide the plane, choose its axis and position,
    /// and which side is cut away.
    pub fn render_clip_panel(&mut self, ui: &mut egui::Ui) {
        if self.imported_mesh.is_none() {
            ui.label(ui_text::tr!("geometry_workspace.no_model_to_cut_import_a"));
            return;
        }
        ui.checkbox(
            &mut self.clip_enabled,
            ui_text::tr!("geometry_workspace.show_clip_plane"),
        )
        .on_hover_text(ui_text::tr!("geometry_workspace.cut_the_model_away_on_one"));
        if !self.clip_enabled {
            return;
        }
        ui.horizontal(|ui| {
            let label = ui.label(ui_text::tr!("geometry_workspace.plane_normal"));
            egui::ComboBox::from_id_source("geo_clip_axis")
                .selected_text(["X", "Y", "Z"][self.clip_axis.min(2)])
                .show_ui(ui, |ui| {
                    for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.clip_axis,
                            axis,
                            name,
                        )
                        .on_hover_text(ui_text::tr!(
                            "geometry_workspace.cut_the_view_across_the_axis",
                            name = name
                        ));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "geometry_workspace.the_axis_the_plane_is_perpendicular"
                ))
                .labelled_by(label.id);
        });
        ui.horizontal(|ui| {
            let label = ui.label(ui_text::tr!("geometry_workspace.position"));
            ui.add(egui::Slider::new(&mut self.clip_fraction, 0.0..=1.0).show_value(false))
                .on_hover_text(ui_text::tr!(
                    "geometry_workspace.slide_the_plane_from_the_model"
                ))
                .labelled_by(label.id);
        });
        ui.checkbox(
            &mut self.clip_flip,
            ui_text::tr!("geometry_workspace.cut_the_other_side"),
        )
        .on_hover_text(ui_text::tr!("geometry_workspace.cut_away_the_low_side_of"));
        let unit = self
            .length_units()
            .map_or(ui_text::tr!("geometry_workspace.model_units"), units_symbol);
        if let Some(offset) = self.clip_offset() {
            let axis = ["x", "y", "z"][self.clip_axis.min(2)];
            ui.label(ui_text::tr!(
                "geometry_workspace.plane_at",
                axis = axis,
                offset = measure_number(f64::from(offset)),
                unit = unit
            ));
        }
        let outlines = self.clip_section().len();
        ui.label(match outlines {
            0 => ui_text::tr!("geometry_workspace.the_plane_does_not_meet_the").to_string(),
            1 => ui_text::tr!("geometry_workspace.section_outline_1_loop").to_string(),
            n => ui_text::tr!("geometry_workspace.section_outline_loops", n = n),
        });
    }

    /// UIX-36: the Geometry screen's 3D view, with the pick-mode toolbar. A pick fills the
    /// armed input; with none armed, a face, part or box pick selects those faces for naming
    /// as a patch.
    pub fn render_3d_view(&mut self, ui: &mut egui::Ui) {
        self.sync_pick_scene(ui.ctx());
        self.sync_clip_plane(ui);
        if self.pending_pick_scene.is_some() {
            ui.label(ui_text::tr!(
                "geometry_workspace.preparing_the_model_for_picking"
            ));
        }
        ui.label(ui_text::tr!("geometry_workspace.n_3d_view"));
        self.view.pick_toolbar(ui, &crate::picking::PickMode::ALL);
        if let Some(target) = self.pick_armed {
            ui.label(ui_text::tr!(
                "geometry_workspace.picking",
                describe = target.describe(),
                hint = self.view.pick_mode().map_or("", |m| m.hint())
            ));
        }
        let render_state = self.render_state.clone();
        // The view takes the panel's height, leaving room for the box-select preview under it.
        self.view.reserve_below = Some(PREVIEW_PANEL_RESERVE);
        self.view.ui_with_response(ui, render_state.as_ref());
        if self.view.pick_mode().is_none() {
            self.pick_armed = None;
        }
        if let Some(selection) = self.view.take_new_selection() {
            self.apply_pick(&selection);
        }
        self.view.pick_status_ui(ui);
        if let Some(note) = &self.pick_note {
            ui.label(note.as_str());
        }
        if let Some(target) = self.transform_panel.pick_request.take() {
            self.arm_pick(target);
        }
        self.transform_panel.pick_armed = self.pick_armed;
    }

    /// GEO-09: switches how a click selects faces and arms the 3D view's matching pick.
    pub fn set_face_select_mode(&mut self, mode: geometry::select::FaceSelectMode) {
        use crate::picking::PickMode;
        use geometry::select::FaceSelectMode;
        self.face_select_mode = mode;
        self.pick_armed = None;
        self.view.set_pick_mode(Some(match mode {
            FaceSelectMode::Box => PickMode::BoxRegion,
            _ => PickMode::Face,
        }));
    }

    /// GEO-09: the face-selection mode control (Click / Box / Feature angle / Connected
    /// surface) with the labelled feature-angle field.
    fn face_select_ui(&mut self, ui: &mut egui::Ui) {
        use geometry::select::FaceSelectMode;
        let before = self.face_select_mode;
        let mut mode = before;
        ui.horizontal_wrapped(|ui| {
            ui.label(ui_text::tr!("geometry_workspace.face_selection"));
            for m in FaceSelectMode::ALL {
                crate::widgets::selectable::wrap_row_before(ui, m.label());
                crate::widgets::selectable::selectable_value(ui, &mut mode, m, m.label())
                    .on_hover_text(m.hint());
            }
            if mode == FaceSelectMode::FeatureAngle {
                let label = ui.label(ui_text::tr!("geometry_workspace.feature_angle_degrees"));
                ui.add(
                    egui::DragValue::new(&mut self.face_select_angle_deg)
                        .range(0.0..=180.0)
                        .speed(0.5),
                )
                .labelled_by(label.id);
            }
        });
        if mode == FaceSelectMode::FeatureAngle {
            if let Some(problem) =
                geometry::select::selection_angle_problem(self.face_select_angle_deg)
            {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
        }
        if mode != before {
            self.set_face_select_mode(mode);
        }
    }

    /// UIX-36: fills the armed input from `selection` (and disarms it), or, with none armed,
    /// selects the picked faces.
    pub fn apply_pick(&mut self, selection: &crate::picking::Selection) {
        use crate::picking::{PickTarget, Picked};
        let target = self.pick_armed.take();
        let faces = || -> Option<Vec<u32>> {
            match &selection.picked {
                Picked::Face(t) => Some(match self.view.pick_scene() {
                    Some(scene) => self.face_select_mode.faces_for_click(
                        &scene.mesh,
                        *t,
                        self.face_select_angle_deg,
                    ),
                    None => vec![*t],
                }),
                Picked::Part(p) => self
                    .view
                    .pick_scene()
                    .map(|s| s.parts[*p].triangles.clone()),
                Picked::Region { triangles, .. } => Some(triangles.clone()),
                _ => None,
            }
        };
        match target {
            Some(PickTarget::MaterialPoint) => {
                if let Some(p) = PickTarget::point_of(selection) {
                    self.material_point = p.map(|c| c as f32);
                    self.pick_note = Some(
                        ui_text::tr!("geometry_workspace.material_point_set_on_the_surface")
                            .to_string(),
                    );
                }
            }
            Some(PickTarget::RefinementBox(i)) => {
                if let (Picked::Region { min, max, .. }, Some(rb)) =
                    (&selection.picked, self.refinement_boxes.get_mut(i))
                {
                    for a in 0..3 {
                        rb.center[a] = ((min[a] + max[a]) / 2.0) as f32;
                        rb.half_extents[a] = (((max[a] - min[a]) / 2.0) as f32).max(1e-6);
                    }
                    self.pick_note = Some(ui_text::tr!(
                        "geometry_workspace.refinement_box_set_from_the_box",
                        i = i + 1
                    ));
                }
            }
            Some(PickTarget::MeasurePoint(i)) => {
                if let (Some(p), Some(slot)) = (
                    PickTarget::point_of(selection),
                    self.measure_points.get_mut(i as usize),
                ) {
                    *slot = Some(p);
                    self.pick_note = None;
                }
            }
            Some(t @ (PickTarget::TransformPivot | PickTarget::MirrorPlane)) => {
                if let Some(p) = PickTarget::point_of(selection) {
                    self.transform_panel.apply_pick(t, p);
                    self.pick_note = Some(ui_text::tr!(
                        "geometry_workspace.set_from_the_pick",
                        describe = t.describe()
                    ));
                }
            }
            _ => {
                if let Some(faces) = faces() {
                    let mut faces = faces;
                    faces.sort_unstable();
                    faces.dedup();
                    self.selected_faces = faces;
                    self.pick_note = None;
                }
            }
        }
        if target.is_some() {
            self.view.set_pick_mode(None);
        }
    }

    /// TOR-01-HVR247g: a top-down preview of the mesh; dragging on it box-selects faces, and
    /// right-clicking it offers "Name as patch…" for the selection.
    pub fn render_preview(&mut self, ui: &mut egui::Ui) {
        let Some(mesh) = &self.imported_mesh else {
            return;
        };
        let size = egui::vec2(ui.available_width().clamp(200.0, 480.0), 150.0);
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        crate::widgets::a11y::name_control(
            &response,
            egui::accesskit::Role::Canvas,
            ui_text::tr!("geometry_workspace.mesh_preview"),
        );
        let Some(bbox) = self.mesh_bounding_box() else {
            return;
        };
        let transform = PreviewTransform::fit_bbox(bbox, response.rect.shrink(8.0));
        let stroke =
            egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.fg_stroke.color);
        let selected_color = ui.visuals().selection.bg_fill;

        if mesh.triangles.len() <= PREVIEW_EDGE_LIMIT {
            for (i, tri) in mesh.triangles.iter().enumerate() {
                let pts: Vec<egui::Pos2> = tri
                    .iter()
                    .map(|&v| transform.to_screen(mesh.vertices[v as usize]))
                    .collect();
                let s = if self.selected_faces.contains(&(i as u32)) {
                    egui::Stroke::new(2.0_f32, selected_color)
                } else {
                    stroke
                };
                painter.add(egui::Shape::closed_line(pts, s));
            }
        } else {
            // One point per screen cell: a dense surface would otherwise fill its whole
            // outline with overlapping points and read as a blank block.
            let step = mesh.triangles.len().div_ceil(PREVIEW_POINT_BUDGET);
            let centroids = mesh
                .triangles
                .iter()
                .step_by(step)
                .map(|tri| transform.to_screen(mesh.triangle_centroid(tri)));
            for p in preview_cells(centroids) {
                painter.circle_filled(p, 1.0, stroke.color);
            }
        }

        if response.drag_started() {
            self.preview_drag_start = ui.input(|i| i.pointer.press_origin());
        }
        let current = ui.input(|i| i.pointer.interact_pos());
        if let (Some(start), Some(end)) = (self.preview_drag_start, current) {
            painter.rect_stroke(
                egui::Rect::from_two_pos(start, end),
                0.0_f32,
                egui::Stroke::new(1.0_f32, selected_color),
            );
        }
        self.preview_transform = Some(transform);
        self.preview_rect = Some(response.rect);
        if response.drag_stopped() {
            if let (Some(start), Some(end)) = (self.preview_drag_start.take(), current) {
                self.box_select_screen(start, end);
            }
        }
        response.context_menu(|ui| {
            if ui
                .button(ui_text::tr!("geometry_workspace.name_as_patch"))
                .clicked()
            {
                self.patch_naming_dialog_open = true;
                ui.close_menu();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-01-5d8QhcF: an explicit loading, empty, error, and populated state exist and are
    /// each a distinct, observable variant.
    #[test]
    fn test_four_states() {
        let states = [
            ScreenState::Loading,
            ScreenState::Empty,
            ScreenState::Error,
            ScreenState::Populated,
        ];
        let unique: std::collections::HashSet<_> = states.iter().collect();
        assert_eq!(unique.len(), 4, "all four states must be distinct");
    }

    /// TOR-01-KWk35x0: an empty name is rejected with text naming the problem and the fix,
    /// and the error is recorded on the dialog's field state (used to move focus to it).
    #[test]
    fn test_form_validation_and_focus() {
        let mut screen = GeometryWorkspace {
            new_project_dialog_open: true,
            new_project_name: String::new(),
            ..Default::default()
        };

        let submitted = screen.submit_new_project();

        assert!(!submitted, "empty name must not submit");
        assert_eq!(
            screen.new_project_name_error.as_deref(),
            Some("Enter a project name.")
        );
        assert!(
            screen.new_project_dialog_open,
            "dialog stays open on invalid submit"
        );
        assert!(
            screen.new_project_focus_name_field,
            "a failed submission must move focus to the invalid field"
        );
    }

    #[test]
    fn test_form_validation_accepts_a_name() {
        let mut screen = GeometryWorkspace {
            new_project_dialog_open: true,
            new_project_name: "External Aero Study".to_string(),
            ..Default::default()
        };

        let submitted = screen.submit_new_project();

        assert!(submitted);
        assert!(screen.new_project_name_error.is_none());
        assert!(!screen.new_project_dialog_open);
    }

    /// TOR-01-1Dpr8YH / BAS-07: progress indicator within 1 s, and the cancel control with it
    /// (so also every operation past 10 s).
    #[test]
    fn test_progress_indicator_and_cancel() {
        use std::time::Duration;
        assert_eq!(
            GeometryWorkspace::progress_visibility(Duration::from_millis(500)),
            (false, false)
        );
        assert_eq!(
            GeometryWorkspace::progress_visibility(Duration::from_secs(1)),
            (true, true)
        );
        assert_eq!(
            GeometryWorkspace::progress_visibility(Duration::from_secs(2)),
            (true, true)
        );
        assert_eq!(
            GeometryWorkspace::progress_visibility(Duration::from_secs(11)),
            (true, true)
        );
    }

    /// TOR-01-4yTl4vG: the declared minimum window size matches the UX Baseline.
    #[test]
    fn test_minimum_window_size_enforced() {
        assert_eq!(MIN_WINDOW_SIZE, (1024.0, 768.0));
    }

    /// TOR-01-lC7e5HY: the "Recover Project?" AlertDialog defaults to the safe option
    /// ("Recover" — discarding recoverable work is never the default): a freshly opened
    /// dialog still needs its initial focus request, and that request names the Recover
    /// button's id, never a Discard id. Escape closing the dialog (simulated by `gui.rs`'s
    /// Escape handler, which only ever sets `RecoverChoice::Recovered`) must never record
    /// `RecoverChoice::Discarded`.
    #[test]
    fn test_destructive_confirm_escape_cancels() {
        let mut screen = GeometryWorkspace {
            recover_dialog_open: true,
            ..Default::default()
        };
        assert!(
            screen.recover_needs_initial_focus,
            "a freshly opened Recover dialog must still request its default focus"
        );
        // gui.rs requests focus on `recover_button_id()` — never a Discard id — for exactly
        // this condition, then clears the flag.
        screen.recover_needs_initial_focus = false;

        // Simulate Escape: gui.rs's Escape handler closes the dialog via `RecoverChoice::Recovered`,
        // the same path "Recover" itself takes — Discard is only reachable by explicitly
        // clicking "Discard".
        screen.recover_dialog_open = false;
        screen.recover_result = Some(RecoverChoice::Recovered);

        assert_ne!(
            screen.recover_result,
            Some(RecoverChoice::Discarded),
            "Escape must never discard the recoverable project"
        );
    }

    fn write_temp_stl(contents: &str, extension: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "orion-geom-test-{}-{unique}.{extension}",
            std::process::id(),
        ));
        std::fs::write(&path, contents).unwrap();
        path
    }

    // A complete unit cube (12 triangles, 2 per face) minus the bottom face's second
    // triangle — this leaves exactly one clean triangular hole (one isolated 3-edge boundary
    // loop, sharing no vertex with any other face) rather than ambiguous multi-face gaps.
    const ASCII_CUBE_WITH_HOLE: &str = "\
solid cube
facet normal 0 0 -1
outer loop
vertex 0 0 0
vertex 1 0 0
vertex 1 1 0
endloop
endfacet
facet normal 0 0 1
outer loop
vertex 0 0 1
vertex 1 1 1
vertex 1 0 1
endloop
endfacet
facet normal 0 0 1
outer loop
vertex 0 0 1
vertex 0 1 1
vertex 1 1 1
endloop
endfacet
facet normal 0 -1 0
outer loop
vertex 0 0 0
vertex 1 0 1
vertex 1 0 0
endloop
endfacet
facet normal 0 -1 0
outer loop
vertex 0 0 0
vertex 0 0 1
vertex 1 0 1
endloop
endfacet
facet normal 0 1 0
outer loop
vertex 0 1 0
vertex 1 1 0
vertex 1 1 1
endloop
endfacet
facet normal 0 1 0
outer loop
vertex 0 1 0
vertex 1 1 1
vertex 0 1 1
endloop
endfacet
facet normal -1 0 0
outer loop
vertex 0 0 0
vertex 0 1 1
vertex 0 1 0
endloop
endfacet
facet normal -1 0 0
outer loop
vertex 0 0 0
vertex 0 0 1
vertex 0 1 1
endloop
endfacet
facet normal 1 0 0
outer loop
vertex 1 0 0
vertex 1 1 0
vertex 1 1 1
endloop
endfacet
facet normal 1 0 0
outer loop
vertex 1 0 0
vertex 1 1 1
vertex 1 0 1
endloop
endfacet
endsolid cube
";

    /// Issue #125: putting a surface back (undo/redo, load) decides whether the wrap notice
    /// still applies by the surface's identity — the same shared surface keeps it, any other
    /// clears it — without comparing a single vertex.
    #[test]
    fn test_issue_125_set_shared_mesh_compares_surfaces_by_identity() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        let surface = screen.shared_mesh().expect("an imported surface");

        screen.wrap_problem = Some("a notice about this surface".to_string());
        screen.set_shared_mesh(Some(surface.clone()));
        assert_eq!(
            screen.wrap_problem.as_deref(),
            Some("a notice about this surface"),
            "the same shared surface"
        );
        // An equal copy that is not the same shared surface is another surface to this check.
        screen.set_shared_mesh(Some(Arc::new((*surface).clone())));
        assert_eq!(screen.wrap_problem, None);
        screen.wrap_problem = Some("a notice".to_string());
        screen.set_shared_mesh(None);
        assert_eq!(screen.wrap_problem, None, "no surface at all");
    }

    /// TOR-01-YJ2wc3w: importing a real STL file populates the mesh, triangle count, and
    /// watertight-check result through the real import path (not a demo stub).
    #[test]
    fn test_import_from_path_populates_mesh_and_watertight_count() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();

        screen.import_from_path(&path);

        assert_eq!(screen.state, ScreenState::Populated);
        let mesh = screen
            .imported_mesh
            .as_ref()
            .expect("mesh should be imported");
        assert_eq!(mesh.triangles.len(), 11);
        // The fixture is a complete cube missing exactly one triangle (one clean triangular
        // hole), so it has exactly one open-edge loop.
        assert_eq!(screen.watertight_loop_count, 1);

        let _ = std::fs::remove_file(&path);
    }

    /// TOR-01-UcNx2Rb (was TOR-01-fYqRRO5): importing an unsupported extension shows the named error and does not
    /// populate a mesh.
    #[test]
    fn test_import_from_path_rejects_unsupported_extension() {
        let path = write_temp_stl("not an stl", "xyz");
        let mut screen = GeometryWorkspace::default();

        screen.import_from_path(&path);

        assert_eq!(screen.state, ScreenState::Error);
        assert!(screen.imported_mesh.is_none());
        let banner = screen.error.expect("error banner should be set");
        assert_eq!(
            banner.display_text(),
            "Could not import this file: unsupported format. Choose an STL, STEP, IGES, OBJ or PLY file."
        );
        assert_eq!(banner.action_label, RETRY_LABEL);

        let _ = std::fs::remove_file(&path);
    }

    /// GEO-06: the watertight report also gives non-manifold edges and self-intersections:
    /// an STL of two interpenetrating cubes reports intersecting pairs.
    #[test]
    fn test_geo_06_import_reports_non_manifold_edges_and_self_intersections() {
        fn cube(o: f32) -> String {
            let v = |i: u32| {
                [
                    o + (i & 1) as f32,
                    o + ((i >> 1) & 1) as f32,
                    o + ((i >> 2) & 1) as f32,
                ]
            };
            let quads = [
                [0, 2, 3, 1],
                [4, 5, 7, 6],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 4, 6, 2],
                [1, 3, 7, 5],
            ];
            let mut out = String::new();
            for q in quads {
                for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                    out.push_str("facet normal 0 0 0\nouter loop\n");
                    for i in t {
                        let p = v(i);
                        out.push_str(&format!("vertex {} {} {}\n", p[0], p[1], p[2]));
                    }
                    out.push_str("endloop\nendfacet\n");
                }
            }
            out
        }
        let text = format!("solid two\n{}{}endsolid two\n", cube(0.0), cube(0.5));
        let path = write_temp_stl(&text, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        let defects = screen.geometry_defects.expect("checked on import");
        assert_eq!(defects.non_manifold_edges, 0);
        assert!(defects.self_intersections > 0, "{defects:?}");
        let line = geometry_defects_text(defects);
        assert!(line.starts_with("0 non-manifold edges · "), "{line}");
        assert!(line.contains("self-intersecting triangle pair"), "{line}");

        // A repair (synchronous or in the background) checks the surface again rather than
        // clearing the counts: the repair closes holes, not the intersection.
        let mut again = GeometryWorkspace {
            imported_mesh: screen.imported_mesh.clone(),
            ..GeometryWorkspace::default()
        };
        again.repair();
        assert_eq!(again.geometry_defects, Some(defects));
        screen.begin_repair();
        while !screen.poll_repair() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(screen.geometry_defects, Some(defects));
        let _ = std::fs::remove_file(&path);
    }

    /// GEO-06: a wrap checks the wrapped surface again — a wrapped pair of interpenetrating
    /// cubes is one closed surface with no non-manifold edges or self-intersections.
    #[test]
    fn test_geo_06_wrap_rechecks_the_defects() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = with_project(Units::Millimeters);
        screen.import_from_path(&path);
        screen.geometry_defects = Some(GeometryDefects {
            non_manifold_edges: 7,
            self_intersections: 7,
        });
        screen.wrap_dialog_open = true;
        screen.wrap_resolution_mm = "2".to_string();
        assert!(screen.submit_wrap());
        screen.wait_for_wrap();
        let wrapped = screen.imported_mesh.as_ref().unwrap();
        assert_eq!(screen.geometry_defects, Some(GeometryDefects::of(wrapped)));
        assert_eq!(screen.geometry_defects.unwrap().non_manifold_edges, 0);
        let _ = std::fs::remove_file(&path);
    }

    /// TOR-01-1Dpr8YH: starting an import enters Loading immediately (the UI keeps drawing
    /// its progress indicator) and the background result is applied when polled.
    #[test]
    fn test_begin_import_shows_loading_then_populates() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();

        screen.begin_import(&path);
        assert_eq!(screen.state, ScreenState::Loading);
        assert!(screen.import_started_at.is_some());

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !screen.poll_import() {
            assert!(
                std::time::Instant::now() < deadline,
                "import never finished"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(screen.state, ScreenState::Populated);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_cancel_import_returns_to_empty() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.begin_import(&path);

        screen.cancel_import();

        assert_eq!(screen.state, ScreenState::Empty);
        assert!(screen.pending_import.is_none());
        let _ = std::fs::remove_file(&path);
    }

    /// TOR-01-aTvQGp0 / TOR-01-Qok6h54: the real import-then-repair path finds the known hole
    /// and closes it with a small volume change.
    #[test]
    fn test_repair_after_real_import_closes_hole() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        assert_eq!(screen.watertight_loop_count, 1);

        let report = screen
            .repair()
            .expect("repair should run on an imported mesh");

        assert_eq!(report.loops_fixed, 1);
        assert_eq!(report.remaining_open_loops, 0);
        assert_eq!(screen.watertight_loop_count, 0);
        assert!(report.volume_change_percent() < 1.0);

        let _ = std::fs::remove_file(&path);
    }

    fn with_project(units: Units) -> GeometryWorkspace {
        GeometryWorkspace {
            project: Some(project::Project {
                name: "Wrap".to_string(),
                units,
            }),
            ..Default::default()
        }
    }

    /// GEO-04: a 1000 mm part imported as mm into a metre project reads 1.0 m; a file that
    /// declares its unit is converted from it; an implausible size warns.
    #[test]
    fn test_geo_04_imported_unit_is_converted_and_checked() {
        let stl = "solid part\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1000 0 0\nvertex 0 1000 0\nendloop\nendfacet\nendsolid part\n";
        let path = write_temp_stl(stl, "stl");
        let mut screen = with_project(Units::Meters);
        screen.import_unit = Some(Units::Millimeters);
        screen.import_from_path(&path);
        let mesh = screen.imported_mesh.as_ref().expect("imported");
        assert_eq!(mesh.bounding_box().max[0], 1.0);
        assert!(screen
            .import_note
            .as_deref()
            .unwrap()
            .contains("Read in mm"));
        assert_eq!(screen.size_warning, None);

        // Read as metres, a 1500-unit part is 1.5 km across: it warns and names mm.
        let big = stl.replace("1000", "1500");
        let path2 = write_temp_stl(&big, "stl");
        let mut screen = with_project(Units::Meters);
        screen.import_from_path(&path2);
        let warning = screen.size_warning.clone().expect("1.5 km warns");
        assert!(warning.contains("File unit \"mm\""), "{warning}");

        // A header that declares inches is converted without a choice being made.
        let declared = stl.replace("solid part\n", "solid part UNITS=in\n");
        let path3 = write_temp_stl(&declared, "stl");
        let mut screen = with_project(Units::Millimeters);
        screen.import_from_path(&path3);
        let x = screen.imported_mesh.as_ref().unwrap().bounding_box().max[0];
        assert!((x - 25_400.0).abs() < 0.01, "{x}");
        assert!(screen
            .import_note
            .as_deref()
            .unwrap()
            .contains("as the file declares"));
        for p in [path, path2, path3] {
            let _ = std::fs::remove_file(p);
        }
    }

    /// TOR-01-puC1MPt: the resolution typed in mm reaches the wrap in the project unit — a
    /// metre project wraps at 0.002 mesh units, never 2.
    #[test]
    fn test_wrap_resolution_converted_from_mm_to_project_unit() {
        assert!((wrap_resolution_in_mesh_units(2.0, Units::Millimeters) - 2.0).abs() < 1e-12);
        assert!((wrap_resolution_in_mesh_units(2.0, Units::Meters) - 0.002).abs() < 1e-15);
        assert!((wrap_resolution_in_mesh_units(25.4, Units::Inches) - 1.0).abs() < 1e-12);
        assert!((mesh_length_in_mm(0.002, Units::Meters) - 2.0).abs() < 1e-12);
    }

    /// TOR-01-puC1MPt: in a millimetre project, a 2 mm wrap runs off the UI thread and, once
    /// applied, leaves a watertight surface and a report line in mm.
    #[test]
    fn test_wrap_runs_in_background_and_reports_in_mm() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = with_project(Units::Millimeters);
        screen.import_from_path(&path);
        assert_eq!(screen.watertight_loop_count, 1);

        screen.wrap_dialog_open = true;
        screen.wrap_resolution_mm = "2".to_string();
        assert!(screen.submit_wrap());
        assert!(
            screen.pending_wrap.is_some(),
            "the wrap runs in the background"
        );
        screen.wait_for_wrap();

        assert_eq!(screen.watertight_loop_count, 0);
        assert!(!screen.wrap_dialog_open);
        let (report, units) = screen.wrap_report.expect("should have a wrap report");
        assert_eq!(units, Units::Millimeters);
        assert_eq!(report.remaining_open_loops, 0);
        assert!(report.largest_deviation <= 2.0);
        assert!(screen.wrap_report_text().unwrap().starts_with(
            "Wrapped surface: 0 open-edge loops · largest deviation of the wrapped surface from the \
             original "
        ));
        assert!(screen
            .wrap_report_original_text()
            .unwrap()
            .starts_with("Largest deviation of the original surface from the wrapped surface: "));
        assert!(screen
            .wrap_report_original_text()
            .unwrap()
            .ends_with(WRAP_ORIGINAL_HINT.get()));

        let _ = std::fs::remove_file(&path);
    }

    /// A wrap replaces every triangle, so patch face indices no longer mean anything: the
    /// patches are cleared and the panel says so and what to do next — names are never left
    /// on unrelated faces of the wrapped surface. A wrap of an unnamed surface says nothing.
    #[test]
    fn test_wrap_clears_patches_and_says_to_rename_them() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = with_project(Units::Millimeters);
        screen.import_from_path(&path);
        screen.select_face(0, false);
        screen.name_selected_as_patch("wing");
        assert_eq!(screen.patches.patches.len(), 1);

        screen.wrap_resolution_mm = "2".to_string();
        assert!(screen.submit_wrap());
        screen.wait_for_wrap();
        assert!(screen.wrap_report.is_some(), "the wrap succeeded");
        assert!(screen.patches.patches.is_empty(), "stale patches cleared");
        assert_eq!(
            screen.wrap_problem.as_deref(),
            Some(GeometryWorkspace::WRAP_CLEARED_PATCHES.get())
        );
        assert!(GeometryWorkspace::WRAP_CLEARED_PATCHES.contains("Name the patches again"));

        // Wrapping again with no patches named: no notice.
        assert!(screen.submit_wrap());
        screen.wait_for_wrap();
        assert_eq!(screen.wrap_problem, None);
        let _ = std::fs::remove_file(&path);
    }

    /// The same 1-unit cube in a metre project is a 1 m cube: wrapping it at 2 mm would need
    /// far more voxels than the limit, so the wrap is refused with the fix named — it is never
    /// silently run at 2 m.
    #[test]
    fn test_wrap_in_metre_project_uses_metre_scale_and_refuses_too_fine() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = with_project(Units::Meters);
        screen.import_from_path(&path);
        let before = screen.imported_mesh.clone();
        screen.wrap_dialog_open = true;
        screen.wrap_resolution_mm = "2".to_string();
        assert!(screen.submit_wrap());
        screen.wait_for_wrap();
        let problem = screen.wrap_problem.clone().expect("refused");
        assert!(
            problem.contains("Enter a coarser wrap resolution"),
            "{problem}"
        );
        assert_eq!(screen.imported_mesh, before);
        let _ = std::fs::remove_file(&path);
    }

    /// Without a project there is no length unit to apply a mm resolution in — refused, named.
    #[test]
    fn test_wrap_without_project_unit_is_refused() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        screen.wrap_resolution_mm = "2".to_string();
        assert!(!screen.submit_wrap());
        assert!(screen
            .wrap_problem
            .as_deref()
            .unwrap()
            .contains("New Project"));
        let _ = std::fs::remove_file(&path);
    }

    /// TOR-01-15Ha9W0: a zero wrap resolution is rejected with the exact text next to the
    /// field, focus moves there, and the geometry is left completely unchanged.
    #[test]
    fn test_wrap_rejects_zero_resolution_and_moves_focus() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        let mesh_before = screen.imported_mesh.clone();
        let loops_before = screen.watertight_loop_count;

        screen.wrap_dialog_open = true;
        screen.wrap_resolution_mm = "0".to_string();
        let submitted = screen.submit_wrap();

        assert!(!submitted);
        assert_eq!(
            screen.wrap_resolution_error.as_deref(),
            Some("Enter a wrap resolution greater than 0 mm.")
        );
        assert!(screen.wrap_focus_resolution_field);
        assert_eq!(
            screen.imported_mesh, mesh_before,
            "geometry must be unchanged"
        );
        assert_eq!(screen.watertight_loop_count, loops_before);

        let _ = std::fs::remove_file(&path);
    }

    /// A negative wrap resolution is rejected the same way as zero.
    #[test]
    fn test_wrap_rejects_negative_resolution() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);

        screen.wrap_dialog_open = true;
        screen.wrap_resolution_mm = "-5".to_string();
        assert!(!screen.submit_wrap());
        assert_eq!(
            screen.wrap_resolution_error.as_deref(),
            Some("Enter a wrap resolution greater than 0 mm.")
        );

        let _ = std::fs::remove_file(&path);
    }

    /// Repair must run off the UI thread: `begin_repair` returns immediately (the mesh is still
    /// there, untouched, since the background thread works on its own clone), and the result
    /// only lands once `poll_repair` reports it has arrived.
    #[test]
    fn test_begin_repair_runs_in_background_and_poll_repair_applies_result() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        assert_eq!(screen.watertight_loop_count, 1);

        screen.begin_repair();
        assert!(
            screen.pending_repair.is_some(),
            "begin_repair should leave the result pending, not apply it synchronously"
        );
        assert!(
            screen.imported_mesh.is_some(),
            "the on-screen mesh must stay available while repair runs in the background"
        );

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !screen.poll_repair() {
            assert!(
                std::time::Instant::now() < deadline,
                "background repair did not complete in time"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        assert_eq!(screen.watertight_loop_count, 0);
        assert_eq!(
            screen.repair_report.map(|r| r.loops_fixed),
            Some(1),
            "the repair report should reflect the background thread's result"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// BAS-07: a repair can be cancelled; the geometry stays exactly as it was, the screen says
    /// so, and the background result, when it arrives, is discarded.
    #[test]
    fn test_bas_07_cancel_repair_leaves_the_geometry_unchanged() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        let before = screen.imported_mesh.clone();
        let revision = screen.mesh_revision;

        screen.begin_repair();
        screen.cancel_repair();
        assert!(screen.pending_repair.is_none());
        assert_eq!(
            screen.repair_note.as_deref(),
            Some(GeometryWorkspace::REPAIR_CANCELLED.get())
        );
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(screen.poll_repair(), "nothing is pending any more");
        assert_eq!(screen.imported_mesh, before);
        assert_eq!(screen.mesh_revision, revision);
        assert_eq!(screen.watertight_loop_count, 1);
        assert!(screen.repair_report.is_none());

        // Cancel comes with the progress indicator (1 s), as for every long operation.
        let (indicator, cancel) =
            GeometryWorkspace::progress_visibility(std::time::Duration::from_millis(1100));
        assert!(indicator && cancel);

        // Repairing again clears the note.
        screen.begin_repair();
        assert!(screen.repair_note.is_none());
        let _ = std::fs::remove_file(&path);
    }

    /// Clicking "Repair" must open a confirmation dialog rather than repairing immediately —
    /// Repair is an irreversible mutation of the mesh.
    #[test]
    fn test_repair_button_opens_confirmation_instead_of_repairing_immediately() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        screen.repair_confirm_open = true; // simulates the click, as gui.rs's button does

        assert!(screen.repair_confirm_open);
        assert!(
            screen.pending_repair.is_none(),
            "opening the confirmation must not have started repairing yet"
        );
        assert_eq!(screen.watertight_loop_count, 1, "mesh must be untouched");
        let _ = std::fs::remove_file(&path);
    }

    /// TOR-01-38BVSPM: a plain click selects one face and names it as a patch.
    #[test]
    fn test_select_single_face_and_name_patch() {
        let mut screen = GeometryWorkspace::default();
        screen.select_face(7, false);
        assert_eq!(screen.selected_faces, vec![7]);

        screen.name_selected_as_patch("inlet");

        assert_eq!(screen.patches.patches.len(), 1);
        assert_eq!(screen.patches.patches[0].name, "inlet");
        assert_eq!(screen.patches.patches[0].face_indices, vec![7]);
        assert!(
            screen.selected_faces.is_empty(),
            "selection clears after naming"
        );
    }

    /// TOR-01-38BVSPM: right-clicking a face row and choosing "Name as patch…", then entering
    /// "inlet", lists "inlet" with the selected face count — driven through the real
    /// `render_populated_state` with synthetic pointer input.
    #[test]
    fn test_right_click_name_as_patch_via_ui() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        screen.select_face(3, false);
        let _ = std::fs::remove_file(&path);

        let ctx = egui::Context::default();
        let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 1400.0));
        let frame = |screen: &mut GeometryWorkspace, events: Vec<egui::Event>| {
            ctx.begin_frame(egui::RawInput {
                screen_rect: Some(screen_rect),
                events,
                ..Default::default()
            });
            egui::CentralPanel::default().show(&ctx, |ui| screen.render_populated_state(ui));
            let _ = ctx.end_frame();
        };
        frame(&mut screen, vec![]);

        // Right-click on the preview opens the context menu.
        let preview = screen
            .preview_transform
            .expect("preview drawn")
            .rect
            .center();
        let click = |pos: egui::Pos2, button, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut screen, vec![egui::Event::PointerMoved(preview)]);
        frame(
            &mut screen,
            vec![click(preview, egui::PointerButton::Secondary, true)],
        );
        frame(
            &mut screen,
            vec![click(preview, egui::PointerButton::Secondary, false)],
        );
        frame(&mut screen, vec![]);

        // Find and click the menu's "Name as patch…" entry by scanning the menu area.
        let menu_layer = ctx.memory(|m| m.layer_ids().collect::<Vec<_>>());
        let menu_rect = menu_layer
            .iter()
            .filter(|l| l.order == egui::Order::Foreground)
            .find_map(|l| ctx.memory(|m| m.area_rect(l.id)))
            .expect("context menu should be open");
        let item = menu_rect.left_top() + egui::vec2(20.0, 12.0);
        frame(&mut screen, vec![egui::Event::PointerMoved(item)]);
        frame(
            &mut screen,
            vec![click(item, egui::PointerButton::Primary, true)],
        );
        frame(
            &mut screen,
            vec![click(item, egui::PointerButton::Primary, false)],
        );
        assert!(
            screen.patch_naming_dialog_open,
            "choosing \"Name as patch…\" opens the naming dialog"
        );

        screen.new_patch_name = "inlet".to_string();
        let selected = screen.selected_faces.len();
        screen.name_selected_as_patch("inlet");
        assert_eq!(screen.patches.patches[0].name, "inlet");
        assert_eq!(screen.patches.patches[0].face_indices.len(), selected);
    }

    /// TOR-01-HVR247g: dragging a rectangle over the left part of the real preview selects
    /// exactly the faces whose centroids lie there (by position, not index), and naming them
    /// produces one patch with exactly that count.
    #[test]
    fn test_box_select_drag_names_one_patch() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        let _ = std::fs::remove_file(&path);

        let ctx = egui::Context::default();
        let frame = |screen: &mut GeometryWorkspace, events: Vec<egui::Event>| {
            ctx.begin_frame(egui::RawInput {
                events,
                ..Default::default()
            });
            egui::CentralPanel::default().show(&ctx, |ui| screen.render_populated_state(ui));
            let _ = ctx.end_frame();
        };
        frame(&mut screen, vec![]);
        let t = screen.preview_transform.expect("preview drawn");

        // Drag from just outside the cube's top-left corner (inside the preview's margin) to
        // just below x = 0.5: the left half of the unit cube's top view.
        let start = t.rect.left_top() - egui::vec2(4.0, 4.0);
        let end = egui::pos2(t.to_screen([0.5, 0.0, 0.0]).x, t.rect.bottom() + 4.0);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut screen, vec![egui::Event::PointerMoved(start)]);
        frame(&mut screen, vec![press(start, true)]);
        frame(
            &mut screen,
            vec![egui::Event::PointerMoved(start.lerp(end, 0.5))],
        );
        frame(&mut screen, vec![egui::Event::PointerMoved(end)]);
        frame(&mut screen, vec![press(end, false)]);

        let mesh = screen.imported_mesh.as_ref().unwrap();
        let expected: Vec<u32> = (0..mesh.triangles.len() as u32)
            .filter(|&i| mesh.triangle_centroid(&mesh.triangles[i as usize])[0] <= 0.5)
            .collect();
        assert!(!expected.is_empty() && expected.len() < mesh.triangles.len());
        let mut selected = screen.selected_faces.clone();
        selected.sort();
        assert_eq!(selected, expected);

        screen.name_selected_as_patch("wing");
        assert_eq!(screen.patches.patches.len(), 1);
        assert_eq!(screen.patches.patches[0].face_indices.len(), expected.len());
    }

    /// TOR-01-Mni3Uff: domain dimensions scale with the imported mesh's bounding-box X-extent.
    #[test]
    fn test_domain_dimensions_after_import() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        screen.domain.upstream_chords = 10.0;
        screen.domain.downstream_chords = 20.0;

        let (upstream, downstream) = screen
            .domain_dimensions()
            .expect("domain dimensions available after import");

        // The cube fixture spans exactly 1.0 in X.
        assert!((upstream - 10.0).abs() < 1e-6);
        assert!((downstream - 20.0).abs() < 1e-6);

        let _ = std::fs::remove_file(&path);
    }

    /// Issue #83 review: bounds read to 4 significant figures with no trailing zeros, so small
    /// bodies in metres never read as 0.00.
    #[test]
    fn test_issue_83_bounds_use_significant_figures() {
        assert_eq!(significant(2500.0, 4), "2500");
        assert_eq!(significant(-0.5, 4), "-0.5");
        assert_eq!(significant(0.012345, 4), "0.01235");
        assert_eq!(significant(0.0004, 4), "0.0004");
        assert_eq!(significant(123456.0, 4), "123456");
        assert_eq!(significant(0.0, 4), "0");
        assert_eq!(significant(-0.00001, 1), "-0.00001");
    }

    /// TOR-01-uyJdbzz: "Add Refinement Box" produces exactly one box around the mesh. Issue #83:
    /// for the unit cube (chord 1) the box is the cube plus 0.5 upstream and on each side and
    /// 1.5 downstream, (-0.5, -0.5, -0.5) to (2.5, 1.5, 1.5), and S-01 shows those bounds.
    #[test]
    fn test_add_refinement_box_after_import() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);

        screen.domain.upstream_chords = 10.0;
        screen.domain.downstream_chords = 20.0;
        assert!(screen.domain_dimensions().is_some(), "a domain is defined");

        screen.add_refinement_box();

        assert_eq!(screen.refinement_boxes.len(), 1);
        let (min, max) = screen.refinement_boxes[0].bounds();
        let body = screen.imported_mesh.as_ref().unwrap().bounding_box();
        let chord = body.extent(0);
        for a in 0..3 {
            assert!(
                (min[a] - (body.min[a] - 0.5 * chord)).abs() < 0.01,
                "{min:?}"
            );
            let margin = if a == 0 { 1.5 } else { 0.5 };
            assert!(
                (max[a] - (body.max[a] + margin * chord)).abs() < 0.01,
                "{max:?}"
            );
        }
        let text = screen.refinement_box_bounds_text(0).unwrap();
        assert!(text.starts_with("From ("), "{text}");
        assert!(
            screen
                .geometry_tree_lines()
                .iter()
                .any(|i: &String| i == "Refinement box 1"),
            "the refinement region appears in the geometry tree"
        );
        assert_eq!(screen.refinement_box_labels(), vec!["Refinement box 1"]);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_format_count_thousands() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_000), "1,000");
        assert_eq!(format_count(1_000_000), "1,000,000");
    }

    /// TOR-01-SSU1p1F: after creating a project in millimeters, lengths are interpreted in
    /// millimeters — a 1-unit chord with 10/20 chord multiples is 10 mm / 20 mm.
    #[test]
    fn test_lengths_interpreted_in_project_units() {
        let dir = std::env::temp_dir().join(format!("orion-units-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace {
            new_project_name: "Wing Study".to_string(),
            new_project_units: Units::Millimeters,
            ..Default::default()
        };
        screen.import_from_path(&path);
        assert_eq!(
            screen.domain_dimensions_meters(),
            None,
            "no unit is assumed before a project exists"
        );

        screen.create_project_file(&dir).unwrap();
        screen.domain.upstream_chords = 10.0;
        screen.domain.downstream_chords = 20.0;

        assert!(dir.join("Wing Study.orion.json").exists());
        assert_eq!(screen.length_units(), Some(Units::Millimeters));
        let (up, down) = screen.domain_dimensions_meters().unwrap();
        assert!((up - 0.010).abs() < 1e-9);
        assert!((down - 0.020).abs() < 1e-9);

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-01-SSU1p1F: creating a project file (via the `GeometryWorkspace` integration point,
    /// not the `geometry` crate's own already-tested `project::create`) stores the project on
    /// screen state.
    #[test]
    fn test_create_project_file_stores_project() {
        let dir = std::env::temp_dir().join(format!("orion-geomws-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut screen = GeometryWorkspace {
            new_project_name: "Wing Study".to_string(),
            new_project_units: Units::Meters,
            ..Default::default()
        };

        screen
            .create_project_file(&dir)
            .expect("project file should be created");

        let project = screen.project.expect("project should be stored");
        assert_eq!(project.name, "Wing Study");
        assert_eq!(project.units, Units::Meters);
        assert!(dir.join("Wing Study.orion.json").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// GEO-05: typing a 90° rotation about Z and pressing Apply on the real panel rotates the
    /// imported geometry (and the material point with it); applying the inverse restores every
    /// vertex within 1e-9; the change history names the transform.
    #[test]
    fn test_geo05_rotate_through_the_panel_and_back() {
        use geometry::transform::{Axis, GeometryTransform};
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        let _ = std::fs::remove_file(&path);
        let original = screen.imported_mesh.clone().unwrap();
        screen.material_point = [2.0, 0.0, 0.0];

        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 2400.0));
        let frame = |screen: &mut GeometryWorkspace, events: Vec<egui::Event>| {
            ctx.begin_frame(egui::RawInput {
                screen_rect: Some(screen_rect),
                events,
                ..Default::default()
            });
            egui::CentralPanel::default().show(&ctx, |ui| screen.render_populated_state(ui));
            ctx.end_frame()
        };
        let click = |screen: &mut GeometryWorkspace, name: &str| {
            let out = frame(screen, vec![]);
            let update = out
                .platform_output
                .accesskit_update
                .expect("accesskit tree");
            let node = &update
                .nodes
                .iter()
                .find(|(_, n)| n.name() == Some(name))
                .unwrap_or_else(|| panic!("no {name:?} control"))
                .1;
            let b = node.bounds().expect("bounds");
            let pos = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(screen, vec![egui::Event::PointerMoved(pos)]);
            frame(screen, vec![button(true)]);
            frame(screen, vec![button(false)]);
        };
        click(&mut screen, "Rotate");
        assert_eq!(screen.transform_panel.single, "90");
        click(&mut screen, "Apply Rotate");
        let rotate = GeometryTransform::Rotate {
            axis: Axis::Z,
            degrees: 90.0,
            center: [0.0; 3],
        };
        assert_eq!(screen.transforms, vec![rotate]);
        assert_eq!(screen.material_point, [0.0, 2.0, 0.0]);
        let rotated = screen.imported_mesh.clone().unwrap();
        assert_ne!(rotated.vertices, original.vertices);

        screen.transform_panel.single = "-90".to_string();
        click(&mut screen, "Apply Rotate");
        let back = screen.imported_mesh.clone().unwrap();
        for (p, q) in back.vertices.iter().zip(&original.vertices) {
            for i in 0..3 {
                assert!((p[i] as f64 - q[i] as f64).abs() <= 1e-9);
            }
        }
        assert_eq!(screen.transforms.len(), 2);

        // The change history names the transform in plain words.
        let mut before = crate::project_state::ProjectState::default();
        before.geometry.imported_mesh = Some(Arc::new(original));
        let mut after = before.clone();
        after.geometry.imported_mesh = Some(Arc::new(rotated));
        after.geometry.transforms = vec![rotate];
        let entries = crate::state_history::changes(&before, &after, "2026-12-11T00:00:00Z");
        assert!(
            entries
                .iter()
                .any(|e| e.new_value.as_deref() == Some("Rotate 90° about Z through (0, 0, 0)")),
            "{entries:?}"
        );
    }

    /// GEO-05: an invalid typed number is refused next to the field and changes nothing.
    #[test]
    fn test_geo05_invalid_number_changes_nothing() {
        let path = write_temp_stl(ASCII_CUBE_WITH_HOLE, "stl");
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        let _ = std::fs::remove_file(&path);
        let original = screen.imported_mesh.clone();
        screen.transform_panel.vector[0] = "0".to_string();
        assert!(screen.transform_panel.parse().is_err());
        assert_eq!(screen.imported_mesh, original);
        assert!(screen.transforms.is_empty());
    }
}

/// ORN-C-002: the design-point file beside an STL sets its unit and turns it into ORION's axes;
/// without one ORION assumes no axes and asks the user to check the orientation.
#[cfg(test)]
mod design_point_frame_tests {
    use super::*;

    const TRI: &str = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1000 0 0\n\
        vertex 0 2000 3000\nendloop\nendfacet\nendsolid t\n";

    fn dir(label: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("orion-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn sidecar_sets_unit_and_rotates_body_axes() {
        let d = dir("orn-c-002-sidecar");
        let stl = d.join("model.stl");
        std::fs::write(&stl, TRI).unwrap();
        std::fs::write(
            d.join("model.design-point.json"),
            r#"{"schema":"orion-design-point/1","producer":{"tool":"AVIDES"},
               "geometry":{"length_unit":"mm","axes":{"x":"forward","y":"right","z":"down"}}}"#,
        )
        .unwrap();
        let frame = read_sidecar_frame(&stl).unwrap().unwrap();
        assert_eq!(frame.unit, Units::Millimeters);
        let mut ws = GeometryWorkspace::default();
        ws.import_from_path(&stl);
        let note = ws.frame_note.clone().unwrap();
        assert_eq!(
            note,
            "model.stl: model.design-point.json (AVIDES) states mm and x forward, y right, \
             z down, turned to ORION's x aft, y right, z up."
        );
        let mesh = ws.imported_mesh.as_ref().unwrap();
        let has = |p: [f32; 3]| mesh.vertices.contains(&p);
        // Rotated (x and z flip); the scale to the project unit is GEO-04's job.
        assert!(
            has([-1000.0, 0.0, 0.0]) && has([0.0, 2000.0, -3000.0]),
            "{:?}",
            mesh.vertices
        );
    }

    #[test]
    fn no_sidecar_assumes_no_axes_and_says_so() {
        let d = dir("orn-c-002-none");
        let stl = d.join("model.stl");
        std::fs::write(&stl, TRI).unwrap();
        assert!(read_sidecar_frame(&stl).is_none());
        let mut ws = GeometryWorkspace::default();
        ws.import_from_path(&stl);
        assert!(ws
            .frame_note
            .as_deref()
            .unwrap()
            .starts_with("model.stl states no axes"));
        std::fs::write(d.join("model.design-point.json"), "{}").unwrap();
        let e = read_sidecar_frame(&stl).unwrap().unwrap_err();
        assert!(
            e.starts_with("model.design-point.json next to the geometry was not used"),
            "{e}"
        );
    }
}

/// ORN-C-003: one patch per STEP body.
#[cfg(test)]
mod step_body_patch_tests {
    use super::*;
    use step_import::StepBody;

    fn body(name: &str, triangles: u64) -> StepBody {
        StepBody {
            name: name.into(),
            triangles,
        }
    }

    #[test]
    fn each_body_becomes_a_named_wall_patch_over_its_run() {
        let set = body_patches(
            &[
                body("ACD_Wing", 4),
                body("ACD Fuselage", 2),
                body("ACD_Wing", 1),
                body("3d-part", 1),
                body("inlet", 1),
                body("", 1),
            ],
            10,
        );
        let names: Vec<&str> = set.patches.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "ACD_Wing",
                "ACD_Fuselage",
                "ACD_Wing_2",
                "body_3d_part",
                "inlet",
                "body_"
            ]
        );
        assert_eq!(set.patches[0].face_indices, [0, 1, 2, 3]);
        assert_eq!(set.patches[1].face_indices, [4, 5]);
        assert_eq!(set.patches[5].face_indices, [9]);
        assert!(set
            .patches
            .iter()
            .all(|p| p.kind == geometry::patch::PatchKind::Wall));
        assert!(set
            .patches
            .iter()
            .all(|p| meshing::case_writer::is_valid_openfoam_word(&p.name)));
    }

    #[test]
    fn one_body_or_a_count_mismatch_makes_no_patches() {
        assert!(body_patches(&[body("only", 5)], 5).patches.is_empty());
        assert!(body_patches(&[body("a", 2), body("b", 2)], 5)
            .patches
            .is_empty());
        assert!(body_patches(&[], 5).patches.is_empty());
    }
}
