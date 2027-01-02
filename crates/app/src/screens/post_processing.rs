//! The Post-Processing screen — reads a converged run's result fields straight from
//! disk (never from any in-app run metadata, so a case solved from a plain WSL terminal reads
//! identically to one solved through the GUI), shows them on the case's own mesh and as a
//! per-field summary, lets the user add a cut plane and read the field values at a picked
//! point, and exports a report. TOR-05-jOrfkkV / TOR-05-z7SkUGs / TOR-05-7Bqk6Wh /
//! TOR-05-QgkX7gX / TOR-05-NdYX1ws. Also the field selector's five derived fields and the
//! Force Breakdown table: TOR-05-qfryvEN / TOR-05-vVxfHwY.
//!
//! The case is loaded on a background thread (`post_processing::case_loader`), so the screen
//! shows a real Loading state with a spinner from its first frame and offers Cancel once the
//! load has taken 10 seconds (UX Baseline "Screen states" / "Progress feedback").

use crate::theme;
use crate::viewport::MeshViewport;
use crate::widgets::a11y::ShowNamed;
use crate::widgets::error_banner::ErrorBanner;
use crate::widgets::group::GroupExt;
use crate::widgets::skippable::add_enabled_skippable;
use crate::widgets::tool_button::{self, Icon};
use geometry::mesh::TriangleMesh;
use post_processing::axis_systems::AxisSystem;
use post_processing::case_loader::{self, CaseLoadError, LoadedCase};
use post_processing::clip::{self, Clip};
use post_processing::contours::{
    cell_to_point, contour_lines, even_levels, value_range, ContourSegment,
};
use post_processing::cut_plane::{self, Axis, CutPlane};
use post_processing::derived_fields::{self, CellField, DerivedFields, IdealGas, WallFaceSample};
use post_processing::field_reader::ResultFields;
use post_processing::forces_reader::{ForceAxes, ForceBreakdown, ForceBreakdownState};
use post_processing::iso_surface::{iso_surface, IsoSurface};
use post_processing::line_plot;
use post_processing::nonphysical;
use post_processing::poly_mesh::PolyMesh;
use post_processing::report::{self, ReportContent};
use post_processing::slice::{self, slice_point_values, Slice};
use post_processing::streamlines::{seed_line, Streamline, StreamlineField, StreamlineOptions};
use post_processing::vector_glyphs::{vector_glyphs, Glyph, DEFAULT_MAX_GLYPHS};
use post_processing::vtk_export::{self, ExportError, ExportMesh, ExportProgress};
use run_control::history::{RunHistory, RunStatusRecord};
use run_control::session::{RunSession, RunStatus};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

mod high_speed;
mod live;
pub use live::{LiveFieldView, LIVE_POLL_INTERVAL};
mod animation;
pub use animation::{
    frame_file_name, Animation, CaseStep, ANIMATION_CANCEL_LABEL, ANIMATION_EXPORT_LABEL,
    ANIMATION_NEEDS_TIMES, STUDY_ANIMATION_EXPORT_LABEL, STUDY_ANIMATION_NEEDS_CASES,
};
mod force_comparison;
pub use force_comparison::{
    comparison_lines, ForceComparisonPanel, FORCE_COMPARISON_BUTTON, FORCE_COMPARISON_TITLE,
};
pub(crate) mod volume;
pub use volume::{
    VolumeDetail, VolumeState, SHOW_VOLUME_LABEL, VOLUME_DETAIL_LABEL, VOLUME_FIELD_LABEL,
    VOLUME_OPACITY_LABEL, VOLUME_STRENGTH_LABEL,
};

/// TOR-05-QgkX7gX: the Empty state's text and its link to Run & Monitoring.
/// MON-20: low quality keeps one cell in this many (25 percent).
pub const LOW_QUALITY_STRIDE: usize = 4;
/// MON-20: the live view's low-quality checkbox.
pub const LOW_QUALITY_LABEL: ui_text::Text = ui_text::text!("post_processing.low_quality_label");
pub const EMPTY_TEXT: ui_text::Text = ui_text::text!("post_processing.empty_text");
pub const GO_TO_RUN_LINK: ui_text::Text = ui_text::text!("post_processing.go_to_run_link");
pub const LOADING_TEXT: ui_text::Text = ui_text::text!("post_processing.loading_text");
pub const CANCEL_LABEL: ui_text::Text = ui_text::text!("post_processing.cancel_label");
pub const RETRY_LABEL: ui_text::Text = ui_text::text!("post_processing.retry_label");
/// PST-16: stops the derived field being computed.
pub const CANCEL_CELL_FIELD_LABEL: ui_text::Text =
    ui_text::text!("post_processing.cancel_cell_field_label");
/// RUN-02 "post only": the error banner's action when the results are only in the processor
/// folders of a parallel run — it reconstructs them (`RunSession::reconstruct_only`).
pub const RECONSTRUCT_LABEL: ui_text::Text = ui_text::text!("post_processing.reconstruct_label");
/// RUN-02: the Loading state's text while the post-only reconstruct runs.
pub const RECONSTRUCTING_TEXT: ui_text::Text =
    ui_text::text!("post_processing.reconstructing_text");
pub const ADD_CUT_PLANE_LABEL: ui_text::Text =
    ui_text::text!("post_processing.add_cut_plane_label");
pub const EXPORT_REPORT_LABEL: ui_text::Text =
    ui_text::text!("post_processing.export_report_label");
/// Keyboard & focus: the keyboard alternative to clicking a point in the viewport.
pub const PICK_CENTRE_LABEL: ui_text::Text = ui_text::text!("post_processing.pick_centre_label");
pub const PICK_HINT: ui_text::Text = ui_text::text!("post_processing.pick_hint");
/// How the point readout's values are obtained (TOR-05-z7SkUGs "at that exact point").
pub const SAMPLING_NOTE: ui_text::Text = ui_text::text!("post_processing.sampling_note");
/// UX Baseline "Progress feedback" / BAS-07: a load lasting this long offers Cancel.
pub const CANCEL_AFTER: Duration = crate::screens::mesh_workspace::CANCEL_AFTER;
/// Re-reads the case from disk (fields, derived fields, forces output) — the next action every
/// "unavailable" message on the Populated state names.
pub const RELOAD_LABEL: ui_text::Text = ui_text::text!("post_processing.reload_label");
/// TOR-05-qfryvEN: the derived-field selector's label.
pub const FIELD_SELECTOR_LABEL: ui_text::Text =
    ui_text::text!("post_processing.field_selector_label");
/// TOR-05-vVxfHwY: the Force Breakdown table's (collapsible) caption — clicking it opens the
/// table.
pub const FORCE_BREAKDOWN_TITLE: ui_text::Text =
    ui_text::text!("post_processing.force_breakdown_title");
/// PST-05: the Plot Over Line section.
pub const LINE_PLOT_TITLE: ui_text::Text = ui_text::text!("post_processing.line_plot_title");
pub const LINE_PLOT_BUTTON: ui_text::Text = ui_text::text!("post_processing.line_plot_button");
pub const LINE_EXPORT_LABEL: ui_text::Text = ui_text::text!("post_processing.line_export_label");
/// PST-13: export the mesh and the shown time's cell fields to VTK, and the cell values to CSV.
pub const VTK_EXPORT_LABEL: ui_text::Text = ui_text::text!("post_processing.vtk_export_label");
/// INT-10: export the mesh and the shown time's cell fields to a CGNS file, with the stamp.
pub const CGNS_EXPORT_LABEL: ui_text::Text = ui_text::text!("post_processing.cgns_export_label");
/// The Cancel button beside a running export's progress bar.
pub const EXPORT_CANCEL_LABEL: ui_text::Text = ui_text::text!("post_processing.cancel_label");
const NO_CASE_FOR_EXPORT: ui_text::Text = ui_text::text!("post_processing.no_case_for_export");
pub const CELL_CSV_EXPORT_LABEL: ui_text::Text =
    ui_text::text!("post_processing.cell_csv_export_label");
pub const IMAGE_EXPORT_LABEL: ui_text::Text = ui_text::text!("post_processing.image_export_label");
/// How long a requested screenshot may take before the export is reported as failed.
pub const IMAGE_CAPTURE_TIMEOUT: Duration = Duration::from_secs(2);
const IMAGE_CAPTURE_FAILED: ui_text::Text = ui_text::text!("post_processing.image_capture_failed");

/// PST-13: crops `image` to `rect_px` (`[x0, y0, x1, y1]` in pixels), clamped to the image.
/// Returns an empty image when nothing of the rectangle is inside.
pub fn crop_color_image(image: &egui::ColorImage, rect_px: [f32; 4]) -> egui::ColorImage {
    let [w, h] = image.size;
    let clamp = |v: f32, max: usize| (v.max(0.0).round() as usize).min(max);
    let (x0, x1) = (clamp(rect_px[0], w), clamp(rect_px[2], w));
    let (y0, y1) = (clamp(rect_px[1], h), clamp(rect_px[3], h));
    if x1 <= x0 || y1 <= y0 {
        return egui::ColorImage::new([0, 0], egui::Color32::TRANSPARENT);
    }
    let mut pixels = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        pixels.extend_from_slice(&image.pixels[y * w + x0..y * w + x1]);
    }
    egui::ColorImage {
        size: [x1 - x0, y1 - y0],
        pixels,
    }
}

/// PST-13: encodes `image` as an opaque 8-bit RGB PNG.
pub fn encode_png(image: &egui::ColorImage) -> Result<Vec<u8>, String> {
    let [w, h] = image.size;
    let rgb: Vec<u8> = image
        .pixels
        .iter()
        .flat_map(|p| [p.r(), p.g(), p.b()])
        .collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&rgb).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}
pub const LINE_PLOT_EMPTY: ui_text::Text = ui_text::text!("post_processing.line_plot_empty");

/// PST-05: what the plot shows, and how many points had no value.
pub fn line_summary(points: usize, missing: usize, variable: &str) -> String {
    if missing == 0 {
        ui_text::tr!(
            "post_processing.at_points_along_the_line",
            variable = variable,
            points = points
        )
    } else {
        ui_text::tr!(
            "post_processing.at_of_points_along_the_line",
            variable = variable,
            missing = points - missing,
            points = points,
            missing2 = missing,
            tr = if missing == 1 {
                ui_text::tr!("post_processing.point_is")
            } else {
                ui_text::tr!("post_processing.points_are")
            },
            else_value = if missing == 1 { "has" } else { "have" }
        )
    }
}

/// MON-15: the cut plane's inputs.
pub const PLANE_NORMAL_LABEL: ui_text::Text = ui_text::text!("post_processing.plane_normal_label");
/// PST-03: the vector arrows on the cut plane.
pub const SHOW_VECTORS_LABEL: ui_text::Text = ui_text::text!("post_processing.show_vectors_label");
pub const VECTOR_FIELD_LABEL: ui_text::Text = ui_text::text!("post_processing.vector_field_label");
/// PST-03: the contour lines of a scalar on the cut plane.
pub const SHOW_CONTOURS_LABEL: ui_text::Text =
    ui_text::text!("post_processing.show_contours_label");
pub const CONTOUR_FIELD_LABEL: ui_text::Text =
    ui_text::text!("post_processing.contour_field_label");
pub const CONTOUR_LEVELS_LABEL: ui_text::Text =
    ui_text::text!("post_processing.contour_levels_label");
/// The most contour levels, and the default.
pub const MAX_CONTOUR_LEVELS: usize = 50;
pub const DEFAULT_CONTOUR_LEVELS: usize = 10;
/// PST-03: the iso-surface of a scalar.
pub const SHOW_ISO_SURFACE_LABEL: ui_text::Text =
    ui_text::text!("post_processing.show_iso_surface_label");
pub const ISO_FIELD_LABEL: ui_text::Text = ui_text::text!("post_processing.iso_field_label");
pub const ISO_VALUE_LABEL: ui_text::Text = ui_text::text!("post_processing.iso_value_label");
/// PST-03: streamlines of a vector field from a line of seeds.
pub const SHOW_STREAMLINES_LABEL: ui_text::Text =
    ui_text::text!("post_processing.show_streamlines_label");
pub const STREAMLINE_FIELD_LABEL: ui_text::Text =
    ui_text::text!("post_processing.streamline_field_label");
pub const SEED_START_LABEL: ui_text::Text = ui_text::text!("post_processing.seed_start_label");
pub const SEED_END_LABEL: ui_text::Text = ui_text::text!("post_processing.seed_end_label");
pub const SEED_COUNT_LABEL: ui_text::Text = ui_text::text!("post_processing.seed_count_label");
/// The most seeds, and the default.
pub const MAX_SEED_COUNT: usize = 200;
pub const DEFAULT_SEED_COUNT: usize = 10;
pub const PLANE_POSITION_LABEL: ui_text::Text =
    ui_text::text!("post_processing.plane_position_label");
pub const PLANE_ORIGIN_LABEL: ui_text::Text = ui_text::text!("post_processing.plane_origin_label");
pub const PLANE_NORMAL_VECTOR_LABEL: ui_text::Text =
    ui_text::text!("post_processing.plane_normal_vector_label");

/// PST-03: the id of the contour "Levels" field.
pub fn contour_levels_field_id() -> egui::Id {
    egui::Id::new("post-processing-contour-levels")
}

/// PST-03: the id of the "Iso value" field.
pub fn iso_level_field_id() -> egui::Id {
    egui::Id::new("post-processing-iso-level")
}

/// PST-03: the ids of the streamline seed fields.
pub fn seed_start_field_id() -> egui::Id {
    egui::Id::new("post-processing-seed-start")
}

pub fn seed_end_field_id() -> egui::Id {
    egui::Id::new("post-processing-seed-end")
}

pub fn seed_count_field_id() -> egui::Id {
    egui::Id::new("post-processing-seed-count")
}

/// PST-03: the streamlines of the shown field and what to say about them.
#[derive(Clone, Debug)]
pub struct StreamlineSet {
    pub(crate) lines: Vec<Streamline>,
    seeds: usize,
    inside: usize,
    length: f64,
    speed: (f64, f64),
    /// The tube radius: 0.15 of the mean cell length.
    radius: f64,
}

/// PST-03: the typed seed line (`None` start or end: the default) and count.
pub type SeedInput = (Option<[f64; 3]>, Option<[f64; 3]>, usize);

fn parse_seed_point(text: &str, what: &str) -> Result<Option<[f64; 3]>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let parts: Vec<f64> = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect();
    let words = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .count();
    if parts.len() == 3 && words == 3 {
        Ok(Some([parts[0], parts[1], parts[2]]))
    } else {
        Err(ui_text::tr!(
            "post_processing.must_be_three_numbers_x_y",
            what = what
        ))
    }
}

/// PST-03: a unit tube cross-section frame step; returns a unit vector perpendicular to `t`
/// closest to `prev`.
fn transport(prev: [f64; 3], t: [f64; 3]) -> [f64; 3] {
    let d = prev[0] * t[0] + prev[1] * t[1] + prev[2] * t[2];
    let mut n = [prev[0] - d * t[0], prev[1] - d * t[1], prev[2] - d * t[2]];
    let mut len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len < 1e-9 {
        let axis = if t[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let d = axis[0] * t[0] + axis[1] * t[1] + axis[2] * t[2];
        n = [axis[0] - d * t[0], axis[1] - d * t[1], axis[2] - d * t[2]];
        len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
    }
    [n[0] / len, n[1] / len, n[2] / len]
}

/// MON-15: the id of the position field (axis normals) and of the three normal-vector fields.
pub fn plane_position_field_id() -> egui::Id {
    egui::Id::new("orion.cut_plane.position")
}

pub fn plane_normal_field_id(i: usize) -> egui::Id {
    egui::Id::new(("orion.cut_plane.normal", i))
}

/// MON-15: which direction the cut plane's normal points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneNormal {
    X,
    Y,
    Z,
    Custom,
}

impl PlaneNormal {
    pub const ALL: [PlaneNormal; 4] = [
        PlaneNormal::X,
        PlaneNormal::Y,
        PlaneNormal::Z,
        PlaneNormal::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PlaneNormal::X => "X",
            PlaneNormal::Y => "Y",
            PlaneNormal::Z => "Z",
            PlaneNormal::Custom => ui_text::tr!("post_processing.custom"),
        }
    }

    fn axis(self) -> Option<Axis> {
        match self {
            PlaneNormal::X => Some(Axis::X),
            PlaneNormal::Y => Some(Axis::Y),
            PlaneNormal::Z => Some(Axis::Z),
            PlaneNormal::Custom => None,
        }
    }
}

/// MON-15: the cut plane's inputs as typed (metres). `position` is the offset along an axis
/// normal; `origin` and `normal` are used for a Custom normal.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaneInputs {
    pub normal: PlaneNormal,
    pub position: String,
    pub origin: [String; 3],
    pub normal_vector: [String; 3],
}

impl Default for PlaneInputs {
    fn default() -> Self {
        Self {
            normal: PlaneNormal::Z,
            position: String::new(),
            origin: Default::default(),
            normal_vector: Default::default(),
        }
    }
}

fn parse_finite(text: &str, what: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| ui_text::tr!("post_processing.type_a_number_for_the_such", what = what))
}

impl PlaneInputs {
    /// Inputs that describe `plane`.
    pub fn from_plane(plane: CutPlane) -> Self {
        let text = |v: [f64; 3]| v.map(format_number);
        let (normal, position) = match plane.axis_aligned() {
            Some((Axis::X, v)) => (PlaneNormal::X, v),
            Some((Axis::Y, v)) => (PlaneNormal::Y, v),
            Some((Axis::Z, v)) => (PlaneNormal::Z, v),
            None => (PlaneNormal::Custom, 0.0),
        };
        Self {
            normal,
            position: format_number(position),
            origin: text(plane.origin),
            normal_vector: text(plane.normal),
        }
    }

    /// The typed plane, or the problem with it and its fix.
    pub fn parsed(&self) -> Result<CutPlane, String> {
        if let Some(axis) = self.normal.axis() {
            return Ok(CutPlane::axis(
                axis,
                parse_finite(&self.position, "position")?,
            ));
        }
        let mut origin = [0.0; 3];
        let mut normal = [0.0; 3];
        for (i, name) in ["x", "y", "z"].iter().enumerate() {
            origin[i] = parse_finite(
                &self.origin[i],
                &ui_text::tr!("post_processing.origin", name = name),
            )?;
        }
        for (i, name) in ["nx", "ny", "nz"].iter().enumerate() {
            normal[i] = parse_finite(
                &self.normal_vector[i],
                &ui_text::tr!("post_processing.normal", name = name),
            )?;
        }
        CutPlane::from_normal(origin, normal)
            .ok_or_else(|| ui_text::tr!("post_processing.the_normal_cannot_be_zero_in").to_string())
    }
}

/// PST-08: the moment centre and axes the user chose for the Force Breakdown, as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ForceFrameInputs {
    /// Metres.
    pub centre: [String; 3],
    pub drag: [String; 3],
    pub lift: [String; 3],
    /// The last Apply's problem, naming the field and the fix.
    pub error: Option<String>,
    /// The applied choice: moments about this centre, with these axes.
    pub chosen: Option<([f64; 3], ForceAxes)>,
    /// MIL-09: the axis system the forces and moments are written in, with the angle of attack
    /// and sideslip (degrees, as typed) the stability and wind axes need.
    pub system: AxisSystem,
    pub alpha: String,
    pub beta: String,
    /// The applied axis system and its angles.
    pub chosen_system: Option<(AxisSystem, f64, f64)>,
}

impl ForceFrameInputs {
    /// Fills the inputs from the case's own centre and axes (drag x, lift y when the case
    /// has none).
    pub fn reset_to(&mut self, breakdown: &ForceBreakdown) {
        let text = |v: [f64; 3]| v.map(format_number);
        let axes = breakdown.axes.unwrap_or(ForceAxes {
            drag: [1.0, 0.0, 0.0],
            lift: [0.0, 1.0, 0.0],
            pitch: [0.0, 0.0, -1.0],
        });
        self.centre = text(breakdown.moment_centre);
        self.drag = text(axes.drag);
        self.lift = text(axes.lift);
        self.error = None;
        self.chosen = None;
        self.system = AxisSystem::Body;
        self.alpha = "0".into();
        self.beta = "0".into();
        self.chosen_system = None;
    }

    /// MIL-09: the typed axis system with its angles (0 for the body axes, which ignore
    /// them), or the problem with its fix.
    pub fn parsed_system(&self) -> Result<(AxisSystem, f64, f64), String> {
        if !self.system.uses_angles() {
            return Ok((self.system, 0.0, 0.0));
        }
        let alpha = parse_finite(
            &self.alpha,
            ui_text::tr!("post_processing.angle_of_attack_alpha"),
        )?;
        let beta = parse_finite(&self.beta, ui_text::tr!("post_processing.sideslip_beta"))?;
        for (value, name) in [
            (alpha, ui_text::tr!("post_processing.angle_of_attack_alpha")),
            (beta, ui_text::tr!("post_processing.sideslip_beta")),
        ] {
            if value.abs() > 180.0 {
                return Err(ui_text::tr!(
                    "post_processing.the_is_degrees_enter_an_angle",
                    name = name,
                    value = value
                ));
            }
        }
        Ok((self.system, alpha, beta))
    }

    /// The typed centre and axes, or the first problem with its fix.
    pub fn parsed(&self) -> Result<([f64; 3], ForceAxes), String> {
        let vector = |texts: &[String; 3], what: &str| -> Result<[f64; 3], String> {
            let mut out = [0.0; 3];
            for (i, axis) in ["x", "y", "z"].iter().enumerate() {
                out[i] = parse_finite(&texts[i], &format!("{what} {axis}"))?;
            }
            Ok(out)
        };
        let centre = vector(&self.centre, ui_text::tr!("post_processing.moment_centre"))?;
        let axes = ForceAxes::from_drag_lift(
            vector(&self.drag, ui_text::tr!("post_processing.drag_direction"))?,
            vector(&self.lift, ui_text::tr!("post_processing.lift_direction"))?,
        )?;
        Ok((centre, axes))
    }
}

/// PST-08: the Force Breakdown's frame inputs: labels and buttons.
pub const FORCE_FRAME_CENTRE_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_frame_centre_label");
pub const FORCE_FRAME_DRAG_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_frame_drag_label");
pub const FORCE_FRAME_LIFT_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_frame_lift_label");
pub const FORCE_FRAME_SYSTEM_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_frame_system_label");
pub const FORCE_FRAME_ALPHA_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_frame_alpha_label");
pub const FORCE_FRAME_BETA_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_frame_beta_label");
pub const FORCE_FRAME_APPLY_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_frame_apply_label");
pub const FORCE_FRAME_RESET_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_frame_reset_label");

/// PST-05: Plot Over Line's inputs, as typed (metres).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinePlotInputs {
    pub start: [String; 3],
    pub end: [String; 3],
    pub points: String,
    pub variable: Option<line_plot::LineVariable>,
}

impl LinePlotInputs {
    /// A line through the middle of the mesh along x, 100 points (only fills blank inputs).
    pub fn prefill(&mut self, min: [f64; 3], max: [f64; 3]) {
        let mid = |a: usize| format_number((min[a] + max[a]) / 2.0);
        if self.start.iter().all(String::is_empty) {
            self.start = [format_number(min[0]), mid(1), mid(2)];
        }
        if self.end.iter().all(String::is_empty) {
            self.end = [format_number(max[0]), mid(1), mid(2)];
        }
        if self.points.is_empty() {
            self.points = "100".into();
        }
    }

    /// The typed start, end and number of points; the error names the input and the fix.
    pub fn parsed(&self) -> Result<([f64; 3], [f64; 3], usize), String> {
        let point = |name: &str, texts: &[String; 3]| {
            let mut out = [0.0; 3];
            for (i, (t, axis)) in texts.iter().zip(["x", "y", "z"]).enumerate() {
                out[i] = t
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| {
                        ui_text::tr!(
                            "post_processing.must_be_a_number_enter_it",
                            name = name,
                            axis = axis
                        )
                    })?;
            }
            Ok::<_, String>(out)
        };
        let start = point(ui_text::tr!("post_processing.start"), &self.start)?;
        let end = point(ui_text::tr!("post_processing.end"), &self.end)?;
        let n = self.points.trim().parse::<usize>().map_err(|_| {
            ui_text::tr!("post_processing.points_must_be_a_whole_number").to_string()
        })?;
        Ok((start, end, n))
    }
}

/// PST-07: the wall check's note when every wall's y+ is computed as OpenFOAM computes it.
pub const Y_PLUS_OPENFOAM_LINE: ui_text::Text =
    ui_text::text!("post_processing.y_plus_openfoam_line");

/// NUM-04: the wall-treatment check section's title.
pub const WALL_CHECK_TITLE: ui_text::Text = ui_text::text!("post_processing.wall_check_title");
/// PST-04: the surface pressure section's title.
pub const SURFACE_PRESSURE_TITLE: ui_text::Text =
    ui_text::text!("post_processing.surface_pressure_title");

/// NUM-04: a percentage to one decimal place (`14.9 %`).
pub fn format_percent(p: f64) -> String {
    format!("{p:.1} %")
}

/// NUM-04: the check's one-line result, naming the fix when faces are out of range.
pub fn wall_check_summary(faces: usize, out: usize, percent: f64) -> String {
    if faces == 0 {
        ui_text::tr!("post_processing.no_wall_patch_has_a_wall").into()
    } else if out == 0 {
        ui_text::tr!(
            "post_processing.all_wall_faces_checked_have_y",
            faces = faces
        )
    } else {
        ui_text::tr!(
            "post_processing.of_wall_faces_have_y_outside",
            out = out,
            faces = faces,
            percent = format_percent(percent)
        )
    }
}
/// TOR-05-vVxfHwY: the table's column headers.
pub const FORCE_TABLE_HEADERS: [ui_text::Text; 6] = [
    ui_text::text!("post_processing.patch"),
    ui_text::text!("post_processing.quantity"),
    ui_text::text!("post_processing.part"),
    ui_text::text!("post_processing.x_component"),
    ui_text::text!("post_processing.y_component"),
    ui_text::text!("post_processing.z_component"),
];
/// TOR-05-38fDxPS: the Force Breakdown's Empty state for a run solved with force and moment
/// monitoring off.
pub const FORCE_MONITORING_OFF_TEXT: ui_text::Text =
    ui_text::text!("post_processing.force_monitoring_off_text");
/// UX Baseline "Screen states": the Force Breakdown's Empty state.
pub const FORCE_EMPTY_TEXT: ui_text::Text = ui_text::text!("post_processing.force_empty_text");

/// TOR-05-qfryvEN: the five derived fields the field selector lists, on top of the raw fields
/// jNF7Dy7 already reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DerivedField {
    Mach,
    TotalPressure,
    Vorticity,
    QCriterion,
    WallShearStress,
    YPlus,
}

impl DerivedField {
    pub const ALL: [DerivedField; 6] = [
        DerivedField::Mach,
        DerivedField::TotalPressure,
        DerivedField::Vorticity,
        DerivedField::QCriterion,
        DerivedField::WallShearStress,
        DerivedField::YPlus,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            DerivedField::Mach => ui_text::tr!("post_processing.mach_number"),
            DerivedField::TotalPressure => ui_text::tr!("post_processing.total_pressure"),
            DerivedField::Vorticity => ui_text::tr!("post_processing.vorticity"),
            DerivedField::QCriterion => "Q-criterion",
            DerivedField::WallShearStress => ui_text::tr!("post_processing.wall_shear_stress"),
            DerivedField::YPlus => "y+",
        }
    }

    /// The unit each derived field is displayed in (kinematic: per unit density).
    pub fn unit(&self) -> &'static str {
        match self {
            DerivedField::TotalPressure | DerivedField::WallShearStress => "m²/s²",
            DerivedField::Vorticity => "1/s",
            DerivedField::QCriterion => "1/s²",
            DerivedField::YPlus | DerivedField::Mach => "",
        }
    }

    /// Cell-based fields are read at the cell nearest the picked point; wall-based fields at
    /// the wall face nearest it.
    fn is_wall_based(&self) -> bool {
        matches!(self, DerivedField::WallShearStress | DerivedField::YPlus)
    }

    /// PST-16: the lazily computed per-cell field behind this selector entry, `None` for the
    /// wall-based ones (computed at load).
    fn cell_field(&self) -> Option<CellField> {
        match self {
            DerivedField::Mach => Some(CellField::Mach),
            DerivedField::TotalPressure => Some(CellField::TotalPressure),
            DerivedField::Vorticity => Some(CellField::Vorticity),
            DerivedField::QCriterion => Some(CellField::QCriterion),
            DerivedField::WallShearStress | DerivedField::YPlus => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenState {
    Loading,
    Empty,
    Error,
    Populated,
}

/// TOR-05-QgkX7gX: what the project's Run History says about this case's latest run — the
/// converged-run signal S-05's Empty state is based on (shared with Run & Monitoring's
/// history, Epic YptOlU9), never a guess from the folder alone.
#[derive(Clone, Debug, PartialEq)]
pub enum RunSignal {
    /// No run of this case is recorded — e.g. it was solved from a plain WSL terminal
    /// (TOR-05-jOrfkkV). Its results on disk are then the only evidence, and are opened.
    NoRecord,
    /// The latest recorded run of this case: its 1-based row in the Run History table, its
    /// status, and the iteration it ended at.
    Latest {
        position: usize,
        status: RunStatusRecord,
        final_iteration: Option<u32>,
    },
}

impl RunSignal {
    /// The latest record in `history` that solved `case_dir` (a record written before case
    /// directories were recorded counts as this project's case).
    pub fn from_history(history: &RunHistory, case_dir: &Path) -> Self {
        history
            .records
            .iter()
            .enumerate()
            .rfind(|(_, r)| r.case_dir.as_deref().is_none_or(|d| d == case_dir))
            .map(|(i, r)| RunSignal::Latest {
                position: i + 1,
                status: r.status,
                final_iteration: r.final_iteration,
            })
            .unwrap_or(RunSignal::NoRecord)
    }

    fn converged(&self) -> bool {
        matches!(
            self,
            RunSignal::Latest {
                status: RunStatusRecord::Converged,
                ..
            }
        )
    }
    /// A run whose results are worth opening: converged, or finished at its end time. A
    /// transient run never meets residual targets, so it ends Finished; a steady run that
    /// used all its iterations ends Finished too. Both wrote their final fields, and the run
    /// line and the report still say they did not converge.
    fn inspectable(&self) -> bool {
        self.converged()
            || matches!(
                self,
                RunSignal::Latest {
                    status: RunStatusRecord::Finished,
                    ..
                }
            )
    }
}

/// Loads one case — `case_loader::load_case` in the app; tests substitute a loader they hold
/// open to exercise the Loading state and Cancel.
/// The second argument is the time directory to load (`None`: the final time, PST-02).
pub type CaseLoader = Arc<
    dyn Fn(&Path, Option<&str>, &AtomicBool) -> Result<LoadedCase, CaseLoadError> + Send + Sync,
>;

/// Runs inside an export thread just before the writer starts; tests substitute one they hold
/// open to exercise the progress line and Cancel.
pub type ExportHook = Arc<dyn Fn(&ExportProgress) + Send + Sync>;

/// PST-13 / BAS-07: a VTK or CSV export running on its own thread.
/// PST-11: the other run being loaded for a comparison.
struct CompareJob {
    rx: mpsc::Receiver<Result<OtherRun, String>>,
    cancel: Arc<AtomicBool>,
    name: String,
}

/// PST-11: the run this one is compared with: its folder name, the time read and its fields.
#[derive(Clone)]
struct OtherRun {
    name: String,
    time: String,
    fields: ResultFields,
}

/// PST-11: the name suffix of a difference field (`p_diff`).
pub const DIFF_SUFFIX: &str = "_diff";

/// PST-11: the Compare runs section's heading, field caption and buttons.
pub const COMPARE_HEADING: ui_text::Text = ui_text::text!("post_processing.compare_heading");
pub const COMPARE_PATH_LABEL: ui_text::Text = ui_text::text!("post_processing.compare_path_label");
pub const COMPARE_BROWSE_LABEL: ui_text::Text =
    ui_text::text!("post_processing.compare_browse_label");
pub const COMPARE_LABEL: ui_text::Text = ui_text::text!("post_processing.compare_label");
pub const COMPARE_CANCEL_LABEL: ui_text::Text =
    ui_text::text!("post_processing.compare_cancel_label");
pub const COMPARE_CLEAR_LABEL: ui_text::Text =
    ui_text::text!("post_processing.compare_clear_label");

/// PST-11: the other-run path field's id.
pub fn compare_path_field_id() -> egui::Id {
    egui::Id::new("post-processing-compare-path")
}

/// Loads `other` (latest time) in the background and checks it shares `this` run's mesh.
fn load_other_run(this: &Path, other: &Path, cancel: &AtomicBool) -> Result<OtherRun, String> {
    let name = other
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| ui_text::tr!("post_processing.the_other_run").into());
    let loaded = post_processing::case_loader::load_case(other, cancel).map_err(|e| match e {
        CaseLoadError::Cancelled => {
            ui_text::tr!("post_processing.the_comparison_was_cancelled").to_string()
        }
        e => ui_text::tr!(
            "post_processing.the_results_of_could_not_be",
            name = name,
            e = format!("{:?}", e)
        ),
    })?;
    let mesh_this = ExportMesh::load(this)
        .map_err(|e| ui_text::tr!("post_processing.this_run_s_mesh", e = e))?;
    let mesh_other = ExportMesh::load(other)
        .map_err(|e| ui_text::tr!("post_processing.the_mesh_of", name = name, e = e))?;
    post_processing::run_compare::same_mesh(&mesh_other, &mesh_this).map_err(|e| {
        let mut c = e.chars();
        let first = c
            .next()
            .map(|f| f.to_uppercase().to_string())
            .unwrap_or_default();
        ui_text::tr!(
            "post_processing.then_click_compare_again",
            first = first,
            c = c.as_str()
        )
    })?;
    Ok(OtherRun {
        name,
        time: loaded.time_name,
        fields: loaded.fields,
    })
}

struct ExportJob {
    rx: mpsc::Receiver<Result<usize, ExportError>>,
    progress: Arc<ExportProgress>,
    /// "VTK" or "cell values" (the progress line and the log).
    what: &'static str,
    /// The file name the note names.
    name: String,
}

/// PST-16: a per-cell derived field being computed on a background thread.
struct CellFieldJob {
    field: CellField,
    rx: mpsc::Receiver<Result<Vec<f64>, String>>,
    cancel: Arc<AtomicBool>,
    started_at: Instant,
}

struct LoadJob {
    rx: mpsc::Receiver<Result<LoadedCase, CaseLoadError>>,
    cancel: Arc<AtomicBool>,
    started_at: Instant,
    /// PST-02: a time-slider step — the Populated view stays up while it loads, and the cut
    /// plane, pick and Plot Over Line inputs are kept.
    time_step: Option<String>,
}

/// MON-18: what the colour bar under the field view says.
#[derive(Clone, Debug, PartialEq)]
pub struct ColourBar {
    /// The variable and its unit, e.g. `"p (Pa)"`, `"Ma (dimensionless)"`.
    pub title: String,
    pub low: String,
    pub high: String,
}

/// MON-17: how the colour range of the field view is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColourRangeMode {
    /// The widest range of every time shown since the case was opened — colours stay put while
    /// stepping or playing through time.
    Automatic,
    /// The minimum and maximum the user typed; values outside take the end colours.
    Fixed,
    /// The range of the time shown now (the latest data loaded).
    #[default]
    Latest,
}

impl ColourRangeMode {
    pub const ALL: [ColourRangeMode; 3] = [
        ColourRangeMode::Automatic,
        ColourRangeMode::Fixed,
        ColourRangeMode::Latest,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ColourRangeMode::Automatic => ui_text::tr!("post_processing.automatic_all_times_shown"),
            ColourRangeMode::Fixed => ui_text::tr!("post_processing.fixed"),
            ColourRangeMode::Latest => ui_text::tr!("post_processing.range_from_the_latest_data"),
        }
    }
}

/// MON-17: the colour range controls' labels.
pub const COLOUR_RANGE_LABEL: ui_text::Text = ui_text::text!("post_processing.colour_range_label");
pub const COLOUR_MAP_LABEL: ui_text::Text = ui_text::text!("post_processing.colour_map_label");
pub const RANGE_MIN_LABEL: ui_text::Text = ui_text::text!("post_processing.range_min_label");
pub const RANGE_MAX_LABEL: ui_text::Text = ui_text::text!("post_processing.range_max_label");

/// PST-02: the time slider's step buttons and Play / Pause.
pub const STEP_BACK_LABEL: ui_text::Text = ui_text::text!("post_processing.step_back_label");
pub const STEP_FORWARD_LABEL: ui_text::Text = ui_text::text!("post_processing.step_forward_label");
pub const PLAY_LABEL: ui_text::Text = ui_text::text!("post_processing.play_label");
pub const PAUSE_LABEL: ui_text::Text = ui_text::text!("post_processing.pause_label");
pub const TIME_SLIDER_LABEL: ui_text::Text = ui_text::text!("post_processing.time_slider_label");
/// PST-02: Play shows each time for at least this long before stepping on.
pub const PLAY_INTERVAL: Duration = Duration::from_millis(500);

/// What the Populated state's controls asked the app to do this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PopulatedAction {
    pub export_report: bool,
    /// "Reload Results" was clicked: re-read the case (the caller has the clock for `retry`).
    pub reload: bool,
}

/// Everything the Populated state draws that costs more than O(1) to derive — rebuilt only
/// when an input changes (`refresh_view`), never per frame (UX Baseline "Responsiveness
/// budget").
#[derive(Clone, Debug, Default, PartialEq)]
struct ViewCache {
    /// (raw field name, display name) for the "Colour by" selector.
    field_choices: Vec<(String, String)>,
    summary_lines: Vec<String>,
    legend: Option<String>,
    /// MON-18: the colour bar's title (variable and unit) and its two end values.
    colour_bar: Option<ColourBar>,
    /// MON-14: `unlisted_fields_note`.
    unlisted_note: Option<String>,
    point_readout: Option<String>,
    selected_value_text: Option<String>,
    /// MON-15: `slice_line`.
    slice_line: Option<String>,
    /// PST-03: `clip_line`.
    clip_line: Option<String>,
    /// PST-03: the arrows on the cut plane and their line, empty when vectors are off.
    glyphs: Vec<Glyph>,
    vectors_line: Option<String>,
    /// PST-03: the contour segments on the cut plane and their line, empty when contours are off.
    contour_segments: Vec<ContourSegment>,
    contours_line: Option<String>,
    /// PST-03: the iso-surface's line, `None` when it is off or its value is not a number.
    iso_line: Option<String>,
    /// PST-03: the streamlines' line, `None` when they are off or the input is invalid.
    streamlines_line: Option<String>,
    /// PST-03: the volume rendering's line, `None` when it is off.
    volume_line: Option<String>,
}

pub struct PostProcessing {
    /// MIL-03: the installation chosen in Settings > OpenFOAM (set by `gui.rs` before an
    /// export), for the report's configuration identity.
    pub chosen_installation: Option<wsl2_bridge::OpenFoamInstallation>,
    /// F10 (full-app test): draw the outer boundary (far field, inlet, outlet) around a body
    /// inside the domain too. Off by default: it hides the body and is one flat colour.
    pub show_outer_boundary: bool,
    /// F10: whether the loaded mesh has a body inside the domain, by mesh (its address).
    body_inside_cache: Option<(usize, bool)>,
    pub state: ScreenState,
    pub error: Option<ErrorBanner>,
    pub case_dir: PathBuf,
    pub case_name: String,
    /// Shared with the background threads that compute a derived cell field (PST-16).
    pub poly_mesh: Option<Arc<PolyMesh>>,
    pub fields: Option<Arc<ResultFields>>,
    /// The shown time directory's name, e.g. `"1000"` (the final time until the time slider
    /// picks another, PST-02).
    pub time_name: String,
    /// PST-02: every result time directory, earliest first.
    pub times: Vec<String>,
    /// PST-02: Play is on — `tick_playback` steps forward once each `PLAY_INTERVAL` until the
    /// last time.
    pub playing: bool,
    /// PST-02: when the shown time last changed by Play.
    last_play_step: Option<Instant>,
    /// The `application` entry of `system/controlDict`, or the problem reading it.
    pub solver: Result<String, String>,
    /// Issue #134 review: a time the reconstruct marker names that could not be checked.
    pub unchecked_time: Option<String>,
    /// The run this screen was opened for.
    pub run: RunSignal,
    /// The (case, run signal) the Empty/open decision was last made for — re-decided only
    /// when either changes or the tab is entered, so the Empty state never re-reads the case
    /// folder every frame.
    decided_for: Option<(PathBuf, RunSignal)>,
    pub cut_plane: Option<CutPlane>,
    /// MON-15: the cut plane's typed inputs.
    pub plane_inputs: PlaneInputs,
    /// MON-15: the mesh topology the slice reads, loaded when the first plane is added.
    slice_mesh: Option<ExportMesh>,
    /// MON-15: the slice of the cut plane, or why there is none.
    slice: Option<Result<Slice, String>>,
    /// PST-03: the clip the cut plane makes (its negative side), when there is a slice.
    clip: Option<Clip>,
    /// PST-03: draw vector arrows on the cut plane.
    pub show_vectors: bool,
    /// PST-03: the vector field drawn (empty: `U` if present, else the first vector field).
    pub vector_field: String,
    /// PST-03: draw contour lines of a scalar on the cut plane.
    pub show_contours: bool,
    /// PST-03: the contour field (empty: the colour field).
    pub contour_field: String,
    /// PST-03: the typed number of levels.
    pub contour_levels_text: String,
    /// PST-03: draw the iso-surface of a scalar.
    pub show_iso_surface: bool,
    /// PST-03: the iso-surface's field (empty: the colour field).
    pub iso_field: String,
    /// PST-03: the typed iso value (empty: the middle of the field's range).
    pub iso_level_text: String,
    /// PST-03: the iso-surface for `iso_key`, or why there is none.
    iso: Option<Result<IsoSurface, String>>,
    /// What `iso` was computed for (field, level, time, cell count), so it is recomputed only
    /// when one of them changes.
    iso_key: Option<(String, Option<u64>, String, usize)>,
    /// PST-03: the field's (min, max) over the mesh points, shown as a hint by the value field.
    iso_range: Option<(f64, f64)>,
    /// PST-03: volume rendering of a scalar.
    pub volume: VolumeState,
    /// UIX-37: the field-view option sections' search box and advanced toggle.
    pub options_view: crate::option_panel::PanelView,
    /// PST-03: draw streamlines of a vector field.
    pub show_streamlines: bool,
    /// PST-03: the streamline field (empty: `U` if present, else the first vector field).
    pub streamline_field: String,
    /// PST-03: the typed seed line ends ("x y z"; empty: the default) and seed count.
    pub seed_start_text: String,
    pub seed_end_text: String,
    pub seed_count_text: String,
    /// PST-03: the streamlines for `streamline_key`, or why there are none.
    pub(crate) streamlines: Option<Result<StreamlineSet, String>>,
    streamline_key: Option<(String, String, String, String, String, usize)>,
    pub picked_point: Option<[f64; 3]>,
    /// Why the last click picked nothing (e.g. it missed the cut plane).
    pub pick_message: Option<String>,
    /// TOR-05-qfryvEN: the field selector's current choice.
    pub selected_field: DerivedField,
    /// The raw field the viewport's mesh surface is coloured by.
    pub color_field: String,
    /// MON-17: how the colour range is set, and the fixed range as typed.
    pub range_mode: ColourRangeMode,
    /// MON-16: the colour map used for the viewport and the colour bar, for any variable.
    pub colour_map: theme::ColourMap,
    pub fixed_min: String,
    pub fixed_max: String,
    /// MON-17: each field's widest (min, max) over every time loaded since the case was opened
    /// (Automatic range).
    seen_ranges: std::collections::BTreeMap<String, (f64, f64)>,
    /// The case's kinematic viscosity — `constant/transportProperties` (OpenFOAM v2406) or
    /// `constant/physicalProperties` (OpenFOAM 11), see
    /// `derived_fields::read_case_kinematic_viscosity`. `None` when neither file is readable or
    /// parses to a positive value; wall shear stress and y+ then show a named unavailable
    /// message (`selected_field_value_text`), never a silent default.
    pub nu: Option<f64>,
    /// TOR-05-qfryvEN: the wall-based derived fields, computed once by the background loader.
    pub derived: Option<DerivedFields>,
    /// PST-16: the case's ideal gas, for the Mach number computed when it is selected.
    gas: Option<Result<IdealGas, String>>,
    /// PST-16: the cell fields computed so far for the loaded time (each 8 bytes a cell), or why
    /// one is unavailable.
    cell_values: std::collections::BTreeMap<CellField, Result<Vec<f64>, String>>,
    /// PST-16: the cell field being computed now, if any.
    cell_job: Option<CellFieldJob>,
    /// PST-16: the field whose computation the user cancelled; not started again until the
    /// selection changes.
    cell_cancelled_field: Option<CellField>,
    /// TOR-05-vVxfHwY: the Force Breakdown, read once by the background loader (again on
    /// Retry / Reload Results).
    pub forces: Option<ForceBreakdownState>,
    /// NUM-04: the loaded case's wall-treatment check.
    pub wall_check: Option<Result<post_processing::wall_treatment::WallTreatmentCheck, String>>,
    /// NUM-16: the Force Comparison section's inputs and last result.
    pub force_cmp: ForceComparisonPanel,
    /// PST-08: the moment centre and axes chosen for the Force Breakdown.
    pub force_frame: ForceFrameInputs,
    /// PST-05: Plot Over Line's inputs as typed and its last result.
    pub line: LinePlotInputs,
    pub line_samples: Option<Result<Vec<line_plot::LineSample>, String>>,
    /// PST-05: Export line (CSV)… was pressed (the app asks where to save).
    pub line_export_request: bool,
    /// PST-13: "Export VTK…" / "Export cell values…" was clicked; the app asks where to
    /// save, then calls `export_vtk_to` / `export_cell_values_to`.
    pub vtk_export_request: bool,
    /// INT-10: "Export CGNS…" was clicked; the app asks where to save, then calls
    /// `export_cgns_to`.
    pub cgns_export_request: bool,
    pub cell_csv_export_request: bool,
    /// PST-13: "Export image (PNG)…" was clicked; the app asks where to save, then calls
    /// `begin_image_export`.
    pub image_export_request: bool,
    /// PST-13: where the PNG goes, and when its screenshot was requested.
    pub pending_image: Option<(PathBuf, Instant)>,
    /// PST-14: the report's setup, mesh, convergence and history-state sections, set by the
    /// app just before an export.
    pub report_sections: String,
    /// PST-14: the PDF report's charts (residual history, probe pressure), set with
    /// `report_sections`.
    pub report_charts: Vec<post_processing::pdf_chart::Chart>,
    /// PST-12: "Export animation…" was clicked; the app asks for a folder, then calls
    /// `begin_animation`.
    pub animation_request: bool,
    /// PST-12: "Export study animation…" was clicked; the app gathers the study's cases and asks
    /// for a folder, then calls `begin_study_animation`.
    pub study_animation_request: bool,
    /// PST-12: the animation being made, if any.
    pub animation: Option<Animation>,
    /// PST-13: the outcome of the last VTK or cell-values export, shown beside the buttons.
    pub data_export_note: Option<Result<String, String>>,
    pub line_note: Option<Result<String, String>>,
    /// `derived_fields::resolved_axes` of the loaded mesh, for point reconstruction.
    resolved_axes: [bool; 3],
    /// The loaded mesh's bounding box.
    bounds: Option<([f64; 3], [f64; 3])>,
    view: ViewCache,
    /// How many times `view` has been rebuilt — a frame with no input change must not rebuild
    /// it (tests assert this; no timing involved).
    pub view_refreshes: usize,
    /// The viewport needs the (re)coloured mesh surface (`take_mesh_update`).
    mesh_dirty: bool,
    /// ADV-04/06: the wall heat painting and the shock surface.
    pub high_speed: high_speed::HighSpeed,
    /// MON-20: low-quality view: the surface and cut plane use at most a quarter of the cells,
    /// and the iso-surface, volume and streamline views are off.
    pub low_quality: bool,
    /// Where the viewport was drawn on the last frame.
    pub viewport_rect: Option<egui::Rect>,
    /// TOR-05-7Bqk6Wh: the last export's outcome — a success line, or a failure banner.
    pub report_status: Option<String>,
    pub report_banner: Option<ErrorBanner>,
    job: Option<LoadJob>,
    /// MON-13: a failed time step leaves the shown time up (the live view retries) instead of
    /// turning the screen to Error.
    keep_view_on_error: bool,
    /// MON-13: the last time step failed and was kept out (`keep_view_on_error`).
    step_failed: bool,
    pub loader: CaseLoader,
    /// Test hook: see `ExportHook`.
    pub export_hook: Option<ExportHook>,
    export_job: Option<ExportJob>,
    /// PST-11: the other run's case folder as typed or browsed.
    pub compare_path_text: String,
    /// PST-11: set by Browse…; the app opens the folder picker and fills `compare_path_text`.
    pub compare_browse_request: bool,
    compare_job: Option<CompareJob>,
    compare_other: Option<OtherRun>,
    /// PST-11: the comparison's problem, shown next to the path field.
    compare_error: Option<String>,
    /// RUN-02 "post only": the reconstruct started from the banner's "Reconstruct results",
    /// with when it started (for the Loading state's elapsed time and Cancel).
    reconstruct: Option<(RunSession, Instant)>,

    /// TOR-07-6iiNBJ9: the credibility record attached from History & Trust with
    /// "Attach to Report", as report lines. Shown in the Report Preview and written into the
    /// exported report.
    pub attached_credibility: Option<Vec<String>>,
    /// MIL-07: the project's handling marking, put on the exported report.
    pub marking: project_store::marking::HandlingMarking,
    /// MIL-03 / MIL-07: the identity and marking every plot image and data file carries; set
    /// before an export.
    pub stamp: crate::export_stamp::ExportStamp,

    /// NUM-17: the non-physical value check of the loaded results (negative T or rho, Mach above
    /// `mach_limit`, negative turbulence quantities). Worked out once per load or limit change.
    pub nonphysical: Option<nonphysical::Report>,
    /// NUM-17: the Mach number above which a cell is flagged.
    pub mach_limit: f64,
    /// NUM-17: the flagged cells are marked in the viewport.
    pub show_nonphysical_cells: bool,
}

impl Default for PostProcessing {
    fn default() -> Self {
        Self {
            show_outer_boundary: false,
            body_inside_cache: None,
            state: ScreenState::Empty,
            error: None,
            case_dir: PathBuf::new(),
            chosen_installation: None,
            case_name: String::new(),
            poly_mesh: None,
            fields: None,
            time_name: String::new(),
            times: Vec::new(),
            playing: false,
            last_play_step: None,
            unchecked_time: None,
            solver: Err(ui_text::tr!("post_processing.no_case_is_open").to_string()),
            run: RunSignal::NoRecord,
            decided_for: None,
            cut_plane: None,
            plane_inputs: PlaneInputs::default(),
            slice_mesh: None,
            slice: None,
            clip: None,
            show_vectors: false,
            vector_field: String::new(),
            show_contours: false,
            contour_field: String::new(),
            contour_levels_text: DEFAULT_CONTOUR_LEVELS.to_string(),
            show_iso_surface: false,
            iso_field: String::new(),
            iso_level_text: String::new(),
            iso: None,
            iso_key: None,
            iso_range: None,
            volume: VolumeState::default(),
            options_view: Default::default(),
            show_streamlines: false,
            streamline_field: String::new(),
            seed_start_text: String::new(),
            seed_end_text: String::new(),
            seed_count_text: DEFAULT_SEED_COUNT.to_string(),
            streamlines: None,
            streamline_key: None,
            picked_point: None,
            pick_message: None,
            selected_field: DerivedField::TotalPressure,
            color_field: "p".to_string(),
            range_mode: ColourRangeMode::default(),
            colour_map: theme::ColourMap::default(),
            fixed_min: String::new(),
            fixed_max: String::new(),
            seen_ranges: Default::default(),
            nu: None,
            derived: None,
            gas: None,
            cell_values: std::collections::BTreeMap::new(),
            cell_job: None,
            cell_cancelled_field: None,
            forces: None,
            wall_check: None,
            force_cmp: ForceComparisonPanel::default(),
            force_frame: ForceFrameInputs::default(),
            line: LinePlotInputs::default(),
            line_samples: None,
            line_export_request: false,
            vtk_export_request: false,
            cgns_export_request: false,
            cell_csv_export_request: false,
            image_export_request: false,
            pending_image: None,
            animation_request: false,
            study_animation_request: false,
            animation: None,
            report_sections: String::new(),
            report_charts: Vec::new(),
            data_export_note: None,
            line_note: None,
            resolved_axes: [false; 3],
            bounds: None,
            view: ViewCache::default(),
            view_refreshes: 0,
            mesh_dirty: false,
            high_speed: high_speed::HighSpeed::default(),
            low_quality: false,
            viewport_rect: None,
            report_status: None,
            report_banner: None,
            job: None,
            keep_view_on_error: false,
            step_failed: false,
            loader: Arc::new(case_loader::load_case_at),
            export_hook: None,
            export_job: None,
            compare_path_text: String::new(),
            compare_browse_request: false,
            compare_job: None,
            compare_other: None,
            compare_error: None,
            reconstruct: None,

            attached_credibility: None,
            marking: Default::default(),
            stamp: Default::default(),
            nonphysical: None,
            mach_limit: nonphysical::DEFAULT_MACH_LIMIT,
            show_nonphysical_cells: true,
        }
    }
}

/// TOR-05-NdYX1ws: each way a case can fail to load, named with its own fix. Issue #151: a
/// problem with one file names that file relative to the case, never an absolute path.
pub fn load_error_banner(error: CaseLoadError) -> ErrorBanner {
    let error_kind = match error {
        CaseLoadError::DecomposedOnly => ErrorKind::DecomposedOnly,
        _ => ErrorKind::Other,
    };
    let (problem, next_action): (String, &str) = match error {
        CaseLoadError::NoResults => (
            ui_text::tr!("post_processing.could_not_read_the_result_fields").into(),
            ui_text::tr!("post_processing.run_the_solver_on_run_monitor"),
        ),
        CaseLoadError::DecomposedOnly => (
            ui_text::tr!("post_processing.could_not_read_the_result_fields_2").into(),
            ui_text::tr!("post_processing.click_reconstruct_results_to_bring_the"),
        ),
        CaseLoadError::MeshMissing => (
            ui_text::tr!("post_processing.could_not_read_the_mesh_the").into(),
            ui_text::tr!("post_processing.mesh_the_case_on_the_mesh"),
        ),
        CaseLoadError::IncompleteFile { file, detail } => (
            ui_text::tr!(
                "post_processing.could_not_read_the_case_is",
                file = file,
                detail = detail
            ),
            ui_text::tr!("post_processing.wait_for_the_run_to_finish"),
        ),
        // Permanent: waiting does not change a file that disagrees with the mesh.
        CaseLoadError::Mismatched { file, detail } => (
            ui_text::tr!(
                "post_processing.could_not_use_the_result_fields",
                file = file,
                detail = detail
            ),
            ui_text::tr!("post_processing.run_the_case_again_on_the"),
        ),
        CaseLoadError::Unreadable { file, detail } => (
            ui_text::tr!(
                "post_processing.could_not_read_the_case_could",
                file = file,
                detail = detail
            ),
            ui_text::tr!("post_processing.check_that_the_file_exists_and"),
        ),
        CaseLoadError::Reconstructing => (
            ui_text::tr!("post_processing.could_not_read_the_result_fields_3").into(),
            ui_text::tr!("post_processing.wait_for_the_run_to_finish_2"),
        ),
        CaseLoadError::Compressed(file) => (
            ui_text::tr!("post_processing.could_not_read_the_case_is_2", file = file),
            ui_text::tr!("post_processing.click_expand_compressed_files_under_disk"),
        ),
        CaseLoadError::UnsupportedLayout(file) => (
            ui_text::tr!("post_processing.could_not_read_the_case_holds", file = file),
            ui_text::tr!("post_processing.set_writeformat_ascii_in_system"),
        ),
        CaseLoadError::Damaged { file, detail } => (
            ui_text::tr!(
                "post_processing.could_not_read_the_case_is_3",
                file = file,
                detail = detail
            ),
            ui_text::tr!("post_processing.re_run_the_mesher_or_the"),
        ),
        CaseLoadError::TimeMissing(time) => (
            ui_text::tr!("post_processing.could_not_show_time_its_time", time = time),
            ui_text::tr!("post_processing.click_retry_to_load_the_case"),
        ),
        CaseLoadError::Cancelled => (
            ui_text::tr!("post_processing.loading_the_result_fields_was_cancelled").into(),
            ui_text::tr!("post_processing.click_retry_to_load_them_again"),
        ),
    };
    let action = if matches!(error_kind, ErrorKind::DecomposedOnly) {
        RECONSTRUCT_LABEL
    } else {
        RETRY_LABEL
    };
    ErrorBanner::new(problem, next_action, action)
}

/// Which banner action a load error gets (RUN-02: only DecomposedOnly reconstructs).
enum ErrorKind {
    DecomposedOnly,
    Other,
}

/// A value for display: at most 3 decimals, trailing zeros trimmed (`-142.3`, `100.825`, `0`).
pub fn format_number(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    };
    if s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

fn with_unit(value: String, unit: &str) -> String {
    if unit.is_empty() {
        value
    } else {
        format!("{value} {unit}")
    }
}

fn format_vector(v: [f64; 3]) -> String {
    format!(
        "({}, {}, {})",
        format_number(v[0]),
        format_number(v[1]),
        format_number(v[2])
    )
}

/// The order fields are listed in: pressure first, then velocity, then turbulence.
/// NUM-17: the label of the Mach limit field.
pub const MACH_LIMIT_LABEL: ui_text::Text = ui_text::text!("post_processing.mach_limit_label");
/// NUM-17: the switch that marks the flagged cells in the viewport.
pub const SHOW_FLAGGED_CELLS_LABEL: ui_text::Text =
    ui_text::text!("post_processing.show_flagged_cells_label");
/// NUM-17: at most this many flagged cells are marked (a marker per cell beyond it would hide the
/// view and cost frame time).
pub const MAX_FLAG_MARKERS: usize = 5000;

// not-ui-text: field names.
const DISPLAY_ORDER: [&str; 8] = ["p", "U", "T", "rho", "Ma", "k", "epsilon", "omega"];

impl PostProcessing {
    /// TOR-05-QgkX7gX / TOR-05-jOrfkkV: called every frame the tab renders. Decides between
    /// the Empty state and opening the case — only when the case, or its latest run's record,
    /// changed, or the user just entered the tab (`entered`) — so the Empty state costs no
    /// disk access per frame. A converged or finished latest run opens (a transient run only
    /// ever finishes); a running, failed or stopped one is Empty; with no record at all, results on
    /// disk (a run from outside the application) open.
    pub fn sync(
        &mut self,
        case_dir: &Path,
        case_name: &str,
        signal: RunSignal,
        entered: bool,
        now: Instant,
    ) {
        let decided = self
            .decided_for
            .as_ref()
            .is_some_and(|(dir, s)| dir == case_dir && *s == signal);
        if decided && !(entered && self.state == ScreenState::Empty) {
            return;
        }
        if self.study_animation_running() {
            return;
        }
        let should_open = match &signal {
            RunSignal::Latest { .. } => signal.inspectable(),
            RunSignal::NoRecord => case_loader::has_results_on_disk(case_dir),
        };
        if should_open {
            self.open(case_dir, case_name, signal, now);
        } else {
            self.cancel_job();
            self.clear_case(case_dir, case_name, signal.clone());
            self.decided_for = Some((case_dir.to_path_buf(), signal));
            self.state = ScreenState::Empty;
        }
    }

    fn clear_case(&mut self, case_dir: &Path, case_name: &str, signal: RunSignal) {
        self.case_dir = case_dir.to_path_buf();
        self.case_name = case_name.to_string();
        self.run = signal;
        self.poly_mesh = None;
        self.fields = None;
        self.time_name.clear();
        self.times.clear();
        self.seen_ranges.clear();
        self.playing = false;
        self.last_play_step = None;
        self.solver = Err(ui_text::tr!("post_processing.no_case_is_open").to_string());
        self.unchecked_time = None;
        self.nu = None;
        self.derived = None;
        self.drop_cell_fields();
        self.forces = None;
        self.wall_check = None;
        self.force_cmp.clear();
        self.resolved_axes = [false; 3];
        self.bounds = None;
        self.cut_plane = None;
        self.plane_inputs = PlaneInputs::default();
        self.slice_mesh = None;
        self.high_speed.reset();
        self.iso_key = None;
        self.volume.grid_key = None;
        self.streamline_key = None;
        self.slice = None;
        self.clip = None;
        self.picked_point = None;
        self.pick_message = None;
        self.report_status = None;
        self.report_banner = None;
        self.error = None;
        self.refresh_view();
    }

    /// Rebuilds `view` from the current inputs. Called by every mutator that changes what the
    /// Populated state shows (load, colour field, cut plane, pick, field selection) — never
    /// from a plain redraw.
    /// UIX-27: the colour map, the colour range mode and the contour level count the settings
    /// ask for. The view is redrawn when a case is shown.
    pub fn apply_view_settings(
        &mut self,
        map: theme::ColourMap,
        mode: ColourRangeMode,
        contour_levels: &str,
    ) {
        let changed = map != self.colour_map || mode != self.range_mode;
        self.colour_map = map;
        self.range_mode = mode;
        self.contour_levels_text = contour_levels.to_string();
        if changed && self.fields.is_some() {
            self.mesh_dirty = true;
            self.refresh_view();
        }
    }

    pub(crate) fn refresh_view(&mut self) {
        self.recompute_high_speed();
        self.recompute_iso();
        self.recompute_volume();
        self.recompute_streamlines();
        let (glyphs, vectors_line) = self.vector_view();
        let (contour_segments, contours_line) = self.contour_view();
        self.view = ViewCache {
            field_choices: self
                .field_names()
                .into_iter()
                .map(|n| {
                    let shown = self.display_name(&n);
                    (n, shown)
                })
                .collect(),
            summary_lines: self.field_summary_lines(),
            legend: self.color_legend(),
            unlisted_note: self.unlisted_fields_note(),
            colour_bar: self.colour_bar(),
            point_readout: self.point_readout(),
            selected_value_text: self.selected_field_value_text(),
            slice_line: self.slice_line(),
            clip_line: self.clip_line(),
            glyphs,
            vectors_line,
            contour_segments,
            contours_line,
            iso_line: self.iso_line(),
            streamlines_line: self.streamlines_line(),
            volume_line: self.volume_line(),
        };
        self.view_refreshes += 1;
    }

    fn cancel_job(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// TOR-05-jOrfkkV / TOR-05-NdYX1ws: (re)loads the case on a background thread — used by
    /// the Run & Monitoring convergence trigger, by `sync`, and by Retry. The screen is in
    /// Loading from this call until `poll` receives the result.
    pub fn open(&mut self, case_dir: &Path, case_name: &str, signal: RunSignal, now: Instant) {
        self.cancel_job();
        self.clear_case(case_dir, case_name, signal.clone());
        self.decided_for = Some((case_dir.to_path_buf(), signal));
        self.spawn_load(None, now);
    }

    /// Starts the background loader for `time` (`None`: the final time). A full open shows
    /// Loading; a time-slider step (`Some`) keeps the Populated view up until it arrives.
    fn spawn_load(&mut self, time: Option<String>, now: Instant) {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let loader = Arc::clone(&self.loader);
        let thread_cancel = Arc::clone(&cancel);
        let dir = self.case_dir.clone();
        let thread_time = time.clone();
        let spawned = std::thread::Builder::new()
            .name("post-processing-load".to_string())
            .spawn(move || {
                let _ = tx.send(loader(&dir, thread_time.as_deref(), &thread_cancel));
            });
        match spawned {
            Ok(_) => {
                let step = time.is_some();
                self.job = Some(LoadJob {
                    rx,
                    cancel,
                    started_at: now,
                    time_step: time,
                });
                if !step {
                    self.state = ScreenState::Loading;
                }
            }
            Err(e) => {
                self.playing = false;
                tracing::error!("post-processing: could not start the loader thread: {e}");
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("post_processing.could_not_start_loading_the_result"),
                    ui_text::tr!("post_processing.close_other_programs_then_click_retry"),
                    RETRY_LABEL,
                ));
                self.state = ScreenState::Error;
            }
        }
    }

    /// Retry: loads the same case again.
    pub fn retry(&mut self, now: Instant) {
        let (dir, name, run) = (
            self.case_dir.clone(),
            self.case_name.clone(),
            self.run.clone(),
        );
        self.open(&dir, &name, run, now);
    }

    /// PST-02: the shown time's position in `times`.
    pub fn time_index(&self) -> Option<usize> {
        self.times.iter().position(|t| *t == self.time_name)
    }

    /// PST-02: the time a slider step is loading, if one is.
    pub fn loading_time(&self) -> Option<&str> {
        self.job.as_ref().and_then(|j| j.time_step.as_deref())
    }

    /// PST-02: shows the time directory at `index` of `times` (a step loads it on the
    /// background thread; the view keeps showing the current time until it arrives). Ignored
    /// when that time is already shown or is the one being loaded.
    pub fn select_time(&mut self, index: usize, now: Instant) {
        let Some(time) = self.times.get(index).cloned() else {
            return;
        };
        if self.state != ScreenState::Populated
            || (time == self.time_name && self.job.is_none())
            || self.loading_time() == Some(time.as_str())
        {
            return;
        }
        self.cancel_job();
        self.spawn_load(Some(time), now);
    }

    /// PST-02: Step back (-1) / Step forward (+1), clamped to the first and last time.
    pub fn step_time(&mut self, delta: isize, now: Instant) {
        let current = self
            .loading_time()
            .and_then(|t| self.times.iter().position(|x| x == t))
            .or_else(|| self.time_index());
        let Some(current) = current else {
            return;
        };
        let last = self.times.len().saturating_sub(1) as isize;
        let next = (current as isize + delta).clamp(0, last) as usize;
        self.select_time(next, now);
    }

    /// PST-02: Play / Pause. Play from the last time starts again from the first.
    pub fn toggle_play(&mut self, now: Instant) {
        if self.playing {
            self.playing = false;
            return;
        }
        if self.times.len() < 2 {
            return;
        }
        self.playing = true;
        self.last_play_step = Some(now);
        if self.time_index() == Some(self.times.len() - 1) {
            self.select_time(0, now);
        }
    }

    /// PST-02: called every frame — while playing, steps forward once the shown time has been
    /// up for `PLAY_INTERVAL` and no step is loading; stops at the last time.
    pub fn tick_playback(&mut self, now: Instant) {
        if !self.playing || self.job.is_some() {
            return;
        }
        if self.state != ScreenState::Populated {
            self.playing = false;
            return;
        }
        let Some(index) = self.time_index() else {
            self.playing = false;
            return;
        };
        if index + 1 >= self.times.len() {
            self.playing = false;
            return;
        }
        if self
            .last_play_step
            .is_none_or(|at| now.saturating_duration_since(at) >= PLAY_INTERVAL)
        {
            self.last_play_step = Some(now);
            self.select_time(index + 1, now);
        }
    }

    /// PST-02: the time slider row — Step back, Play/Pause, Step forward, the slider over the
    /// time directories, and which time is shown (or loading).
    pub fn render_time_controls(&mut self, ui: &mut egui::Ui, now: Instant) {
        if self.times.is_empty() {
            return;
        }
        let shown = self.time_index();
        ui.horizontal(|ui| {
            if ui
                .button(STEP_BACK_LABEL)
                .on_hover_text(ui_text::tr!(
                    "post_processing.show_the_previous_stored_time"
                ))
                .clicked()
            {
                self.playing = false;
                self.step_time(-1, now);
            }
            let play = if self.playing {
                PAUSE_LABEL
            } else {
                PLAY_LABEL
            };
            let icon = if self.playing { Icon::Pause } else { Icon::Run };
            if tool_button::action_button(ui, icon, play.get())
                .on_hover_text(ui_text::tr!(
                    "post_processing.step_through_the_stored_times_or"
                ))
                .clicked()
            {
                self.toggle_play(now);
            }
            if ui
                .button(STEP_FORWARD_LABEL)
                .on_hover_text(ui_text::tr!("post_processing.show_the_next_stored_time"))
                .clicked()
            {
                self.playing = false;
                self.step_time(1, now);
            }
            let mut index = self
                .loading_time()
                .and_then(|t| self.times.iter().position(|x| x == t))
                .or(shown)
                .unwrap_or(0);
            let last = self.times.len() - 1;
            let label = ui.label(TIME_SLIDER_LABEL);
            let slider = ui
                .add(
                    egui::Slider::new(&mut index, 0..=last)
                        .show_value(false)
                        .step_by(1.0),
                )
                .on_hover_text(ui_text::tr!(
                    "post_processing.drag_to_choose_which_stored_time"
                ))
                .labelled_by(label.id);
            if slider.changed() {
                self.playing = false;
                self.select_time(index, now);
            }
            ui.label(match self.loading_time() {
                Some(t) => ui_text::tr!(
                    "post_processing.loading_time_of",
                    t = t,
                    index = index + 1,
                    value = last + 1
                ),
                None => ui_text::tr!(
                    "post_processing.time_of",
                    time_name = self.time_name,
                    i = shown.map_or(0, |i| i + 1),
                    value = last + 1
                ),
            });
            if self.loading_time().is_some() {
                ui.spinner();
            }
        });
    }

    /// Called every frame: applies the background load's result once it arrives.
    pub fn poll(&mut self) {
        self.poll_cell_field();
        let Some(job) = &self.job else {
            return;
        };
        match job.rx.try_recv() {
            Ok(result) => {
                let step = self.job.take().and_then(|j| j.time_step).is_some();
                self.finish_load(result, step);
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.job = None;
                tracing::error!("post-processing: the loader thread stopped without a result");
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("post_processing.could_not_read_the_result_fields_4"),
                    ui_text::tr!("post_processing.click_retry_to_load_them_again"),
                    RETRY_LABEL,
                ));
                self.state = ScreenState::Error;
            }
        }
    }

    /// Tests: blocks until the background load delivers, then applies it — the frame-level
    /// equivalent of the user waiting for the spinner to finish.
    #[cfg(test)]
    pub(crate) fn wait_for_load(&mut self) {
        if let Some(job) = self.job.take() {
            let result = job
                .rx
                .recv_timeout(Duration::from_secs(30))
                .expect("the case loader never delivered");
            self.finish_load(result, job.time_step.is_some());
        }
    }

    /// Applies a finished load; a failed time step is kept out when `keep_view_on_error` and
    /// the Populated view is up (MON-13: the solver may still be writing that time).
    fn finish_load(&mut self, result: Result<LoadedCase, CaseLoadError>, step: bool) {
        if step && self.keep_view_on_error && self.state == ScreenState::Populated {
            if let Err(e) = &result {
                tracing::info!("post-processing: a time step could not be read yet: {e:?}");
                self.step_failed = true;
                return;
            }
        }
        self.apply_load(result, step);
    }

    /// UX Baseline "Progress feedback": Cancel on a load that has run 10 s or more.
    pub fn cancel_loading(&mut self) {
        // RUN-02: Cancel on a post-only reconstruct stops reconstructPar; `poll_reconstruct`
        // shows it as cancelled once the process has ended.
        if let Some((session, _)) = &mut self.reconstruct {
            if let Err(e) = session.cancel() {
                tracing::warn!("post-processing: could not stop the reconstruct: {e}");
            }
            return;
        }
        if self.job.is_none() {
            return;
        }
        self.cancel_job();
        tracing::info!("post-processing: loading cancelled by the user");
        self.error = Some(load_error_banner(CaseLoadError::Cancelled));
        self.state = ScreenState::Error;
    }

    /// How long the current load (or post-only reconstruct) has been running at `now`.
    pub fn loading_elapsed(&self, now: Instant) -> Option<Duration> {
        self.job
            .as_ref()
            .map(|j| j.started_at)
            .or(self.reconstruct.as_ref().map(|(_, at)| *at))
            .map(|at| now.saturating_duration_since(at))
    }

    /// RUN-02: whether the error banner's action reconstructs the results rather than retrying.
    pub fn wants_reconstruct(&self) -> bool {
        self.error
            .as_ref()
            .is_some_and(|b| b.action_label == RECONSTRUCT_LABEL)
    }

    /// RUN-02 "post only": takes over the reconstruct the app started for this case (or the
    /// reason it could not start, shown as the error with "Reconstruct results" to try again).
    /// The screen is Loading until `poll_reconstruct` sees it end.
    pub fn start_reconstruct(&mut self, started: Result<RunSession, String>, now: Instant) {
        self.cancel_job();
        match started {
            Ok(session) => {
                tracing::info!("post-processing: reconstructing the parallel results");
                self.reconstruct = Some((session, now));
                self.error = None;
                self.state = ScreenState::Loading;
            }
            Err(reason) => {
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "post_processing.could_not_reconstruct_the_results",
                        reason = reason
                    ),
                    ui_text::tr!("post_processing.fix_that_then_click_reconstruct_results"),
                    RECONSTRUCT_LABEL,
                ));
                self.state = ScreenState::Error;
            }
        }
    }

    /// Whether a post-only reconstruct is running (the Loading state shows its text).
    pub fn is_reconstructing(&self) -> bool {
        self.reconstruct.is_some()
    }

    /// RUN-02: called every frame: polls the post-only reconstruct; once it has finished the
    /// case is loaded again, and a failed or stopped reconstruct is shown with the reason and
    /// "Reconstruct results" to try again.
    pub fn poll_reconstruct(&mut self, now: Instant) {
        let Some((session, _)) = &mut self.reconstruct else {
            return;
        };
        if session.status == RunStatus::Running {
            session.poll();
        }
        if session.status == RunStatus::Running {
            return;
        }
        let (session, _) = self.reconstruct.take().expect("checked above");
        match session.status {
            RunStatus::Finished | RunStatus::Converged => self.retry(now),
            RunStatus::Stopped => {
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("post_processing.reconstructing_the_results_was_cancelled"),
                    ui_text::tr!("post_processing.click_reconstruct_results_to_start_it"),
                    RECONSTRUCT_LABEL,
                ));
                self.state = ScreenState::Error;
            }
            _ => {
                let why = session
                    .failure
                    .as_ref()
                    .map(|f| f.to_string())
                    .unwrap_or_else(|| {
                        ui_text::tr!("post_processing.reconstructpar_did_not_finish").to_string()
                    });
                tracing::warn!("post-processing: reconstruct failed: {why}");
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "post_processing.could_not_reconstruct_the_results_2",
                        why = why
                    ),
                    ui_text::tr!("post_processing.check_that_the_processor_folders_are"),
                    RECONSTRUCT_LABEL,
                ));
                self.state = ScreenState::Error;
            }
        }
    }

    /// Applies a load. A time-slider step (`step`) keeps the Plot Over Line inputs as typed.
    fn apply_load(&mut self, result: Result<LoadedCase, CaseLoadError>, step: bool) {
        match result {
            Ok(loaded) => {
                tracing::info!(
                    "post-processing: loaded {} cells, time {}",
                    loaded.poly_mesh.cell_centers.len(),
                    loaded.time_name
                );
                self.resolved_axes = derived_fields::resolved_axes(&loaded.poly_mesh);
                self.bounds = cut_plane::bounds(&loaded.poly_mesh.points);
                self.drop_cell_fields();
                self.poly_mesh = Some(Arc::new(loaded.poly_mesh));
                self.fields = Some(Arc::new(loaded.fields));
                self.gas = loaded.gas;
                self.time_name = loaded.time_name;
                self.apply_comparison();
                self.times = loaded.times;
                self.nu = loaded.nu;
                self.solver = loaded.solver;
                self.unchecked_time = loaded.unchecked_time;
                self.derived = Some(loaded.derived);
                self.forces = Some(loaded.forces);
                // PST-08: a newly opened case starts from its own centre and axes; a time step
                // keeps the user's choice.
                if let Some(ForceBreakdownState::Ready(b)) = &self.forces {
                    if !step || self.force_frame.centre.iter().all(String::is_empty) {
                        self.force_frame.reset_to(b);
                    }
                }
                self.wall_check = Some(loaded.wall_check);
                self.line_samples = None;
                self.line_note = None;
                if !step {
                    if let Some((min, max)) = cut_plane::bounds(
                        self.poly_mesh.as_ref().map_or(&[][..], |m| &m.cell_centers),
                    ) {
                        self.line.prefill(min, max);
                    }
                }
                if !self.field_names().contains(&self.color_field) {
                    self.color_field = "p".to_string();
                }
                self.record_seen_ranges();
                if self.cut_plane.is_some() && !step {
                    self.slice_mesh = None;
                }
                self.iso_key = None;
                self.volume.grid_key = None;
                self.streamline_key = None;
                self.recompute_slice();
                self.mesh_dirty = true;
                self.error = None;
                self.state = ScreenState::Populated;
                self.recheck_nonphysical();
                self.ensure_selected_cell_field();
                self.refresh_view();
            }
            Err(e) => {
                self.playing = false;
                tracing::warn!("post-processing: case could not be loaded: {e:?}");
                self.error = Some(load_error_banner(e));
                self.state = ScreenState::Error;
            }
        }
    }

    /// NUM-17: runs the non-physical value check over the loaded results with `mach_limit`.
    pub fn recheck_nonphysical(&mut self) {
        let n = self.cell_count();
        self.nonphysical = self
            .fields
            .as_ref()
            .map(|fields| nonphysical::check(fields, n, self.mach_limit));
        if let Some(report) = self.nonphysical.as_ref().filter(|r| !r.is_clean()) {
            tracing::warn!(
                "post-processing: non-physical values in {} cells",
                report.all_cells().len()
            );
        }
    }

    /// NUM-17: the centres of the cells the check flagged (at most `MAX_FLAG_MARKERS`).
    pub fn flagged_cell_centres(&self) -> Vec<[f64; 3]> {
        let (Some(report), Some(mesh)) = (&self.nonphysical, &self.poly_mesh) else {
            return Vec::new();
        };
        report
            .all_cells()
            .into_iter()
            .filter_map(|c| mesh.cell_centers.get(c).copied())
            .take(MAX_FLAG_MARKERS)
            .collect()
    }

    /// NUM-17: the check's section — verdict, findings, what was checked, the Mach limit field
    /// and the switch that marks the flagged cells in the viewport.
    pub fn render_nonphysical_check(&mut self, ui: &mut egui::Ui) {
        let Some(report) = &self.nonphysical else {
            return;
        };
        // Folded, with the verdict in its heading, so the sections below stay on screen at the
        // minimum window size (Layout floor).
        let mut heading = egui::RichText::new(report.lines()[0].clone()).strong();
        if !report.is_clean() {
            heading = heading.color(ui.visuals().error_fg_color);
        }
        egui::CollapsingHeader::new(heading)
            .default_open(false)
            .show_remembered(ui, "post_processing/nonphysical_check", |ui| {
                self.render_nonphysical_details(ui)
            });
    }

    /// NUM-17: the body of the check's section (see `render_nonphysical_check`).
    pub fn render_nonphysical_details(&mut self, ui: &mut egui::Ui) {
        let Some(report) = self.nonphysical.clone() else {
            return;
        };
        for line in &report.lines()[1..] {
            ui.label(line);
        }
        ui.horizontal(|ui| {
            let label = ui.label(MACH_LIMIT_LABEL);
            let mut limit = self.mach_limit;
            let response = ui
                .add(
                    egui::DragValue::new(&mut limit)
                        .range(0.1..=50.0)
                        .speed(0.1),
                )
                .on_hover_text(ui_text::tr!(
                    "post_processing.set_the_mach_number_above_which"
                ))
                .labelled_by(label.id);
            if response.changed() && limit != self.mach_limit {
                self.mach_limit = limit;
                self.recheck_nonphysical();
            }
        });
        if !report.is_clean() {
            ui.checkbox(&mut self.show_nonphysical_cells, SHOW_FLAGGED_CELLS_LABEL)
                .on_hover_text(ui_text::tr!(
                    "post_processing.highlight_the_flagged_cells_in_the"
                ));
            let flagged = report.all_cells().len();
            if self.show_nonphysical_cells {
                ui.label(if flagged > MAX_FLAG_MARKERS {
                    ui_text::tr!(
                        "post_processing.the_viewport_marks_the_first_of",
                        MAX_FLAG_MARKERS = MAX_FLAG_MARKERS,
                        flagged = flagged
                    )
                } else {
                    ui_text::tr!("post_processing.the_viewport_marks_each_flagged_cell").to_string()
                });
            }
        }
    }

    /// MON-20: whether the view draws cell `cell`: always at full quality; in low quality every
    /// fourth cell (so at most 25 percent), except a case of fewer than four cells.
    fn view_keeps_cell(&self, cell: usize) -> bool {
        !self.low_quality
            || self.cell_count() < LOW_QUALITY_STRIDE
            || cell % LOW_QUALITY_STRIDE == LOW_QUALITY_STRIDE - 1
    }

    /// MON-20: how many cells the view uses of how many the case has.
    pub fn view_cells(&self) -> (usize, usize) {
        let total = self.cell_count();
        if !self.low_quality || total < LOW_QUALITY_STRIDE {
            (total, total)
        } else {
            (total / LOW_QUALITY_STRIDE, total)
        }
    }

    /// MON-20: switches low-quality view on or off and rebuilds what is drawn.
    pub fn set_low_quality(&mut self, on: bool) {
        if self.low_quality != on {
            self.low_quality = on;
            self.mesh_dirty = true;
            self.refresh_view();
        }
    }

    /// MON-20: the line that says what low quality is using (shown only while it is on).
    pub fn low_quality_line(&self) -> Option<String> {
        self.low_quality.then(|| {
            let (used, total) = self.view_cells();
            let percent = if total == 0 {
                0.0
            } else {
                100.0 * used as f64 / total as f64
            };
            ui_text::tr!(
                "post_processing.low_quality_the_view_uses_of",
                used = used,
                total = total,
                percent = format!("{:.0}", percent)
            )
        })
    }

    pub fn cell_count(&self) -> usize {
        self.poly_mesh
            .as_ref()
            .map(|m| m.cell_centers.len())
            .unwrap_or(0)
    }

    /// The loaded raw fields, in display order.
    pub fn field_names(&self) -> Vec<String> {
        let Some(fields) = &self.fields else {
            return Vec::new();
        };
        // MON-14: the known fields in their usual order, then every other cell field the
        // solver wrote, by name.
        let mut names: Vec<String> = DISPLAY_ORDER
            .iter()
            .filter(|n| fields.fields.contains_key(**n))
            .map(|n| n.to_string())
            .collect();
        names.extend(
            fields
                .fields
                .keys()
                .filter(|n| !DISPLAY_ORDER.contains(&n.as_str()))
                .cloned(),
        );
        names
    }

    /// MON-14: the files in the shown time directory that are not offered as fields, each with
    /// why, e.g. `Not in the Colour by list: phi (the flux through the cell faces, …)`.
    pub fn unlisted_fields_note(&self) -> Option<String> {
        let skipped = &self.fields.as_ref()?.skipped;
        if skipped.is_empty() {
            return None;
        }
        let parts: Vec<String> = skipped
            .iter()
            .map(|(name, why)| format!("{name} ({why})"))
            .collect();
        Some(ui_text::tr!(
            "post_processing.not_listed_from_time",
            parts = parts.join("; ")
        ))
    }

    fn is_vector_field(&self, name: &str) -> bool {
        self.fields
            .as_ref()
            .and_then(|f| f.vector_values(name, self.cell_count()))
            .is_some()
    }

    /// A field's per-cell scalar (or, for a vector field, magnitude) values.
    fn cell_magnitudes(&self, name: &str) -> Option<Vec<f64>> {
        let fields = self.fields.as_ref()?;
        let n = self.cell_count();
        if let Some(values) = fields.scalar_values(name, n) {
            return Some(values);
        }
        fields.vector_values(name, n).map(|vs| {
            vs.iter()
                .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
                .collect()
        })
    }

    fn display_name(&self, name: &str) -> String {
        if self.is_vector_field(name) {
            format!("|{name}|")
        } else {
            name.to_string()
        }
    }

    /// The unit text shown beside `name`'s values. Issue #151: a field file with no `dimensions`
    /// entry says so and why, naming the file relative to the case, instead of a bare label.
    fn unit_of(&self, name: &str) -> String {
        let unit = self
            .fields
            .as_ref()
            .map(|f| f.unit(name).to_string())
            .unwrap_or_default();
        if unit == post_processing::field_reader::UNITS_UNKNOWN {
            ui_text::tr!(
                "post_processing.units_unknown_has_no_dimensions_entry",
                time_name = self.time_name,
                name = name
            )
        } else {
            unit
        }
    }

    /// TOR-05-jOrfkkV: one line per field of the final time directory — its minimum, maximum,
    /// and unweighted mean over the cells, with the field's own units (vector fields by
    /// magnitude), e.g. `p: min 100.25 · max 101.35 · mean 100.8 Pa`.
    pub fn field_summary_lines(&self) -> Vec<String> {
        self.field_names()
            .iter()
            .filter_map(|name| {
                let values = self.cell_magnitudes(name)?;
                if values.is_empty() {
                    return None;
                }
                let min = values.iter().copied().fold(f64::INFINITY, f64::min);
                let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let mean = values.iter().sum::<f64>() / values.len() as f64;
                Some(with_unit(
                    ui_text::tr!(
                        "post_processing.min_max_mean",
                        display_name = self.display_name(name),
                        format_number = format_number(min),
                        format_number2 = format_number(max),
                        mean = format_number(mean)
                    ),
                    &self.unit_of(name),
                ))
            })
            .collect()
    }

    /// TOR-05-jOrfkkV: the case's boundary surface (each polygonal boundary face fanned into
    /// triangles) and one colour per triangle — its owner cell's `color_field` value on the
    /// theme colour map, scaled between that field's minimum and maximum.
    pub fn boundary_surface(&self) -> Option<(TriangleMesh, Vec<[f32; 3]>)> {
        let mesh = self.poly_mesh.as_ref()?;
        let values = self.cell_magnitudes(&self.color_field)?;
        let (min, max) = self.colour_range()?;
        let span = max - min;
        let vertices = mesh
            .points
            .iter()
            .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
            .collect();
        let mut triangles = Vec::new();
        let mut colors = Vec::new();
        // MON-15: with a slice shown, boundary faces on the plane's normal side are left out
        // (a clip), so the slice is not hidden inside the closed boundary surface.
        let clip = match (&self.slice, self.cut_plane) {
            (Some(Ok(_)), Some(plane)) => Some(plane),
            _ => None,
        };
        // PST-03: with an iso-surface shown, the boundary faces are left out entirely.
        let iso = match &self.iso {
            Some(Ok(iso)) if !iso.triangles.is_empty() => Some(iso),
            _ => None,
        };
        // PST-03: streamlines run inside the mesh, so a closed boundary surface would hide them;
        // with any streamline shown, the boundary faces are left out too.
        let streamlines_shown = matches!(
            &self.streamlines,
            Some(Ok(set)) if set.lines.iter().any(|l| l.points.len() >= 2)
        );
        // ADV-04: painting the walls leaves out the empty and wedge patches of a 2D or axisymmetric
        // case: they are not surfaces, and seen from the side they would hide the wall.
        let flat_faces = self
            .high_speed
            .painted()
            .map(|_| high_speed::flat_face_flags(mesh));
        // F10: around a body inside the domain, only the body's walls are drawn (unless the
        // user asks for the outer boundary too).
        let body_faces = if self.show_outer_boundary {
            None
        } else {
            enclosed_wall_faces(mesh)
        };
        for (face_index, face) in mesh
            .boundary_faces
            .iter()
            .enumerate()
            .filter(|_| iso.is_none() && !streamlines_shown && !self.volume_shown())
            .filter(|(i, _)| {
                !flat_faces
                    .as_ref()
                    .is_some_and(|f| f.get(*i).copied().unwrap_or(false))
            })
            .filter(|(_, face)| self.view_keeps_cell(face.owner_cell))
            .filter(|(i, _)| {
                body_faces
                    .as_ref()
                    .is_none_or(|keep| keep.get(*i).copied().unwrap_or(true))
            })
        {
            if let Some(plane) = clip {
                let n = face.vertices.len().max(1) as f64;
                let mut centre = [0.0; 3];
                for &v in &face.vertices {
                    let p = mesh.points.get(v)?;
                    for i in 0..3 {
                        centre[i] += p[i] / n;
                    }
                }
                if plane.signed_distance(centre) > 0.0 {
                    continue;
                }
            }
            let color = match self.wall_face_colour(face_index) {
                Some(c) => c,
                None => {
                    let value = *values.get(face.owner_cell)?;
                    let t = if span > 0.0 {
                        ((value - min) / span) as f32
                    } else {
                        0.5
                    };
                    self.colour_map.sample(t)
                }
            };
            for k in 1..face.vertices.len().saturating_sub(1) {
                triangles.push([
                    face.vertices[0] as u32,
                    face.vertices[k] as u32,
                    face.vertices[k + 1] as u32,
                ]);
                colors.push(color);
            }
        }
        let mut vertices: Vec<[f32; 3]> = vertices;
        // MON-15: the slice's polygons, fanned into triangles, coloured by their cell's value.
        if let Some(Ok(slice)) = &self.slice {
            for polygon in slice
                .polygons
                .iter()
                .filter(|p| self.view_keeps_cell(p.cell))
            {
                let value = *values.get(polygon.cell)?;
                let t = if span > 0.0 {
                    ((value - min) / span) as f32
                } else {
                    0.5
                };
                let color = self.colour_map.sample(t);
                let base = vertices.len() as u32;
                vertices.extend(
                    polygon
                        .points
                        .iter()
                        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]),
                );
                for k in 1..polygon.points.len() - 1 {
                    triangles.push([base, base + k as u32, base + k as u32 + 1]);
                    colors.push(color);
                }
            }
        }
        // PST-03: the iso-surface's triangles, coloured by their cell's value.
        if let Some(iso) = iso {
            for triangle in &iso.triangles {
                let value = *values.get(triangle.cell)?;
                let t = if span > 0.0 {
                    ((value - min) / span) as f32
                } else {
                    0.5
                };
                let base = vertices.len() as u32;
                vertices.extend(
                    triangle
                        .points
                        .iter()
                        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]),
                );
                triangles.push([base, base + 1, base + 2]);
                colors.push(self.colour_map.sample(t));
            }
        }
        // ADV-06: the shock surface, each triangle coloured by the pressure ratio across it.
        if let Some(shock) = self.high_speed.shock_triangles() {
            let hi = shock.max_pressure_ratio.max(1.0 + 1e-9);
            for triangle in &shock.triangles {
                let t = ((triangle.pressure_ratio - 1.0) / (hi - 1.0)).clamp(0.0, 1.0) as f32;
                let base = vertices.len() as u32;
                vertices.extend(
                    triangle
                        .points
                        .iter()
                        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]),
                );
                triangles.push([base, base + 1, base + 2]);
                colors.push(high_speed::shock_colour(t));
            }
        }
        // PST-03: each streamline as a thin three-sided tube coloured by speed.
        if let Some(Ok(set)) = &self.streamlines {
            let (lo, hi) = set.speed;
            for line in set.lines.iter().filter(|l| l.points.len() >= 2) {
                let base = vertices.len() as u32;
                let n = line.points.len();
                let mut frame = [0.0, 0.0, 1.0];
                for (i, p) in line.points.iter().enumerate() {
                    let (a, b) = (
                        line.points[i.saturating_sub(1)],
                        line.points[(i + 1).min(n - 1)],
                    );
                    let mut t = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let len = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt().max(1e-300);
                    t = t.map(|c| c / len);
                    frame = transport(frame, t);
                    let side = [
                        t[1] * frame[2] - t[2] * frame[1],
                        t[2] * frame[0] - t[0] * frame[2],
                        t[0] * frame[1] - t[1] * frame[0],
                    ];
                    for angle in [0.0_f64, 2.094_395_102_393_195_5, 4.188_790_204_786_391] {
                        let (s, c) = angle.sin_cos();
                        vertices.push([
                            (p[0] + set.radius * (c * frame[0] + s * side[0])) as f32,
                            (p[1] + set.radius * (c * frame[1] + s * side[1])) as f32,
                            (p[2] + set.radius * (c * frame[2] + s * side[2])) as f32,
                        ]);
                    }
                }
                for i in 0..n - 1 {
                    let speed = 0.5 * (line.speeds[i] + line.speeds[i + 1]);
                    let t = if hi > lo {
                        ((speed - lo) / (hi - lo)) as f32
                    } else {
                        0.5
                    };
                    let color = self.colour_map.sample(t);
                    let (r0, r1) = (base + 3 * i as u32, base + 3 * (i as u32 + 1));
                    for k in 0..3u32 {
                        let k2 = (k + 1) % 3;
                        triangles.push([r0 + k, r0 + k2, r1 + k]);
                        colors.push(color);
                        triangles.push([r0 + k2, r1 + k2, r1 + k]);
                        colors.push(color);
                    }
                }
            }
        }
        Some((
            TriangleMesh {
                vertices,
                triangles,
            },
            colors,
        ))
    }

    /// The coloured surface, once after each load or colour-field change — the caller hands
    /// it to the viewport (`MeshViewport::set_colored_mesh`).
    pub fn take_mesh_update(&mut self) -> Option<(TriangleMesh, Vec<[f32; 3]>)> {
        if !self.mesh_dirty {
            return None;
        }
        self.mesh_dirty = false;
        self.boundary_surface()
    }

    /// The viewport legend: which field colours the surface, over which range.
    pub fn color_legend(&self) -> Option<String> {
        if let Some((legend, _)) = self.wall_heat_legend() {
            return Some(legend);
        }
        let (min, max) = self.colour_range()?;
        let mode = match self.range_mode {
            ColourRangeMode::Automatic => {
                ui_text::tr!("post_processing.automatic_all_times_shown_2")
            }
            ColourRangeMode::Fixed if self.fixed_range().is_ok() => {
                ui_text::tr!("post_processing.fixed_2")
            }
            ColourRangeMode::Fixed => {
                ui_text::tr!("post_processing.latest_data_until_the_fixed_range")
            }
            ColourRangeMode::Latest => "",
        };
        Some(with_unit(
            ui_text::tr!(
                "post_processing.colour_from_low_to_high",
                color_field = self.display_name(&self.color_field),
                format_number = format_number(min),
                format_number2 = format_number(max),
                mode = mode
            ),
            &self.unit_of(&self.color_field),
        ))
    }

    /// MON-18: the colour bar for the colour field: its name and unit, and the range's ends.
    pub fn colour_bar(&self) -> Option<ColourBar> {
        if let Some((_, bar)) = self.wall_heat_legend() {
            return Some(bar);
        }
        let (min, max) = self.colour_range()?;
        // The bar's title is short: a field with no `dimensions` entry says "units unknown"
        // here and gives the whole reason (`unit_of`) in the field list and the summary.
        let unit = match self
            .fields
            .as_ref()
            .map(|f| f.unit(&self.color_field).to_string())
        {
            Some(u) if u == post_processing::field_reader::UNITS_UNKNOWN => {
                ui_text::tr!("post_processing.units_unknown").to_string()
            }
            _ => self.unit_of(&self.color_field),
        };
        let unit = if unit.is_empty() {
            "dimensionless".to_string()
        } else {
            unit
        };
        Some(ColourBar {
            title: format!("{} ({unit})", self.display_name(&self.color_field)),
            low: format_number(min),
            high: format_number(max),
        })
    }

    /// MON-18: draws the colour bar — its title, the low value, the colour map from low to high,
    /// and the high value.
    fn render_colour_bar(ui: &mut egui::Ui, bar: &ColourBar, map: theme::ColourMap) {
        ui.horizontal(|ui| {
            ui.label(&bar.title);
            ui.label(&bar.low);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(200.0, 14.0), egui::Sense::hover());
            const STEPS: usize = 40;
            let painter = ui.painter_at(rect);
            let width = rect.width() / STEPS as f32;
            for i in 0..STEPS {
                let c = map.sample((i as f32 + 0.5) / STEPS as f32);
                let colour = egui::Color32::from_rgb(
                    (c[0] * 255.0).round() as u8,
                    (c[1] * 255.0).round() as u8,
                    (c[2] * 255.0).round() as u8,
                );
                let x = rect.left() + width * i as f32;
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(x, rect.top()),
                        egui::pos2(x + width + 0.5, rect.bottom()),
                    ),
                    0.0,
                    colour,
                );
            }
            painter.rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.fg_stroke.color),
            );
            ui.label(&bar.high);
        });
    }

    /// MON-17: the colour field's (min, max) in the shown time.
    fn latest_range(&self, name: &str) -> Option<(f64, f64)> {
        let values = self.cell_magnitudes(name)?;
        let min = values.iter().copied().fold(f64::INFINITY, f64::min);
        let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (min <= max).then_some((min, max))
    }

    /// MON-17: widens each field's Automatic range by the time just loaded.
    fn record_seen_ranges(&mut self) {
        for name in self.field_names() {
            if let Some((min, max)) = self.latest_range(&name) {
                let entry = self.seen_ranges.entry(name).or_insert((min, max));
                entry.0 = entry.0.min(min);
                entry.1 = entry.1.max(max);
            }
        }
    }

    /// MON-17: the typed fixed range, or the problem with it and its fix.
    pub fn fixed_range(&self) -> Result<(f64, f64), String> {
        let parse = |text: &str, what: &str| -> Result<f64, String> {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    ui_text::tr!("post_processing.type_a_number_for_the_such_2", what = what)
                })
        };
        let min = parse(&self.fixed_min, "minimum")?;
        let max = parse(&self.fixed_max, "maximum")?;
        if min >= max {
            return Err(ui_text::tr!("post_processing.the_maximum_must_be_larger_than").into());
        }
        Ok((min, max))
    }

    /// MON-17: the range the colour field is drawn over in the current mode. A fixed range
    /// that does not parse falls back to the latest data (its error shows by the fields).
    pub fn colour_range(&self) -> Option<(f64, f64)> {
        let latest = self.latest_range(&self.color_field)?;
        Some(match self.range_mode {
            ColourRangeMode::Latest => latest,
            ColourRangeMode::Automatic => self
                .seen_ranges
                .get(&self.color_field)
                .copied()
                .unwrap_or(latest),
            ColourRangeMode::Fixed => self.fixed_range().unwrap_or(latest),
        })
    }

    /// MON-17: the colour range row — the mode, and for Fixed the minimum and maximum with the
    /// error next to them. Typing a fixed range starts from the current range.
    pub fn render_colour_range(&mut self, ui: &mut egui::Ui) {
        let mut mode = self.range_mode;
        ui.horizontal(|ui| {
            egui::ComboBox::from_label(COLOUR_RANGE_LABEL)
                .selected_text(mode.label())
                .show_ui(ui, |ui| {
                    for m in ColourRangeMode::ALL {
                        crate::widgets::selectable::selectable_value(ui, &mut mode, m, m.label())
                            .on_hover_text(crate::option_hints::colour_range(m));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "post_processing.choose_how_the_colour_scale_limits"
                ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "post.colour_range");
        });
        let mut changed = false;
        let mut map = self.colour_map;
        ui.horizontal(|ui| {
            egui::ComboBox::from_label(COLOUR_MAP_LABEL)
                .selected_text(map.label())
                .show_ui(ui, |ui| {
                    for m in theme::ColourMap::ALL {
                        crate::widgets::selectable::selectable_value(ui, &mut map, m, m.label())
                            .on_hover_text(crate::option_hints::colour_map(m));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "post_processing.choose_the_colours_used_to_draw"
                ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "post.colour_map");
        });
        if map != self.colour_map {
            self.colour_map = map;
            changed = true;
        }
        if mode != self.range_mode {
            if mode == ColourRangeMode::Fixed
                && self.fixed_min.trim().is_empty()
                && self.fixed_max.trim().is_empty()
            {
                if let Some((min, max)) = self.colour_range() {
                    self.fixed_min = format_number(min);
                    self.fixed_max = format_number(max);
                }
            }
            self.range_mode = mode;
            changed = true;
        }
        if self.range_mode == ColourRangeMode::Fixed {
            ui.horizontal(|ui| {
                let label = ui.label(RANGE_MIN_LABEL);
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut self.fixed_min).desired_width(90.0))
                    .on_hover_text(ui_text::tr!("post_processing.set_the_value_at_the_low"))
                    .labelled_by(label.id)
                    .changed();
                let label = ui.label(RANGE_MAX_LABEL);
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut self.fixed_max).desired_width(90.0))
                    .on_hover_text(ui_text::tr!("post_processing.set_the_value_at_the_high"))
                    .labelled_by(label.id)
                    .changed();
            });
            if let Err(e) = self.fixed_range() {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        }
        if changed {
            self.mesh_dirty = true;
            self.refresh_view();
        }
    }

    /// The bounding box of the mesh's points.
    fn mesh_bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        self.bounds
    }

    /// TOR-05-z7SkUGs: a plane normal to z through the mesh's own bounding-box centre.
    pub fn add_cut_plane(&mut self) {
        let Some((min, max)) = self.mesh_bounds() else {
            return;
        };
        let plane = cut_plane::default_cut_plane([
            (min[0] + max[0]) / 2.0,
            (min[1] + max[1]) / 2.0,
            (min[2] + max[2]) / 2.0,
        ]);
        self.cut_plane = Some(plane);
        self.plane_inputs = PlaneInputs::from_plane(plane);
        self.picked_point = None;
        self.pick_message = None;
        self.recompute_slice();
        self.mesh_dirty = true;
        self.refresh_view();
    }

    /// MON-15: makes the typed plane the cut plane and slices with it. An input that does not
    /// parse leaves the last good plane in place (its error shows by the field).
    pub fn apply_plane_inputs(&mut self) {
        let Ok(plane) = self.plane_inputs.parsed() else {
            return;
        };
        if self.cut_plane == Some(plane) {
            return;
        }
        self.cut_plane = Some(plane);
        self.picked_point = None;
        self.pick_message = None;
        self.recompute_slice();
        self.mesh_dirty = true;
        self.refresh_view();
    }

    /// MON-15: slices the mesh with the cut plane (PST-03: the section's data are the cells'
    /// own values).
    fn recompute_slice(&mut self) {
        self.clip = None;
        let Some(plane) = self.cut_plane else {
            self.slice = None;
            return;
        };
        if self.slice_mesh.is_none() {
            match ExportMesh::load(&self.case_dir) {
                Ok(mesh) => self.slice_mesh = Some(mesh),
                Err(e) => {
                    self.slice = Some(Err(ui_text::tr!(
                        "post_processing.the_slice_could_not_be_made",
                        e = e
                    )));
                    return;
                }
            }
        }
        self.slice = self
            .slice_mesh
            .as_ref()
            .map(|mesh| slice::slice(mesh, plane));
        // PST-03: the clip is the region the 3D view keeps (the plane's negative side).
        self.clip = self
            .slice_mesh
            .as_ref()
            .and_then(|mesh| clip::clip(mesh, plane).ok());
    }

    /// PST-03: "Clip (kept side): N cells (M cut), volume V m³, mean p X Pa" for the colour
    /// field; `None` without a clip.
    fn clip_line(&self) -> Option<String> {
        let clip = self.clip.as_ref()?;
        let name = self.display_name(&self.color_field);
        let mean = match self
            .cell_magnitudes(&self.color_field)
            .and_then(|values| clip.volume_weighted_mean(&values))
        {
            Some(m) => with_unit(format_number(m), &self.unit_of(&self.color_field)),
            None => ui_text::tr!("post_processing.not_available").to_string(),
        };
        Some(ui_text::tr!(
            "post_processing.clip_kept_side_cells_cut_volume",
            cell_count = clip.cell_count(),
            cut_cells = clip.cut_cells.len(),
            volume = format_number(clip.volume()),
            name = name,
            mean = mean
        ))
    }

    /// MON-15: "Slice: N cells, area A m², mean p V Pa" for the colour field, or the problem.
    fn slice_line(&self) -> Option<String> {
        match self.slice.as_ref()? {
            Err(e) => Some(e.clone()),
            Ok(slice) => {
                let name = self.display_name(&self.color_field);
                let mean = self
                    .cell_magnitudes(&self.color_field)
                    .and_then(|values| slice.area_weighted_mean(&values));
                let mean = match mean {
                    Some(m) => with_unit(format_number(m), &self.unit_of(&self.color_field)),
                    None => ui_text::tr!("post_processing.not_available").to_string(),
                };
                Some(ui_text::tr!(
                    "post_processing.slice_cells_area_m_mean",
                    cell_count = slice.cell_count(),
                    area = format_number(slice.area()),
                    name = name,
                    mean = mean
                ))
            }
        }
    }

    /// The cut plane's description, e.g. `z = 0.5 m` (OpenFOAM meshes are in metres), or for a
    /// plane at another angle `through (x, y, z) m, normal (nx, ny, nz)`.
    pub fn cut_plane_text(&self) -> Option<String> {
        self.cut_plane.map(|p| match p.axis_aligned() {
            Some((axis, v)) => format!("{} = {} m", axis.name(), format_number(v)),
            None => ui_text::tr!(
                "post_processing.through_m_normal",
                origin = format_vector(p.origin),
                normal = format_vector(p.normal)
            ),
        })
    }

    /// MON-15: the cut plane's numeric inputs — the normal, and the position (or the origin and
    /// normal vector for Custom) — with each error in text next to its field.
    pub fn render_plane_inputs(&mut self, ui: &mut egui::Ui) {
        let before = self.plane_inputs.clone();
        let mut normal = self.plane_inputs.normal;
        ui.horizontal(|ui| {
            egui::ComboBox::from_label(PLANE_NORMAL_LABEL)
                .selected_text(normal.label())
                .show_ui(ui, |ui| {
                    for n in PlaneNormal::ALL {
                        crate::widgets::selectable::selectable_value(ui, &mut normal, n, n.label())
                            .on_hover_text(crate::option_hints::plane_normal(n));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "post_processing.choose_which_way_the_cut_plane"
                ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "post.plane_normal");
        });
        if normal != before.normal {
            // Carry the current plane over to the new choice, so switching never blanks a field.
            if let Some(plane) = self.cut_plane {
                let mut inputs = PlaneInputs::from_plane(plane);
                if let Some(axis) = normal.axis() {
                    inputs.position = format_number(plane.origin[axis.index()]);
                }
                inputs.normal = normal;
                self.plane_inputs = inputs;
            } else {
                self.plane_inputs.normal = normal;
            }
        }
        if self.plane_inputs.normal == PlaneNormal::Custom {
            for (label, values, axes) in [
                (
                    PLANE_ORIGIN_LABEL,
                    &mut self.plane_inputs.origin,
                    ["x", "y", "z"],
                ),
                (
                    PLANE_NORMAL_VECTOR_LABEL,
                    &mut self.plane_inputs.normal_vector,
                    ["nx", "ny", "nz"],
                ),
            ] {
                ui.horizontal(|ui| {
                    let l = ui.label(label);
                    for (i, (axis, v)) in axes.iter().zip(values.iter_mut()).enumerate() {
                        let mut edit = egui::TextEdit::singleline(v).desired_width(70.0);
                        if label == PLANE_NORMAL_VECTOR_LABEL {
                            edit = edit.id(plane_normal_field_id(i));
                        }
                        ui.add(edit)
                            .labelled_by(l.id)
                            .on_hover_text(format!("{label}: {axis}"));
                    }
                    if label == PLANE_ORIGIN_LABEL {
                        // not-ui-text: option help id (option_help.txt, options.csv)
                        crate::option_help::button(ui, "post.plane_origin");
                    }
                });
            }
        } else {
            ui.horizontal(|ui| {
                let l = ui.label(PLANE_POSITION_LABEL);
                ui.add(
                    egui::TextEdit::singleline(&mut self.plane_inputs.position)
                        .id(plane_position_field_id())
                        .desired_width(90.0),
                )
                .on_hover_text(ui_text::tr!(
                    "post_processing.set_where_the_plane_sits_along"
                ))
                .labelled_by(l.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "post.plane_origin");
            });
        }
        if let Err(e) = self.plane_inputs.parsed() {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if self.plane_inputs != before {
            self.apply_plane_inputs();
        }
    }

    /// TOR-05-z7SkUGs: picks where a world-space ray (from `MeshViewport::screen_to_ray`)
    /// crosses the cut plane, if it crosses it inside the mesh's bounds.
    pub fn pick_on_ray(&mut self, origin: [f32; 3], direction: [f32; 3]) {
        let (Some(plane), Some(bounds)) = (self.cut_plane, self.mesh_bounds()) else {
            return;
        };
        let origin = origin.map(f64::from);
        let direction = direction.map(f64::from);
        let extent = (0..3)
            .map(|i| bounds.1[i] - bounds.0[i])
            .fold(0.0_f64, f64::max);
        match cut_plane::ray_plane_intersection(origin, direction, plane)
            .filter(|p| cut_plane::within_bounds(*p, bounds, extent * 1e-6))
        {
            Some(point) => {
                self.picked_point = Some(point);
                self.pick_message = None;
            }
            None => {
                self.picked_point = None;
                self.pick_message = Some(
                    ui_text::tr!("post_processing.that_click_missed_the_cut_plane").to_string(),
                );
            }
        }
        self.refresh_view();
    }

    /// Keyboard & focus: picks the cut plane's centre (the "Pick plane centre" button, and
    /// Enter/Space on the focused viewport).
    pub fn pick_plane_centre(&mut self) {
        let (Some(plane), Some(bounds)) = (self.cut_plane, self.mesh_bounds()) else {
            self.pick_message =
                Some(ui_text::tr!("post_processing.add_a_cut_plane_first_then").to_string());
            return;
        };
        self.picked_point = Some(cut_plane::plane_centre(plane, bounds));
        self.pick_message = None;
        self.refresh_view();
    }

    /// TOR-05-z7SkUGs: every raw field's value at the picked point, reconstructed linearly
    /// from the nearest-centred cell (`SAMPLING_NOTE`), as (name, display text with units).
    pub fn picked_field_values(&self) -> Vec<(String, String)> {
        let (Some(point), Some(fields), Some(mesh)) =
            (self.picked_point, &self.fields, &self.poly_mesh)
        else {
            return Vec::new();
        };
        let Some(cell) = cut_plane::nearest_cell(point, &mesh.cell_centers) else {
            return Vec::new();
        };
        let n = self.cell_count();
        self.field_names()
            .into_iter()
            .map(|name| {
                let unit = self.unit_of(&name);
                let resolved = self.resolved_axes;
                let text = if let Some(values) = fields.scalar_values(&name, n) {
                    derived_fields::reconstruct_scalar_at(point, cell, mesh, resolved, &values)
                        .map(format_number)
                        .map_err(|e| e.to_string())
                } else if let Some(values) = fields.vector_values(&name, n) {
                    derived_fields::reconstruct_vector_at(point, cell, mesh, resolved, &values)
                        .map(format_vector)
                        .map_err(|e| e.to_string())
                } else {
                    Err(ui_text::tr!(
                        "post_processing.has_no_per_cell_values",
                        name = name
                    ))
                };
                let text = match text {
                    Ok(t) => with_unit(t, &unit),
                    Err(reason) => ui_text::tr!("post_processing.unavailable", reason = reason),
                };
                (name, text)
            })
            .collect()
    }

    /// UIX-35: every raw field's own value in `cell` (the cell-centred value the case file
    /// holds), as (name, display text with units). `None` while no results are loaded or the
    /// loaded results are for a mesh without that cell.
    pub fn cell_field_values(&self, cell: usize) -> Option<Vec<(String, String)>> {
        let fields = self.fields.as_ref()?;
        let n = self.cell_count();
        if cell >= n {
            return None;
        }
        Some(
            self.field_names()
                .into_iter()
                .map(|name| {
                    let unit = self.unit_of(&name);
                    // Six significant digits: within 0.0005 % of the value in the case file.
                    let value = fields
                        .fields
                        .get(&name)
                        .and_then(|data| data.value_at(cell));
                    let text = match value {
                        Some(post_processing::field_reader::FieldValue::Scalar(v)) => {
                            with_unit(format_significant(v), &unit)
                        }
                        Some(post_processing::field_reader::FieldValue::Vector(v)) => with_unit(
                            format!("({})", format_vector_significant(v).join(", ")),
                            &unit,
                        ),
                        None => ui_text::tr!(
                            "post_processing.unavailable_has_no_value_for_this",
                            name = name
                        ),
                    };
                    (name, text)
                })
                .collect(),
        )
    }

    /// TOR-05-z7SkUGs: the point readout line, e.g.
    /// `Point (1.20, 0.00, 0.35) · p = -142.3 Pa · U = (18.1, 0.2, -0.4) m/s`.
    pub fn point_readout(&self) -> Option<String> {
        let point = self.picked_point?;
        let mut line = ui_text::tr!(
            "post_processing.point",
            point = format!("{:.2}", point[0]),
            point2 = format!("{:.2}", point[1]),
            point3 = format!("{:.2}", point[2])
        );
        for (name, value) in self.picked_field_values() {
            line.push_str(&format!(" · {name} = {value}"));
        }
        Some(line)
    }

    /// The wireframe's run line: `Run 21 · Converged at iteration 1,204`.
    pub fn run_line(&self) -> String {
        match &self.run {
            RunSignal::Latest {
                position,
                status: RunStatusRecord::Converged,
                final_iteration: Some(iteration),
            } => ui_text::tr!(
                "post_processing.run_converged_at_iteration",
                position = position,
                iteration = report::format_thousands(*iteration as usize)
            ),
            RunSignal::Latest {
                position, status, ..
            } => ui_text::tr!(
                "post_processing.run",
                position = position,
                label = status.label()
            ),
            RunSignal::NoRecord => ui_text::tr!(
                "post_processing.run_outside_orion_not_in_this",
                time_name = self.time_name
            ),
        }
    }

    /// The Report Preview's first line, with the solver from `system/controlDict`.
    pub fn case_line(&self) -> String {
        match &self.solver {
            Ok(solver) => report::case_line(&self.case_name, solver, self.cell_count()),
            Err(problem) => ui_text::tr!(
                "post_processing.case_solver_unknown_cells",
                case_name = self.case_name,
                problem = problem,
                cell_count = report::format_thousands(self.cell_count())
            ),
        }
    }

    /// TOR-05-7Bqk6Wh: everything on screen, as report content. A case whose solver cannot
    /// be read from `system/controlDict` is refused with the fix, never reported as a guess.
    pub fn report_content(&self) -> Result<ReportContent, ErrorBanner> {
        let solver = self.solver.clone().map_err(|problem| {
            ErrorBanner::new(
                ui_text::tr!(
                    "post_processing.could_not_export_the_report_the",
                    problem = problem
                ),
                ui_text::tr!("post_processing.add_an_application_entry_to_the"),
                ui_text::tr!("post_processing.dismiss"),
            )
        })?;
        Ok(self.report_content_with_solver(solver))
    }

    fn report_content_with_solver(&self, solver: String) -> ReportContent {
        ReportContent {
            case_name: self.case_name.clone(),
            solver,
            cell_count: self.cell_count(),
            run_line: self.run_line(),
            final_time: self.time_name.clone(),
            converged: self.run.converged(),
            cut_plane: self.cut_plane_text(),
            field_summary: self.field_summary_lines(),
            point_readout: self.point_readout(),
        }
    }

    /// TOR-05-7Bqk6Wh / TOR-07-6iiNBJ9: the Report Preview's lines — the case line, the
    /// convergence line, then the attached credibility record (if any), exactly as the
    /// exported report writes them.
    pub fn report_preview_lines(&self) -> Vec<String> {
        let mut lines = vec![self.case_line()];
        if self.run.converged() {
            lines.push(ui_text::tr!("post_processing.residuals_converged").to_string());
        }
        if let Some(report) = &self.nonphysical {
            lines.push(report.lines()[0].clone());
        }
        if let Some(credibility) = &self.attached_credibility {
            lines.extend(credibility.iter().cloned());
        }
        lines
    }

    /// TOR-05-7Bqk6Wh / TOR-07-6iiNBJ9: the full report text — case, run, cut plane, field
    /// summary and point readout, then the attached credibility record. A solver that cannot
    /// be read is written as unknown with its reason, as the preview shows it; exporting such
    /// a case is refused (`export_report_to`).
    pub fn report_text(&self) -> String {
        let solver = match &self.solver {
            Ok(solver) => solver.clone(),
            Err(problem) => ui_text::tr!("post_processing.solver_unknown", problem = problem),
        };
        let mut text = report::generate_report_text(&self.report_content_with_solver(solver));
        // NUM-17: the non-physical value check goes in the report as it is on screen.
        if let Some(check) = &self.nonphysical {
            text = report::append_credibility_section(&text, &check.lines());
        }
        match &self.attached_credibility {
            Some(lines) => report::append_credibility_section(&text, lines),
            None => text,
        }
    }

    /// F16 (full-app test): the report's forces, as the Force Breakdown shows them: the total
    /// force and moment (pressure + viscous) with their units and moment centre, the total along
    /// the case's drag and lift axes when it has them, and the last force coefficients the run
    /// wrote (`forceCoeffs1`). Empty when the case has neither.
    pub fn report_force_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(ForceBreakdownState::Ready(b)) = &self.forces {
            if let Some(total) = b.rows.iter().find(|r| r.patch == "Total") {
                lines.push(b.units.note());
                lines.push(moment_centre_caption(b.moment_centre));
                let [x, y, z] = format_vector_significant(total.force.total());
                lines.push(ui_text::tr!(
                    "post_processing.report_total_force",
                    x = x,
                    y = y,
                    z = z,
                    unit = b.units.force_unit()
                ));
                let [x, y, z] = format_vector_significant(total.moment.total());
                lines.push(ui_text::tr!(
                    "post_processing.report_total_moment",
                    x = x,
                    y = y,
                    z = z,
                    unit = b.units.moment_unit()
                ));
                if let Some(axes) = b.axes {
                    let c = axes.components(total);
                    lines.push(ui_text::tr!(
                        "post_processing.report_along_axes",
                        drag = format_significant(c.drag),
                        lift = format_significant(c.lift),
                        moment = format_significant(c.pitching_moment),
                        force_unit = b.units.force_unit(),
                        moment_unit = b.units.moment_unit()
                    ));
                }
            }
        }
        let last = run_control::force_coeffs::find_force_coeffs_file(&self.case_dir)
            .and_then(|f| run_control::force_coeffs::read_force_coeffs_samples(&f))
            .and_then(|s| s.last().copied());
        if let Some(c) = last {
            lines.push(ui_text::tr!(
                "post_processing.report_coefficients",
                time = format_significant(c.time),
                cd = format_significant(c.cd),
                cl = format_significant(c.cl),
                cm = format_significant(c.cm)
            ));
        }
        lines
    }

    /// TOR-05-7Bqk6Wh: writes the report to `path`. The outcome is shown on screen (a success
    /// line, or a banner naming the problem and the next action) and logged without the path.
    pub fn export_report_to(&mut self, path: &Path) -> Result<(), ErrorBanner> {
        let result = self.report_content().and_then(|_| {
            // MIL-03: the export carries the identity of the configuration that made it.
            let identity =
                crate::config_identity(&self.case_dir, self.chosen_installation.as_ref());
            let mut text = self.report_text();
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push('\n');
            // F16: the forces and coefficients, before the setup and convergence sections.
            let forces = self.report_force_lines();
            if !forces.is_empty() {
                text.push_str(ui_text::tr!("post_processing.report_forces_heading"));
                text.push('\n');
                for line in forces {
                    text.push_str("  ");
                    text.push_str(&line);
                    text.push('\n');
                }
                text.push('\n');
            }
            // PST-14: setup, mesh statistics, convergence history and history state.
            text.push_str(&self.report_sections);
            for line in identity.lines() {
                text.push_str(&line);
                text.push('\n');
            }
            // MIL-07: the project's handling marking at the top (and the CUI banner at the end).
            let text = self.marking.mark_text(&text, "");
            let pdf = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
            let written = if pdf {
                // PST-14: the report as a PDF.
                let title =
                    ui_text::tr!("post_processing.orion_report", case_name = self.case_name);
                std::fs::write(
                    path,
                    post_processing::pdf::report_pdf(&title, &text, &self.report_charts),
                )
            } else {
                report::write_report(path, &text)
            };
            written.map_err(|e| {
                tracing::error!("post-processing: report could not be written: {e}");
                ErrorBanner::new(
                    ui_text::tr!("post_processing.could_not_write_the_report", e = e),
                    ui_text::tr!("post_processing.choose_a_folder_you_can_write"),
                    ui_text::tr!("post_processing.dismiss"),
                )
            })
        });
        match &result {
            Ok(()) => {
                tracing::info!("post-processing: report written");
                self.report_banner = None;
                let name = path.file_name().map_or_else(
                    || ui_text::tr!("post_processing.the_report").to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                self.report_status = Some(ui_text::tr!(
                    "post_processing.report_written_to_in_the_folder",
                    name = name
                ));
            }
            Err(banner) => {
                self.report_status = None;
                self.report_banner = Some(banner.clone());
            }
        }
        result
    }

    /// TOR-05-qfryvEN: a cell-based derived field's per-cell values, in cell order, as the
    /// background loader computed them — or the message naming why it is unavailable.
    pub fn derived_cell_values(&self, field: DerivedField) -> Result<&[f64], String> {
        if self.derived.is_none() {
            return Err(ui_text::tr!("post_processing.no_case_is_loaded").to_string());
        }
        let Some(cell_field) = field.cell_field() else {
            return Err(ui_text::tr!(
                "post_processing.is_a_wall_face_field",
                label = field.label()
            ));
        };
        match self.cell_values.get(&cell_field) {
            Some(values) => values.as_deref().map_err(Clone::clone),
            None if self.cell_cancelled_field == Some(cell_field) => {
                Err(ui_text::tr!("post_processing.was_not_computed_you_cancelled_it").to_string())
            }
            None => Err(
                ui_text::tr!("post_processing.is_being_computed_the_readout_appears").to_string(),
            ),
        }
    }

    /// PST-16: forgets every computed cell field and stops the one being computed (a new case
    /// or time was loaded).
    fn drop_cell_fields(&mut self) {
        self.cancel_cell_field();
        self.cell_cancelled_field = None;
        self.cell_values.clear();
    }

    /// PST-16: stops the cell field being computed; nothing of it is kept.
    fn cancel_cell_field(&mut self) {
        if let Some(job) = self.cell_job.take() {
            job.cancel.store(true, Ordering::SeqCst);
            self.cell_cancelled_field = Some(job.field);
        }
    }

    /// PST-16: starts the background computation of the selected per-cell field when it is not
    /// computed yet (nothing runs for the wall-based fields, or one already running).
    fn ensure_selected_cell_field(&mut self) {
        let Some(field) = self.selected_field.cell_field() else {
            return;
        };
        if self.cell_values.contains_key(&field)
            || self.cell_job.is_some()
            || self.cell_cancelled_field == Some(field)
        {
            return;
        }
        let (Some(mesh), Some(fields)) = (&self.poly_mesh, &self.fields) else {
            return;
        };
        let (mesh, fields, gas) = (Arc::clone(mesh), Arc::clone(fields), self.gas.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        let thread_cancel = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("post-processing-cell-field".to_string())
            .spawn(move || {
                let _ = tx.send(derived_fields::compute_cell_field(
                    &mesh,
                    &fields,
                    gas,
                    field,
                    &thread_cancel,
                ));
            });
        match spawned {
            Ok(_) => {
                self.cell_job = Some(CellFieldJob {
                    field,
                    rx,
                    cancel,
                    started_at: Instant::now(),
                });
            }
            Err(e) => {
                tracing::error!("post-processing: could not start the derived-field thread: {e}");
                self.cell_values.insert(
                    field,
                    Err(ui_text::tr!(
                        "post_processing.unavailable_the_system_refused_a_new",
                        e = e
                    )),
                );
            }
        }
    }

    /// PST-16: called every frame: stores a finished cell field and, when the user has since
    /// selected another, starts that one.
    fn poll_cell_field(&mut self) {
        let Some(job) = &self.cell_job else {
            return;
        };
        let outcome = match job.rx.try_recv() {
            Ok(outcome) => outcome,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(ui_text::tr!(
                "post_processing.unavailable_the_computation_stopped",
                field = cell_field_label(job.field)
            )),
        };
        let field = job.field;
        self.cell_job = None;
        self.cell_values.insert(field, outcome);
        self.ensure_selected_cell_field();
        self.refresh_view();
    }

    /// Tests: selects `field` as the user would and blocks until its computation is stored.
    #[cfg(test)]
    pub(crate) fn select_and_wait(&mut self, field: DerivedField) {
        self.selected_field = field;
        self.ensure_selected_cell_field();
        self.wait_for_cell_field();
    }

    /// Tests: blocks until a field being computed is stored. Its progress lines are taller than
    /// the result's, so a click aimed while it runs can miss what moves up under it.
    #[cfg(test)]
    pub(crate) fn wait_for_cell_field(&mut self) {
        while self.cell_job.is_some() {
            std::thread::sleep(Duration::from_millis(5));
            self.poll_cell_field();
        }
    }

    /// TOR-05-qfryvEN: the wall-based derived fields' per-wall-face samples (every wall
    /// patch's faces, patches in name order), as the background loader computed them.
    pub fn derived_wall_samples(&self) -> Result<&[WallFaceSample], String> {
        let derived = self
            .derived
            .as_ref()
            .ok_or_else(|| ui_text::tr!("post_processing.no_case_is_loaded").to_string())?;
        derived.wall.as_deref().map_err(Clone::clone)
    }

    /// TOR-05-qfryvEN: one wall-based field's value per wall face, in `derived_wall_samples`
    /// order.
    pub fn derived_wall_face_values(&self, field: DerivedField) -> Result<Vec<f64>, String> {
        if !field.is_wall_based() {
            return Err(ui_text::tr!(
                "post_processing.is_a_cell_field",
                label = field.label()
            ));
        }
        Ok(self
            .derived_wall_samples()?
            .iter()
            .map(|s| match field {
                DerivedField::WallShearStress => s.tau_w,
                _ => s.y_plus,
            })
            .collect())
    }

    /// TOR-05-qfryvEN: the field selector's readout — the selected field at the cell nearest
    /// the picked point (cell-based fields) or at the wall face nearest it (wall-based
    /// fields), with its units and which cell/face it is. Without a pick it says how to make
    /// one; an unavailable field shows its named reason and next action, never a gap.
    pub fn selected_field_value_text(&self) -> Option<String> {
        self.derived.as_ref()?;
        let field = self.selected_field;
        let label = field.label();
        let with_field_unit = |v: f64| with_unit(format_significant(v), field.unit());
        if field.is_wall_based() {
            let samples = match self.derived_wall_samples() {
                Ok(samples) => samples,
                Err(reason) => return Some(format!("{label} {reason}")),
            };
            let Some(point) = self.picked_point else {
                return Some(ui_text::tr!(
                    "post_processing.add_cut_plane_then_click_a",
                    label = label
                ));
            };
            let Some(sample) = samples.iter().min_by(|a, b| {
                distance_sq(a.centre, point).total_cmp(&distance_sq(b.centre, point))
            }) else {
                return Some(ui_text::tr!(
                    "post_processing.unavailable_the_case_has_no_wall",
                    label = label
                ));
            };
            let value = match field {
                DerivedField::WallShearStress => sample.tau_w,
                _ => sample.y_plus,
            };
            return Some(ui_text::tr!(
                "post_processing.at_wall_face_of_patch_centre",
                label = label,
                value = with_field_unit(value),
                index_in_patch = sample.index_in_patch,
                patch = sample.patch,
                centre = format_vector(sample.centre)
            ));
        }
        let values = match self.derived_cell_values(field) {
            Ok(values) => values,
            Err(reason) => return Some(format!("{label} {reason}")),
        };
        let Some(point) = self.picked_point else {
            return Some(ui_text::tr!(
                "post_processing.add_cut_plane_then_click_a_2",
                label = label
            ));
        };
        let poly_mesh = self.poly_mesh.as_ref()?;
        let cell = cut_plane::nearest_cell(point, &poly_mesh.cell_centers)?;
        let value = *values.get(cell)?;
        Some(ui_text::tr!(
            "post_processing.in_cell_the_cell_nearest_the",
            label = label,
            value = with_field_unit(value),
            cell = cell
        ))
    }

    /// Every wall-patch name this case declares (`type wall;` in `constant/polyMesh/boundary`).
    pub fn wall_patch_names(&self) -> Vec<String> {
        self.poly_mesh
            .as_ref()
            .map(|m| m.wall_faces.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// TOR-05-vVxfHwY: the Force Breakdown as the background loader read it — `None` only
    /// when no case is loaded.
    pub fn force_breakdown(&self) -> Option<&ForceBreakdownState> {
        self.forces.as_ref()
    }
}

fn cell_field_label(field: CellField) -> &'static str {
    match field {
        CellField::Mach => DerivedField::Mach.label(),
        CellField::TotalPressure => DerivedField::TotalPressure.label(),
        CellField::Vorticity => DerivedField::Vorticity.label(),
        CellField::QCriterion => DerivedField::QCriterion.label(),
    }
}

impl PostProcessing {
    /// F10: the loaded mesh has walls inside the domain (`enclosed_wall_faces`), cached per mesh.
    fn body_inside(&mut self) -> bool {
        let Some(mesh) = &self.poly_mesh else {
            return false;
        };
        let key = Arc::as_ptr(mesh) as usize;
        match self.body_inside_cache {
            Some((k, inside)) if k == key => inside,
            _ => {
                let inside = enclosed_wall_faces(mesh).is_some();
                self.body_inside_cache = Some((key, inside));
                inside
            }
        }
    }
}

/// F10 (full-app test): which boundary faces belong to a wall patch, when the walls all lie
/// inside the domain (a body in a far-field box), so the outer boundary would hide them behind
/// one flat colour. `None` for a case whose walls reach the domain's edge (a channel, a step),
/// where every boundary face is drawn.
pub fn enclosed_wall_faces(mesh: &PolyMesh) -> Option<Vec<bool>> {
    let walls: Vec<&post_processing::poly_mesh::PatchFaces> = mesh
        .patches
        .iter()
        .filter(|p| p.patch_type == "wall" && p.count > 0)
        .collect();
    if walls.is_empty() {
        return None;
    }
    let bounds = |points: &mut dyn Iterator<Item = [f64; 3]>| {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in points {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        (lo, hi)
    };
    let (lo, hi) = bounds(&mut mesh.points.iter().copied());
    let mut keep = vec![false; mesh.boundary_faces.len()];
    let mut wall_points = Vec::new();
    for patch in &walls {
        for i in patch.first..(patch.first + patch.count).min(keep.len()) {
            keep[i] = true;
            for &v in &mesh.boundary_faces[i].vertices {
                if let Some(p) = mesh.points.get(v) {
                    wall_points.push(*p);
                }
            }
        }
    }
    let (wlo, whi) = bounds(&mut wall_points.into_iter());
    // The walls are a body inside the domain when, in some direction, they reach neither of
    // the domain's sides. A direction where they reach both sides is the span of a 2D case (or
    // a body between two walls) and says nothing; reaching one side is allowed once (a half
    // model on its symmetry plane). Internal flow has walls across the whole domain.
    let mut one_side = 0;
    let mut free_direction = false;
    for i in 0..3 {
        let margin = (hi[i] - lo[i]) * 1e-3;
        let low = wlo[i] <= lo[i] + margin;
        let high = whi[i] >= hi[i] - margin;
        match (low, high) {
            (false, false) => free_direction = true,
            (true, true) => {}
            _ => one_side += 1,
        }
    }
    (free_direction && one_side <= 1).then_some(keep)
}

fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

/// A value to 6 significant figures (relative rounding under 5e-6), trailing zeros trimmed —
/// scientific notation outside 1e-3..1e6 so small values keep their precision. Parses back
/// with `str::parse::<f64>`.
pub fn format_significant(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v == 0.0 {
            "0".to_string()
        } else {
            v.to_string()
        };
    }
    let exponent = v.abs().log10().floor() as i32;
    let trim = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (-3..6).contains(&exponent) {
        let decimals = (5 - exponent).max(0) as usize;
        let s = trim(&format!("{v:.decimals$}"));
        if s == "-0" {
            "0".to_string()
        } else {
            s
        }
    } else {
        let s = format!("{v:.5e}");
        match s.split_once('e') {
            Some((mantissa, exp)) => format!("{}e{exp}", trim(mantissa)),
            None => s,
        }
    }
}

fn format_vector_significant(v: [f64; 3]) -> [String; 3] {
    v.map(format_significant)
}

impl PostProcessing {
    /// TOR-05-QgkX7gX: the Empty state's exact text and link. Returns whether the link was
    /// clicked (the caller switches to Run & Monitor).
    pub fn render_empty_state(ui: &mut egui::Ui) -> bool {
        crate::widgets::shell::card(ui, None, |ui| {
            ui.label(EMPTY_TEXT);
            ui.add(crate::widgets::shell::primary_button(
                ui,
                GO_TO_RUN_LINK.get(),
            ))
            .on_hover_text(ui_text::tr!(
                "post_processing.open_run_monitor_to_start_the"
            ))
            .clicked()
        })
    }

    /// UX Baseline "Screen states" / "Progress feedback": the Loading state — its text and a
    /// spinner from the first frame, the elapsed time, and Cancel once the load has run 10 s.
    /// Returns whether Cancel was clicked.
    pub fn render_loading_state(&self, ui: &mut egui::Ui, now: Instant) -> bool {
        let elapsed = self.loading_elapsed(now).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(if self.is_reconstructing() {
                RECONSTRUCTING_TEXT
            } else {
                LOADING_TEXT
            });
        });
        ui.label(ui_text::tr!(
            "post_processing.elapsed_s",
            as_secs = elapsed.as_secs()
        ));
        elapsed >= CANCEL_AFTER && ui.button(CANCEL_LABEL).clicked()
    }

    /// Returns whether the error banner's action ("Retry") was clicked.
    pub fn render_error_state(&self, ui: &mut egui::Ui) -> bool {
        match &self.error {
            Some(banner) => banner.ui(ui).clicked(),
            None => false,
        }
    }

    /// PST-03: the vector fields on offer, in field order.
    pub fn vector_field_names(&self) -> Vec<String> {
        self.field_names()
            .into_iter()
            .filter(|n| self.is_vector_field(n))
            .collect()
    }

    /// PST-03: the vector field drawn: the chosen one, else `U`, else the first.
    pub fn effective_vector_field(&self) -> Option<String> {
        let names = self.vector_field_names();
        names
            .iter()
            .find(|n| **n == self.vector_field)
            .or_else(|| names.iter().find(|n| *n == "U"))
            .or_else(|| names.first())
            .cloned()
    }

    /// PST-03: the arrows (at most `DEFAULT_MAX_GLYPHS`) and the "Vectors: ..." line.
    fn vector_view(&self) -> (Vec<Glyph>, Option<String>) {
        let (true, Some(Ok(slice))) = (self.show_vectors, &self.slice) else {
            return (Vec::new(), None);
        };
        let Some(name) = self.effective_vector_field() else {
            return (
                Vec::new(),
                Some(ui_text::tr!("post_processing.vectors_no_vector_field_in_these").to_string()),
            );
        };
        let Some(values) = self
            .fields
            .as_ref()
            .and_then(|f| f.vector_values(&name, self.cell_count()))
        else {
            return (Vec::new(), None);
        };
        let max = slice
            .polygons
            .iter()
            .filter_map(|p| values.get(p.cell))
            .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            .fold(0.0_f64, f64::max);
        let glyphs = vector_glyphs(slice, &values, DEFAULT_MAX_GLYPHS);
        let line = ui_text::tr!(
            "post_processing.vectors_arrows_max",
            name = name,
            glyphs = glyphs.len(),
            display_name = self.display_name(&name),
            unit_of = with_unit(format_number(max), &self.unit_of(&name))
        );
        (glyphs, Some(line))
    }

    /// PST-03: the "Show vectors" checkbox and the "Vector field" selector.
    pub fn render_vector_inputs(&mut self, ui: &mut egui::Ui) {
        let mut changed = ui
            .checkbox(&mut self.show_vectors, SHOW_VECTORS_LABEL)
            .on_hover_text(ui_text::tr!(
                "post_processing.draw_arrows_that_show_flow_direction"
            ))
            .changed();
        let names = self.vector_field_names();
        if self.show_vectors && !names.is_empty() {
            let current = self.effective_vector_field().unwrap_or_default();
            let mut chosen = current.clone();
            egui::ComboBox::from_label(VECTOR_FIELD_LABEL)
                .selected_text(current.clone())
                .show_ui(ui, |ui| {
                    for name in &names {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut chosen,
                            name.clone(),
                            name,
                        )
                        .on_hover_text(ui_text::tr!(
                            "post_processing.draw_arrows_from_the_field",
                            name = name
                        ));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "post_processing.choose_the_field_drawn_as_arrows"
                ));
            if chosen != current {
                self.vector_field = chosen;
                changed = true;
            }
        }
        if changed {
            self.refresh_view();
        }
    }

    /// PST-03: the contour segments last computed for the view.
    pub fn view_contour_segments(&self) -> &[ContourSegment] {
        &self.view.contour_segments
    }

    /// PST-03: the contour field drawn: the chosen one, else the colour field, else the first.
    pub fn effective_contour_field(&self) -> Option<String> {
        let names = self.field_names();
        names
            .iter()
            .find(|n| **n == self.contour_field)
            .or_else(|| names.iter().find(|n| **n == self.color_field))
            .or_else(|| names.first())
            .cloned()
    }

    /// PST-03: the typed level count, or what is wrong with it and how to fix it.
    pub fn contour_level_count(&self) -> Result<usize, String> {
        match self.contour_levels_text.trim().parse::<usize>() {
            Ok(n) if (1..=MAX_CONTOUR_LEVELS).contains(&n) => Ok(n),
            _ => Err(ui_text::tr!(
                "post_processing.levels_must_be_a_whole_number",
                MAX_CONTOUR_LEVELS = MAX_CONTOUR_LEVELS,
                DEFAULT_CONTOUR_LEVELS = DEFAULT_CONTOUR_LEVELS
            )),
        }
    }

    /// PST-03: the contour segments on the cut plane and the "Contours: ..." line. The levels
    /// are even, strictly inside the range of the slice's point values (cell values averaged
    /// onto the mesh points, then interpolated to the cut).
    fn contour_view(&self) -> (Vec<ContourSegment>, Option<String>) {
        let (true, Some(Ok(slice)), Some(mesh)) =
            (self.show_contours, &self.slice, &self.slice_mesh)
        else {
            return (Vec::new(), None);
        };
        let (Some(name), Ok(count)) = (self.effective_contour_field(), self.contour_level_count())
        else {
            return (Vec::new(), None);
        };
        let Some(cells) = self.cell_magnitudes(&name) else {
            return (Vec::new(), None);
        };
        let points = cell_to_point(mesh, &cells);
        let valued = match slice_point_values(mesh, slice.plane, &points) {
            Ok(v) => v,
            Err(e) => {
                return (
                    Vec::new(),
                    Some(ui_text::tr!("post_processing.contours", e = e)),
                )
            }
        };
        let Some((lo, hi)) = value_range(&valued) else {
            return (
                Vec::new(),
                Some(ui_text::tr!("post_processing.contours_the_cut_plane_crosses_no").to_string()),
            );
        };
        let levels = even_levels(lo, hi, count);
        let (Some(first), Some(last)) = (levels.first(), levels.last()) else {
            return (
                Vec::new(),
                Some(ui_text::tr!(
                    "post_processing.contours_is_constant_on_the_cut",
                    display_name = self.display_name(&name)
                )),
            );
        };
        let unit = self.unit_of(&name);
        let line = ui_text::tr!(
            "post_processing.contours_levels_from_to",
            display_name = self.display_name(&name),
            levels = levels.len(),
            format_number = format_number(*first),
            unit = with_unit(format_number(*last), &unit)
        );
        (contour_lines(&valued, &levels), Some(line))
    }

    /// PST-03: the "Show contours" checkbox, "Contour field" selector and "Levels" field.
    pub fn render_contour_inputs(&mut self, ui: &mut egui::Ui) {
        let mut changed = ui
            .checkbox(&mut self.show_contours, SHOW_CONTOURS_LABEL)
            .on_hover_text(ui_text::tr!("post_processing.draw_lines_of_equal_value_on"))
            .changed();
        if self.show_contours {
            let names = self.field_names();
            let current = self.effective_contour_field().unwrap_or_default();
            let mut chosen = current.clone();
            egui::ComboBox::from_label(CONTOUR_FIELD_LABEL)
                .selected_text(self.display_name(&current))
                .show_ui(ui, |ui| {
                    for name in &names {
                        let shown = self.display_name(name);
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut chosen,
                            name.clone(),
                            shown,
                        )
                        .on_hover_text(ui_text::tr!(
                            "post_processing.draw_contour_lines_of_the_field",
                            name = name
                        ));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "post_processing.choose_the_field_the_contour_lines"
                ));
            if chosen != current {
                self.contour_field = chosen;
                changed = true;
            }
            ui.horizontal(|ui| {
                let l = ui.label(CONTOUR_LEVELS_LABEL);
                let edit = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.contour_levels_text)
                            .id(contour_levels_field_id())
                            .desired_width(50.0),
                    )
                    .on_hover_text(ui_text::tr!(
                        "post_processing.set_how_many_contour_lines_to"
                    ));
                changed |= edit.changed();
                edit.labelled_by(l.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "post.contour_levels");
                if let Err(e) = self.contour_level_count() {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
        }
        if changed {
            self.refresh_view();
        }
    }

    /// PST-03: the iso-surface's field: the chosen one if it exists, else the colour field.
    pub fn effective_iso_field(&self) -> Option<String> {
        let names = self.field_names();
        names
            .iter()
            .find(|n| **n == self.iso_field)
            .or_else(|| names.iter().find(|n| **n == self.color_field))
            .or_else(|| names.first())
            .cloned()
    }

    /// PST-03: the typed iso value (`None`: use the middle of the range), or what is wrong with
    /// the text and how to fix it.
    pub fn iso_level_input(&self) -> Result<Option<f64>, String> {
        let text = self.iso_level_text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        text.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(Some)
            .ok_or_else(|| ui_text::tr!("post_processing.iso_value_must_be_a_number").to_string())
    }

    /// PST-03: (re)computes the iso-surface when its field, level, time or mesh changed.
    /// MON-19: iso-surfaces, also in the live view.
    fn recompute_iso(&mut self) {
        if !self.show_iso_surface || self.low_quality {
            if self.iso.is_some() || self.iso_key.is_some() {
                self.iso = None;
                self.iso_key = None;
                self.iso_range = None;
                self.mesh_dirty = true;
            }
            return;
        }
        let (Some(name), Ok(level)) = (self.effective_iso_field(), self.iso_level_input()) else {
            if self.iso.take().is_some() {
                self.mesh_dirty = true;
            }
            self.iso_key = None;
            self.iso_range = None;
            return;
        };
        let key = (
            name.clone(),
            level.map(f64::to_bits),
            self.time_name.clone(),
            self.cell_count(),
        );
        if self.iso_key.as_ref() == Some(&key) {
            return;
        }
        self.iso_key = Some(key);
        self.mesh_dirty = true;
        self.iso_range = None;
        self.iso = Some(self.make_iso(&name, level));
    }

    fn make_iso(&mut self, name: &str, level: Option<f64>) -> Result<IsoSurface, String> {
        let shown = self.display_name(name);
        let cells = self.cell_magnitudes(name).ok_or_else(|| {
            ui_text::tr!(
                "post_processing.iso_surface_is_not_available_at",
                shown = shown
            )
        })?;
        if self.slice_mesh.is_none() {
            let mesh = ExportMesh::load(&self.case_dir)
                .map_err(|e| ui_text::tr!("post_processing.the_iso_surface_could_not_be", e = e))?;
            self.slice_mesh = Some(mesh);
        }
        let mesh = self.slice_mesh.as_ref().ok_or_else(String::new)?;
        let points = cell_to_point(mesh, &cells);
        let (lo, hi) = points
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(None, |r: Option<(f64, f64)>, v| {
                Some(r.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))))
            })
            .ok_or_else(|| {
                ui_text::tr!(
                    "post_processing.iso_surface_has_no_values_on",
                    shown = shown
                )
            })?;
        self.iso_range = Some((lo, hi));
        let level = level.unwrap_or((lo + hi) / 2.0);
        let surface = iso_surface(mesh, &points, level)?;
        if surface.triangles.is_empty() {
            return Err(ui_text::tr!(
                "post_processing.iso_surface_is_outside_s_range",
                unit_of = with_unit(format_number(level), &self.unit_of(name)),
                shown = shown,
                lo = format_number(lo),
                unit_of2 = with_unit(format_number(hi), &self.unit_of(name))
            ));
        }
        Ok(surface)
    }

    /// PST-03: "Iso-surface: p = X Pa, area A m², N triangles", or why there is none.
    fn iso_line(&self) -> Option<String> {
        match self.iso.as_ref()? {
            Err(e) => Some(e.clone()),
            Ok(iso) => {
                let name = self.effective_iso_field()?;
                Some(ui_text::tr!(
                    "post_processing.iso_surface_area_m_triangles",
                    display_name = self.display_name(&name),
                    unit_of = with_unit(format_number(iso.level), &self.unit_of(&name)),
                    area = format_number(iso.area()),
                    triangles = iso.triangles.len()
                ))
            }
        }
    }

    /// PST-03: the "Show iso-surface" checkbox, "Iso-surface field" selector and "Iso value"
    /// field, with the field's range as a hint and an inline message when the value is not a
    /// number.
    pub fn render_iso_inputs(&mut self, ui: &mut egui::Ui) {
        let mut changed = ui
            .checkbox(&mut self.show_iso_surface, SHOW_ISO_SURFACE_LABEL)
            .on_hover_text(ui_text::tr!(
                "post_processing.draw_the_surface_where_a_field"
            ))
            .changed();
        if self.show_iso_surface {
            let names = self.field_names();
            let current = self.effective_iso_field().unwrap_or_default();
            let mut chosen = current.clone();
            egui::ComboBox::from_label(ISO_FIELD_LABEL)
                .selected_text(self.display_name(&current))
                .show_ui(ui, |ui| {
                    for name in &names {
                        let shown = self.display_name(name);
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut chosen,
                            name.clone(),
                            shown,
                        )
                        .on_hover_text(ui_text::tr!(
                            "post_processing.draw_the_iso_surface_of_the",
                            name = name
                        ));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!("post_processing.choose_the_field_for_the_iso"));
            if chosen != current {
                self.iso_field = chosen;
                changed = true;
            }
            ui.horizontal(|ui| {
                let l = ui.label(ISO_VALUE_LABEL);
                let edit = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.iso_level_text)
                            .id(iso_level_field_id())
                            .desired_width(90.0),
                    )
                    .on_hover_text(ui_text::tr!("post_processing.set_the_value_the_surface_is"));
                changed |= edit.changed();
                edit.labelled_by(l.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "post.iso_value");
                if let Err(e) = self.iso_level_input() {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                } else if let Some((lo, hi)) = self.iso_range {
                    let unit = self
                        .effective_iso_field()
                        .map(|n| self.unit_of(&n))
                        .unwrap_or_default();
                    ui.label(ui_text::tr!(
                        "post_processing.range_to",
                        lo = format_number(lo),
                        unit = with_unit(format_number(hi), &unit)
                    ));
                }
            });
        }
        if changed {
            self.refresh_view();
        }
    }

    /// PST-03: the streamline field: the chosen vector field, else `U`, else the first.
    pub fn effective_streamline_field(&self) -> Option<String> {
        let names = self.vector_field_names();
        names
            .iter()
            .find(|n| **n == self.streamline_field)
            .or_else(|| names.iter().find(|n| *n == "U"))
            .or_else(|| names.first())
            .cloned()
    }

    /// PST-03: the typed seed line and count, or the first problem and how to fix it.
    pub fn seed_input(&self) -> Result<SeedInput, String> {
        let start = parse_seed_point(
            &self.seed_start_text,
            ui_text::tr!("post_processing.seed_start"),
        )?;
        let end = parse_seed_point(
            &self.seed_end_text,
            ui_text::tr!("post_processing.seed_end"),
        )?;
        let count = self
            .seed_count_text
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=MAX_SEED_COUNT).contains(n))
            .ok_or_else(|| {
                ui_text::tr!(
                    "post_processing.seed_count_must_be_a_whole",
                    MAX_SEED_COUNT = MAX_SEED_COUNT,
                    DEFAULT_SEED_COUNT = DEFAULT_SEED_COUNT
                )
            })?;
        Ok((start, end, count))
    }

    /// PST-03: the default seed line: 1 % inside the mesh's bounding box, across z at the
    /// middle of y, 5 % of the x extent in from the minimum-x face (the inflow side of a
    /// typical external-aerodynamics case). A thin z extent (a 2D case, under a tenth of the y
    /// extent) goes across y at the middle of z instead.
    fn default_seed_line(&self) -> Option<([f64; 3], [f64; 3])> {
        let (lo, hi) = self.mesh_bounds()?;
        let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        let x = lo[0] + 0.05 * d[0];
        Some(if d[2] <= 0.1 * d[1] {
            (
                [x, lo[1] + 0.01 * d[1], lo[2] + 0.5 * d[2]],
                [x, hi[1] - 0.01 * d[1], lo[2] + 0.5 * d[2]],
            )
        } else {
            (
                [x, lo[1] + 0.5 * d[1], lo[2] + 0.01 * d[2]],
                [x, lo[1] + 0.5 * d[1], hi[2] - 0.01 * d[2]],
            )
        })
    }

    /// PST-03: (re)computes the streamlines when their field, seeds, time or mesh changed.
    /// MON-19: streamlines, also in the live view.
    fn recompute_streamlines(&mut self) {
        if !self.show_streamlines || self.low_quality {
            if self.streamlines.is_some() || self.streamline_key.is_some() {
                self.streamlines = None;
                self.streamline_key = None;
                self.mesh_dirty = true;
            }
            return;
        }
        let (Some(name), Ok(_)) = (self.effective_streamline_field(), self.seed_input()) else {
            let had = self.streamlines.take().is_some();
            self.mesh_dirty |= had;
            self.streamline_key = None;
            if self.effective_streamline_field().is_none() {
                self.streamlines = Some(Err(ui_text::tr!(
                    "post_processing.streamlines_no_vector_field_is_available"
                )
                .to_string()));
            }
            return;
        };
        let key = (
            name.clone(),
            self.seed_start_text.trim().to_string(),
            self.seed_end_text.trim().to_string(),
            self.seed_count_text.trim().to_string(),
            self.time_name.clone(),
            self.cell_count(),
        );
        if self.streamline_key.as_ref() == Some(&key) {
            return;
        }
        self.streamline_key = Some(key);
        self.mesh_dirty = true;
        self.streamlines = Some(self.make_streamlines(&name));
    }

    fn make_streamlines(&mut self, name: &str) -> Result<StreamlineSet, String> {
        let (start, end, count) = self.seed_input()?;
        let shown = self.display_name(name);
        let vectors = self
            .fields
            .as_ref()
            .and_then(|f| f.vector_values(name, self.cell_count()))
            .ok_or_else(|| {
                ui_text::tr!(
                    "post_processing.streamlines_is_not_available_at_this",
                    shown = shown
                )
            })?;
        if self.slice_mesh.is_none() {
            let mesh = ExportMesh::load(&self.case_dir).map_err(|e| {
                ui_text::tr!("post_processing.the_streamlines_could_not_be_made", e = e)
            })?;
            self.slice_mesh = Some(mesh);
        }
        let (default_start, default_end) = self.default_seed_line().ok_or_else(|| {
            ui_text::tr!("post_processing.streamlines_the_mesh_has_no_extent").to_string()
        })?;
        let seeds = seed_line(
            start.unwrap_or(default_start),
            end.unwrap_or(default_end),
            count,
        );
        let mesh = self.slice_mesh.as_ref().ok_or_else(String::new)?;
        let field = StreamlineField::new(mesh, &vectors)?;
        let lines: Vec<Streamline> = seeds
            .iter()
            .map(|&s| field.line_from(s, &StreamlineOptions::default()))
            .collect();
        let inside = lines.iter().filter(|l| !l.points.is_empty()).count();
        if inside == 0 {
            return Err(ui_text::tr!(
                "post_processing.streamlines_none_of_the_seeds_is",
                seeds = seeds.len()
            ));
        }
        let length = lines.iter().map(Streamline::length).sum();
        let speeds = lines.iter().flat_map(|l| l.speeds.iter().copied());
        let speed = speeds.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
        Ok(StreamlineSet {
            lines,
            seeds: seeds.len(),
            inside,
            length,
            speed,
            radius: 0.15 * field.mean_cell_length(),
        })
    }

    /// PST-03: "Streamlines: N of M seeds inside the mesh, total length L m, speed a to b m/s",
    /// or why there are none.
    fn streamlines_line(&self) -> Option<String> {
        match self.streamlines.as_ref()? {
            Err(e) => Some(e.clone()),
            Ok(set) => {
                let name = self.effective_streamline_field()?;
                Some(ui_text::tr!(
                    "post_processing.streamlines_of_seeds_inside_the_mesh",
                    inside = set.inside,
                    seeds = set.seeds,
                    length = format_number(set.length),
                    speed = format_number(set.speed.0),
                    unit_of = with_unit(format_number(set.speed.1), &self.unit_of(&name))
                ))
            }
        }
    }

    /// PST-03: the "Show streamlines" checkbox, "Streamline field" selector, and the seed line
    /// fields, each with its own label and an inline message when its text is not valid.
    pub fn render_streamline_inputs(&mut self, ui: &mut egui::Ui) {
        let mut changed = ui
            .checkbox(&mut self.show_streamlines, SHOW_STREAMLINES_LABEL)
            .on_hover_text(ui_text::tr!(
                "post_processing.draw_the_paths_the_flow_follows"
            ))
            .changed();
        if self.show_streamlines {
            let names = self.vector_field_names();
            let current = self.effective_streamline_field().unwrap_or_default();
            let mut chosen = current.clone();
            egui::ComboBox::from_label(STREAMLINE_FIELD_LABEL)
                .selected_text(self.display_name(&current))
                .show_ui(ui, |ui| {
                    for name in &names {
                        let shown = self.display_name(name);
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut chosen,
                            name.clone(),
                            shown,
                        )
                        .on_hover_text(ui_text::tr!(
                            "post_processing.trace_streamlines_of_the_field",
                            name = name
                        ));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "post_processing.choose_the_velocity_field_to_trace"
                ));
            if chosen != current {
                self.streamline_field = chosen;
                changed = true;
            }
            let defaults = self.default_seed_line();
            let hint = |p: Option<[f64; 3]>| {
                p.map(|p| p.map(format_number).join(" "))
                    .unwrap_or_default()
            };
            let rows = [
                (
                    SEED_START_LABEL,
                    seed_start_field_id(),
                    hint(defaults.map(|d| d.0)),
                    ui_text::tr!("post_processing.seed_start"),
                ),
                (
                    SEED_END_LABEL,
                    seed_end_field_id(),
                    hint(defaults.map(|d| d.1)),
                    ui_text::tr!("post_processing.seed_end"),
                ),
            ];
            for (i, (label, id, hint, what)) in rows.into_iter().enumerate() {
                ui.horizontal(|ui| {
                    let l = ui.label(label);
                    let text = if i == 0 {
                        &mut self.seed_start_text
                    } else {
                        &mut self.seed_end_text
                    };
                    let edit = ui
                        .add(
                            egui::TextEdit::singleline(text)
                                .id(id)
                                .hint_text(hint)
                                .desired_width(180.0),
                        )
                        .on_hover_text(ui_text::tr!("post_processing.set_an_end_of_the_line"));
                    changed |= edit.changed();
                    edit.labelled_by(l.id);
                    if let Err(e) = parse_seed_point(
                        if i == 0 {
                            &self.seed_start_text
                        } else {
                            &self.seed_end_text
                        },
                        what,
                    ) {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                });
            }
            ui.horizontal(|ui| {
                let l = ui.label(SEED_COUNT_LABEL);
                let edit = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.seed_count_text)
                            .id(seed_count_field_id())
                            .desired_width(50.0),
                    )
                    .on_hover_text(ui_text::tr!(
                        "post_processing.set_how_many_streamlines_start_on"
                    ));
                changed |= edit.changed();
                edit.labelled_by(l.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "post.seeds");
                let bad = self
                    .seed_count_text
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=MAX_SEED_COUNT).contains(n))
                    .is_none();
                if bad {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        ui_text::tr!(
                            "post_processing.seed_count_must_be_a_whole",
                            MAX_SEED_COUNT = MAX_SEED_COUNT,
                            DEFAULT_SEED_COUNT = DEFAULT_SEED_COUNT
                        ),
                    );
                }
            });
        }
        if changed {
            self.refresh_view();
        }
    }

    /// PST-03: draws the contour segments, over a dark halo.
    fn draw_contour_lines(
        &self,
        painter: &egui::Painter,
        to_screen: &dyn Fn([f64; 3]) -> Option<egui::Pos2>,
        tokens: &theme::Tokens,
    ) {
        let halo = egui::Stroke::new(3.5_f32, theme::color32(tokens.viewport_bg));
        let stroke = egui::Stroke::new(1.5_f32, theme::color32(tokens.contour_line));
        let screen: Vec<[egui::Pos2; 2]> = self
            .view
            .contour_segments
            .iter()
            .filter_map(|s| Some([to_screen(s.a)?, to_screen(s.b)?]))
            .collect();
        for s in [halo, stroke] {
            for seg in &screen {
                painter.line_segment(*seg, s);
            }
        }
    }

    /// PST-03: draws the arrows, the longest being a twentieth of the mesh's diagonal.
    /// MON-19: vector arrows, also in the live view.
    fn draw_vector_arrows(
        &self,
        painter: &egui::Painter,
        to_screen: &dyn Fn([f64; 3]) -> Option<egui::Pos2>,
        tokens: &theme::Tokens,
    ) {
        let (Some((lo, hi)), true) = (self.mesh_bounds(), !self.view.glyphs.is_empty()) else {
            return;
        };
        let diagonal = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt();
        let longest = self
            .view
            .glyphs
            .iter()
            .map(|g| g.in_plane.iter().map(|c| c * c).sum::<f64>().sqrt())
            .fold(0.0_f64, f64::max);
        if diagonal <= 0.0 || longest <= 0.0 {
            return;
        }
        let scale = diagonal / 20.0 / longest;
        let halo = egui::Stroke::new(4.0_f32, theme::color32(tokens.viewport_bg));
        let stroke = egui::Stroke::new(1.5_f32, theme::color32(tokens.vector_arrow));
        for g in &self.view.glyphs {
            let tip_world = [
                g.base[0] + g.in_plane[0] * scale,
                g.base[1] + g.in_plane[1] * scale,
                g.base[2] + g.in_plane[2] * scale,
            ];
            let (Some(a), Some(b)) = (to_screen(g.base), to_screen(tip_world)) else {
                continue;
            };
            let dir = b - a;
            let len = dir.length();
            if len < 1.0 {
                continue;
            }
            let dir = dir / len;
            let head = (len * 0.3).clamp(3.0, 8.0);
            let normal = egui::vec2(-dir.y, dir.x);
            let (left, right) = (
                b - dir * head + normal * head * 0.5,
                b - dir * head - normal * head * 0.5,
            );
            for s in [halo, stroke] {
                painter.line_segment([a, b], s);
                painter.line_segment([b, left], s);
                painter.line_segment([b, right], s);
            }
        }
    }

    /// TOR-05-z7SkUGs: draws the cut plane (its in-mesh rectangle, projected through the
    /// viewport's own camera) and the picked-point marker over the viewport, in theme tokens.
    pub fn draw_viewport_overlay(&self, ui: &egui::Ui, viewport: &MeshViewport, rect: egui::Rect) {
        let tokens = theme::tokens_for(ui.visuals());
        let painter = ui.painter_at(rect);
        let to_screen =
            |p: [f64; 3]| viewport.world_to_screen([p[0] as f32, p[1] as f32, p[2] as f32], rect);
        if let (Some(plane), Some(bounds)) = (self.cut_plane, self.mesh_bounds()) {
            let corners: Option<Vec<egui::Pos2>> = cut_plane::plane_corners(plane, bounds)
                .into_iter()
                .map(to_screen)
                .collect();
            if let Some(corners) = corners.filter(|c| c.len() >= 3) {
                let (r, g, b) = tokens.cut_plane;
                painter.add(egui::Shape::convex_polygon(
                    corners,
                    egui::Color32::from_rgba_unmultiplied(r, g, b, 48),
                    egui::Stroke::new(2.0_f32, theme::color32(tokens.cut_plane)),
                ));
            }
        }
        self.draw_contour_lines(&painter, &to_screen, &tokens);
        self.draw_vector_arrows(&painter, &to_screen, &tokens);
        if self.show_nonphysical_cells {
            let flag = ui.visuals().error_fg_color;
            for pos in self
                .flagged_cell_centres()
                .into_iter()
                .filter_map(to_screen)
            {
                painter.circle(
                    pos,
                    3.5,
                    flag,
                    egui::Stroke::new(1.0_f32, theme::color32(tokens.viewport_bg)),
                );
            }
        }
        if let Some(pos) = self.picked_point.and_then(to_screen) {
            painter.circle(
                pos,
                5.0,
                theme::color32(tokens.pick_marker),
                egui::Stroke::new(2.0_f32, theme::color32(tokens.viewport_bg)),
            );
        }
    }

    /// The colour field selector and the colour range controls (UIX-37 section "Colour").
    fn render_colour_controls(&mut self, ui: &mut egui::Ui) {
        let mut color_field = self.color_field.clone();
        let selected_text = self
            .view
            .field_choices
            .iter()
            .find(|(n, _)| *n == color_field)
            .map(|(_, shown)| shown.clone())
            .unwrap_or_else(|| color_field.clone());
        egui::ComboBox::from_label(ui_text::tr!("post_processing.colour_by"))
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                for (name, shown) in &self.view.field_choices {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut color_field,
                        name.clone(),
                        shown,
                    )
                    .on_hover_text(ui_text::tr!(
                        "post_processing.colour_the_view_by_the_field",
                        name = name
                    ));
                }
            })
            .response
            .on_hover_text(ui_text::tr!(
                "post_processing.choose_the_field_that_colours_the"
            ));
        if color_field != self.color_field {
            self.color_field = color_field;
            self.mesh_dirty = true;
            self.refresh_view();
        }
        self.render_colour_range(ui);
        // F10: around a body, the outer boundary is left out unless asked for.
        if self.body_inside() {
            let mut show = self.show_outer_boundary;
            if ui
                .checkbox(
                    &mut show,
                    ui_text::tr!("post_processing.show_outer_boundary"),
                )
                .on_hover_text(ui_text::tr!("post_processing.show_outer_boundary_hover"))
                .changed()
            {
                self.show_outer_boundary = show;
                self.mesh_dirty = true;
                self.refresh_view();
            }
        }
        if let Some(note) = &self.view.unlisted_note {
            ui.add(egui::Label::new(egui::RichText::new(note).weak().small()).wrap());
        }
    }

    /// The field view proper: colour field and range, the viewport (boundary surface and cut
    /// plane, click to pick), colour bar, legend and the cut plane's inputs. Shared by the
    /// Post-Processing screen and the Run & Monitoring live field view (MON-13).
    pub fn render_field_view(
        &mut self,
        ui: &mut egui::Ui,
        viewport: &mut MeshViewport,
        render_state: Option<&egui_wgpu::RenderState>,
    ) {
        // UIX-37: the view controls are grouped in collapsible sections with a search box;
        // each option is listed in options.csv.
        let mut view = std::mem::take(&mut self.options_view);
        // On a wide window the view stands on the left with the tools in cards on its right; on a
        // narrow one everything stacks (the tools first, as before).
        const SIDE_BY_SIDE_FROM: f32 = 1100.0;
        const GAP: f32 = 12.0;
        const SIDE_BY_SIDE_VIEW_HEIGHT: f32 = 560.0;
        let total = ui.available_width();
        if total >= SIDE_BY_SIDE_FROM {
            let left = (total * 0.6).round();
            let right = total - left - GAP;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(left, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(left);
                        let before = viewport.fixed_height;
                        viewport.fixed_height = Some(SIDE_BY_SIDE_VIEW_HEIGHT);
                        self.field_view_scene(ui, viewport, render_state);
                        viewport.fixed_height = before;
                    },
                );
                ui.add_space(GAP);
                ui.allocate_ui_with_layout(
                    egui::vec2(right, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(right);
                        self.field_view_colour(ui, &mut view);
                        self.field_view_tools(ui, &view);
                    },
                );
            });
        } else {
            self.field_view_colour(ui, &mut view);
            self.field_view_scene(ui, viewport, render_state);
            self.field_view_tools(ui, &view);
        }
        self.options_view = view;
    }

    /// The search box and the Colour section of the field view.
    fn field_view_colour(&mut self, ui: &mut egui::Ui, view: &mut crate::option_panel::PanelView) {
        const PANEL: &str = "Post-Processing";
        view.header(ui, PANEL);
        ui.add_space(6.0);
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Colour", |ui| self.render_colour_controls(ui));
    }

    /// The 3D view with its colour bar, legend and cut-plane line.
    fn field_view_scene(
        &mut self,
        ui: &mut egui::Ui,
        viewport: &mut MeshViewport,
        render_state: Option<&egui_wgpu::RenderState>,
    ) {
        let response = viewport.ui_with_response(ui, render_state);
        let rect = response.rect;
        self.viewport_rect = Some(rect);
        if response.clicked() && self.cut_plane.is_some() {
            match response.interact_pointer_pos() {
                Some(pos) => {
                    let (origin, direction) = viewport.screen_to_ray(pos, rect);
                    self.pick_on_ray(origin, direction);
                }
                // Keyboard activation (Enter/Space on the focused viewport) has no pointer.
                None => self.pick_plane_centre(),
            }
        }
        self.draw_volume(ui, viewport, rect);
        self.draw_viewport_overlay(ui, viewport, rect);
        if let Some(bar) = &self.view.colour_bar {
            Self::render_colour_bar(ui, bar, self.colour_map);
        }
        if let Some(legend) = &self.view.legend {
            ui.label(legend);
        }
        if let Some(text) = self.cut_plane_text() {
            ui.label(ui_text::tr!("post_processing.cut_plane", text = text));
        }
    }

    /// The cut plane, iso-surface, volume rendering and streamline sections (cards) and the
    /// lines that say what each drew.
    fn field_view_tools(&mut self, ui: &mut egui::Ui, view: &crate::option_panel::PanelView) {
        const PANEL: &str = "Post-Processing";
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Cut plane", |ui| {
            if self.cut_plane.is_some() {
                self.render_plane_inputs(ui);
                self.render_vector_inputs(ui);
                self.render_contour_inputs(ui);
            } else {
                ui.label(ui_text::tr!("post_processing.no_cut_plane_yet_click_add"));
            }
        });
        view.section_card(ui, PANEL, "Iso-surface", |ui| {
            self.render_iso_inputs(ui);
            if let Some(line) = &self.view.iso_line {
                ui.label(line);
            }
        });
        view.section_card(ui, PANEL, high_speed::WALL_HEAT_TITLE.get(), |ui| {
            self.render_high_speed(ui);
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Volume rendering", |ui| {
            self.render_volume_inputs(ui);
            if let Some(line) = &self.view.volume_line {
                ui.label(line);
            }
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Streamlines", |ui| {
            self.render_streamline_inputs(ui);
            if let Some(line) = &self.view.streamlines_line {
                ui.label(line);
            }
        });
        if let Some(line) = &self.view.slice_line {
            ui.label(line);
        }
        if let Some(line) = &self.view.clip_line {
            ui.label(line);
        }
        if let Some(line) = &self.view.vectors_line {
            ui.label(line);
        }
        if let Some(line) = &self.view.contours_line {
            ui.label(line);
        }
    }

    /// TOR-05-jOrfkkV / TOR-05-z7SkUGs / TOR-05-7Bqk6Wh: the Populated state — actions, run
    /// line, the coloured mesh with its cut plane and pick, the point readout, the field
    /// summary, the report preview, the derived-field selector, and the Force Breakdown.
    /// Draws only stored values (`view`, `derived`, `forces`): a redraw reads no file and
    /// recomputes nothing over the cells.
    pub fn render_populated(
        &mut self,
        ui: &mut egui::Ui,
        viewport: &mut MeshViewport,
        render_state: Option<&egui_wgpu::RenderState>,
    ) -> PopulatedAction {
        let mut action = PopulatedAction::default();
        // Nine buttons do not fit a narrow window in one row: they wrap rather than run off it.
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(ADD_CUT_PLANE_LABEL)
                .on_hover_text(ui_text::tr!("post_processing.add_a_flat_slice_through_the"))
                .clicked()
            {
                self.add_cut_plane();
            }
            if ui
                .button(EXPORT_REPORT_LABEL)
                .on_hover_text(ui_text::tr!("post_processing.ctrl_e"))
                .clicked()
            {
                action.export_report = true;
            }
            // Always enabled: a disabled button would break Tab traversal in egui 0.28
            // (see the workflow bar); without a cut plane it says what to do instead.
            if ui
                .button(PICK_CENTRE_LABEL)
                .on_hover_text(ui_text::tr!(
                    "post_processing.use_the_next_point_clicked_in"
                ))
                .clicked()
            {
                self.pick_plane_centre();
            }
            let exporting = self.export_job.is_some();
            if add_enabled_skippable(ui, !exporting, egui::Button::new(VTK_EXPORT_LABEL))
                .on_hover_text(ui_text::tr!("post_processing.save_the_result_as_vtk_files"))
                .on_disabled_hover_text(ui_text::tr!(
                    "post_processing.wait_for_the_current_export_to"
                ))
                .clicked()
            {
                self.vtk_export_request = true;
            }
            if add_enabled_skippable(ui, !exporting, egui::Button::new(CGNS_EXPORT_LABEL))
                .on_hover_text(ui_text::tr!("post_processing.save_the_result_as_a_cgns"))
                .on_disabled_hover_text(ui_text::tr!(
                    "post_processing.wait_for_the_current_export_to"
                ))
                .clicked()
            {
                self.cgns_export_request = true;
            }
            if add_enabled_skippable(ui, !exporting, egui::Button::new(CELL_CSV_EXPORT_LABEL))
                .on_hover_text(ui_text::tr!("post_processing.save_the_value_in_every_cell"))
                .on_disabled_hover_text(ui_text::tr!(
                    "post_processing.wait_for_the_current_export_to"
                ))
                .clicked()
            {
                self.cell_csv_export_request = true;
            }
            if ui
                .button(IMAGE_EXPORT_LABEL)
                .on_hover_text(ui_text::tr!("post_processing.save_a_picture_of_the_view"))
                .clicked()
            {
                self.image_export_request = true;
            }
            if add_enabled_skippable(
                ui,
                self.animation.is_none(),
                egui::Button::new(ANIMATION_EXPORT_LABEL),
            )
            .on_hover_text(ui_text::tr!("post_processing.save_the_stored_times_as_an"))
            .on_disabled_hover_text(ui_text::tr!(
                "post_processing.not_available_for_this_result_or"
            ))
            .clicked()
            {
                self.animation_request = true;
            }
            if add_enabled_skippable(
                ui,
                self.animation.is_none(),
                egui::Button::new(STUDY_ANIMATION_EXPORT_LABEL),
            )
            .on_hover_text(ui_text::tr!(
                "post_processing.save_an_animation_across_the_study"
            ))
            .on_disabled_hover_text(ui_text::tr!(
                "post_processing.not_available_for_this_result_or"
            ))
            .clicked()
            {
                self.study_animation_request = true;
            }
            if ui
                .button(RELOAD_LABEL)
                .on_hover_text(ui_text::tr!(
                    "post_processing.read_the_case_results_from_disk"
                ))
                .clicked()
            {
                action.reload = true;
            }
        });
        self.render_export_progress(ui);
        self.render_animation_progress(ui, Instant::now());
        self.render_compare(ui);
        ui.label(self.run_line());
        if let Some(time) = &self.unchecked_time {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                ui_text::tr!(
                    "post_processing.time_may_be_incomplete_a_stopped",
                    time = time
                ),
            );
        }
        if let Some(status) = &self.report_status {
            ui.label(status);
        }
        match &self.data_export_note {
            Some(Ok(note)) => {
                ui.label(note.as_str());
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e.as_str());
            }
            None => {}
        }
        if let Some(banner) = self.report_banner.clone() {
            if ui
                .push_id("report_banner", |ui| banner.ui(ui))
                .inner
                .clicked()
            {
                self.report_banner = None;
            }
        }

        self.render_field_view(ui, viewport, render_state);

        ui.add_space(8.0);
        ui.label(PICK_HINT);
        if let Some(message) = &self.pick_message {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        if let Some(line) = &self.view.point_readout {
            ui.label(line);
            ui.label(SAMPLING_NOTE);
        }
        ui.add_space(8.0);

        crate::widgets::shell::card(ui, None, |ui| {
            ui.label(
                egui::RichText::new(ui_text::tr!(
                    "post_processing.fields_at_time_final_time_directory",
                    time_name = self.time_name
                ))
                .strong(),
            );
            for line in &self.view.summary_lines {
                ui.label(line);
            }
        });
        ui.add_space(8.0);
        if self.nonphysical.is_some() {
            crate::widgets::shell::card(ui, None, |ui| self.render_nonphysical_check(ui));
            ui.add_space(8.0);
        }
        crate::widgets::shell::card(ui, None, |ui| {
            ui.label(egui::RichText::new(ui_text::tr!("post_processing.report_preview")).strong());
            for line in self.report_preview_lines() {
                ui.label(line);
            }
        });
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| self.render_field_selector(ui));
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| {
            if self.render_force_breakdown(ui) {
                action.reload = true;
            }
        });
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| self.render_force_comparison(ui));
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| self.render_wall_check(ui));
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| self.render_surface_pressure(ui));
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| self.render_line_plot(ui));
        action
    }

    /// PST-05: samples the chosen variable along the typed line.
    pub fn plot_line(&mut self) {
        let (Some(mesh), Some(fields)) = (&self.poly_mesh, &self.fields) else {
            self.line_samples = Some(Err(ui_text::tr!("post_processing.load_a_case_first").into()));
            return;
        };
        self.line_note = None;
        self.line_samples = Some(self.line.parsed().and_then(|(start, end, n)| {
            let variable = self
                .line
                .variable
                .clone()
                .ok_or(ui_text::tr!("post_processing.choose_a_variable_to_plot"))?;
            line_plot::sample_line(mesh, fields, self.resolved_axes, &variable, start, end, n)
        }));
    }

    /// PST-05: writes the last line's samples to `path`, with a note.
    pub fn export_line_to(&mut self, path: &std::path::Path) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (Some(Ok(samples)), Some(variable)) = (&self.line_samples, &self.line.variable) else {
            self.line_note = Some(Err(ui_text::tr!("post_processing.press_plot_first").into()));
            return;
        };
        let csv = self.stamp.csv(&line_plot::samples_csv(samples, variable));
        self.line_note = Some(
            match project_store::atomic_write::atomic_write(path, csv.as_bytes()) {
                Ok(()) => Ok(ui_text::tr!(
                    "post_processing.exported_points_to",
                    samples = samples.len(),
                    name = name
                )),
                Err(e) => Err(ui_text::tr!(
                    "post_processing.could_not_write_choose_a_folder",
                    name = name,
                    e = e
                )),
            },
        );
    }

    /// PST-13: starts writing the mesh and the shown time's cell fields to `path` as a VTK
    /// `.vtu` on a background thread; `poll_export` finishes it.
    pub fn export_vtk_to(&mut self, path: &Path) {
        if self.export_job.is_some() {
            return;
        }
        let Some(fields) = self.fields.clone() else {
            self.finish_export(
                "VTK",
                Err(ExportError::Failed(NO_CASE_FOR_EXPORT.into())),
                "",
            );
            return;
        };
        let case_dir = self.case_dir.clone();
        let path = path.to_path_buf();
        let name = Self::export_name(&path);
        let stamp = self.stamp.clone();
        self.spawn_export("VTK", name, move |progress| {
            vtk_export::export_vtk_stamped(&case_dir, &fields, &path, progress, |t| stamp.vtu(t))
        });
    }

    /// INT-10: starts writing the mesh and the shown time's cell fields to `path` as a CGNS file
    /// (cell-centred `FlowSolution_t`, the stamp as `Descriptor_t` nodes) on a background
    /// thread; `poll_export` finishes it.
    pub fn export_cgns_to(&mut self, path: &Path) {
        if self.export_job.is_some() {
            return;
        }
        let Some(fields) = self.fields.clone() else {
            self.finish_export(
                "CGNS",
                Err(ExportError::Failed(NO_CASE_FOR_EXPORT.into())),
                "",
            );
            return;
        };
        let case_dir = self.case_dir.clone();
        let path = path.to_path_buf();
        let name = Self::export_name(&path);
        let stamp = self.stamp.cgns();
        self.spawn_export("CGNS", name, move |progress| {
            let cells = meshing::mesh_formats::MeshSummary::of_case(&case_dir)?.cells;
            if progress.cancel.load(Ordering::SeqCst) {
                return Err(ExportError::Cancelled);
            }
            let bytes = meshing::cgns::cgns_bytes_stamped(&case_dir, Some(&fields), &stamp)
                .map_err(|why| {
                    ui_text::tr!(
                        "post_processing.could_not_export_cgns_reload_the",
                        why = why
                    )
                })?;
            vtk_export::write_atomic_bytes_with_progress(&path, &bytes, progress)?;
            Ok(cells)
        });
    }

    /// PST-13: starts writing one row per cell (centre and every field) to `path` as CSV on a
    /// background thread; `poll_export` finishes it.
    pub fn export_cell_values_to(&mut self, path: &Path) {
        if self.export_job.is_some() {
            return;
        }
        let (Some(mesh), Some(fields)) = (&self.poly_mesh, &self.fields) else {
            self.finish_export(
                ui_text::tr!("post_processing.cell_values"),
                Err(ExportError::Failed(NO_CASE_FOR_EXPORT.into())),
                "",
            );
            return;
        };
        let (centres, fields) = (mesh.cell_centers.clone(), fields.clone());
        let path = path.to_path_buf();
        let name = Self::export_name(&path);
        let stamp = self.stamp.clone();
        self.spawn_export(
            ui_text::tr!("post_processing.cell_values"),
            name,
            move |progress| {
                vtk_export::export_cell_values_stamped(&centres, &fields, &path, progress, |t| {
                    stamp.csv(&t)
                })
            },
        );
    }

    fn spawn_export(
        &mut self,
        what: &'static str,
        name: String,
        work: impl FnOnce(&ExportProgress) -> Result<usize, ExportError> + Send + 'static,
    ) {
        let progress = Arc::new(ExportProgress::default());
        let (tx, rx) = mpsc::channel();
        let thread_progress = Arc::clone(&progress);
        let hook = self.export_hook.clone();
        let spawned = std::thread::Builder::new()
            .name("orion-export".into())
            .spawn(move || {
                if let Some(hook) = hook {
                    hook(&thread_progress);
                }
                let result = if thread_progress.cancel.load(Ordering::SeqCst) {
                    Err(ExportError::Cancelled)
                } else {
                    work(&thread_progress)
                };
                let _ = tx.send(result);
            });
        match spawned {
            Ok(_) => {
                self.export_job = Some(ExportJob {
                    rx,
                    progress,
                    what,
                    name,
                })
            }
            Err(e) => {
                tracing::error!("post-processing: could not start the export thread: {e}");
                self.finish_export(
                    what,
                    Err(ExportError::Failed(
                        ui_text::tr!("post_processing.could_not_start_the_export_the").into(),
                    )),
                    &name,
                );
            }
        }
    }

    /// True while a VTK or CSV export is running in the background.
    pub fn export_running(&self) -> bool {
        self.export_job.is_some()
    }

    /// The running export's progress, 0 to 1 (`None` when none is running).
    pub fn export_fraction(&self) -> Option<f32> {
        self.export_job.as_ref().map(|j| j.progress.fraction())
    }

    /// Asks the running export to stop; it writes no file.
    pub fn cancel_export(&mut self) {
        if let Some(job) = &self.export_job {
            job.progress.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Collects a finished export and keeps the UI repainting while one runs.
    pub fn poll_export(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.export_job else {
            return;
        };
        let result = match job.rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(50));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err(ExportError::Failed(
                ui_text::tr!("post_processing.the_export_stopped_unexpectedly_and_no").into(),
            )),
        };
        let (what, name) = (job.what, job.name.clone());
        self.export_job = None;
        self.finish_export(what, result, &name);
        ctx.request_repaint();
    }

    fn finish_export(&mut self, what: &str, result: Result<usize, ExportError>, name: &str) {
        self.data_export_note = Some(match result {
            Ok(cells) => Ok(ui_text::tr!(
                "post_processing.exported_cells_to",
                cells = cells,
                name = name
            )),
            Err(e) => Err(e.to_string()),
        });
        self.log_export(what, &self.data_export_note);
    }

    /// PST-11: starts loading the run in `compare_path_text` in the background.
    pub fn start_compare(&mut self) {
        let other = PathBuf::from(self.compare_path_text.trim());
        if self.compare_path_text.trim().is_empty() {
            self.compare_error =
                Some(ui_text::tr!("post_processing.enter_or_browse_to_the_other").into());
            return;
        }
        if other == self.case_dir {
            self.compare_error =
                Some(ui_text::tr!("post_processing.that_is_this_run_s_own").into());
            return;
        }
        self.compare_error = None;
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let name = other
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let this = self.case_dir.clone();
        let flag = cancel.clone();
        std::thread::spawn(move || {
            let _ = tx.send(load_other_run(&this, &other, &flag));
        });
        self.compare_job = Some(CompareJob { rx, cancel, name });
    }

    /// PST-11: collects a finished comparison load; `true` while one is still running.
    pub fn poll_compare(&mut self) -> bool {
        let Some(job) = &self.compare_job else {
            return false;
        };
        let result = match job.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return true,
            Err(mpsc::TryRecvError::Disconnected) => Err(ui_text::tr!(
                "post_processing.the_comparison_stopped_unexpectedly_click"
            )
            .into()),
        };
        self.compare_job = None;
        match result {
            Ok(other) => {
                self.compare_other = Some(other);
                self.apply_comparison();
            }
            Err(e) => {
                // A failed comparison must not leave the previous run's differences on show.
                self.clear_comparison();
                self.compare_error = Some(e);
            }
        }
        false
    }

    /// PST-11: removes the difference fields and forgets the other run.
    pub fn clear_comparison(&mut self) {
        self.compare_other = None;
        self.compare_error = None;
        if let Some(fields) = &mut self.fields {
            // `make_mut` copies only if a derived-field thread still holds the fields.
            let fields = Arc::make_mut(fields);
            fields.fields.retain(|n, _| !n.ends_with(DIFF_SUFFIX));
            fields.units.retain(|n, _| !n.ends_with(DIFF_SUFFIX));
        }
    }

    /// PST-11: (re)computes the difference fields (this run at the shown time minus the other
    /// run) into the field list, so each can be chosen as the colour field.
    fn apply_comparison(&mut self) {
        let Some(other) = &self.compare_other else {
            return;
        };
        let n = self.cell_count();
        let Some(fields) = &mut self.fields else {
            return;
        };
        let fields = Arc::make_mut(fields);
        fields.fields.retain(|name, _| !name.ends_with(DIFF_SUFFIX));
        fields.units.retain(|name, _| !name.ends_with(DIFF_SUFFIX));
        match post_processing::run_compare::compare_fields(&other.fields, fields, n) {
            Ok(c) => {
                let diff = c.as_result_fields();
                fields.fields.extend(diff.fields);
                fields.units.extend(diff.units);
            }
            Err(e) => self.compare_error = Some(format!("{e}.")),
        }
    }

    /// The comparison error, if the last comparison failed.
    pub fn compare_error_text(&self) -> Option<&str> {
        self.compare_error.as_deref()
    }

    /// PST-11: one line per difference field: "p_diff: max |Δ| 0 Pa, RMS 0 Pa", after the line
    /// naming what is compared. Empty without a comparison.
    pub fn compare_lines(&self) -> Vec<String> {
        let Some(other) = &self.compare_other else {
            return Vec::new();
        };
        let mut lines = vec![ui_text::tr!(
            "post_processing.difference_this_run_time_minus_time",
            time_name = self.time_name,
            other = other.name,
            time = other.time,
            DIFF_SUFFIX = DIFF_SUFFIX
        )];
        for name in self
            .field_names()
            .into_iter()
            .filter(|n| n.ends_with(DIFF_SUFFIX))
        {
            let Some(values) = self.cell_magnitudes(&name) else {
                continue;
            };
            let max = values.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
            let rms = if values.is_empty() {
                0.0
            } else {
                (values.iter().map(|v| v * v).sum::<f64>() / values.len() as f64).sqrt()
            };
            let unit = self.unit_of(&name);
            lines.push(ui_text::tr!(
                "post_processing.max_rms",
                name = name,
                unit = with_unit(format_number(max), &unit),
                unit2 = with_unit(format_number(rms), &unit)
            ));
        }
        lines
    }

    /// PST-11: the Compare with another run section.
    fn render_compare(&mut self, ui: &mut egui::Ui) {
        let running = self.poll_compare();
        if running {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        egui::CollapsingHeader::new(COMPARE_HEADING)
            .default_open(self.compare_other.is_some())
            .show_remembered(ui, "post_processing/compare", |ui| {
                ui.horizontal(|ui| {
                    let label = ui.label(COMPARE_PATH_LABEL);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.compare_path_text)
                            .id(compare_path_field_id())
                            .desired_width(280.0),
                    )
                    .on_hover_text(ui_text::tr!("post_processing.enter_the_folder_of_the_run"))
                    .labelled_by(label.id);
                    if ui
                        .button(COMPARE_BROWSE_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "post_processing.choose_the_folder_of_the_other"
                        ))
                        .clicked()
                    {
                        self.compare_browse_request = true;
                    }
                    if add_enabled_skippable(ui, !running, egui::Button::new(COMPARE_LABEL))
                        .on_hover_text(ui_text::tr!(
                            "post_processing.compare_this_result_with_the_other"
                        ))
                        .on_disabled_hover_text(ui_text::tr!(
                            "post_processing.a_comparison_is_already_running"
                        ))
                        .clicked()
                    {
                        self.start_compare();
                    }
                    if let Some(e) = &self.compare_error {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                });
                if let Some(job) = &self.compare_job {
                    let mut cancel = false;
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(ui_text::tr!(
                            "post_processing.loading_to_compare",
                            job = job.name
                        ));
                        cancel = ui
                            .button(COMPARE_CANCEL_LABEL)
                            .on_hover_text(ui_text::tr!("post_processing.stop_the_comparison"))
                            .clicked();
                    });
                    if cancel {
                        job.cancel.store(true, Ordering::SeqCst);
                    }
                }
                let lines = self.compare_lines();
                if !lines.is_empty() {
                    for line in &lines {
                        ui.label(line);
                    }
                    if ui
                        .button(COMPARE_CLEAR_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "post_processing.remove_the_comparison_from_the_view"
                        ))
                        .clicked()
                    {
                        self.clear_comparison();
                    }
                }
            });
    }

    /// The progress line and Cancel button under the button row while an export runs.
    fn render_export_progress(&mut self, ui: &mut egui::Ui) {
        let Some(job) = &self.export_job else {
            return;
        };
        let fraction = job.progress.fraction();
        let text = ui_text::tr!(
            "post_processing.exporting",
            what = job.what,
            fraction = format!("{:.0}", fraction * 100.0)
        );
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(240.0)
                    .text(text),
            );
            cancel = ui
                .button(EXPORT_CANCEL_LABEL)
                .on_hover_text(ui_text::tr!("post_processing.stop_the_export"))
                .clicked();
        });
        if cancel {
            self.cancel_export();
        }
    }

    /// PST-13: remembers where the PNG goes and asks the renderer for a screenshot; `poll_image_export`
    /// finishes the export on a later frame.
    pub fn begin_image_export(&mut self, ctx: &egui::Context, path: PathBuf, now: Instant) {
        self.pending_image = Some((path, now));
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        ctx.request_repaint();
    }

    /// PST-13: finishes a pending image export once the screenshot arrives (or times out).
    pub fn poll_image_export(&mut self, ctx: &egui::Context, now: Instant) {
        let Some((path, asked)) = self.pending_image.clone() else {
            return;
        };
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        match shot {
            Some(image) => {
                self.pending_image = None;
                self.export_image_to(&path, &image, ctx.pixels_per_point());
            }
            None if now.duration_since(asked) >= IMAGE_CAPTURE_TIMEOUT => {
                self.pending_image = None;
                self.data_export_note = Some(Err(IMAGE_CAPTURE_FAILED.to_string()));
                self.log_export("image", &self.data_export_note);
            }
            None => ctx.request_repaint_after(Duration::from_millis(100)),
        }
    }

    /// PST-13 / PST-12: `screenshot` cropped to the 3D viewport, as PNG bytes.
    fn viewport_png(&self, screenshot: &egui::ColorImage, scale: f32) -> Result<Vec<u8>, String> {
        let Some(r) = self.viewport_rect else {
            return Err(IMAGE_CAPTURE_FAILED.to_string());
        };
        let crop = crop_color_image(
            screenshot,
            [
                r.min.x * scale,
                r.min.y * scale,
                r.max.x * scale,
                r.max.y * scale,
            ],
        );
        if crop.size[0] == 0 || crop.size[1] == 0 {
            return Err(IMAGE_CAPTURE_FAILED.to_string());
        }
        self.stamp.png(&crop)
    }

    /// PST-13: crops `screenshot` to the 3D viewport and writes it to `path` as a PNG.
    pub fn export_image_to(&mut self, path: &Path, screenshot: &egui::ColorImage, scale: f32) {
        let name = Self::export_name(path);
        self.data_export_note = Some(self.viewport_png(screenshot, scale).and_then(|bytes| {
            project_store::atomic_write::atomic_write(path, &bytes)
                .map_err(|e| {
                    ui_text::tr!(
                        "post_processing.could_not_write_choose_a_folder_2",
                        name = name,
                        kind = e.kind()
                    )
                })
                .map(|()| ui_text::tr!("post_processing.exported_the_3d_view_to", name = name))
        }));
        self.log_export("image", &self.data_export_note);
    }

    fn export_name(path: &Path) -> String {
        path.file_name().map_or_else(
            || ui_text::tr!("post_processing.the_file").to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    fn log_export(&self, what: &str, note: &Option<Result<String, String>>) {
        match note {
            Some(Ok(_)) => tracing::info!("post-processing: {what} export written"),
            Some(Err(e)) => tracing::error!("post-processing: {what} export failed: {e}"),
            None => {}
        }
    }

    /// PST-05: the Plot Over Line section: start and end points, number of points, variable,
    /// Plot, the plot of value against distance, and CSV export.
    pub fn render_line_plot(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(egui::RichText::new(LINE_PLOT_TITLE).strong())
            .default_open(false)
            .show_remembered(ui, "post_processing/line_plot", |ui| {
                let variables = match (&self.fields, &self.poly_mesh) {
                    (Some(f), Some(m)) => line_plot::LineVariable::all(f, m.cell_centers.len()),
                    _ => Vec::new(),
                };
                if self
                    .line
                    .variable
                    .as_ref()
                    .is_none_or(|v| !variables.contains(v))
                {
                    self.line.variable = variables.first().cloned();
                }
                egui::Grid::new("line_plot_inputs").show(ui, |ui| {
                    for (label, values) in [
                        (
                            ui_text::tr!("post_processing.start_x_y_z_m"),
                            &mut self.line.start,
                        ),
                        (
                            ui_text::tr!("post_processing.end_x_y_z_m"),
                            &mut self.line.end,
                        ),
                    ] {
                        let l = ui.label(label);
                        ui.horizontal(|ui| {
                            for (axis, v) in ["x", "y", "z"].iter().zip(values.iter_mut()) {
                                ui.add(egui::TextEdit::singleline(v).desired_width(70.0))
                                    .labelled_by(l.id)
                                    .on_hover_text(format!("{label}: {axis}"));
                            }
                        });
                        ui.end_row();
                    }
                    let l = ui.label(ui_text::tr!("post_processing.points"));
                    ui.add(egui::TextEdit::singleline(&mut self.line.points).desired_width(70.0))
                        .on_hover_text(ui_text::tr!(
                            "post_processing.set_how_many_points_to_sample"
                        ))
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(ui_text::tr!("post_processing.variable"));
                    let selected = self
                        .line
                        .variable
                        .as_ref()
                        .map(|v| v.label())
                        .unwrap_or_default();
                    egui::ComboBox::from_id_source("line_plot_variable")
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            for v in &variables {
                                let label = v.label();
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut self.line.variable,
                                    Some(v.clone()),
                                    label.as_str(),
                                )
                                .on_hover_text(ui_text::tr!(
                                    "post_processing.plot_along_the_line",
                                    label = label
                                ));
                            }
                        })
                        .response
                        .on_hover_text(ui_text::tr!(
                            "post_processing.choose_the_field_to_plot_along"
                        ))
                        .labelled_by(l.id);
                    ui.end_row();
                });
                let mut plot = false;
                let mut export = false;
                ui.horizontal(|ui| {
                    plot = ui
                        .button(LINE_PLOT_BUTTON)
                        .on_hover_text(ui_text::tr!(
                            "post_processing.plot_the_field_along_the_line"
                        ))
                        .clicked();
                    if matches!(self.line_samples, Some(Ok(_))) {
                        export = ui
                            .button(LINE_EXPORT_LABEL)
                            .on_hover_text(ui_text::tr!(
                                "post_processing.save_the_plotted_values_as_a"
                            ))
                            .clicked();
                    }
                });
                if plot {
                    self.plot_line();
                }
                if export {
                    self.line_export_request = true;
                }
                match &self.line_samples {
                    None => {
                        ui.label(LINE_PLOT_EMPTY);
                    }
                    Some(Err(e)) => {
                        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    }
                    Some(Ok(samples)) => {
                        let points: Vec<[f64; 2]> = samples
                            .iter()
                            .filter_map(|s| s.value.as_ref().ok().map(|v| [s.distance, *v]))
                            .collect();
                        let missing = samples.len() - points.len();
                        let label = self
                            .line
                            .variable
                            .as_ref()
                            .map(|v| v.label())
                            .unwrap_or_default();
                        ui.label(line_summary(samples.len(), missing, &label));
                        egui_plot::Plot::new("line_plot")
                            .height(220.0)
                            .custom_x_axes(vec![crate::screens::plot_series::x_axis_hints(
                                ui,
                                ui_text::tr!("post_processing.distance_along_the_line_m"),
                            )])
                            .y_axis_label(label.as_str())
                            .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
                            .show_named(ui, ui_text::tr!("post_processing.line_plot"), |p| {
                                p.line(
                                    egui_plot::Line::new(egui_plot::PlotPoints::from(
                                        points.clone(),
                                    ))
                                    .name(label.as_str()),
                                );
                            });
                    }
                }
                match &self.line_note {
                    Some(Ok(n)) => {
                        ui.label(n.as_str());
                    }
                    Some(Err(e)) => {
                        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    }
                    None => {}
                }
            });
    }

    /// PST-04: each wall patch's pressure force integrated from the shown time's p field, and,
    /// when the forces output lists the patch, its own pressure force and the difference.
    pub fn surface_pressure_lines(&self) -> Result<Vec<String>, String> {
        let mesh = self
            .poly_mesh
            .as_ref()
            .ok_or(ui_text::tr!("post_processing.no_case_is_loaded_2"))?;
        if mesh.wall_faces.is_empty() {
            return Err(ui_text::tr!("post_processing.the_case_has_no_wall_patch").into());
        }
        let n = self.cell_count();
        let p = self
            .fields
            .as_ref()
            .and_then(|f| f.scalar_values("p", n))
            .ok_or(ui_text::tr!("post_processing.the_p_field_is_not_a"))?;
        let ours = post_processing::surface_pressure::pressure_forces(mesh, &p, 0.0)
            .ok_or(ui_text::tr!("post_processing.the_p_field_does_not_match"))?;
        let unit = match self.fields.as_ref().map(|f| f.unit("p")) {
            Some("Pa") => "N".to_string(),
            Some("m²/s²") => "m⁴/s²".to_string(),
            Some(u) if !u.is_empty() => format!("{u}·m²"),
            _ => ui_text::tr!("post_processing.p_unit_m").to_string(),
        };
        let mut lines: Vec<String> = ours
            .iter()
            .map(|o| {
                let [x, y, z] = format_vector_significant(o.force);
                ui_text::tr!(
                    "post_processing.over_m_from_the_time_p",
                    patch = o.patch,
                    x = x,
                    y = y,
                    z = z,
                    unit = unit,
                    area = format_significant(o.area),
                    time_name = self.time_name
                )
            })
            .collect();
        let at_final_time = self.times.last().is_none_or(|t| *t == self.time_name);
        if !at_final_time {
            lines.push(ui_text::tr!("post_processing.the_forces_output_s_last_row").into());
        } else if let Some(ForceBreakdownState::Ready(breakdown)) = &self.forces {
            let output_unit = breakdown.units.force_unit();
            for row in post_processing::surface_pressure::compare(&ours, breakdown) {
                let [x, y, z] = format_vector_significant(row.forces_output);
                let diff = row.difference_percent.map_or(
                    ui_text::tr!("post_processing.the_forces_output_is_zero").to_string(),
                    |d| ui_text::tr!("post_processing.difference", d = format_percent(d)),
                );
                lines.push(ui_text::tr!(
                    "post_processing.forces_output_pressure_force_last_row",
                    patch = row.patch,
                    x = x,
                    y = y,
                    z = z,
                    output_unit = output_unit,
                    diff = diff
                ));
            }
        }
        Ok(lines)
    }

    /// PST-04: the Surface pressure force section.
    pub fn render_surface_pressure(&self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(egui::RichText::new(SURFACE_PRESSURE_TITLE).strong())
            .default_open(false)
            .show_remembered(ui, "post_processing/surface_pressure", |ui| {
                match self.surface_pressure_lines() {
                    Ok(lines) => {
                        for line in lines {
                            ui.label(line);
                        }
                        ui.label(ui_text::tr!("post_processing.integrated_as_the_sum_of_p"));
                    }
                    Err(e) => {
                        ui.label(e);
                    }
                }
            });
    }

    /// PST-07: which y+ the wall check and the y+ colouring show: OpenFOAM's own, or the
    /// estimate and why. `None` with no case loaded.
    pub fn y_plus_method_line(&self) -> Option<String> {
        match &self.derived.as_ref()?.y_plus_method {
            derived_fields::YPlusMethod::OpenFoam => Some(Y_PLUS_OPENFOAM_LINE.to_string()),
            derived_fields::YPlusMethod::Estimate(why) => Some(why.clone()),
        }
    }

    /// NUM-04: the wall-treatment check: the percentage of wall faces whose y+ is outside the
    /// range their wall model needs, in total and per wall patch.
    pub fn render_wall_check(&self, ui: &mut egui::Ui) {
        let heading = match &self.wall_check {
            Some(Ok(c)) if c.totals().0 > 0 => ui_text::tr!(
                "post_processing.of_wall_faces_out_of_range",
                WALL_CHECK_TITLE = WALL_CHECK_TITLE,
                percent = format_percent(c.percent())
            ),
            _ => WALL_CHECK_TITLE.to_string(),
        };
        egui::CollapsingHeader::new(egui::RichText::new(heading).strong())
            .default_open(false)
            .show_remembered(
                ui,
                "post_processing/wall_treatment_check",
                |ui| match &self.wall_check {
                    None => {
                        ui.label(ui_text::tr!("post_processing.no_case_is_loaded_2"));
                    }
                    Some(Err(e)) => {
                        ui.label(e.as_str());
                    }
                    Some(Ok(c)) => {
                        let (faces, out) = c.totals();
                        ui.label(wall_check_summary(faces, out, c.percent()));
                        if let Some(line) = self.y_plus_method_line() {
                            ui.label(line);
                        }
                        egui::Grid::new("wall_treatment_grid")
                            .striped(true)
                            .show(ui, |ui| {
                                for h in [
                                    ui_text::tr!("post_processing.patch"),
                                    ui_text::tr!("post_processing.wall_model"),
                                    ui_text::tr!("post_processing.needs_y"),
                                    ui_text::tr!("post_processing.y_min_to_max"),
                                    ui_text::tr!("post_processing.faces_out_of_range"),
                                ] {
                                    ui.strong(h);
                                }
                                ui.end_row();
                                for p in &c.patches {
                                    ui.label(p.patch.as_str());
                                    ui.label(p.model.as_deref().unwrap_or(ui_text::tr!(
                                        "post_processing.none_given_in_nut"
                                    )));
                                    match p.range {
                                        Some(r) if r.min > 0.0 => ui.label(ui_text::tr!(
                                            "post_processing.to",
                                            r = r.min,
                                            r2 = r.max,
                                            label = r.label
                                        )),
                                        Some(r) => ui.label(ui_text::tr!(
                                            "post_processing.or_less",
                                            r = r.max,
                                            label = r.label
                                        )),
                                        None => ui.label(ui_text::tr!(
                                            "post_processing.not_checked_no_known_range"
                                        )),
                                    };
                                    ui.label(ui_text::tr!(
                                        "post_processing.to_2",
                                        y_plus_min = format!("{:.3}", p.y_plus_min),
                                        y_plus_max = format!("{:.3}", p.y_plus_max)
                                    ));
                                    if p.range.is_some() {
                                        ui.label(ui_text::tr!(
                                            "post_processing.of",
                                            out_of_range = p.out_of_range,
                                            faces = p.faces,
                                            percent = format_percent(p.percent())
                                        ));
                                    } else {
                                        ui.label("—");
                                    }
                                    ui.end_row();
                                }
                            });
                    }
                },
            );
    }

    /// TOR-05-qfryvEN: the field selector — lists the five derived fields and shows the
    /// selected one at the picked point (its stored value; see `selected_field_value_text`).
    pub fn render_field_selector(&mut self, ui: &mut egui::Ui) {
        let before = self.selected_field;
        egui::ComboBox::from_label(FIELD_SELECTOR_LABEL)
            .selected_text(self.selected_field.label())
            .show_ui(ui, |ui| {
                for field in DerivedField::ALL {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut self.selected_field,
                        field,
                        field.label(),
                    )
                    .on_hover_text(crate::option_hints::derived_field(field));
                }
            })
            .response
            .on_hover_text(ui_text::tr!(
                "post_processing.choose_a_field_worked_out_from"
            ));
        if self.selected_field != before {
            self.cell_cancelled_field = None;
            self.ensure_selected_cell_field();
            self.refresh_view();
        }
        if let Some(job) = &self.cell_job {
            let (field, seconds) = (job.field, job.started_at.elapsed().as_secs());
            let cancel = ui
                .horizontal(|ui| {
                    ui.spinner();
                    ui.label(ui_text::tr!(
                        "post_processing.computing_s_so_far",
                        field = cell_field_label(field),
                        seconds = seconds
                    ));
                    ui.button(CANCEL_CELL_FIELD_LABEL)
                        .on_hover_text(ui_text::tr!("post_processing.stop_working_out_this_field"))
                        .clicked()
                })
                .inner;
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            if cancel {
                self.cancel_cell_field();
                self.refresh_view();
            }
        }
        if let Some(text) = &self.view.selected_value_text {
            ui.label(text);
        }
    }

    /// TOR-05-vVxfHwY: the Force Breakdown — a collapsible section the user opens by its
    /// caption. Inside: the moment centre and units it was computed with, then one row per
    /// (patch, force/moment, pressure/viscous/total) with x/y/z columns, every wall patch then
    /// "Total" — a compact long layout that fits the 1024 px minimum window, inside a
    /// horizontal scroll area for very long patch names. Empty and error states are explicit
    /// text with the next action. Returns whether "Reload Results" was clicked.
    pub fn render_force_breakdown(&mut self, ui: &mut egui::Ui) -> bool {
        let mut reload = false;
        let mut apply = false;
        let mut reset = false;
        let frame = &mut self.force_frame;
        egui::CollapsingHeader::new(egui::RichText::new(FORCE_BREAKDOWN_TITLE).strong())
            .default_open(false)
            .show_remembered(ui, "post_processing/force_breakdown", |ui| {
                match &self.forces {
                    None => {
                        ui.label(ui_text::tr!("post_processing.no_case_is_loaded_2"));
                    }
                    Some(ForceBreakdownState::NoWallPatches) => {
                        ui.label(FORCE_EMPTY_TEXT);
                    }
                    Some(ForceBreakdownState::MonitoringOff) => {
                        ui.label(FORCE_MONITORING_OFF_TEXT);
                    }
                    Some(ForceBreakdownState::Unavailable(message)) => {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                        reload = ui
                            .push_id("force_breakdown_reload", |ui| {
                                ui.button(RELOAD_LABEL).on_hover_text(ui_text::tr!(
                                    "post_processing.read_the_case_results_from_disk"
                                ))
                            })
                            .inner
                            .clicked();
                    }
                    Some(ForceBreakdownState::Ready(breakdown)) => {
                        let (a, r) = Self::render_force_frame(ui, frame);
                        (apply, reset) = (a, r);
                        let (framed, case_centre) = match frame.chosen {
                            Some((centre, axes)) => (
                                breakdown.in_frame(centre, Some(axes)),
                                Some(breakdown.moment_centre),
                            ),
                            None => (breakdown.clone(), None),
                        };
                        let system = frame.chosen_system.unwrap_or((AxisSystem::Body, 0.0, 0.0));
                        let shown = framed.in_axis_system(system.0, system.1, system.2);
                        Self::render_force_table(ui, &shown, &framed, case_centre, system);
                    }
                }
            });
        if apply {
            self.apply_force_frame();
        }
        if reset {
            if let Some(ForceBreakdownState::Ready(b)) = &self.forces {
                self.force_frame.reset_to(b);
            }
        }
        reload
    }

    /// PST-08: applies the typed moment centre and axes to the Force Breakdown, or shows the
    /// first problem next to the inputs (the shown values stay as they were).
    pub fn apply_force_frame(&mut self) {
        match (self.force_frame.parsed(), self.force_frame.parsed_system()) {
            (Ok(choice), Ok(system)) => {
                self.force_frame.chosen = Some(choice);
                self.force_frame.chosen_system = Some(system);
                self.force_frame.error = None;
            }
            (Err(e), _) | (_, Err(e)) => self.force_frame.error = Some(e),
        }
    }

    /// PST-08: the moment centre and drag/lift inputs with Apply and reset; returns which
    /// button was clicked.
    fn render_force_frame(ui: &mut egui::Ui, frame: &mut ForceFrameInputs) -> (bool, bool) {
        egui::Grid::new("force_frame_inputs").show(ui, |ui| {
            for (label, values) in [
                (FORCE_FRAME_CENTRE_LABEL, &mut frame.centre),
                (FORCE_FRAME_DRAG_LABEL, &mut frame.drag),
                (FORCE_FRAME_LIFT_LABEL, &mut frame.lift),
            ] {
                let l = ui.label(label);
                ui.horizontal(|ui| {
                    for (axis, v) in ["x", "y", "z"].iter().zip(values.iter_mut()) {
                        ui.add(egui::TextEdit::singleline(v).desired_width(70.0))
                            .labelled_by(l.id)
                            .on_hover_text(format!("{label}: {axis}"));
                    }
                });
                ui.end_row();
            }
        });
        egui::Grid::new("force_frame_system").show(ui, |ui| {
            let l = ui.label(FORCE_FRAME_SYSTEM_LABEL);
            egui::ComboBox::from_id_source("force_frame_system_choice")
                .selected_text(frame.system.label())
                .show_ui(ui, |ui| {
                    for system in AxisSystem::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut frame.system,
                            system,
                            system.label(),
                        )
                        .on_hover_text(crate::option_hints::axis_system(system));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "post_processing.choose_the_axes_the_forces_are"
                ))
                .labelled_by(l.id);
            ui.end_row();
            if frame.system.uses_angles() {
                for (label, value) in [
                    (FORCE_FRAME_ALPHA_LABEL, &mut frame.alpha),
                    (FORCE_FRAME_BETA_LABEL, &mut frame.beta),
                ] {
                    let l = ui.label(label);
                    ui.add(egui::TextEdit::singleline(value).desired_width(70.0))
                        .labelled_by(l.id)
                        .on_hover_text(label);
                    ui.end_row();
                }
            }
        });
        let mut clicked = (false, false);
        ui.horizontal(|ui| {
            clicked.0 = ui
                .button(FORCE_FRAME_APPLY_LABEL)
                .on_hover_text(ui_text::tr!(
                    "post_processing.recompute_the_forces_in_these_axes"
                ))
                .clicked();
            clicked.1 = ui
                .button(FORCE_FRAME_RESET_LABEL)
                .on_hover_text(ui_text::tr!("post_processing.go_back_to_the_case_s"))
                .clicked();
        });
        if let Some(e) = &frame.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        clicked
    }

    /// `case_centre` is the Case Setup centre when the user chose another one (PST-08).
    /// `breakdown` is what the first table shows (in the chosen axis system, MIL-09);
    /// `framed` is the same before the axis system was applied, which the case-axes table needs.
    fn render_force_table(
        ui: &mut egui::Ui,
        breakdown: &ForceBreakdown,
        framed: &ForceBreakdown,
        case_centre: Option<[f64; 3]>,
        system: (AxisSystem, f64, f64),
    ) {
        ui.label(match case_centre {
            Some(case) => chosen_centre_caption(breakdown.moment_centre, case),
            None => moment_centre_caption(breakdown.moment_centre),
        });
        ui.label(axis_system_caption(system, breakdown.references));
        ui.label(breakdown.units.note());
        let force_quantity = ui_text::tr!(
            "post_processing.force",
            force_unit = breakdown.units.force_unit()
        );
        let moment_quantity = ui_text::tr!(
            "post_processing.moment",
            moment_unit = breakdown.units.moment_unit()
        );
        egui::ScrollArea::horizontal()
            .id_source("force_breakdown_scroll")
            .show(ui, |ui| {
                egui::Grid::new("force_breakdown_table")
                    .striped(true)
                    .show(ui, |ui| {
                        for header in FORCE_TABLE_HEADERS {
                            ui.label(egui::RichText::new(header).strong());
                        }
                        ui.end_row();
                        for row in &breakdown.rows {
                            for (quantity, parts) in [
                                (&force_quantity, &row.force),
                                (&moment_quantity, &row.moment),
                            ] {
                                for (part, v) in [
                                    (ui_text::tr!("post_processing.pressure"), parts.pressure),
                                    (ui_text::tr!("post_processing.viscous"), parts.viscous),
                                    (ui_text::tr!("post_processing.total"), parts.total()),
                                ] {
                                    ui.label(&row.patch);
                                    ui.label(quantity.as_str());
                                    ui.label(part);
                                    for component in format_vector_significant(v) {
                                        ui.label(component);
                                    }
                                    ui.end_row();
                                }
                            }
                        }
                    });
            });
        Self::render_axis_table(ui, framed);
    }

    /// TOR-05-iCIHWPF: "Along the case axes" — each patch and the Total with its Drag (F·d̂),
    /// Lift (F·l̂), and Pitching moment (M·p̂) from the case's own drag/lift/pitch axes, in the
    /// breakdown's units. Shown only when the case has those axes (never assumed).
    fn render_axis_table(ui: &mut egui::Ui, breakdown: &ForceBreakdown) {
        let Some(axes) = breakdown.axes else {
            return;
        };
        ui.add_space(8.0);
        ui.label(egui::RichText::new(AXIS_TABLE_TITLE).strong());
        ui.label(ui_text::tr!(
            "post_processing.drag_direction_lift_direction_pitch_axis",
            drag = crate::screens::case_setup_wizard::vector_display(axes.drag),
            lift = crate::screens::case_setup_wizard::vector_display(axes.lift),
            pitch = crate::screens::case_setup_wizard::vector_display(axes.pitch)
        ));
        let headers = axis_table_headers(&breakdown.units);
        egui::Grid::new("force_axis_table")
            .striped(true)
            .show(ui, |ui| {
                for header in &headers {
                    ui.label(egui::RichText::new(header).strong());
                }
                ui.end_row();
                for row in &breakdown.rows {
                    let c = axes.components(row);
                    let name = egui::RichText::new(&row.patch);
                    ui.label(if row.patch == "Total" {
                        name.strong()
                    } else {
                        name
                    });
                    for value in [c.drag, c.lift, c.pitching_moment] {
                        ui.label(format_significant(value));
                    }
                    ui.end_row();
                }
            });
    }
}

/// TOR-05-iCIHWPF: the axis table's title.
pub const AXIS_TABLE_TITLE: ui_text::Text = ui_text::text!("post_processing.axis_table_title");

/// TOR-05-iCIHWPF / TOR-05-OmeMQqU: the axis table's column headers, with the breakdown's units.
pub fn axis_table_headers(units: &post_processing::forces_reader::ForceUnits) -> [String; 4] {
    [
        ui_text::tr!("post_processing.patch").to_string(),
        ui_text::tr!("post_processing.drag", force_unit = units.force_unit()),
        ui_text::tr!("post_processing.lift", force_unit = units.force_unit()),
        ui_text::tr!(
            "post_processing.pitching_moment",
            moment_unit = units.moment_unit()
        ),
    ]
}

/// TOR-05-vVxfHwY: the line naming the centre the moments are about — the Case Setup moment
/// centre, as the forces function objects' `CofR` in `system/controlDict`.
pub fn moment_centre_caption(centre: [f64; 3]) -> String {
    let [cx, cy, cz] = centre.map(format_significant);
    ui_text::tr!(
        "post_processing.moments_about_the_moment_centre_set",
        cx = cx,
        cy = cy,
        cz = cz
    )
}

/// MIL-09: the line stating the axis system the forces and moments are written in, and the
/// reference area and length of the coefficients (the moment point is named by the line above).
pub fn axis_system_caption(
    (system, alpha, beta): (AxisSystem, f64, f64),
    references: Option<post_processing::forces_reader::ForceReferences>,
) -> String {
    let axes = match system {
        AxisSystem::Body => {
            ui_text::tr!("post_processing.forces_and_moments_in_body_axes").to_string()
        }
        AxisSystem::Stability => ui_text::tr!(
            "post_processing.forces_and_moments_in_stability_axes",
            alpha = format_significant(alpha)
        ),
        AxisSystem::Wind => ui_text::tr!(
            "post_processing.forces_and_moments_in_wind_axes",
            alpha = format_significant(alpha),
            beta = format_significant(beta)
        ),
    };
    match references {
        Some(r) => ui_text::tr!(
            "post_processing.reference_area_m_reference_length_m",
            axes = axes,
            area_m2 = format_significant(r.area_m2),
            length_m = format_significant(r.length_m)
        ),
        None => ui_text::tr!(
            "post_processing.the_case_sets_no_reference_area",
            axes = axes
        ),
    }
}

/// PST-08: the caption when the user chose the centre, naming the Case Setup one too.
pub fn chosen_centre_caption(centre: [f64; 3], case: [f64; 3]) -> String {
    let [cx, cy, cz] = centre.map(format_significant);
    let [sx, sy, sz] = case.map(format_significant);
    ui_text::tr!(
        "post_processing.moments_about_the_chosen_centre_m",
        cx = cx,
        cy = cy,
        cz = cz,
        sx = sx,
        sy = sy,
        sz = sz
    )
}

/// Hand-written OpenFOAM case fixtures — the same files a case solved from a plain WSL
/// terminal leaves behind (FoamFile headers, `dimensions`, `boundaryField`), with no
/// application metadata. Shared by this screen's tests and the app-level S-05 tests.
#[cfg(test)]
pub(crate) mod fixtures {
    use std::path::Path;

    pub const NX: usize = 5;
    pub const NY: usize = 2;
    pub const NZ: usize = 1;
    pub const NU: f64 = 0.01;
    /// Kinematic pressure (incompressible solvers such as simpleFoam).
    pub const KINEMATIC: &str = "[0 2 -2 0 0 0 0]";
    /// Static pressure in pascals (compressible solvers such as rhoSimpleFoam).
    pub const PASCALS: &str = "[1 -1 -2 0 0 0 0]";

    fn vertex_index(i: usize, j: usize, k: usize) -> usize {
        i + j * (NX + 1) + k * (NX + 1) * (NY + 1)
    }

    fn cell_index(i: usize, j: usize, k: usize) -> usize {
        i + j * NX + k * NX * NY
    }

    fn header(class: &str, object: &str) -> String {
        format!(
            "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n// * * * * * * * //\n\n"
        )
    }

    fn write_foam_list(path: &Path, class: &str, items: &[String]) {
        let object = path.file_name().unwrap().to_string_lossy().to_string();
        let mut text = header(class, &object);
        text.push_str(&format!("{}\n(\n", items.len()));
        for item in items {
            text.push_str(item);
            text.push('\n');
        }
        text.push_str(")\n");
        std::fs::write(path, text).unwrap();
    }

    /// Every cell centre of the grid, in cell order.
    pub fn cell_centres() -> Vec<[f64; 3]> {
        let mut out = Vec::new();
        for k in 0..NZ {
            for j in 0..NY {
                for i in 0..NX {
                    out.push([i as f64 + 0.5, j as f64 + 0.5, k as f64 + 0.5]);
                }
            }
        }
        out
    }

    /// How many boundary faces the grid has (each drawn as two triangles).
    pub const BOUNDARY_FACES: usize = 2 * (NY * NZ + NX * NZ + NX * NY);

    /// Writes a complete solved case into `case_dir`: an `NX` x `NY` x `NZ` grid of unit hex
    /// cells (`constant/polyMesh` with a boundary whose `walls` patch at y = 0 is the only
    /// `type wall;` patch), `system/controlDict` naming `application`, `nu` in
    /// `constant/transportProperties`, the initial-conditions directory `0`, and the final
    /// time directory `1000` holding `p` (with `p_dims`) and `U` evaluated at every cell
    /// centre.
    pub fn write_grid_case(
        case_dir: &Path,
        application: &str,
        p_dims: &str,
        p_of: impl Fn([f64; 3]) -> f64,
        u_of: impl Fn([f64; 3]) -> [f64; 3],
    ) {
        let point_count = (NX + 1) * (NY + 1) * (NZ + 1);
        let mut points = vec![[0.0_f64; 3]; point_count];
        for k in 0..=NZ {
            for j in 0..=NY {
                for i in 0..=NX {
                    points[vertex_index(i, j, k)] = [i as f64, j as f64, k as f64];
                }
            }
        }
        let mut faces: Vec<Vec<usize>> = Vec::new();
        let mut owner: Vec<usize> = Vec::new();
        let mut neighbour: Vec<usize> = Vec::new();
        for k in 0..NZ {
            for j in 0..NY {
                for i in 1..NX {
                    faces.push(vec![
                        vertex_index(i, j, k),
                        vertex_index(i, j + 1, k),
                        vertex_index(i, j + 1, k + 1),
                        vertex_index(i, j, k + 1),
                    ]);
                    owner.push(cell_index(i - 1, j, k));
                    neighbour.push(cell_index(i, j, k));
                }
            }
        }
        for k in 0..NZ {
            for j in 1..NY {
                for i in 0..NX {
                    // Normal +y, out of the owner (the cell below), as OpenFOAM orders faces.
                    faces.push(vec![
                        vertex_index(i, j, k),
                        vertex_index(i, j, k + 1),
                        vertex_index(i + 1, j, k + 1),
                        vertex_index(i + 1, j, k),
                    ]);
                    owner.push(cell_index(i, j - 1, k));
                    neighbour.push(cell_index(i, j, k));
                }
            }
        }
        let mut patches = Vec::new();
        let start = faces.len();
        for k in 0..NZ {
            for j in 0..NY {
                faces.push(vec![
                    vertex_index(0, j, k),
                    vertex_index(0, j, k + 1),
                    vertex_index(0, j + 1, k + 1),
                    vertex_index(0, j + 1, k),
                ]);
                owner.push(cell_index(0, j, k));
            }
        }
        patches.push(("inlet", "patch", start, faces.len() - start));
        let start = faces.len();
        for k in 0..NZ {
            for j in 0..NY {
                faces.push(vec![
                    vertex_index(NX, j, k),
                    vertex_index(NX, j + 1, k),
                    vertex_index(NX, j + 1, k + 1),
                    vertex_index(NX, j, k + 1),
                ]);
                owner.push(cell_index(NX - 1, j, k));
            }
        }
        patches.push(("outlet", "patch", start, faces.len() - start));
        let start = faces.len();
        for k in 0..NZ {
            for i in 0..NX {
                faces.push(vec![
                    vertex_index(i, 0, k),
                    vertex_index(i + 1, 0, k),
                    vertex_index(i + 1, 0, k + 1),
                    vertex_index(i, 0, k + 1),
                ]);
                owner.push(cell_index(i, 0, k));
            }
        }
        patches.push(("walls", "wall", start, faces.len() - start));
        let start = faces.len();
        for k in 0..NZ {
            for i in 0..NX {
                faces.push(vec![
                    vertex_index(i, NY, k),
                    vertex_index(i, NY, k + 1),
                    vertex_index(i + 1, NY, k + 1),
                    vertex_index(i + 1, NY, k),
                ]);
                owner.push(cell_index(i, NY - 1, k));
            }
        }
        patches.push(("top", "patch", start, faces.len() - start));
        let start = faces.len();
        for &(k, owner_k) in &[(0, 0), (NZ, NZ - 1)] {
            for j in 0..NY {
                for i in 0..NX {
                    let mut face = vec![
                        vertex_index(i, j, k),
                        vertex_index(i + 1, j, k),
                        vertex_index(i + 1, j + 1, k),
                        vertex_index(i, j + 1, k),
                    ];
                    // Outward, as OpenFOAM orders every boundary face: -z at the back.
                    if k == 0 {
                        face.reverse();
                    }
                    faces.push(face);
                    owner.push(cell_index(i, j, owner_k));
                }
            }
        }
        patches.push(("frontAndBack", "empty", start, faces.len() - start));

        let dir = case_dir.join("constant").join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        let point_lines: Vec<String> = points
            .iter()
            .map(|p| format!("({} {} {})", p[0], p[1], p[2]))
            .collect();
        write_foam_list(&dir.join("points"), "vectorField", &point_lines);
        let face_lines: Vec<String> = faces
            .iter()
            .map(|f| {
                let ids: Vec<String> = f.iter().map(|i| i.to_string()).collect();
                format!("{}({})", f.len(), ids.join(" "))
            })
            .collect();
        write_foam_list(&dir.join("faces"), "faceList", &face_lines);
        let owner_lines: Vec<String> = owner.iter().map(|o| o.to_string()).collect();
        write_foam_list(&dir.join("owner"), "labelList", &owner_lines);
        let neighbour_lines: Vec<String> = neighbour.iter().map(|n| n.to_string()).collect();
        write_foam_list(&dir.join("neighbour"), "labelList", &neighbour_lines);
        let mut boundary = header("polyBoundaryMesh", "boundary");
        boundary.push_str(&format!("{}\n(\n", patches.len()));
        for (name, patch_type, start_face, n_faces) in &patches {
            boundary.push_str(&format!(
                "    {name}\n    {{\n        type {patch_type};\n        nFaces {n_faces};\n        startFace {start_face};\n    }}\n"
            ));
        }
        boundary.push_str(")\n");
        std::fs::write(dir.join("boundary"), boundary).unwrap();

        std::fs::write(
            case_dir.join("constant/transportProperties"),
            format!(
                "{}transportModel  Newtonian;\nnu              [0 2 -1 0 0 0 0] {NU};\n",
                header("dictionary", "transportProperties")
            ),
        )
        .unwrap();
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        std::fs::write(
            case_dir.join("system/controlDict"),
            format!(
                "{}application     {application};\nstartFrom       latestTime;\nendTime         1000;\n",
                header("dictionary", "controlDict")
            ),
        )
        .unwrap();

        let centres = cell_centres();
        for (time, final_values) in [("0", false), ("1000", true)] {
            let time_dir = case_dir.join(time);
            std::fs::create_dir_all(&time_dir).unwrap();
            let mut p_text = header("volScalarField", "p");
            p_text.push_str(&format!("dimensions      {p_dims};\n\n"));
            let mut u_text = header("volVectorField", "U");
            u_text.push_str("dimensions      [0 1 -1 0 0 0 0];\n\n");
            if final_values {
                p_text.push_str(&format!(
                    "internalField   nonuniform List<scalar>\n{}\n(\n",
                    centres.len()
                ));
                u_text.push_str(&format!(
                    "internalField   nonuniform List<vector>\n{}\n(\n",
                    centres.len()
                ));
                for c in &centres {
                    p_text.push_str(&format!("{}\n", p_of(*c)));
                    let u = u_of(*c);
                    u_text.push_str(&format!("({} {} {})\n", u[0], u[1], u[2]));
                }
                p_text.push_str(")\n;\n");
                u_text.push_str(")\n;\n");
            } else {
                p_text.push_str("internalField   uniform 0;\n");
                u_text.push_str("internalField   uniform (0 0 0);\n");
            }
            p_text.push_str(
                "\nboundaryField\n{\n    walls\n    {\n        type zeroGradient;\n    }\n}\n",
            );
            u_text
                .push_str("\nboundaryField\n{\n    walls\n    {\n        type noSlip;\n    }\n}\n");
            std::fs::write(time_dir.join("p"), p_text).unwrap();
            std::fs::write(time_dir.join("U"), u_text).unwrap();
        }
    }

    /// The linear reference fields the point-readout tests use: affine in x and y, so the
    /// linear reconstruction at any point is exact.
    pub fn linear_p(c: [f64; 3]) -> f64 {
        100.0 + 0.2 * c[0] + 0.3 * c[1]
    }

    pub fn linear_u(c: [f64; 3]) -> [f64; 3] {
        [1.0 + 0.1 * c[0], 2.0 - 0.1 * c[1], 0.0]
    }

    /// Splits the grid's single `walls` patch (the `NX` faces at y = 0, in x order) into
    /// consecutive named wall patches of the given face counts — e.g. "wing" and "fuselage".
    pub fn split_wall_patch(case_dir: &Path, parts: &[(&str, usize)]) {
        let path = case_dir.join("constant/polyMesh/boundary");
        let text = std::fs::read_to_string(&path).unwrap();
        let entry_start = text.find("    walls\n").expect("the walls patch");
        let entry_end = entry_start + text[entry_start..].find("    }\n").unwrap() + 6;
        let entry = &text[entry_start..entry_end];
        let start_face: usize = entry
            .split("startFace ")
            .nth(1)
            .and_then(|s| s.split(';').next())
            .and_then(|s| s.trim().parse().ok())
            .expect("startFace");
        assert_eq!(parts.iter().map(|(_, n)| n).sum::<usize>(), NX * NZ);
        let mut replacement = String::new();
        let mut next = start_face;
        for (name, n_faces) in parts {
            replacement.push_str(&format!(
                "    {name}\n    {{\n        type wall;\n        nFaces {n_faces};\n        startFace {next};\n    }}\n"
            ));
            next += n_faces;
        }
        let count_before = "\n5\n(\n";
        let count_after = format!("\n{}\n(\n", 4 + parts.len());
        let new_text = format!(
            "{}{}{}",
            &text[..entry_start],
            replacement,
            &text[entry_end..]
        )
        .replacen(count_before, &count_after, 1);
        std::fs::write(path, new_text).unwrap();
    }

    /// The two on-disk layouts of the `forces` function object's output.
    #[derive(Clone, Copy, Debug)]
    pub enum ForcesLayout {
        /// OpenFOAM 11: one `forces.dat`, nested parentheses.
        Nested,
        /// OpenFOAM v2406 (ESI): flat `force.dat` + `moment.dat`.
        Flat,
    }

    /// One patch's forces output under `postProcessing/<patch>_forces/0/` (the run's start
    /// time, as OpenFOAM names it): an earlier (time 500) row, then the final (time 1000) row
    /// `force`/`moment` = (pressure, viscous); porous is zero.
    pub fn write_forces_output(
        case_dir: &Path,
        patch: &str,
        layout: ForcesLayout,
        force: ([f64; 3], [f64; 3]),
        moment: ([f64; 3], [f64; 3]),
    ) {
        let dir = case_dir
            .join("postProcessing")
            .join(format!("{patch}_forces"))
            .join("0");
        std::fs::create_dir_all(&dir).unwrap();
        let v = |a: [f64; 3]| format!("{} {} {}", a[0], a[1], a[2]);
        let sum = |p: [f64; 3], q: [f64; 3]| [p[0] + q[0], p[1] + q[1], p[2] + q[2]];
        match layout {
            ForcesLayout::Nested => {
                std::fs::write(
                    dir.join("forces.dat"),
                    format!(
                        "# Forces\n# CofR : (0 0 0)\n# Time forces(pressure viscous porous) moment(pressure viscous porous)\n\
                         500\t((9 9 9) (9 9 9) (0 0 0)) ((9 9 9) (9 9 9) (0 0 0))\n\
                         1000\t(({}) ({}) (0 0 0)) (({}) ({}) (0 0 0))\n",
                        v(force.0),
                        v(force.1),
                        v(moment.0),
                        v(moment.1)
                    ),
                )
                .unwrap();
            }
            ForcesLayout::Flat => {
                for (file, (p, q)) in [("force.dat", force), ("moment.dat", moment)] {
                    std::fs::write(
                        dir.join(file),
                        format!(
                            "# {file}\n# Time total_x total_y total_z pressure_x pressure_y pressure_z viscous_x viscous_y viscous_z porous_x porous_y porous_z\n\
                             500\t9 9 9 9 9 9 9 9 9 0 0 0\n\
                             1000\t{}\t{}\t{}\t0 0 0\n",
                            v(sum(p, q)),
                            v(p),
                            v(q)
                        ),
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// F10 (full-app test): a body inside the domain is found in 3D, in a 2D case (walls
    /// across the whole span) and in a half model on its symmetry plane; a channel whose walls
    /// are the domain is not.
    #[test]
    fn test_f10_a_body_inside_the_domain_is_found() {
        use post_processing::poly_mesh::{BoundaryFace, PatchFaces, PolyMesh};
        // A domain box (as the points of one far-field face per corner) and one wall face
        // whose corners are `wall`.
        fn mesh(wall: [[f64; 3]; 2]) -> PolyMesh {
            let mut points = vec![[-10.0, -10.0, -1.0], [10.0, 10.0, 1.0]];
            let [a, b] = wall;
            points.extend([a, [b[0], a[1], a[2]], b, [a[0], b[1], b[2]]]);
            PolyMesh {
                points,
                boundary_faces: vec![
                    BoundaryFace {
                        vertices: vec![0, 1],
                        owner_cell: 0,
                    },
                    BoundaryFace {
                        vertices: vec![2, 3, 4, 5],
                        owner_cell: 0,
                    },
                ],
                patches: vec![
                    PatchFaces {
                        name: "farfield".into(),
                        patch_type: "patch".into(),
                        first: 0,
                        count: 1,
                    },
                    PatchFaces {
                        name: "body".into(),
                        patch_type: "wall".into(),
                        first: 1,
                        count: 1,
                    },
                ],
                ..Default::default()
            }
        }
        let body = super::enclosed_wall_faces(&mesh([[-1.0, -1.0, -0.5], [1.0, 1.0, 0.5]]));
        assert_eq!(body, Some(vec![false, true]));
        // 2D: the cylinder spans the whole depth.
        assert!(super::enclosed_wall_faces(&mesh([[-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]])).is_some());
        // A half wing on the y = -10 symmetry plane.
        assert!(
            super::enclosed_wall_faces(&mesh([[-1.0, -10.0, -0.5], [1.0, 2.0, 0.5]])).is_some()
        );
        // A channel: the walls reach every side.
        assert!(
            super::enclosed_wall_faces(&mesh([[-10.0, -10.0, -1.0], [10.0, 10.0, 1.0]])).is_none()
        );
        // A wall in a corner, touching two sides, is not a body in the flow either.
        assert!(
            super::enclosed_wall_faces(&mesh([[-10.0, -10.0, -0.5], [1.0, 1.0, 0.5]])).is_none()
        );
    }

    /// NUM-04: the check's summary names the percentage and, when faces are out, the fix.
    #[test]
    fn test_num_04_wall_check_summary_names_percentage_and_fix() {
        let s = super::wall_check_summary(1000, 149, 14.9);
        assert!(
            s.starts_with("149 of 1000 wall faces (14.9 %) have y+ outside"),
            "{s}"
        );
        assert!(s.contains("Mesh tab") && s.contains("Case Setup"), "{s}");
        assert!(super::wall_check_summary(5, 0, 0.0).starts_with("All 5 wall faces"));
        assert!(super::wall_check_summary(0, 0, 0.0).contains("nothing was checked"));
    }

    use super::fixtures::{self, linear_p, linear_u, KINEMATIC, PASCALS};

    /// Issue #151: an unreadable or still-being-written file is named in the banner, with its
    /// cause and the next action — not folded into "the time directory is incomplete".
    #[test]
    fn test_issue_151_unreadable_and_incomplete_files_are_named_in_the_banner() {
        let unreadable = load_error_banner(CaseLoadError::Unreadable {
            file: "1000/U".into(),
            detail: "Access is denied. (os error 5)".into(),
        });
        assert!(
            unreadable.problem.contains("1000/U"),
            "{}",
            unreadable.problem
        );
        assert!(
            unreadable.problem.contains("Access is denied"),
            "{}",
            unreadable.problem
        );
        assert!(
            !unreadable.problem.contains("incomplete"),
            "{}",
            unreadable.problem
        );
        assert!(unreadable.next_action.contains("read the case folder"));
        let incomplete = load_error_banner(CaseLoadError::IncompleteFile {
            file: "1000/p".into(),
            detail: "it holds 3 values but the mesh has 4 cells".into(),
        });
        assert!(
            incomplete.problem.contains("1000/p is incomplete"),
            "{}",
            incomplete.problem
        );
        assert!(incomplete.next_action.contains("Wait for the run"));
        // A permanent mismatch must not tell the user to wait.
        let mismatched = load_error_banner(CaseLoadError::Mismatched {
            file: "1000/p".into(),
            detail: "it holds 3 values but the mesh has 4 cells".into(),
        });
        assert!(
            mismatched
                .problem
                .contains("1000/p does not match the mesh"),
            "{}",
            mismatched.problem
        );
        assert!(!mismatched.next_action.contains("Wait"));
        assert!(mismatched.next_action.contains("Run the case again"));
        assert!(mismatched.next_action.contains("constant/polyMesh"));
    }
    use super::*;
    use std::sync::atomic::AtomicU32;

    fn unique_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "orion-post-processing-screen-test-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    impl PostProcessing {
        /// Opens `case_dir` as a run from outside the application and waits for the load.
        fn open_now(&mut self, case_dir: &Path, case_name: &str) {
            self.open(case_dir, case_name, RunSignal::NoRecord, Instant::now());
            self.wait_for_load();
        }
    }

    /// The `FoamFile` header every real OpenFOAM mesh and field file starts with.
    fn foam_header(class: &str, object: &str) -> String {
        format!(
            "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
        )
    }

    fn write_poly_mesh(case_dir: &Path) {
        let dir = case_dir.join("constant").join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        // Every real OpenFOAM mesh and field file starts with a `FoamFile` header.
        let with_header =
            |object: &str, body: &str| format!("{}{body}", foam_header("dictionary", object));
        std::fs::write(
            dir.join("points"),
            with_header(
                "points",
                "8\n(\n(0 0 0)\n(1 0 0)\n(1 1 0)\n(0 1 0)\n(0 0 1)\n(1 0 1)\n(1 1 1)\n(0 1 1)\n)\n",
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("faces"),
            with_header("faces", "1\n(\n4(0 1 2 3)\n)\n"),
        )
        .unwrap();
        std::fs::write(dir.join("owner"), with_header("owner", "1\n(\n0\n)\n")).unwrap();
        std::fs::write(dir.join("neighbour"), with_header("neighbour", "0\n(\n)\n")).unwrap();
    }

    fn write_fields(time_dir: &Path) {
        std::fs::create_dir_all(time_dir).unwrap();
        std::fs::write(
            time_dir.join("p"),
            format!(
                "{}dimensions [1 -1 -2 0 0 0 0];\ninternalField nonuniform List<scalar>\n1\n(\n-142.3\n)\n;",
                foam_header("volScalarField", "p")
            ),
        )
        .unwrap();
        std::fs::write(
            time_dir.join("U"),
            format!(
                "{}dimensions [0 1 -1 0 0 0 0];\ninternalField nonuniform List<vector>\n1\n(\n(18.1 0.2 -0.4)\n)\n;",
                foam_header("volVectorField", "U")
            ),
        )
        .unwrap();
    }

    fn converged_record(case_dir: &Path, status: RunStatusRecord) -> RunHistory {
        let mut history = RunHistory::default();
        history.push(run_control::history::RunRecord {
            inputs: None,
            id: "run-1".to_string(),
            started_at: "2026-11-18T09:00:00Z".to_string(),
            status,
            source: run_control::history::RunSource::Interactive,
            log_path: None,
            locked: false,
            case_dir: Some(case_dir.to_path_buf()),
            final_iteration: Some(1204),
            solver_process: None,
            summary: Default::default(),
        });
        history
    }

    /// TOR-05-QgkX7gX: no record and nothing past `0` on disk is Empty; a record whose latest
    /// run is still running (or failed) is Empty even with complete fields on disk; a
    /// converged record opens.
    #[test]
    fn test_sync_is_empty_until_the_latest_run_has_converged() {
        let case_dir = unique_dir("no-run");
        std::fs::create_dir_all(case_dir.join("0")).unwrap();
        let mut screen = PostProcessing::default();
        screen.sync(&case_dir, "demo", RunSignal::NoRecord, true, Instant::now());
        assert_eq!(screen.state, ScreenState::Empty);

        fixtures::write_grid_case(&case_dir, "simpleFoam", KINEMATIC, linear_p, linear_u);
        for status in [RunStatusRecord::Running, RunStatusRecord::Failed] {
            let signal = RunSignal::from_history(&converged_record(&case_dir, status), &case_dir);
            screen.sync(&case_dir, "demo", signal, true, Instant::now());
            assert_eq!(screen.state, ScreenState::Empty, "{status:?}");
        }
        let signal = RunSignal::from_history(
            &converged_record(&case_dir, RunStatusRecord::Converged),
            &case_dir,
        );
        screen.sync(&case_dir, "demo", signal, false, Instant::now());
        assert_eq!(screen.state, ScreenState::Loading);
        screen.wait_for_load();
        assert_eq!(screen.state, ScreenState::Populated);
        assert_eq!(screen.run_line(), "Run 1 · Converged at iteration 1,204");

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// A transient run never meets residual targets: it ends Finished at its end time. Its
    /// results open (with a run line that says it finished), while a stopped run stays Empty.
    #[test]
    fn test_a_finished_run_opens_and_a_stopped_run_does_not() {
        let case_dir = unique_dir("finished-run");
        fixtures::write_grid_case(&case_dir, "simpleFoam", KINEMATIC, linear_p, linear_u);
        let mut screen = PostProcessing::default();
        let stopped = RunSignal::from_history(
            &converged_record(&case_dir, RunStatusRecord::Stopped),
            &case_dir,
        );
        screen.sync(&case_dir, "demo", stopped, true, Instant::now());
        assert_eq!(screen.state, ScreenState::Empty);

        let finished = RunSignal::from_history(
            &converged_record(&case_dir, RunStatusRecord::Finished),
            &case_dir,
        );
        screen.sync(&case_dir, "demo", finished, true, Instant::now());
        screen.wait_for_load();
        assert_eq!(screen.state, ScreenState::Populated);
        assert!(
            !screen.run.converged(),
            "a finished run is not reported as converged"
        );

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// NUM-17 acceptance: a field with an injected negative value is found, its cells are marked
    /// in the viewport at their centres, and the check is on screen and in the report.
    #[test]
    fn test_num_17_injected_negative_temperature_is_found_and_its_cell_shown() {
        let case_dir = unique_dir("num17");
        fixtures::write_grid_case(&case_dir, "rhoSimpleFoam", PASCALS, linear_p, linear_u);
        let n = fixtures::NX * fixtures::NY * fixtures::NZ;
        let mut t: Vec<String> = vec!["300".to_string(); n];
        t[7] = "-12.5".to_string();
        std::fs::write(
            case_dir.join("1000/T"),
            format!(
                "{}dimensions [0 0 0 1 0 0 0];\ninternalField nonuniform List<scalar>\n{n}\n(\n{}\n)\n;",
                foam_header("volScalarField", "T"),
                t.join("\n")
            ),
        )
        .unwrap();

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "grid");
        assert_eq!(screen.state, ScreenState::Populated);
        let report = screen.nonphysical.clone().expect("checked on load");
        assert_eq!(report.findings.len(), 1, "{report:?}");
        assert_eq!(report.findings[0].cells, vec![7]);
        assert_eq!(
            screen.flagged_cell_centres(),
            vec![fixtures::cell_centres()[7]]
        );
        assert!(screen.field_names().iter().any(|i: &String| i == "T"));
        assert!(screen
            .report_preview_lines()
            .iter()
            .any(|i: &String| i == "Non-physical value check: 1 problem found."));
        let text = screen.report_text();
        assert!(
            text.contains("Negative temperature in T: 1 cell, lowest -12.5."),
            "{text}"
        );

        // On screen: the verdict, the finding and the viewport switch.
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                screen.render_nonphysical_check(ui);
                screen.render_nonphysical_details(ui);
            });
        });
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                texts.push(t.galley.text().to_string());
            }
        }
        for wanted in [
            "Non-physical value check: 1 problem found.",
            "Negative temperature in T: 1 cell, lowest -12.5.",
            MACH_LIMIT_LABEL.get(),
            SHOW_FLAGGED_CELLS_LABEL.get(),
        ] {
            assert!(texts.iter().any(|t| t == wanted), "{wanted} in {texts:?}");
        }

        // A higher Mach limit re-checks; the clean case says so.
        std::fs::write(
            case_dir.join("1000/T"),
            format!(
                "{}dimensions [0 0 0 1 0 0 0];\ninternalField uniform 300;\n",
                foam_header("volScalarField", "T")
            ),
        )
        .unwrap();
        screen.open_now(&case_dir, "grid");
        assert!(screen.nonphysical.as_ref().unwrap().is_clean());
        assert!(screen.flagged_cell_centres().is_empty());
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// Issue #151: a field file with no `dimensions` entry says its units are unknown, why, and
    /// which file (relative to the case), instead of guessing a unit.
    #[test]
    fn test_issue_151_a_field_without_dimensions_says_its_units_are_unknown() {
        let case_dir = unique_dir("no-dimensions");
        write_poly_mesh(&case_dir);
        write_fields(&case_dir.join("1000"));
        std::fs::write(
            case_dir.join("1000/p"),
            format!(
                "{}internalField nonuniform List<scalar>\n1\n(\n-142.3\n)\n;",
                foam_header("volScalarField", "p")
            ),
        )
        .unwrap();

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "plane.stl");
        assert_eq!(screen.state, ScreenState::Populated);
        let lines = screen.field_summary_lines();
        let p = lines.iter().find(|l| l.starts_with("p:")).unwrap();
        assert!(
            p.contains("units unknown: 1000/p has no dimensions entry"),
            "{p}"
        );
        assert!(!p.contains(case_dir.to_str().unwrap()), "{p}");
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-jOrfkkV: a case built entirely outside the application (no app metadata) opens,
    /// its fields are summarised with their own units, and its boundary surface is coloured.
    #[test]
    fn test_open_reads_an_externally_built_case() {
        let case_dir = unique_dir("external");
        write_poly_mesh(&case_dir);
        write_fields(&case_dir.join("1000"));

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "plane.stl");
        assert_eq!(screen.state, ScreenState::Populated);
        assert_eq!(screen.cell_count(), 1);
        assert_eq!(
            screen.field_summary_lines(),
            vec![
                "p: min -142.3 · max -142.3 · mean -142.3 Pa".to_string(),
                format!(
                    "|U|: min {0} · max {0} · mean {0} m/s",
                    format_number((18.1f64 * 18.1 + 0.2 * 0.2 + 0.4 * 0.4).sqrt())
                ),
            ]
        );
        let (mesh, colors) = screen.take_mesh_update().expect("a surface to draw");
        assert_eq!(mesh.triangles.len(), 2);
        assert_eq!(colors.len(), 2);
        assert!(screen.take_mesh_update().is_none(), "handed over once");

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-z7SkUGs (unit): a ray through a known point of the cut plane reads the affine
    /// reference fields' exact values there, in the fields' own units.
    #[test]
    fn test_pick_on_ray_reads_the_exact_value_at_the_point() {
        let case_dir = unique_dir("pick");
        fixtures::write_grid_case(&case_dir, "simpleFoam", KINEMATIC, linear_p, linear_u);
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "grid");
        screen.add_cut_plane();
        assert_eq!(screen.cut_plane_text().as_deref(), Some("z = 0.5 m"));

        screen.pick_on_ray([2.25, 1.25, 10.0], [0.0, 0.0, -1.0]);
        assert_eq!(
            screen.point_readout().as_deref(),
            Some("Point (2.25, 1.25, 0.50) · p = 100.825 m²/s² · U = (1.225, 1.875, 0) m/s")
        );

        // A ray missing the plane's in-mesh rectangle picks nothing and says so.
        screen.pick_on_ray([20.0, 1.25, 10.0], [0.0, 0.0, -1.0]);
        assert_eq!(screen.picked_point, None);
        assert!(screen.pick_message.is_some());

        // Keyboard alternative: the plane centre.
        screen.pick_plane_centre();
        assert_eq!(screen.picked_point, Some([2.5, 1.0, 0.5]));

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-07-6iiNBJ9 (unit): a credibility record attached from History & Trust is shown in
    /// the Report Preview and written, after the case and field lines, into the exported file.
    #[test]
    fn test_tor_07_6iinbj9_exported_report_includes_attached_credibility() {
        let case_dir = unique_dir("report-credibility");
        fixtures::write_grid_case(&case_dir, "simpleFoam", KINEMATIC, linear_p, linear_u);
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "grid");
        let lines = vec![
            "Credibility record — run run-1".to_string(),
            "Validation basis: Not Done".to_string(),
        ];
        screen.attached_credibility = Some(lines.clone());

        let preview = screen.report_preview_lines();
        assert_eq!(preview[0], screen.case_line());
        let path = case_dir.join("report.txt");
        screen.export_report_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let summary = text.find("Field summary").expect("field summary");
        for line in &lines {
            assert!(preview.contains(line), "preview is missing '{line}'");
            let at = text
                .find(line.as_str())
                .expect("line in the exported report");
            assert!(at > summary, "credibility comes after the field lines");
        }
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MIL-03: the exported report carries the configuration identity — ORION version and
    /// build, OpenFOAM, the WSL2 distribution and the case inputs' SHA-256 — and a
    /// one-character change in an input file changes the hash.
    #[test]
    fn test_mil_03_exported_report_carries_the_configuration_identity() {
        let case_dir = unique_dir("report-identity");
        fixtures::write_grid_case(&case_dir, "simpleFoam", KINEMATIC, linear_p, linear_u);
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "grid");
        screen.chosen_installation = Some(wsl2_bridge::OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            wsl2_bridge::OpenFoamVersion::V11,
        ));
        let path = case_dir.join("report.txt");
        screen.export_report_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let version = format!(
            "ORION: v{} (build {})",
            env!("CARGO_PKG_VERSION"),
            crate::BUILD_ID
        );
        for part in [
            "Configuration identity:",
            version.as_str(),
            "OpenFOAM: OpenFOAM 11 (chosen in Settings > OpenFOAM)",
            "WSL2 distribution: Ubuntu",
            "Case inputs SHA-256 (0/, constant/, system/): ",
        ] {
            assert!(text.contains(part), "missing '{part}' in {text}");
        }
        let hash = |t: &str| {
            t.lines()
                .find_map(|l| {
                    l.trim()
                        .strip_prefix("Case inputs SHA-256 (0/, constant/, system/): ")
                })
                .unwrap()
                .to_string()
        };
        let before = hash(&text);
        assert_eq!(before.len(), 64);
        let control = case_dir.join("system/controlDict");
        let mut dict = std::fs::read_to_string(&control).unwrap();
        dict.push(' ');
        std::fs::write(&control, dict).unwrap();
        screen.export_report_to(&path).unwrap();
        assert_ne!(before, hash(&std::fs::read_to_string(&path).unwrap()));
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MIL-07: the exported report carries the project's marking (statement D and the export
    /// warning at the top, the CUI banner at both ends); with no marking it carries none.
    #[test]
    fn test_mil_07_exported_report_carries_the_marking() {
        use project_store::marking::{Distribution, HandlingMarking, EXPORT_CONTROL_WARNING};
        let case_dir = unique_dir("report-marked");
        fixtures::write_grid_case(&case_dir, "rhoSimpleFoam", PASCALS, linear_p, linear_u);
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "grid");
        let path = case_dir.join("report.txt");
        screen.export_report_to(&path).unwrap();
        let plain = std::fs::read_to_string(&path).unwrap();
        assert!(!plain.contains("DISTRIBUTION STATEMENT"), "{plain}");
        assert!(!plain.contains("CUI"), "{plain}");

        screen.marking = HandlingMarking {
            distribution: Some(Distribution::D),
            reason: "Critical Technology".into(),
            date: "13 Dec 2026".into(),
            office: "AFRL/RQ".into(),
            export_control: true,
            cui: true,
        };
        screen.export_report_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("CUI\nDISTRIBUTION STATEMENT D."), "{text}");
        assert!(text.contains(EXPORT_CONTROL_WARNING), "{text}");
        assert!(text.ends_with("\nCUI\n"), "{text}");
        assert!(text.contains("Case: grid, rhoSimpleFoam"), "{text}");
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-7Bqk6Wh (unit): the report holds the case values and metadata; without a picked
    /// point it says so; a missing solver name is refused with the fix.
    #[test]
    fn test_export_report_to_writes_values_and_metadata() {
        let case_dir = unique_dir("report");
        fixtures::write_grid_case(&case_dir, "rhoSimpleFoam", PASCALS, linear_p, linear_u);
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "grid");
        screen.add_cut_plane();

        let path = case_dir.join("report.txt");
        screen.export_report_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("Case: grid, rhoSimpleFoam, 10 cells.\n"),
            "{text}"
        );
        assert!(text.contains("Cut plane: z = 0.5 m\n"), "{text}");
        assert!(
            text.contains("  p: min 100.25 · max 101.35 · mean 100.8 Pa\n"),
            "{text}"
        );
        assert!(text.contains("Point readout: no point picked on the cut plane.\n"));
        assert!(!text.contains("Point ("), "no fabricated origin");

        std::fs::write(
            case_dir.join("system/controlDict"),
            "startFrom latestTime;\n",
        )
        .unwrap();
        screen.retry(Instant::now());
        screen.wait_for_load();
        let banner = screen.export_report_to(&path).unwrap_err();
        assert_eq!(
            banner.problem,
            "Could not export the report: the solver is unknown (system/controlDict has no \
             application entry)."
        );
        assert_eq!(screen.report_banner, Some(banner));

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-NdYX1ws: a time directory with a truncated field file shows the named error with
    /// Retry, and Retry re-reads the same case directory.
    #[test]
    fn test_incomplete_time_directory_shows_named_error_with_retry() {
        let case_dir = unique_dir("incomplete");
        write_poly_mesh(&case_dir);
        let time_dir = case_dir.join("500");
        std::fs::create_dir_all(&time_dir).unwrap();
        std::fs::write(
            time_dir.join("p"),
            "internalField nonuniform List<scalar>\n1\n(\n-142.3\n",
        )
        .unwrap(); // truncated: never closes the list.

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "plane.stl");
        assert_eq!(screen.state, ScreenState::Error);
        let banner = screen.error.clone().expect("error banner should be set");
        assert_eq!(
            banner.display_text(),
            "Could not read the case: 500/U is incomplete: the file is not in the time \
             directory (OpenFOAM may not have written it yet). Wait for the run to finish \
             writing it, then retry."
        );
        assert_eq!(banner.action_label, "Retry");

        // Retry: fix the file, re-open the same case_dir, now succeeds.
        write_fields(&time_dir);
        screen.retry(Instant::now());
        screen.wait_for_load();
        assert_eq!(screen.state, ScreenState::Populated);

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// Issue #134: a final time named by `.orion-reconstructing` that is not a whole copy of
    /// the processor results is refused with its own message (not shown as the result) — even
    /// though its `U` and `p` are complete — and once the time is whole (the marker is stale
    /// after a crash and a by-hand reconstruct), it loads.
    #[test]
    fn test_issue_134_a_marked_partial_final_time_is_not_shown_as_the_result() {
        let case_dir = unique_dir("marked-partial");
        write_poly_mesh(&case_dir);
        write_fields(&case_dir.join("500"));
        write_fields(&case_dir.join("processor0").join("500"));
        std::fs::write(
            case_dir.join("processor0/500/phi"),
            "x
// ****
",
        )
        .unwrap();
        std::fs::write(
            case_dir.join(post_processing::reconstruct_marker::MARKER),
            "500",
        )
        .unwrap();

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "plane.stl");
        assert_eq!(screen.state, ScreenState::Error);
        assert_eq!(
            screen.error.clone().unwrap().display_text(),
            "Could not read the result fields: the final time is still being reconstructed, or a \
             reconstruct was stopped before it finished. Wait for the run to finish, or click \
             Resume on Run & Monitor to reconstruct it again, then retry."
        );

        // The same time, whole (reconstructed by hand): the stale marker no longer blocks it.
        std::fs::write(
            case_dir.join("500/phi"),
            "x
// ****
",
        )
        .unwrap();
        screen.retry(Instant::now());
        screen.wait_for_load();
        assert_eq!(screen.state, ScreenState::Populated);
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-NdYX1ws caveat: `p` written but `U` not yet is incomplete, not Populated.
    #[test]
    fn test_time_directory_with_p_but_no_u_is_incomplete() {
        let case_dir = unique_dir("p-only");
        write_poly_mesh(&case_dir);
        write_fields(&case_dir.join("1000"));
        std::fs::remove_file(case_dir.join("1000/U")).unwrap();

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "plane.stl");
        assert_eq!(screen.state, ScreenState::Error);
        assert_eq!(
            screen.error.as_ref().unwrap().problem,
            "Could not read the case: 1000/U is incomplete: the file is not in the time directory (OpenFOAM may not have written it yet)."
        );
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// A missing mesh, a damaged mesh, and a decomposed-only run each get their own message
    /// and fix — not "the time directory is incomplete".
    #[test]
    fn test_mesh_and_decomposed_failures_are_named_accurately() {
        let case_dir = unique_dir("named-failures");
        write_fields(&case_dir.join("1000"));
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "plane.stl");
        assert_eq!(
            screen.error.as_ref().unwrap().display_text(),
            "Could not read the mesh: the case has no constant/polyMesh. Mesh the case on the \
             Mesh tab, then retry."
        );

        write_poly_mesh(&case_dir);
        std::fs::write(
            case_dir.join("constant/polyMesh/owner"),
            format!("{}1\n(\n", foam_header("labelList", "owner")),
        )
        .unwrap();
        screen.retry(Instant::now());
        screen.wait_for_load();
        assert_eq!(
            screen.error.as_ref().unwrap().display_text(),
            "Could not read the case: constant/polyMesh/owner is incomplete: the list is not \
             closed with ')'. Wait for the run to finish writing it, then retry."
        );

        // Issue #151: a mesh file with no FoamFile header is damaged, named by its path inside
        // the case, not "still being written".
        std::fs::write(case_dir.join("constant/polyMesh/owner"), "1\n(\n0\n)\n").unwrap();
        screen.retry(Instant::now());
        screen.wait_for_load();
        let shown = screen.error.as_ref().unwrap().display_text();
        assert!(
            shown.starts_with("Could not read the case: constant/polyMesh/owner is damaged: "),
            "{shown}"
        );
        assert!(shown.contains("no FoamFile header"), "{shown}");
        assert!(shown.contains("then retry."), "{shown}");
        assert!(!shown.contains(case_dir.to_str().unwrap()), "{shown}");
        let _ = std::fs::remove_dir_all(&case_dir);

        let case_dir = unique_dir("decomposed");
        write_fields(&case_dir.join("processor0").join("1000"));
        write_fields(&case_dir.join("processor1").join("1000"));
        screen.sync(
            &case_dir,
            "plane.stl",
            RunSignal::NoRecord,
            true,
            Instant::now(),
        );
        screen.wait_for_load();
        assert_eq!(
            screen.error.as_ref().unwrap().display_text(),
            "Could not read the result fields: the results are only in the processor* \
             directories of a parallel run. Click Reconstruct results to bring the final time \
             into the case folder; the results then load."
        );
        assert_eq!(
            screen.error.as_ref().unwrap().action_label,
            RECONSTRUCT_LABEL
        );
        assert!(screen.wants_reconstruct());
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// RUN-02 "post only" — Given a parallel run whose results are only in its processor
    /// folders, When the user clicks "Reconstruct results", Then only reconstructPar runs (no
    /// mesher, no solver), the screen shows its progress, and the reconstructed case loads; a
    /// failing reconstruct is named with "Reconstruct results" to try again.
    #[test]
    fn test_run_02_reconstruct_results_runs_reconstruct_only_and_loads_the_case() {
        use stub_backend::StubBackend;
        let installation = wsl2_bridge::OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            wsl2_bridge::OpenFoamVersion::V11,
        );
        let case_dir = unique_dir("post-only");
        write_poly_mesh(&case_dir);
        write_fields(&case_dir.join("processor0").join("1000"));
        write_fields(&case_dir.join("processor1").join("1000"));
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "plane.stl");
        assert!(screen.wants_reconstruct());

        // A failing reconstruct is named, and offers Reconstruct results again.
        let failing = StubBackend::new().with_delay_polls(1).with_exit_code(1);
        screen.start_reconstruct(
            RunSession::reconstruct_only(&installation, &case_dir, Box::new(failing))
                .map_err(|e| format!("{e:?}")),
            Instant::now(),
        );
        assert_eq!(screen.state, ScreenState::Loading);
        assert!(screen.is_reconstructing());
        for _ in 0..10 {
            screen.poll_reconstruct(Instant::now());
        }
        assert_eq!(screen.state, ScreenState::Error);
        let shown = screen.error.as_ref().unwrap().display_text();
        assert!(
            shown.starts_with(
                "Could not reconstruct the results: reconstructPar exited with code 1."
            ),
            "{shown}"
        );
        assert!(screen.wants_reconstruct());

        // A reconstruct that succeeds (its time folder is at the case root once it exits 0)
        // loads the case.
        let backend = StubBackend::new().with_delay_polls(2).with_exit_code(0);
        let obs = backend.observations();
        screen.start_reconstruct(
            RunSession::reconstruct_only(&installation, &case_dir, Box::new(backend))
                .map_err(|e| format!("{e:?}")),
            Instant::now(),
        );
        write_fields(&case_dir.join("1000"));
        for _ in 0..10 {
            screen.poll_reconstruct(Instant::now());
        }
        assert!(!screen.is_reconstructing());
        screen.wait_for_load();
        assert_eq!(screen.state, ScreenState::Populated, "{:?}", screen.error);
        let launched: Vec<String> = obs
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.launched.clone())
            .collect();
        assert_eq!(launched, ["reconstructPar"]);

        // Refused before anything starts: the reason is shown with Reconstruct results.
        screen.start_reconstruct(Err("no usable installation.".to_string()), Instant::now());
        assert_eq!(screen.state, ScreenState::Error);
        assert!(screen
            .error
            .as_ref()
            .unwrap()
            .display_text()
            .starts_with("Could not reconstruct the results: no usable installation."));
        assert!(screen.wants_reconstruct());
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_format_number_trims_and_rounds() {
        assert_eq!(format_number(-142.3), "-142.3");
        assert_eq!(format_number(100.825_000_1), "100.825");
        assert_eq!(format_number(2.0), "2");
        assert_eq!(format_number(-0.0001), "0");
    }

    mod rotation_fixture {
        use super::*;
        pub const K: f64 = 2.0;
        pub const NU: f64 = fixtures::NU;
        pub const P0: f64 = 10.0;

        /// TOR-05-qfryvEN's 10-cell reference fixture: the 5x2x1 grid with the known analytic
        /// field `U = (-k*y, k*x, 0)` (a uniform rigid-body rotation) and a uniform kinematic
        /// pressure `p0`.
        pub fn write_fixture(case_dir: &Path) {
            fixtures::write_grid_case(
                case_dir,
                "simpleFoam",
                KINEMATIC,
                |_| P0,
                |c| [-K * c[1], K * c[0], 0.0],
            );
        }
    }

    /// TOR-05-qfryvEN: "Total pressure", "Vorticity", "Q-criterion", "Wall shear stress", and
    /// "y+" are listed, and each matches the reference fixture's analytic value within 0.1
    /// percent in every cell (cell-based fields) or wall face (wall-based fields).
    /// PST-05 — Given the 10-cell reference case (U = (-k y, k x, 0)), When Plot Over Line
    /// plots Uy along its prefilled line at 100 points, Then each plotted value equals the
    /// reference profile k x at that point, and the CSV export holds the same 100 values.
    #[test]
    fn test_pst_05_plot_over_line_on_the_reference_case() {
        use rotation_fixture::K;
        let case_dir = unique_dir("line-plot");
        rotation_fixture::write_fixture(&case_dir);
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "reference");
        assert_eq!(screen.state, ScreenState::Populated);
        assert_eq!(screen.line.points, "100");
        screen.line.variable = Some(line_plot::LineVariable::Component("U".into(), 1));
        screen.plot_line();
        let Some(Ok(samples)) = &screen.line_samples else {
            panic!("{:?}", screen.line_samples);
        };
        assert_eq!(samples.len(), 100);
        for s in samples {
            let v = *s.value.as_ref().unwrap();
            assert!((v - K * s.point[0]).abs() < 1e-9, "{:?}: {v}", s.point);
        }
        let csv = case_dir.join("line.csv");
        screen.export_line_to(&csv);
        assert_eq!(
            screen.line_note,
            Some(Ok("Exported 100 points to line.csv.".to_string()))
        );
        let text = std::fs::read_to_string(&csv).unwrap();
        assert_eq!(text.lines().count(), 101);
        assert!(text.starts_with("distance,x,y,z,Uy\n"));
        // A typing mistake is named with its fix; nothing is plotted.
        screen.line.end[1] = "one".into();
        screen.plot_line();
        assert_eq!(
            screen.line_samples,
            Some(Err(
                "End y must be a number. Enter it in metres.".to_string()
            ))
        );
        assert!(super::line_summary(100, 3, "p").contains("3 points are outside the mesh"));
        // The section draws its inputs, the summary and the plot (opened, three frames).
        screen.line.end[1] = "1".into();
        screen.plot_line();
        let ctx = egui::Context::default();
        ctx.memory_mut(|m| m.set_everything_is_visible(true)); // draw collapsed bodies too
        let mut shown = Vec::new();
        for _ in 0..3 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    screen.render_line_plot(ui);
                });
            });
            shown = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        assert!(
            shown
                .iter()
                .any(|t| t == "Uy at 100 points along the line."),
            "{shown:?}"
        );
        assert!(shown.iter().any(|t| t == LINE_EXPORT_LABEL), "{shown:?}");
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_derived_fields_match_analytic_reference_fixture_within_tolerance() {
        use rotation_fixture::{K, NU, P0};

        let case_dir = unique_dir("derived-fields");
        rotation_fixture::write_fixture(&case_dir);

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "reference");
        assert_eq!(screen.state, ScreenState::Populated);
        assert_eq!(screen.cell_count(), 10);
        assert_eq!(screen.nu, Some(NU));

        // TOR-05-qfryvEN, PST-06: exactly these six names are listed.
        let labels: Vec<&str> = DerivedField::ALL.iter().map(|f| f.label()).collect();
        assert_eq!(
            labels,
            vec![
                "Mach number",
                "Total pressure",
                "Vorticity",
                "Q-criterion",
                "Wall shear stress",
                "y+",
            ]
        );

        for field in [
            DerivedField::TotalPressure,
            DerivedField::Vorticity,
            DerivedField::QCriterion,
        ] {
            screen.select_and_wait(field);
        }
        let poly_mesh = screen.poly_mesh.as_ref().unwrap();

        let vorticity = screen.derived_cell_values(DerivedField::Vorticity).unwrap();
        let expected_vorticity = 2.0 * K;
        for (cell, got) in vorticity.iter().enumerate() {
            let rel_err = (got - expected_vorticity).abs() / expected_vorticity;
            assert!(
                rel_err < 0.001,
                "cell {cell}: got {got}, expected {expected_vorticity}"
            );
        }

        let q = screen
            .derived_cell_values(DerivedField::QCriterion)
            .unwrap();
        let expected_q = K * K;
        for (cell, got) in q.iter().enumerate() {
            let rel_err = (got - expected_q).abs() / expected_q;
            assert!(
                rel_err < 0.001,
                "cell {cell}: got {got}, expected {expected_q}"
            );
        }

        let total_pressure = screen
            .derived_cell_values(DerivedField::TotalPressure)
            .unwrap();
        for (cell, got) in total_pressure.iter().enumerate() {
            let center = poly_mesh.cell_centers[cell];
            let u = -K * center[1];
            let v = K * center[0];
            let expected = P0 + 0.5 * (u * u + v * v);
            let rel_err = (got - expected).abs() / expected;
            assert!(
                rel_err < 0.001,
                "cell {cell}: got {got}, expected {expected}"
            );
        }

        let wall_patches = screen.wall_patch_names();
        assert_eq!(wall_patches, vec!["walls".to_string()]);
        // PST-07: a noSlip wall in a case with no nut field uses OpenFOAM's plain-wall y+.
        assert_eq!(
            screen.y_plus_method_line().as_deref(),
            Some(Y_PLUS_OPENFOAM_LINE.get())
        );

        let tau = screen
            .derived_wall_face_values(DerivedField::WallShearStress)
            .unwrap();
        let expected_tau = NU * K;
        assert_eq!(tau.len(), 5); // NX wall faces.
        for (face, got) in tau.iter().enumerate() {
            let rel_err = (got - expected_tau).abs() / expected_tau;
            assert!(
                rel_err < 0.001,
                "wall face {face}: got {got}, expected {expected_tau}"
            );
        }

        let y_plus = screen
            .derived_wall_face_values(DerivedField::YPlus)
            .unwrap();
        // PST-07: y+ as OpenFOAM's yPlus computes it on this noSlip wall (the whole cell
        // velocity, wall-normal part included): y sqrt(nu |U_cell| / delta) / nu with
        // y = delta = 0.5 and U_cell = K (-0.5, x_c, 0).
        for (face, got) in y_plus.iter().enumerate() {
            let x_c = face as f64 + 0.5;
            let expected_y_plus = 0.5 * (NU * K * (0.25 + x_c * x_c).sqrt() / 0.5).sqrt() / NU;
            let rel_err = (got - expected_y_plus).abs() / expected_y_plus;
            assert!(
                rel_err < 0.001,
                "wall face {face}: got {got}, expected {expected_y_plus}"
            );
        }

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// Reviewer follow-up on TOR-05-qfryvEN: with no `nu` available (neither
    /// `constant/transportProperties` nor `constant/physicalProperties`), the wall-based
    /// fields show a named "unavailable" message rather than silently disappearing.
    #[test]
    fn test_selected_field_value_text_names_wall_field_unavailable_without_nu() {
        let case_dir = unique_dir("no-nu");
        rotation_fixture::write_fixture(&case_dir);
        std::fs::remove_file(case_dir.join("constant/transportProperties")).unwrap();

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "reference");
        assert_eq!(screen.nu, None);

        screen.selected_field = DerivedField::WallShearStress;
        let text = screen.selected_field_value_text().unwrap();
        assert!(text.contains("Wall shear stress"));
        assert!(text.contains("unavailable"));
        assert!(
            text.contains("Add `nu [0 2 -1 0 0 0 0] <value>;` to constant/transportProperties"),
            "names the next action: {text}"
        );

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// PST-16: a cell field is not held until it is selected: after the load only the default
    /// selection is computed; selecting another computes it on a background thread and the
    /// readout then shows its value; a reload forgets the stored ones.
    #[test]
    fn test_pst_16_cell_fields_are_computed_when_selected_and_dropped_on_reload() {
        let case_dir = unique_dir("lazy-cell-fields");
        rotation_fixture::write_fixture(&case_dir);
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "reference");

        // The default selection (total pressure) is the only one started by the load.
        screen.select_and_wait(DerivedField::TotalPressure);
        assert!(screen
            .derived_cell_values(DerivedField::TotalPressure)
            .is_ok());
        let err = screen
            .derived_cell_values(DerivedField::Vorticity)
            .unwrap_err();
        assert!(err.contains("being computed"), "{err}");

        screen.picked_point = Some([0.5, 0.5, 0.5]);
        screen.select_and_wait(DerivedField::Vorticity);
        screen.refresh_view();
        let text = screen.view.selected_value_text.clone().unwrap();
        assert!(text.starts_with("Vorticity = "), "{text}");
        assert!(screen.derived_cell_values(DerivedField::Vorticity).is_ok());

        // A wall-based field starts no job.
        screen.selected_field = DerivedField::YPlus;
        screen.ensure_selected_cell_field();
        assert!(screen.cell_job.is_none());

        // Reloading forgets the stored values (they belong to the old time).
        screen.open_now(&case_dir, "reference");
        assert!(screen.derived_cell_values(DerivedField::Vorticity).is_err());
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// PST-16: cancelling a computation keeps nothing and says so; selecting the field again
    /// after another one starts it afresh.
    #[test]
    fn test_pst_16_cancelled_cell_field_is_not_stored_and_can_be_restarted() {
        let case_dir = unique_dir("cancel-cell-field");
        rotation_fixture::write_fixture(&case_dir);
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "reference");
        screen.select_and_wait(DerivedField::TotalPressure);
        screen.selected_field = DerivedField::Vorticity;
        screen.ensure_selected_cell_field();
        assert!(screen.cell_job.is_some());
        screen.cancel_cell_field();
        assert!(screen.cell_job.is_none());
        let err = screen
            .derived_cell_values(DerivedField::Vorticity)
            .unwrap_err();
        assert!(err.contains("cancelled"), "{err}");
        screen.ensure_selected_cell_field();
        assert!(screen.cell_job.is_none(), "not restarted until reselected");

        screen.selected_field = DerivedField::QCriterion;
        screen.cell_cancelled_field = None;
        screen.select_and_wait(DerivedField::Vorticity);
        assert!(screen.derived_cell_values(DerivedField::Vorticity).is_ok());
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// OpenFOAM 11 cases keep `nu` in `constant/physicalProperties` — the screen still reads it
    /// and the wall-based fields work.
    #[test]
    fn test_open_reads_nu_from_physical_properties_when_transport_properties_is_absent() {
        let case_dir = unique_dir("physical-properties");
        rotation_fixture::write_fixture(&case_dir);
        std::fs::remove_file(case_dir.join("constant/transportProperties")).unwrap();
        std::fs::write(
            case_dir.join("constant/physicalProperties"),
            format!(
                "viscosityModel constant;\nnu [0 2 -1 0 0 0 0] {};\n",
                rotation_fixture::NU
            ),
        )
        .unwrap();

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "reference");
        assert_eq!(screen.nu, Some(rotation_fixture::NU));

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// Reviewer follow-up on TOR-05-vVxfHwY: a wall patch with no readable forces output
    /// surfaces a named message through the screen, not a silently empty table.
    #[test]
    fn test_force_breakdown_names_the_patch_with_no_forces_output() {
        let case_dir = unique_dir("force-breakdown-missing");
        write_poly_mesh(&case_dir);
        write_fields(&case_dir.join("1000"));
        let dir = case_dir.join("constant").join("polyMesh");
        std::fs::write(
            dir.join("boundary"),
            "FoamFile\n{\n}\n\n1\n(\n    walls\n    {\n        type wall;\n        nFaces 1;\n        startFace 0;\n    }\n)\n",
        )
        .unwrap();

        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "plane.stl");
        // No postProcessing/walls_forces output written at all.

        let Some(ForceBreakdownState::Unavailable(message)) = screen.force_breakdown() else {
            panic!(
                "no forces output exists for it: {:?}",
                screen.force_breakdown()
            );
        };
        assert!(message.contains("walls"), "{message}");
        assert!(
            message.contains("Re-write the case in Case Setup"),
            "names the next action: {message}"
        );

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_format_significant_keeps_six_significant_figures() {
        assert_eq!(format_significant(0.0), "0");
        assert_eq!(format_significant(12.5), "12.5");
        assert_eq!(format_significant(-3.25), "-3.25");
        assert_eq!(format_significant(1.0625e-3), "0.0010625");
        assert_eq!(format_significant(1.234567e-5), "1.23457e-5");
        assert_eq!(format_significant(123456789.0), "1.23457e8");
        for v in [0.003125_f64, -0.00125, 7.5e-4, 1.0 / 3.0, 98765.4321] {
            let back: f64 = format_significant(v).parse().unwrap();
            assert!((back - v).abs() / v.abs() < 1e-5, "{v} -> {back}");
        }
    }

    /// PST-02: a grid case with result times 500 (p = 7 everywhere) and 1000 (linear p).
    fn two_time_case(label: &str) -> PathBuf {
        let case_dir = unique_dir(label);
        let other = unique_dir(&format!("{label}-other"));
        fixtures::write_grid_case(&case_dir, "simpleFoam", KINEMATIC, linear_p, linear_u);
        fixtures::write_grid_case(&other, "simpleFoam", KINEMATIC, |_| 7.0, linear_u);
        std::fs::rename(other.join("1000"), case_dir.join("500")).unwrap();
        let _ = std::fs::remove_dir_all(&other);
        case_dir
    }

    /// PST-02: the slider lists every result time (numerically ordered); a step shows exactly
    /// the selected time directory's values, keeps the view Populated while it loads, and keeps
    /// the cut plane and Plot Over Line inputs.
    #[test]
    fn test_pst_02_shown_time_equals_the_selected_time_directory() {
        let case_dir = two_time_case("pst02-step");
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "case");
        assert_eq!(screen.state, ScreenState::Populated);
        assert_eq!(screen.times, vec!["500".to_string(), "1000".to_string()]);
        assert_eq!(screen.time_name, "1000");
        let final_p = screen.cell_magnitudes("p").unwrap();
        assert!(final_p.iter().any(|v| (*v - 7.0).abs() > 1e-9));
        screen.add_cut_plane();
        screen.line.points = "7".into();

        let now = Instant::now();
        screen.step_time(-1, now);
        assert_eq!(screen.loading_time(), Some("500"));
        assert_eq!(screen.state, ScreenState::Populated, "the view stays up");
        screen.wait_for_load();
        assert_eq!(screen.time_name, "500");
        assert_eq!(screen.time_index(), Some(0));
        let p = screen.cell_magnitudes("p").unwrap();
        assert!(p.iter().all(|v| (*v - 7.0).abs() < 1e-12), "{p:?}");
        assert!(screen.cut_plane.is_some());
        assert_eq!(screen.line.points, "7");

        // Step back at the first time stays put; step forward returns to the final values.
        screen.step_time(-1, now);
        assert_eq!(screen.loading_time(), None);
        screen.step_time(1, now);
        screen.wait_for_load();
        assert_eq!(screen.time_name, "1000");
        assert_eq!(screen.cell_magnitudes("p").unwrap(), final_p);
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// PST-02: Play from the last time starts again from the first, steps on once per
    /// `PLAY_INTERVAL` (injected clock), and stops at the last time; Pause stops it.
    #[test]
    fn test_pst_02_play_steps_each_interval_and_stops_at_the_last_time() {
        let case_dir = two_time_case("pst02-play");
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "case");
        let t0 = Instant::now();
        screen.toggle_play(t0);
        assert!(screen.playing);
        assert_eq!(screen.loading_time(), Some("500"));
        screen.wait_for_load();
        assert_eq!(screen.time_name, "500");
        screen.tick_playback(t0 + PLAY_INTERVAL / 2);
        assert_eq!(screen.loading_time(), None, "too early to step");
        screen.tick_playback(t0 + PLAY_INTERVAL);
        assert_eq!(screen.loading_time(), Some("1000"));
        screen.wait_for_load();
        screen.tick_playback(t0 + PLAY_INTERVAL * 3);
        assert!(!screen.playing, "stops at the last time");
        assert_eq!(screen.time_name, "1000");

        screen.toggle_play(t0);
        assert!(screen.playing);
        screen.toggle_play(t0);
        assert!(!screen.playing);
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-13: a grid case whose only result time is `time` (linear p).
    fn live_case(label: &str, time: &str) -> PathBuf {
        let case_dir = two_time_case(label);
        std::fs::remove_dir_all(case_dir.join("500")).unwrap();
        std::fs::rename(case_dir.join("1000"), case_dir.join(time)).unwrap();
        case_dir
    }

    /// MON-13: the solver writes time `time` (every cell's p = `p`) into `case_dir`.
    fn write_live_time(case_dir: &Path, time: &str, p: f64) -> PathBuf {
        let other = unique_dir("live-writer");
        fixtures::write_grid_case(&other, "simpleFoam", KINEMATIC, |_| p, linear_u);
        std::fs::rename(other.join("1000"), case_dir.join(time)).unwrap();
        let _ = std::fs::remove_dir_all(&other);
        case_dir.join(time)
    }

    /// One frame of the live view at `at`, with any background load waited for.
    fn live_frame(view: &mut LiveFieldView, case_dir: &Path, at: Instant) {
        view.tick(case_dir, "case", at);
        view.screen.wait_for_load();
        view.tick(case_dir, "case", at);
    }

    /// MON-13: a time directory written while the live view is open is shown within 5 s (on an
    /// injected clock), and the latest-time line says so.
    #[test]
    fn test_mon_13_new_time_directory_is_shown_within_five_seconds() {
        let case_dir = live_case("mon13-new", "500");
        let mut view = LiveFieldView::default();
        let t0 = Instant::now();
        live_frame(&mut view, &case_dir, t0);
        live_frame(&mut view, &case_dir, t0 + Duration::from_secs(1));
        assert_eq!(view.shown_time(), Some("500"));
        assert_eq!(
            view.time_line().unwrap(),
            "Showing time 500 (latest written: 500)"
        );

        let written = Duration::from_millis(1500);
        write_live_time(&case_dir, "1000", 7.0);
        let mut shown_at = None;
        for step in 2..=12 {
            let at = t0 + Duration::from_millis(500 * step);
            live_frame(&mut view, &case_dir, at);
            if view.shown_time() == Some("1000") {
                shown_at = Some(at);
                break;
            }
        }
        let shown_at = shown_at.expect("the new time was never shown");
        assert!(shown_at - (t0 + written) <= Duration::from_secs(5));
        let p = view.screen.cell_magnitudes("p").unwrap();
        assert!(p.iter().all(|v| (*v - 7.0).abs() < 1e-12), "{p:?}");
        assert_eq!(
            view.time_line().unwrap(),
            "Showing time 1000 (latest written: 1000)"
        );
        assert!(view.note.is_none());
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-19: the live view offers iso-surfaces and streamlines; an iso-surface of a set
    /// pressure value touches only cells whose point values cross that value.
    /// MON-20: low quality draws at most a quarter of the cells (exactly the count the line
    /// states), turns the heavy views off, and full quality comes back unchanged.
    #[test]
    fn test_mon_20_low_quality_uses_at_most_a_quarter_of_the_cells() {
        let case_dir = live_case("mon20-low", "500");
        let mut view = LiveFieldView::default();
        let t0 = Instant::now();
        live_frame(&mut view, &case_dir, t0);
        live_frame(&mut view, &case_dir, t0 + Duration::from_secs(1));
        let screen = &mut view.screen;
        screen.show_iso_surface = true;
        screen.iso_field = "p".to_string();
        screen.iso_level_text = "100.8".to_string();
        screen.refresh_view();
        assert!(
            screen.iso.is_some(),
            "the iso-surface is on at full quality"
        );
        let total = screen.cell_count();
        assert!(total >= 8, "the fixture has {total} cells");
        assert_eq!(screen.view_cells(), (total, total));
        assert!(screen.low_quality_line().is_none());
        screen.set_low_quality(false);
        let (full_mesh, _) = {
            screen.mesh_dirty = true;
            screen.take_mesh_update().expect("a mesh")
        };

        screen.set_low_quality(true);
        assert!(screen.iso.is_none(), "iso-surfaces are off in low quality");
        let (used, of) = screen.view_cells();
        assert_eq!(of, total);
        assert!(used * 4 <= total && used > 0, "{used} of {total}");
        let kept = (0..total).filter(|c| screen.view_keeps_cell(*c)).count();
        assert_eq!(kept, used, "the cells drawn are the cells counted");
        let line = screen.low_quality_line().expect("the low-quality line");
        assert!(line.contains(&format!("{used} of {total} cells")), "{line}");
        let (low_mesh, colors) = screen.take_mesh_update().expect("the mesh is rebuilt");
        assert!(low_mesh.triangles.len() < full_mesh.triangles.len());
        assert_eq!(colors.len(), low_mesh.triangles.len());
        // Only boundary faces of kept cells are drawn.
        let mesh = screen.poly_mesh.as_ref().unwrap();
        let expected: usize = mesh
            .boundary_faces
            .iter()
            .filter(|f| f.owner_cell % LOW_QUALITY_STRIDE == LOW_QUALITY_STRIDE - 1)
            .map(|f| f.vertices.len() - 2)
            .sum();
        assert_eq!(low_mesh.triangles.len(), expected);

        screen.set_low_quality(false);
        let (again, _) = screen.take_mesh_update().expect("rebuilt at full quality");
        assert_eq!(again.triangles.len(), full_mesh.triangles.len());
        assert!(screen.iso.is_some(), "the iso-surface returns");
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_mon_19_live_view_iso_surface_touches_only_cells_that_cross_the_value() {
        let case_dir = live_case("mon19-iso", "500");
        let mut view = LiveFieldView::default();
        let t0 = Instant::now();
        live_frame(&mut view, &case_dir, t0);
        live_frame(&mut view, &case_dir, t0 + Duration::from_secs(1));
        assert_eq!(view.shown_time(), Some("500"));
        let screen = &mut view.screen;
        screen.show_iso_surface = true;
        screen.show_streamlines = true;
        screen.iso_field = "p".to_string();
        // The reference case's p is affine in x, from 100.25 to 101.35.
        screen.iso_level_text = "100.8".to_string();
        screen.refresh_view();
        let line = screen.view.iso_line.clone().expect("an iso line");
        assert!(line.starts_with("Iso-surface: p = 100.8"), "{line}");
        assert!(
            screen.view.streamlines_line.is_some(),
            "streamlines are offered too"
        );
        let iso = match &screen.iso {
            Some(Ok(iso)) => iso.clone(),
            other => panic!("{other:?}"),
        };
        assert!(!iso.triangles.is_empty());
        // Every cell the surface touches has point values on both sides of the value.
        let mesh = ExportMesh::load(&case_dir).unwrap();
        let cells = screen.cell_magnitudes("p").unwrap();
        let points = cell_to_point(&mesh, &cells);
        let mut cell_points: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for (f, face) in mesh.faces.iter().enumerate() {
            for cell in [Some(mesh.owner[f]), mesh.neighbour.get(f).copied()]
                .into_iter()
                .flatten()
            {
                cell_points.entry(cell).or_default().extend(face);
            }
        }
        for t in &iso.triangles {
            let values: Vec<f64> = cell_points[&t.cell].iter().map(|&p| points[p]).collect();
            let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            assert!(
                lo <= 100.8 && 100.8 <= hi,
                "cell {} spans {lo}..{hi}",
                t.cell
            );
        }
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-13 / risk register: a truncated field file in the newest time leaves the previous
    /// time up with a quiet note; once the file is complete the time loads.
    #[test]
    fn test_mon_13_truncated_field_keeps_previous_time_until_complete() {
        let case_dir = live_case("mon13-partial", "500");
        let mut view = LiveFieldView::default();
        let t0 = Instant::now();
        live_frame(&mut view, &case_dir, t0);
        live_frame(&mut view, &case_dir, t0 + Duration::from_secs(1));
        assert_eq!(view.shown_time(), Some("500"));

        let dir = write_live_time(&case_dir, "1000", 7.0);
        let full = std::fs::read_to_string(dir.join("p")).unwrap();
        std::fs::write(dir.join("p"), &full[..full.len() / 2]).unwrap();
        for s in 2..=5 {
            live_frame(&mut view, &case_dir, t0 + Duration::from_secs(s));
        }
        assert_eq!(view.shown_time(), Some("500"), "the previous time stays");
        assert_eq!(view.screen.state, ScreenState::Populated);
        assert_eq!(
            view.note.as_deref(),
            Some("Time 1000 is still being written; showing time 500.")
        );

        std::fs::write(dir.join("p"), &full).unwrap();
        for s in 6..=9 {
            live_frame(&mut view, &case_dir, t0 + Duration::from_secs(s));
        }
        assert_eq!(view.shown_time(), Some("1000"));
        assert!(view.note.is_none());
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-13: the colour field and the cut plane are kept across the time change.
    #[test]
    fn test_mon_13_cut_plane_and_colour_settings_survive_the_time_change() {
        let case_dir = live_case("mon13-plane", "500");
        let mut view = LiveFieldView::default();
        let t0 = Instant::now();
        live_frame(&mut view, &case_dir, t0);
        live_frame(&mut view, &case_dir, t0 + Duration::from_secs(1));
        view.screen.add_cut_plane();
        view.screen.color_field = "U".to_string();
        let plane = view.screen.cut_plane;
        assert!(plane.is_some());

        write_live_time(&case_dir, "1000", 7.0);
        for s in 2..=5 {
            live_frame(&mut view, &case_dir, t0 + Duration::from_secs(s));
        }
        assert_eq!(view.shown_time(), Some("1000"));
        assert_eq!(view.screen.cut_plane, plane);
        assert_eq!(view.screen.color_field, "U");
        assert!(view.screen.slice_line().is_some());
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-13: with Follow off a new time does not change the shown time; the time slider
    /// still works, and Follow on catches up.
    #[test]
    fn test_mon_13_follow_off_keeps_the_shown_time() {
        let case_dir = live_case("mon13-nofollow", "500");
        let mut view = LiveFieldView::default();
        let t0 = Instant::now();
        live_frame(&mut view, &case_dir, t0);
        live_frame(&mut view, &case_dir, t0 + Duration::from_secs(1));
        view.follow = false;
        write_live_time(&case_dir, "1000", 7.0);
        for s in 2..=6 {
            live_frame(&mut view, &case_dir, t0 + Duration::from_secs(s));
        }
        assert_eq!(view.shown_time(), Some("500"));
        assert_eq!(view.latest.as_deref(), Some("1000"));
        assert_eq!(
            view.time_line().unwrap(),
            "Showing time 500 (latest written: 1000)"
        );
        view.screen.select_time(1, t0 + Duration::from_secs(7));
        view.screen.wait_for_load();
        assert_eq!(view.screen.time_name, "1000");
        view.screen.select_time(0, t0 + Duration::from_secs(7));
        view.screen.wait_for_load();
        view.follow = true;
        for s in 8..=11 {
            live_frame(&mut view, &case_dir, t0 + Duration::from_secs(s));
        }
        assert_eq!(view.shown_time(), Some("1000"));
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-13: between polls a frame reads nothing from the case folder.
    #[test]
    fn test_mon_13_frames_between_polls_do_no_file_io() {
        let case_dir = live_case("mon13-noio", "500");
        let mut view = LiveFieldView::default();
        let t0 = Instant::now();
        live_frame(&mut view, &case_dir, t0);
        let _ = std::fs::remove_dir_all(&case_dir);
        view.tick(&case_dir, "case", t0 + Duration::from_millis(500));
        assert_eq!(view.latest.as_deref(), Some("500"), "no poll yet");
        view.tick(&case_dir, "case", t0 + Duration::from_millis(1100));
        assert_eq!(view.latest, None, "the poll saw the empty folder");
    }

    /// PST-02: a time removed from disk after the slider listed it is a named error whose
    /// Retry loads the final time.
    #[test]
    fn test_pst_02_missing_time_is_named_and_retry_loads_the_final_time() {
        let case_dir = two_time_case("pst02-missing");
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "case");
        std::fs::remove_dir_all(case_dir.join("500")).unwrap();
        screen.select_time(0, Instant::now());
        screen.wait_for_load();
        assert_eq!(screen.state, ScreenState::Error);
        let banner = screen.error.clone().unwrap();
        assert!(banner.problem.contains("time 500"), "{}", banner.problem);
        assert!(banner.next_action.contains("final time"));
        screen.retry(Instant::now());
        screen.wait_for_load();
        assert_eq!(screen.state, ScreenState::Populated);
        assert_eq!(screen.times, vec!["1000".to_string()]);
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-17: a fixed range of 0 to 100 shows a value of 100 in the top colour (and 50 in the
    /// middle one); Range from the latest data scales between the shown time's own extremes.
    #[test]
    fn test_mon_17_fixed_range_0_to_100_shows_100_in_the_top_colour() {
        let case_dir = unique_dir("mon17-fixed");
        fixtures::write_grid_case(
            &case_dir,
            "simpleFoam",
            KINEMATIC,
            |c| if c[0] < 1.0 { 100.0 } else { 50.0 },
            linear_u,
        );
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "case");
        assert_eq!(ColourRangeMode::ALL.len(), 3, "three range modes");
        let top = theme::colormap(1.0);
        let middle = theme::colormap(0.5);
        let bottom = theme::colormap(0.0);

        assert_eq!(screen.range_mode, ColourRangeMode::Latest);
        let (_, colours) = screen.boundary_surface().unwrap();
        assert!(colours.contains(&top) && colours.contains(&bottom));
        assert!(!colours.contains(&middle));

        screen.range_mode = ColourRangeMode::Fixed;
        screen.fixed_min = "0".into();
        screen.fixed_max = "100".into();
        assert_eq!(screen.colour_range(), Some((0.0, 100.0)));
        let (_, colours) = screen.boundary_surface().unwrap();
        assert!(colours.contains(&top), "100 is drawn in the top colour");
        assert!(
            colours.contains(&middle),
            "50 is drawn in the middle colour"
        );
        assert!(!colours.contains(&bottom));
        assert!(screen.color_legend().unwrap().contains("(fixed)"));

        // A value above the fixed maximum takes the top colour too.
        screen.fixed_max = "80".into();
        let (_, colours) = screen.boundary_surface().unwrap();
        assert!(colours.contains(&top));

        // Bad input is named with its fix and falls back to the latest data.
        screen.fixed_max = "abc".into();
        assert!(screen.fixed_range().unwrap_err().contains("maximum"));
        assert_eq!(screen.colour_range(), Some((50.0, 100.0)));
        screen.fixed_max = "-5".into();
        assert!(screen.fixed_range().unwrap_err().contains("larger"));
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-17: Automatic keeps the widest range of every time shown, so colours do not jump
    /// while stepping; Range from the latest data follows the shown time.
    #[test]
    fn test_mon_17_automatic_range_spans_every_time_shown() {
        let case_dir = two_time_case("mon17-auto");
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "case");
        let final_range = screen.colour_range().unwrap();
        assert!(final_range.0 > 7.0);
        screen.range_mode = ColourRangeMode::Automatic;
        assert_eq!(screen.colour_range(), Some(final_range));
        screen.step_time(-1, Instant::now());
        screen.wait_for_load();
        assert_eq!(screen.time_name, "500");
        assert_eq!(screen.colour_range(), Some((7.0, final_range.1)));
        screen.range_mode = ColourRangeMode::Latest;
        assert_eq!(screen.colour_range(), Some((7.0, 7.0)));
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-14: a field the solver wrote beyond the known names (nut) is offered after them in
    /// Colour by; a face field (phi) is not, and the screen names it with why.
    #[test]
    fn test_mon_14_colour_by_lists_every_cell_field_written_and_names_the_rest() {
        let case_dir = unique_dir("mon14-screen");
        fixtures::write_grid_case(&case_dir, "simpleFoam", KINEMATIC, linear_p, linear_u);
        let n = fixtures::cell_centres().len();
        let values: String = (0..n).map(|i| format!("{}\n", i as f64 * 0.001)).collect();
        std::fs::write(
            case_dir.join("1000").join("nut"),
            format!(
                "{}dimensions [0 2 -1 0 0 0 0];\ninternalField nonuniform List<scalar>\n{n}\n(\n{values})\n;\n",
                foam_header("volScalarField", "nut")
            ),
        )
        .unwrap();
        std::fs::write(
            case_dir.join("1000").join("phi"),
            format!(
                "{}dimensions [0 3 -1 0 0 0 0];\ninternalField uniform 0;\n",
                foam_header("surfaceScalarField", "phi")
            ),
        )
        .unwrap();
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "case");
        assert_eq!(screen.state, ScreenState::Populated);
        assert_eq!(screen.field_names(), vec!["p", "U", "nut"]);
        let note = screen.unlisted_fields_note().unwrap();
        assert!(
            note.contains("phi (the flux through the cell faces"),
            "{note}"
        );
        assert!(screen
            .field_summary_lines()
            .iter()
            .any(|l| l.starts_with("nut: min 0")));
        screen.color_field = "nut".into();
        assert!(screen.color_legend().unwrap().contains("nut"));
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// MON-18: the colour bar names the colour field and its unit, and its ends are the colour
    /// range's (following the range mode); a dimensionless field says so.
    /// PST-13: the crop is clamped to the image and follows the HiDPI scale.
    #[test]
    fn test_pst_13_crop_color_image_clamps_and_scales() {
        let mut img = egui::ColorImage::new([8, 6], egui::Color32::BLACK);
        img.pixels[2 * 8 + 3] = egui::Color32::from_rgb(1, 2, 3);
        let c = crop_color_image(&img, [3.0, 2.0, 5.0, 4.0]);
        assert_eq!(c.size, [2, 2]);
        assert_eq!(c.pixels[0], egui::Color32::from_rgb(1, 2, 3));
        let clamped = crop_color_image(&img, [-4.0, -4.0, 100.0, 100.0]);
        assert_eq!(clamped.size, [8, 6]);
        // A 1.5x display: a 2 x 2 point rect at (2, 1) is 3 x 3 pixels at (3, 1.5).
        let hidpi = crop_color_image(&img, [2.0 * 1.5, 1.0 * 1.5, 4.0 * 1.5, 3.0 * 1.5]);
        assert_eq!(hidpi.size, [3, 3]);
        assert_eq!(crop_color_image(&img, [9.0, 9.0, 12.0, 12.0]).size, [0, 0]);
    }

    /// PST-13: the PNG decodes back to the same size and pixels.
    #[test]
    fn test_pst_13_encode_png_round_trips() {
        let mut img = egui::ColorImage::new([3, 2], egui::Color32::from_rgb(9, 8, 7));
        img.pixels[4] = egui::Color32::from_rgb(200, 100, 50);
        let bytes = encode_png(&img).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (3, 2));
        assert_eq!(&buf[4 * 3..4 * 3 + 3], &[200, 100, 50]);
        assert_eq!(&buf[..3], &[9, 8, 7]);
    }

    /// MON-18.1 view audit: every field the view can colour by gets a colour bar whose title
    /// names the variable and a short unit, including a written field with no `dimensions`
    /// entry (the long explanation of that belongs in the field list, not in the bar).
    #[test]
    fn test_mon_18_every_colourable_field_has_a_bar_with_a_label_and_a_short_unit() {
        let case_dir = unique_dir("mon18-audit");
        fixtures::write_grid_case(&case_dir, "simpleFoam", KINEMATIC, linear_p, linear_u);
        let n = fixtures::NX * fixtures::NY * fixtures::NZ;
        let values: String = (0..n).map(|i| format!("{}\n", i as f64 * 0.001)).collect();
        for (name, dims) in [
            ("nut", "dimensions [0 2 -1 0 0 0 0];\n"),
            ("alpha", "dimensions [0 0 0 0 0 0 0];\n"),
            ("noDims", ""),
        ] {
            std::fs::write(
                case_dir.join("1000").join(name),
                format!(
                    "{}{dims}internalField nonuniform List<scalar>\n{n}\n(\n{values})\n;\n",
                    foam_header("volScalarField", name)
                ),
            )
            .unwrap();
        }
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "case");
        let names = screen.field_names();
        assert!(names.len() >= 5, "{names:?}");
        for name in names {
            screen.color_field = name.clone();
            let bar = screen
                .colour_bar()
                .unwrap_or_else(|| panic!("no bar for {name}"));
            let shown = screen.display_name(&name);
            assert!(bar.title.starts_with(&shown), "{name}: {}", bar.title);
            let unit = bar
                .title
                .strip_prefix(&shown)
                .and_then(|rest| rest.trim().strip_prefix('('))
                .and_then(|rest| rest.strip_suffix(')'))
                .unwrap_or_else(|| panic!("{name}: no unit in {}", bar.title));
            assert!(
                !unit.is_empty() && unit.len() <= 24,
                "{name}: {}",
                bar.title
            );
            assert!(!bar.low.is_empty() && !bar.high.is_empty(), "{name}");
        }
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_mon_18_colour_bar_names_the_variable_and_unit() {
        let case_dir = unique_dir("mon18");
        fixtures::write_grid_case(&case_dir, "rhoSimpleFoam", PASCALS, linear_p, linear_u);
        let mut screen = PostProcessing::default();
        screen.open_now(&case_dir, "case");
        let bar = screen.colour_bar().unwrap();
        assert_eq!(bar.title, "p (Pa)");
        let (min, max) = screen.colour_range().unwrap();
        assert_eq!(
            (bar.low.clone(), bar.high.clone()),
            (format_number(min), format_number(max))
        );
        screen.color_field = "U".into();
        assert_eq!(screen.colour_bar().unwrap().title, "|U| (m/s)");
        screen.range_mode = ColourRangeMode::Fixed;
        screen.fixed_min = "0".into();
        screen.fixed_max = "100".into();
        let bar = screen.colour_bar().unwrap();
        assert_eq!((bar.low.as_str(), bar.high.as_str()), ("0", "100"));
        let _ = std::fs::remove_dir_all(&case_dir);
    }
}
