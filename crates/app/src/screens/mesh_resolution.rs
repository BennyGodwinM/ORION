//! The Mesh Workspace "Mesh resolution" panel (Epic wrFr73e, issue #55). It holds the
//! global base cell size (TOR-02-92ZLqEt), each surface's Min/Max refinement level
//! (TOR-02-lPT1Yub), and the refinement zones (TOR-02-MJCfHfs, TOR-02-5mrbAla).
//!
//! Every value starts as a geometry-derived default. It is shown in an editable field labelled
//! as derived from the geometry, and recorded as such in the change history when a run uses it
//! (TOR-02-uCWaKpo). A value is never applied unseen.
//!
//! Fields are kept as text (the y-plus calculator's pattern), so an invalid edit is never
//! silently coerced. `parse` turns them into `MeshSettings`, or names the first invalid field,
//! with the problem and the fix shown next to it and focus moved to it (TOR-02-YcWdTQp,
//! TOR-02-vxorSeC, UX Baseline "Forms").

use geometry::domain::{DomainBox, RefinementBox};
use geometry::mesh::TriangleMesh;
use geometry::patch::PatchSet;
use meshing::case_writer::{
    background_cells, domain_bounds, level_range_problem, min_above_max_problem, surface_regions,
    LayerSettings, MeshSettings, PatchLevels, BASE_CELL_SIZE_PROBLEM, MAX_SURFACE_LEVEL,
    UNNAMED_REGION,
};
use meshing::refinement_shells::{ShellField, ShellSettings, MAX_SHELLS};
use meshing::refinement_zone::{
    level_problem, RefinementZone, ZoneField, ZoneShape, DEFAULT_BOX_ZONE_LEVEL,
};
use meshing::resolution_defaults::{default_base_cell_size, default_surface_levels};
use std::path::PathBuf;

/// The line naming the near-surface refinement added for the surface levels.
pub const NEAR_SURFACE_LABEL: ui_text::Text = ui_text::text!("mesh_resolution.near_surface_label");

/// The zones list's empty state.
pub const ZONES_EMPTY_TEXT: ui_text::Text = ui_text::text!("mesh_resolution.zones_empty_text");

/// TOR-02-uCWaKpo: the label next to a value that is still the geometry-derived default.
/// MSH-30: the blade preset button's caption.
pub const BLADE_PRESET_LABEL: ui_text::Text = ui_text::text!("mesh_resolution.blade_preset_label");
/// MSH-30: said when no patch is named like a blade.
pub const BLADE_PRESET_NONE: ui_text::Text = ui_text::text!("mesh_resolution.blade_preset_none");
/// MSH-08: the switch that draws the base grid in the view.
pub const BASE_GRID_SWITCH_LABEL: ui_text::Text =
    ui_text::text!("mesh_resolution.base_grid_switch_label");
/// MSH-08: the name of the base grid's outline group.
pub const BASE_GRID_OUTLINE: ui_text::Text = ui_text::text!("mesh_resolution.base_grid_outline");
pub const DERIVED_LABEL: ui_text::Text = ui_text::text!("mesh_resolution.derived_label");

/// Which input a problem is shown next to (and which takes focus).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResolutionField {
    Base,
    Min(usize),
    Max(usize),
    BoxLevel(usize),
    ZoneLevel(usize),
    ZoneRadius(usize),
    ZoneCoordinates(usize),
    /// A problem with the whole zone (not closed, outside the domain, no file chosen), shown on
    /// the zone's row.
    Zone(usize),
    /// Coordinate field \`c\` of zone \`i\` (its input's id; problems use \`ZoneCoordinates\`, which
    /// focuses the first coordinate).
    ZoneCoordinate(usize, usize),
    /// Epic hjPfSiw: the refinement shell fields.
    ShellInner,
    ShellRatio,
    ShellCount,
}

fn shell_field(field: ShellField) -> ResolutionField {
    match field {
        ShellField::InnerDistance => ResolutionField::ShellInner,
        ShellField::GrowthRatio => ResolutionField::ShellRatio,
        ShellField::Count => ResolutionField::ShellCount,
    }
}

impl ResolutionField {
    /// The stable id of the field's text input (focus target).
    pub fn id(self) -> egui::Id {
        egui::Id::new(("mesh_resolution_field", self))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneKind {
    Box,
    Sphere,
    Cylinder,
    ClosedSurface,
}

impl ZoneKind {
    pub const ALL: [ZoneKind; 4] = [
        ZoneKind::Box,
        ZoneKind::Sphere,
        ZoneKind::Cylinder,
        ZoneKind::ClosedSurface,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ZoneKind::Box => ui_text::tr!("mesh_resolution.box"),
            ZoneKind::Sphere => ui_text::tr!("mesh_resolution.sphere"),
            ZoneKind::Cylinder => ui_text::tr!("mesh_resolution.cylinder"),
            ZoneKind::ClosedSurface => ui_text::tr!("mesh_resolution.closed_surface"),
        }
    }

    /// The labels of the zone's coordinate fields, in order.
    fn coordinate_labels(self) -> &'static [ui_text::Text] {
        match self {
            ZoneKind::Box => {
                const {
                    &[
                        ui_text::text!("mesh_resolution.min_x"),
                        ui_text::text!("mesh_resolution.min_y"),
                        ui_text::text!("mesh_resolution.min_z"),
                        ui_text::text!("mesh_resolution.max_x"),
                        ui_text::text!("mesh_resolution.max_y"),
                        ui_text::text!("mesh_resolution.max_z"),
                    ]
                }
            }
            ZoneKind::Sphere => {
                const {
                    &[
                        ui_text::text!("mesh_resolution.centre_x"),
                        ui_text::text!("mesh_resolution.centre_y"),
                        ui_text::text!("mesh_resolution.centre_z"),
                    ]
                }
            }
            ZoneKind::Cylinder => {
                const {
                    &[
                        ui_text::text!("mesh_resolution.axis_start_x"),
                        ui_text::text!("mesh_resolution.axis_start_y"),
                        ui_text::text!("mesh_resolution.axis_start_z"),
                        ui_text::text!("mesh_resolution.axis_end_x"),
                        ui_text::text!("mesh_resolution.axis_end_y"),
                        ui_text::text!("mesh_resolution.axis_end_z"),
                    ]
                }
            }
            ZoneKind::ClosedSurface => &[],
        }
    }

    fn has_radius(self) -> bool {
        matches!(self, ZoneKind::Sphere | ZoneKind::Cylinder)
    }
}

/// One surface region's level fields.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelRow {
    pub patch: String,
    pub min: String,
    pub max: String,
    /// Still the geometry-derived default (labelled as such).
    pub derived: bool,
}

/// One user zone's fields.
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneDraft {
    pub kind: ZoneKind,
    pub coordinates: Vec<String>,
    pub radius: String,
    pub source: Option<PathBuf>,
    /// UIX-09: the bounds of the closed surface in `source`, read when it was chosen (the
    /// viewport draws the zone as these bounds); `None` while no readable file is chosen.
    pub source_bounds: Option<([f64; 3], [f64; 3])>,
    pub level: String,
}

/// The bounds of the STL surface in `path`, as doubles; `None` when it cannot be read.
fn surface_bounds(path: &std::path::Path) -> Option<([f64; 3], [f64; 3])> {
    let mesh = geometry::stl::parse(path).ok()?;
    if mesh.triangles.is_empty() {
        return None;
    }
    let bb = mesh.bounding_box();
    Some((bb.min.map(f64::from), bb.max.map(f64::from)))
}

impl ZoneDraft {
    pub fn new(kind: ZoneKind) -> Self {
        Self {
            kind,
            coordinates: vec![String::new(); kind.coordinate_labels().len()],
            radius: String::new(),
            source: None,
            source_bounds: None,
            level: String::new(),
        }
    }

    fn from_zone(zone: &RefinementZone) -> Self {
        let fmt = |v: &f64| format_length(*v);
        let (kind, coordinates, radius, source) = match &zone.shape {
            ZoneShape::Box { min, max } => (
                ZoneKind::Box,
                min.iter().chain(max.iter()).map(fmt).collect(),
                String::new(),
                None,
            ),
            ZoneShape::Sphere { centre, radius } => (
                ZoneKind::Sphere,
                centre.iter().map(fmt).collect(),
                format_length(*radius),
                None,
            ),
            ZoneShape::Cylinder {
                point1,
                point2,
                radius,
            } => (
                ZoneKind::Cylinder,
                point1.iter().chain(point2.iter()).map(fmt).collect(),
                format_length(*radius),
                None,
            ),
            ZoneShape::ClosedSurface { source } => (
                ZoneKind::ClosedSurface,
                Vec::new(),
                String::new(),
                Some(source.clone()),
            ),
        };
        let source_bounds = source.as_deref().and_then(surface_bounds);
        Self {
            kind,
            coordinates,
            radius,
            source,
            source_bounds,
            level: zone.level.to_string(),
        }
    }
}

/// An S-01 refinement box's level field (TOR-02-5mrbAla).
#[derive(Clone, Debug, PartialEq)]
pub struct BoxLevelDraft {
    pub level: String,
    /// Still the shown default ("Default: 2").
    pub is_default: bool,
}

impl Default for BoxLevelDraft {
    fn default() -> Self {
        Self {
            level: DEFAULT_BOX_ZONE_LEVEL.to_string(),
            is_default: true,
        }
    }
}

/// MSH-18: snappyHexMesh's peak memory per million cells this estimate assumes — the upper
/// end of the usual 1-2 GB per million cells rule of thumb, so the figure errs high like the
/// cell count.
pub const MESH_GB_PER_MILLION_CELLS: f64 = 2.0;

/// MSH-18: the estimate shown above the Mesh button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshSizeEstimate {
    pub cells: f64,
    pub memory_gb: f64,
}

impl MeshSizeEstimate {
    pub fn from_cells(cells: f64) -> Self {
        Self {
            cells,
            memory_gb: cells / 1.0e6 * MESH_GB_PER_MILLION_CELLS,
        }
    }

    /// "Estimated mesh: about 1,250,000 cells (before layers), about 2.5 GB of memory to mesh".
    pub fn text(&self) -> String {
        ui_text::tr!(
            "mesh_resolution.estimated_mesh_about_cells_before_layers",
            u64 = thousands(self.cells.round() as u64),
            memory_gb = format!("{:.1}", self.memory_gb.max(0.1))
        )
    }
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// What the geometry gives the panel each frame (the key decides when defaults are re-derived).
#[derive(Clone, Debug, PartialEq)]
struct GeometryContext {
    key: (usize, [u32; 6], Vec<String>, u64, u64, String),
    domain_min: [f64; 3],
    domain_max: [f64; 3],
    /// The geometry's bounding box in the project unit: its X extent is the chord.
    body_min: [f64; 3],
    body_max: [f64; 3],
    boxes: Vec<([f64; 3], [f64; 3])>,
}

/// A per-frame check of whether the geometry changed, costing O(patches) rather than a pass
/// over every triangle: the Geometry Workspace's `mesh_revision` (bumped on every import,
/// repair, wrap, project load, recovery, and undo/redo, so a replacement mesh with the same
/// counts still has a new revision), and each patch's name and face count (patch edits do not
/// bump the revision). The surface regions follow from these — the named patches with faces,
/// plus the unnamed region when the patches hold fewer faces than the mesh.
type GeometryProbe = (u64, Vec<(String, usize)>);

/// Issue #100: the part of the panel's change key that stands for the S-01 boxes: their count
/// and every box's exact centre and half-extents, so moving or resizing a box (same count)
/// refreshes the bounds shown on the next frame.
fn boxes_probe(boxes: &[RefinementBox]) -> String {
    let mut probe = boxes.len().to_string();
    for b in boxes {
        for v in b.center.iter().chain(b.half_extents.iter()) {
            probe.push_str(&format!(",{:08x}", v.to_bits()));
        }
    }
    probe
}

fn geometry_probe(mesh_revision: u64, patches: &PatchSet) -> GeometryProbe {
    (
        mesh_revision,
        patches
            .patches
            .iter()
            .map(|p| (p.name.clone(), p.face_indices.len()))
            .collect(),
    )
}

/// Formats a length without a trailing ".0" for whole numbers.
pub fn format_length(v: f64) -> String {
    format!("{v}")
}

/// What the caller must do after the panel was drawn this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResolutionAction {
    /// "Browse…" was clicked for this zone: open a native STL dialog and call
    /// `set_zone_source`.
    pub browse_zone: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct ResolutionPanel {
    pub base: String,
    pub base_derived: bool,
    /// MSH-08: draw the base grid over the geometry and show what the surfaces' cells will be.
    pub show_base_grid: bool,
    pub rows: Vec<LevelRow>,
    pub boxes: Vec<BoxLevelDraft>,
    pub zones: Vec<ZoneDraft>,
    /// The zone whose "Remove" is waiting for confirmation, and whether its Cancel still needs
    /// focus.
    pub pending_remove: Option<usize>,
    remove_needs_focus: bool,
    /// Epic hjPfSiw (TOR-02-ejYjM26): "Use refinement shells" and its three field texts. The
    /// fields start empty when the box is first checked — no invented defaults.
    pub shells_on: bool,
    pub shell_inner: String,
    pub shell_ratio: String,
    pub shell_count: String,
    /// The first invalid field from the last rejected Mesh click, with its message.
    pub error: Option<(ResolutionField, String)>,
    /// The field that takes focus next frame.
    pub focus: Option<ResolutionField>,
    /// A pre-issue-#55 project's single user-set level pair, applied to each surface once.
    legacy_levels: Option<(u32, u32)>,
    context: Option<GeometryContext>,
    /// The bounding box and surface regions last computed, with the probe they were computed
    /// at, so an unchanged geometry costs no pass over its triangles (50 ms frame budget).
    geometry_cache: Option<(GeometryProbe, geometry::mesh::BoundingBox, Vec<String>)>,
    /// UIX-36: the zone input whose "Pick" button is armed (set by the Mesh Workspace).
    pub pick_armed: Option<crate::picking::PickTarget>,
    /// UIX-36: a zone "Pick" button pressed this frame, for the Mesh Workspace to arm.
    pub pick_request: Option<crate::picking::PickTarget>,
    /// MSH-30: what the last "Apply blade preset" did.
    pub preset_note: Option<String>,
}

impl ResolutionPanel {
    /// UIX-36: fills zone coordinates from a pick in the 3D view — a point into one corner
    /// (sphere centre, cylinder start or end), a box region into a box zone's two corners.
    /// True when a field changed.
    pub fn apply_pick(
        &mut self,
        target: crate::picking::PickTarget,
        selection: &crate::picking::Selection,
    ) -> bool {
        use crate::picking::{PickTarget, Picked};
        let text = |v: f64| format!("{}", (v * 1e6).round() / 1e6);
        match target {
            PickTarget::ZoneBox(zone) => {
                let (Picked::Region { min, max, .. }, Some(z)) =
                    (&selection.picked, self.zones.get_mut(zone))
                else {
                    return false;
                };
                if z.coordinates.len() != 6 {
                    return false;
                }
                for a in 0..3 {
                    z.coordinates[a] = text(min[a]);
                    z.coordinates[a + 3] = text(max[a]);
                }
                true
            }
            PickTarget::ZoneCoordinates { zone, slot } => {
                let (Some(p), Some(z)) =
                    (PickTarget::point_of(selection), self.zones.get_mut(zone))
                else {
                    return false;
                };
                if z.coordinates.len() < 3 * (slot + 1) {
                    return false;
                }
                for (field, value) in z.coordinates[3 * slot..3 * slot + 3].iter_mut().zip(p) {
                    *field = text(value);
                }
                true
            }
            _ => false,
        }
    }

    /// The panel showing saved settings (project load, recovery, undo/redo). Rows and boxes are
    /// completed from the geometry by the next `sync`.
    pub fn from_settings(settings: &MeshSettings) -> Self {
        Self {
            base: settings
                .base_cell_size
                .map(format_length)
                .unwrap_or_default(),
            base_derived: settings.base_cell_size.is_none() || settings.base_cell_size_derived,
            show_base_grid: false,
            rows: settings
                .surface_levels
                .iter()
                .map(|l| LevelRow {
                    patch: l.patch.clone(),
                    min: l.min.to_string(),
                    max: l.max.to_string(),
                    derived: l.derived,
                })
                .collect(),
            boxes: settings
                .geometry_box_levels
                .iter()
                .map(|l| match l {
                    Some(level) => BoxLevelDraft {
                        level: level.to_string(),
                        is_default: false,
                    },
                    None => BoxLevelDraft::default(),
                })
                .collect(),
            zones: settings.zones.iter().map(ZoneDraft::from_zone).collect(),
            pending_remove: None,
            remove_needs_focus: false,
            error: None,
            focus: None,
            shells_on: settings.shells.is_some(),
            shell_inner: settings
                .shells
                .map(|s| format_length(s.inner_distance))
                .unwrap_or_default(),
            shell_ratio: settings
                .shells
                .map(|s| format_length(s.growth_ratio))
                .unwrap_or_default(),
            shell_count: settings
                .shells
                .map(|s| s.count.to_string())
                .unwrap_or_default(),
            legacy_levels: settings.legacy_levels(),
            context: None,
            geometry_cache: None,
            pick_armed: None,
            pick_request: None,
            preset_note: None,
        }
    }

    /// TOR-02-uCWaKpo: brings the panel in line with the current geometry. Values still marked
    /// derived are re-derived (base cell size from the geometry; levels from the geometry and the
    /// current base cell size), rows follow the surface regions, and each S-01 box has a level
    /// field. A value the user set is never changed.
    ///
    /// This always reads the whole geometry (the bounding box and the surface regions); the
    /// per-frame caller uses `sync_cached` with the Geometry Workspace's mesh revision.
    pub fn sync(
        &mut self,
        mesh: &TriangleMesh,
        domain: &DomainBox,
        patches: &PatchSet,
        boxes: &[RefinementBox],
    ) {
        self.sync_inner(mesh, None, domain, patches, boxes);
    }

    /// `sync` for every frame (50 ms frame budget): the pass over the triangles runs only when
    /// `mesh_revision` (`GeometryWorkspace::mesh_revision`) or a patch changed since the last
    /// call.
    pub fn sync_cached(
        &mut self,
        mesh: &TriangleMesh,
        mesh_revision: u64,
        domain: &DomainBox,
        patches: &PatchSet,
        boxes: &[RefinementBox],
    ) {
        self.sync_inner(mesh, Some(mesh_revision), domain, patches, boxes);
    }

    fn sync_inner(
        &mut self,
        mesh: &TriangleMesh,
        mesh_revision: Option<u64>,
        domain: &DomainBox,
        patches: &PatchSet,
        boxes: &[RefinementBox],
    ) {
        let probe = mesh_revision.map(|r| geometry_probe(r, patches));
        let cached = match (&probe, &self.geometry_cache) {
            (Some(probe), Some((at, bbox, regions))) if at == probe => {
                Some((*bbox, regions.clone()))
            }
            _ => None,
        };
        let (bbox, regions) = match cached {
            Some(hit) => hit,
            None => {
                let bbox = mesh.bounding_box();
                let regions = surface_regions(mesh, patches);
                // A full read with no revision cannot vouch for later frames: drop the cache.
                self.geometry_cache = probe.map(|p| (p, bbox, regions.clone()));
                (bbox, regions)
            }
        };
        let key = (
            mesh.triangles.len(),
            [
                bbox.min[0].to_bits(),
                bbox.min[1].to_bits(),
                bbox.min[2].to_bits(),
                bbox.max[0].to_bits(),
                bbox.max[1].to_bits(),
                bbox.max[2].to_bits(),
            ],
            regions.clone(),
            domain.upstream_chords.to_bits(),
            domain.downstream_chords.to_bits(),
            format!("{}|{}|{}", self.base, self.base_derived, boxes_probe(boxes)),
        );
        if self.context.as_ref().is_some_and(|c| c.key == key) {
            return;
        }
        let (domain_min, domain_max) = domain_bounds(mesh, domain);

        if self.base_derived || self.base.trim().is_empty() {
            self.base = format_length(default_base_cell_size(mesh));
            self.base_derived = true;
        }
        let base = self
            .base
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|b| b.is_finite() && *b > 0.0)
            .unwrap_or_else(|| default_base_cell_size(mesh));
        let derived = default_surface_levels(mesh, patches, base);
        let legacy = self.legacy_levels.take();
        let mut rows = Vec::with_capacity(regions.len());
        for d in derived {
            let existing = self.rows.iter().find(|r| r.patch == d.patch);
            rows.push(match (existing, legacy) {
                (Some(r), _) if !r.derived => r.clone(),
                (None, Some((min, max))) => LevelRow {
                    patch: d.patch.clone(),
                    min: min.to_string(),
                    max: max.to_string(),
                    derived: false,
                },
                _ => LevelRow {
                    patch: d.patch.clone(),
                    min: d.min.to_string(),
                    max: d.max.to_string(),
                    derived: true,
                },
            });
        }
        self.rows = rows;
        self.boxes.resize_with(boxes.len(), BoxLevelDraft::default);

        let box_bounds = boxes
            .iter()
            .map(|b| {
                let (c, h) = (b.center.map(f64::from), b.half_extents.map(f64::from));
                (
                    [c[0] - h[0], c[1] - h[1], c[2] - h[2]],
                    [c[0] + h[0], c[1] + h[1], c[2] + h[2]],
                )
            })
            .collect();
        // The key is taken after the base text may have been filled in, so the next frame does
        // not re-run this for the same values.
        let key = (key.0, key.1, key.2, key.3, key.4, {
            format!("{}|{}|{}", self.base, self.base_derived, boxes_probe(boxes))
        });
        self.context = Some(GeometryContext {
            key,
            domain_min,
            domain_max,
            body_min: bbox.min.map(f64::from),
            body_max: bbox.max.map(f64::from),
            boxes: box_bounds,
        });
    }

    /// TOR-02-92ZLqEt: the achieved background cell size per axis for the current base cell
    /// size, once the geometry is known and the base parses.
    pub fn achieved_cell_size(&self) -> Option<[f64; 3]> {
        let context = self.context.as_ref()?;
        let base: f64 = self.base.trim().parse().ok()?;
        background_cells(context.domain_min, context.domain_max, base)
            .ok()
            .map(|(_, sizes)| sizes)
    }

    /// MSH-08: the domain and the base grid the base cell size gives, once the geometry is
    /// known and the base parses.
    fn base_grid(&self) -> Option<([f64; 3], [f64; 3], meshing::preview::BaseGrid)> {
        let context = self.context.as_ref()?;
        let base: f64 = self.base.trim().parse().ok()?;
        let grid =
            meshing::preview::base_grid(context.domain_min, context.domain_max, base).ok()?;
        Some((context.domain_min, context.domain_max, grid))
    }

    /// MSH-08: the base grid text (counts, cell size against the setting) and the surface cell
    /// size of each named surface at its finest level, under a switch that draws the grid in
    /// the view.
    fn render_base_grid_preview(&mut self, ui: &mut egui::Ui, unit: &str) {
        if self.context.is_none() {
            return;
        }
        ui.checkbox(&mut self.show_base_grid, BASE_GRID_SWITCH_LABEL)
            .on_hover_text(ui_text::tr!(
                "mesh_resolution.draw_the_blockmesh_background_grid_in"
            ));
        let Some((min, max, grid)) = self.base_grid() else {
            return;
        };
        ui.label(grid.text(unit, min, max));
        if !self.show_base_grid {
            return;
        }
        let base = grid.setting;
        for row in &self.rows {
            if let Ok(level) = row.max.trim().parse::<u32>() {
                ui.label(ui_text::tr!(
                    "mesh_resolution.surface_cells_of_at_level",
                    patch = row.patch,
                    level = format!("{:.4}", meshing::preview::surface_cell_size(base, level)),
                    unit = unit,
                    level2 = level
                ));
            }
        }
        ui.weak(ui_text::tr!("mesh_resolution.the_grid_lines_are_drawn_on"));
    }

    /// MSH-18: the cell count and peak meshing memory expected before meshing, from the same
    /// geometry/domain/base/levels estimate the cell limit is checked with
    /// (`refinement_shells::estimate_cells`, checked against real meshes within 25 percent). `None` until the geometry is
    /// known and every field parses.
    pub fn size_estimate(&self) -> Option<MeshSizeEstimate> {
        let context = self.context.as_ref()?;
        let settings = self.parse(LayerSettings::default(), false).ok()?;
        let base = settings.base_cell_size?;
        let cells = meshing::refinement_shells::estimate_cells(
            context.body_min,
            context.body_max,
            context.domain_min,
            context.domain_max,
            base,
            &meshing::refinement_shells::distance_levels(&settings),
        );
        cells
            .is_finite()
            .then(|| MeshSizeEstimate::from_cells(cells))
    }

    /// GEO-13: what the viewport draws for the refinement shapes typed so far — each box,
    /// sphere and cylinder zone whose numbers parse (named as in the list), and each
    /// surface-offset shell while shells are on (named "Shell k"). Each is a set of polylines in
    /// the geometry's coordinates (the project unit, as typed). Zones still being typed draw
    /// nothing; a closed-surface zone is drawn as its surface's bounds.
    pub fn outlines(&self) -> Vec<(String, Vec<meshing::zone_outline::Polyline>)> {
        use meshing::zone_outline as zo;
        let num = |t: &str| t.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        let mut out = Vec::new();
        for (i, draft) in self.zones.iter().enumerate() {
            if draft.kind == ZoneKind::ClosedSurface {
                // UIX-09: a closed-surface zone is drawn as its surface's bounds.
                if let Some((min, max)) = draft.source_bounds {
                    out.push((self.zone_name(i), zo::box_outline(min, max)));
                }
                continue;
            }
            let coords: Option<Vec<f64>> = draft.coordinates.iter().map(|c| num(c)).collect();
            let Some(c) = coords else { continue };
            let p = |o: usize| [c[o], c[o + 1], c[o + 2]];
            let radius = num(&draft.radius).filter(|r| *r > 0.0);
            let lines = match (draft.kind, radius) {
                (ZoneKind::Box, _) => zo::box_outline(p(0), p(3)),
                (ZoneKind::Sphere, Some(r)) => zo::sphere_outline(p(0), r),
                (ZoneKind::Cylinder, Some(r)) => zo::cylinder_outline(p(0), p(3), r),
                _ => continue,
            };
            if !lines.is_empty() {
                out.push((self.zone_name(i), lines));
            }
        }
        if let Some((min, max, grid)) = self.base_grid().filter(|_| self.show_base_grid) {
            out.push((
                BASE_GRID_OUTLINE.to_string(),
                meshing::preview::grid_outline(min, max, &grid),
            ));
        }
        if let (true, Some(ctx)) = (self.shells_on, self.context.as_ref()) {
            let inner = num(&self.shell_inner).filter(|v| *v > 0.0);
            let ratio = num(&self.shell_ratio).filter(|v| *v > 1.0);
            let count = self.shell_count.trim().parse::<u32>().ok();
            if let (Some(inner), Some(ratio), Some(count)) = (inner, ratio, count) {
                for k in 1..=count.min(meshing::refinement_shells::MAX_SHELLS) {
                    let distance = inner * ratio.powi(k as i32 - 1);
                    out.push((
                        ui_text::tr!("mesh_resolution.shell", k = k),
                        zo::shell_outline(ctx.body_min, ctx.body_max, distance),
                    ));
                }
            }
        }
        out
    }

    /// The domain box the zones are checked against, once the geometry is known.
    pub fn domain(&self) -> Option<([f64; 3], [f64; 3])> {
        self.context.as_ref().map(|c| (c.domain_min, c.domain_max))
    }

    /// The display name of user zone `index` ("Box 1", "Sphere 2", …).
    pub fn zone_name(&self, index: usize) -> String {
        let kind = self.zones[index].kind;
        let n = self.zones[..=index]
            .iter()
            .filter(|z| z.kind == kind)
            .count();
        format!("{} {n}", kind.label())
    }

    pub fn add_zone(&mut self, kind: ZoneKind) {
        self.zones.push(ZoneDraft::new(kind));
    }

    pub fn set_zone_source(&mut self, index: usize, path: PathBuf) {
        if let Some(zone) = self.zones.get_mut(index) {
            zone.source_bounds = surface_bounds(&path);
            zone.source = Some(path);
        }
    }

    /// The fields as `MeshSettings` (with `layers`), or the first invalid field and its
    /// message. With `check_zones`, each zone is also checked against the domain (which reads a
    /// closed surface's STL) — as a Mesh click does; a project save does not.
    pub fn parse(
        &self,
        layers: LayerSettings,
        check_zones: bool,
    ) -> Result<MeshSettings, (ResolutionField, String)> {
        let base = self
            .base
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|b| b.is_finite() && *b > 0.0)
            .ok_or((ResolutionField::Base, BASE_CELL_SIZE_PROBLEM.to_string()))?;
        if let Some(context) = &self.context {
            background_cells(context.domain_min, context.domain_max, base)
                .map_err(|e| (ResolutionField::Base, e))?;
        }

        let level = |text: &str| -> Option<u32> {
            text.trim()
                .parse::<u32>()
                .ok()
                .filter(|l| *l <= MAX_SURFACE_LEVEL)
        };
        let mut surface_levels = Vec::with_capacity(self.rows.len());
        for (i, row) in self.rows.iter().enumerate() {
            let name = display_patch(&row.patch);
            let max = level(&row.max)
                .ok_or_else(|| (ResolutionField::Max(i), level_range_problem(name)))?;
            let min = level(&row.min)
                .ok_or_else(|| (ResolutionField::Min(i), level_range_problem(name)))?;
            if min > max {
                return Err((ResolutionField::Min(i), min_above_max_problem(name, max)));
            }
            surface_levels.push(PatchLevels {
                patch: row.patch.clone(),
                min,
                max,
                derived: row.derived,
            });
        }

        let mut geometry_box_levels = Vec::with_capacity(self.boxes.len());
        for (i, b) in self.boxes.iter().enumerate() {
            let l = level(&b.level).ok_or_else(|| {
                (
                    ResolutionField::BoxLevel(i),
                    level_problem(&ui_text::tr!("mesh_resolution.geometry_box", i = i + 1)),
                )
            })?;
            geometry_box_levels.push((!b.is_default).then_some(l));
        }

        let mut zones = Vec::with_capacity(self.zones.len());
        for (i, draft) in self.zones.iter().enumerate() {
            let name = self.zone_name(i);
            let level = level(&draft.level)
                .ok_or_else(|| (ResolutionField::ZoneLevel(i), level_problem(&name)))?;
            let coords: Option<Vec<f64>> = draft
                .coordinates
                .iter()
                .map(|c| c.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
                .collect();
            let coords = coords.ok_or_else(|| {
                (
                    ResolutionField::ZoneCoordinates(i),
                    ui_text::tr!(
                        "mesh_resolution.coordinates_of_zone_must_be_numbers",
                        name = name
                    ),
                )
            })?;
            // A box has no radius; a sphere or cylinder radius that is not a number is named as
            // such, not read as 0 (which would show "must be greater than 0").
            let radius = match draft.kind {
                ZoneKind::Sphere | ZoneKind::Cylinder => draft
                    .radius
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| {
                        (
                            ResolutionField::ZoneRadius(i),
                            ui_text::tr!("mesh_resolution.radius_of_zone_must_be_a", name = name),
                        )
                    })?,
                _ => 0.0,
            };
            let p = |o: usize| [coords[o], coords[o + 1], coords[o + 2]];
            let shape = match draft.kind {
                ZoneKind::Box => ZoneShape::Box {
                    min: p(0),
                    max: p(3),
                },
                ZoneKind::Sphere => ZoneShape::Sphere {
                    centre: p(0),
                    radius,
                },
                ZoneKind::Cylinder => ZoneShape::Cylinder {
                    point1: p(0),
                    point2: p(3),
                    radius,
                },
                ZoneKind::ClosedSurface => ZoneShape::ClosedSurface {
                    source: draft.source.clone().ok_or_else(|| {
                        (
                            ResolutionField::Zone(i),
                            ui_text::tr!(
                                "mesh_resolution.zone_has_no_surface_file_click",
                                name = name
                            ),
                        )
                    })?,
                },
            };
            let zone = RefinementZone { shape, level };
            if check_zones {
                if let Some(domain) = self.domain() {
                    zone.validate(&name, domain).map_err(|p| {
                        let field = match p.field {
                            ZoneField::Level => ResolutionField::ZoneLevel(i),
                            ZoneField::Radius => ResolutionField::ZoneRadius(i),
                            ZoneField::Coordinates => ResolutionField::ZoneCoordinates(i),
                            ZoneField::Zone => ResolutionField::Zone(i),
                        };
                        (field, p.message)
                    })?;
                }
            }
            zones.push(zone);
        }

        // Epic hjPfSiw (TOR-02-K2a4FJF): off is `None`; on, the three fields are checked, in
        // order, against the surface's Max level.
        let shells = if self.shells_on {
            let limit = meshing::refinement_shells::surface_max_level_of(&surface_levels);
            Some(
                ShellSettings::parse(
                    &self.shell_inner,
                    &self.shell_ratio,
                    &self.shell_count,
                    limit,
                )
                .map_err(|p| (shell_field(p.field), p.message))?,
            )
        } else {
            None
        };

        Ok(MeshSettings {
            base_cell_size: Some(base),
            base_cell_size_derived: self.base_derived,
            surface_levels,
            zones,
            geometry_box_levels,
            layers,
            shells,
            // GEO-10: kept by the Mesh Workspace (`render_feature_angle`), set by its callers.
            feature_angle_deg: None,
            // MSH-03: kept by the Mesh Workspace (`render_stage_settings`), set by its callers.
            stages: Default::default(),
            // MSH-04: kept by the Mesh Workspace (`render_stage_settings`), set by its callers.
            polyhedral: false,
            // MSH-26: kept by the Mesh Workspace (`render_rotor_zone`), set by its callers.
            rotor_zone: None,
            // MSH-28: kept by the Mesh Workspace, set by its callers.
            ami_zones: Vec::new(),
            // MSH-16: kept by the Mesh Workspace, set by its callers.
            adaptive: None,
            // ARC-08.2: a pre-#55 level pair not yet carried over to the patches (the Mesh
            // tab has not been shown since the project was opened) is saved again as it was,
            // so a save in between loses nothing.
            legacy_level_min: self.legacy_levels.map(|(min, _)| min),
            legacy_level_max: self.legacy_levels.map(|(_, max)| max),
            // MSH-35 / MSH-34: kept by the Mesh Workspace, set by its callers.
            export_vtk: false,
            tuning: Default::default(),
        })
    }

    /// TOR-02-YcWdTQp: `parse` for a Mesh click — on an invalid field, shows its message next
    /// to it and moves focus to it.
    pub fn parse_for_mesh(&mut self, layers: LayerSettings) -> Option<MeshSettings> {
        match self.parse(layers, true) {
            Ok(settings) => {
                self.error = None;
                Some(settings)
            }
            Err((field, message)) => {
                self.focus = Some(field);
                self.error = Some((field, message));
                None
            }
        }
    }

    /// Takes `settings`' surface levels into the fields (after a Suggested Fix raised them).
    pub fn load_levels(&mut self, settings: &MeshSettings) {
        for row in &mut self.rows {
            if let Some(l) = settings.levels_for(&row.patch) {
                row.min = l.min.to_string();
                row.max = l.max.to_string();
                row.derived = l.derived;
            }
        }
    }

    /// TOR-02-uCWaKpo: the change-history text for a run with `settings` (`unit` is the
    /// project's length unit symbol): each value is marked as a geometry-derived default or a
    /// user value.
    pub fn history_description(settings: &MeshSettings, unit: &str) -> String {
        let tag = |derived: bool| {
            if derived {
                ui_text::tr!("mesh_resolution.geometry_derived_default")
            } else {
                ui_text::tr!("mesh_resolution.user_value")
            }
        };
        let mut parts = vec![ui_text::tr!(
            "mesh_resolution.base_cell_size",
            format_length = settings
                .base_cell_size
                .map(format_length)
                .unwrap_or_default(),
            unit = unit,
            base_cell_size_derived = tag(settings.base_cell_size_derived)
        )];
        for l in &settings.surface_levels {
            parts.push(ui_text::tr!(
                "mesh_resolution.min_level_and_max_level",
                patch = display_patch(&l.patch),
                l = l.min,
                l2 = l.max,
                derived = tag(l.derived)
            ));
        }
        let shell = meshing::case_writer::near_surface_refinement(settings);
        if !shell.is_empty() {
            parts.push(ui_text::tr!(
                "mesh_resolution.near_surface_refinement_added",
                unit = shell_text(&shell, unit)
            ));
        }
        // Epic hjPfSiw (TOR-02-WZVw1wj): the shells the run used, or that they were off.
        parts.push(match settings.shells {
            Some(s) => ui_text::tr!(
                "mesh_resolution.refinement_shells_shell_inner_distance",
                inner_distance = format_length(s.inner_distance),
                unit = unit,
                growth_ratio = format_length(s.growth_ratio),
                s = s.count,
                else_value = if s.count == 1 { "" } else { "s" }
            ),
            None => ui_text::tr!("mesh_resolution.refinement_shells_off").to_string(),
        });
        ui_text::tr!(
            "mesh_resolution.mesh_run_resolution",
            parts = parts.join("; ")
        )
    }

    /// TOR-02-ejYjM26: the chord — the geometry's X extent, the definition the domain box
    /// uses — once the geometry is known.
    pub fn chord(&self) -> Option<f64> {
        let c = self.context.as_ref()?;
        let chord = c.body_max[0] - c.body_min[0];
        (chord.is_finite() && chord > 0.0).then_some(chord)
    }

    /// TOR-02-YpaSDLh: one line per shell as the fields stand — "Shell 1: within 100 mm
    /// (0.1 chord), level 4". Empty while shells are off or the fields do not (yet) parse.
    pub fn shell_lines(&self, unit: &str) -> Vec<String> {
        if !self.shells_on {
            return Vec::new();
        }
        let max_levels: Option<Vec<PatchLevels>> = self
            .rows
            .iter()
            .map(|r| {
                Some(PatchLevels {
                    patch: r.patch.clone(),
                    min: 0,
                    max: r.max.trim().parse::<u32>().ok()?,
                    derived: false,
                })
            })
            .collect();
        let Some(max_levels) = max_levels else {
            return Vec::new();
        };
        let limit = meshing::refinement_shells::surface_max_level_of(&max_levels);
        let Ok(shells) = ShellSettings::parse(
            &self.shell_inner,
            &self.shell_ratio,
            &self.shell_count,
            limit,
        ) else {
            return Vec::new();
        };
        let Some((_, max_level)) = limit else {
            return Vec::new();
        };
        let chord = self.chord();
        shells
            .levels(max_level)
            .iter()
            .enumerate()
            .map(|(i, (distance, level))| {
                let in_chords = chord.map(|c| {
                    let chords = (distance / c * 1000.0).round() / 1000.0;
                    ui_text::tr!(
                        "mesh_resolution.chord",
                        chords = format_length(chords),
                        else_value = if chords > 1.0 { "s" } else { "" }
                    )
                });
                ui_text::tr!(
                    "mesh_resolution.shell_within_level",
                    i = i + 1,
                    distance = format_length(*distance),
                    unit = unit,
                    in_chords = in_chords.unwrap_or_default(),
                    level = level
                )
            })
            .collect()
    }

    /// The near-surface refinement the current fields would add (empty while they do not
    /// parse, or when no surface asks for a level above 0).
    pub fn near_surface_refinement(&self) -> Vec<(f64, u32)> {
        let Some(base) = self
            .base
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|b| b.is_finite() && *b > 0.0)
        else {
            return Vec::new();
        };
        let mins: Option<Vec<u32>> = self
            .rows
            .iter()
            .map(|r| {
                r.min
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|l| *l <= MAX_SURFACE_LEVEL)
            })
            .collect();
        let Some(mins) = mins else {
            return Vec::new();
        };
        let settings = MeshSettings {
            base_cell_size: Some(base),
            surface_levels: mins
                .into_iter()
                .map(|min| PatchLevels {
                    patch: String::new(),
                    min,
                    max: min,
                    derived: false,
                })
                .collect(),
            ..MeshSettings::default()
        };
        meshing::case_writer::near_surface_refinement(&settings)
    }

    fn error_for(&self, field: ResolutionField) -> Option<&str> {
        self.error
            .as_ref()
            .filter(|(f, _)| *f == field)
            .map(|(_, m)| m.as_str())
    }

    /// One labelled text field; editing it calls `on_edit`. Shows `field`'s error next to it and
    /// takes focus when asked.
    fn text_field(
        ui: &mut egui::Ui,
        label: &str,
        value: &mut String,
        field: ResolutionField,
        focus: Option<ResolutionField>,
        width: f32,
    ) -> bool {
        let caption = label;
        let label = ui.label(label);
        let response = ui
            .add(
                egui::TextEdit::singleline(value)
                    .id(field.id())
                    .desired_width(width),
            )
            .on_hover_text(if caption == "Level" {
                ui_text::tr!("mesh_resolution.the_refinement_level_here_each_level").to_string()
            } else {
                ui_text::tr!(
                    "mesh_resolution.a_number_a_problem_with_it",
                    caption = caption
                )
            })
            .labelled_by(label.id);
        if focus == Some(field) {
            response.request_focus();
        }
        response.changed()
    }

    fn show_error(&self, ui: &mut egui::Ui, field: ResolutionField) {
        if let Some(message) = self.error_for(field) {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
    }

    /// MSH-30: gives every blade surface its preset levels (`meshing::blade_preset`) and tips
    /// finer ones; other surfaces are left alone. Returns how many rows changed and sets the
    /// note shown beside the button.
    pub fn apply_blade_preset(&mut self) -> usize {
        let mut blades = 0;
        let mut tips = 0;
        for row in &mut self.rows {
            let Some(kind) = meshing::blade_preset::classify(&row.patch) else {
                continue;
            };
            let (min, max) = kind.levels();
            row.min = min.to_string();
            row.max = max.to_string();
            row.derived = false;
            match kind {
                meshing::blade_preset::BladeSurface::Blade => blades += 1,
                meshing::blade_preset::BladeSurface::Tip => tips += 1,
            }
        }
        self.preset_note = Some(if blades + tips == 0 {
            BLADE_PRESET_NONE.to_string()
        } else {
            ui_text::tr!(
                "mesh_resolution.blade_preset_set_blade_surface_s",
                blades = blades,
                blade_preset = meshing::blade_preset::BLADE_LEVELS.0,
                blade_preset2 = meshing::blade_preset::BLADE_LEVELS.1,
                tips = tips,
                blade_preset3 = meshing::blade_preset::TIP_LEVELS.0,
                blade_preset4 = meshing::blade_preset::TIP_LEVELS.1
            )
        });
        blades + tips
    }

    /// Draws the panel (`unit` is the project's length unit symbol, e.g. "mm").
    pub fn ui(&mut self, ui: &mut egui::Ui, unit: &str) -> ResolutionAction {
        let mut action = ResolutionAction::default();
        let focus = self.focus.take();
        // TOR-02-92ZLqEt / TOR-02-uCWaKpo: base cell size and the achieved size per axis.
        ui.horizontal_wrapped(|ui| {
            if Self::text_field(
                ui,
                &ui_text::tr!("mesh_resolution.base_cell_size_2", unit = unit),
                &mut self.base,
                ResolutionField::Base,
                focus,
                72.0,
            ) {
                self.base_derived = false;
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.base_cell_size");
            if self.base_derived {
                ui.weak(DERIVED_LABEL);
            }
        });
        self.show_error(ui, ResolutionField::Base);
        if let Some([x, y, z]) = self.achieved_cell_size() {
            ui.label(ui_text::tr!(
                "mesh_resolution.achieved_background_cell_size_along_x",
                x = format!("{:.1}", x),
                unit = unit,
                y = format!("{:.1}", y),
                z = format!("{:.1}", z)
            ));
        }

        // MSH-08: the base grid and the surface cell sizes, before meshing.
        self.render_base_grid_preview(ui, unit);

        // MSH-18: cell count and memory, estimated before meshing.
        if let Some(estimate) = self.size_estimate() {
            ui.label(estimate.text());
        }

        // TOR-02-lPT1Yub: per-surface levels.
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(ui_text::tr!("mesh_resolution.surface_refinement"));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.surface_levels");
        });
        if self.rows.is_empty() {
            ui.weak(ui_text::tr!(
                "mesh_resolution.import_a_geometry_on_the_geometry"
            ));
        }
        if !self.rows.is_empty() {
            // The explanation sits under the button, so it wraps at any text size (UIX-16).
            if ui
                .button(BLADE_PRESET_LABEL)
                .on_hover_text(ui_text::tr!(
                    "mesh_resolution.set_finer_surface_levels_on_the"
                ))
                .clicked()
            {
                self.apply_blade_preset();
            }
            ui.weak(ui_text::tr!(
                "mesh_resolution.rotor_blades_and_their_tips_surfaces"
            ));
            if let Some(note) = &self.preset_note {
                ui.label(note);
            }
        }
        for i in 0..self.rows.len() {
            let name = display_patch(&self.rows[i].patch).to_string();
            let mut edited = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(&name);
                edited |= Self::text_field(
                    ui,
                    &ui_text::tr!("mesh_resolution.min_level", name = name),
                    &mut self.rows[i].min,
                    ResolutionField::Min(i),
                    focus,
                    32.0,
                );
                edited |= Self::text_field(
                    ui,
                    &ui_text::tr!("mesh_resolution.max_level", name = name),
                    &mut self.rows[i].max,
                    ResolutionField::Max(i),
                    focus,
                    32.0,
                );
                if self.rows[i].derived && !edited {
                    ui.weak(DERIVED_LABEL);
                }
            });
            if edited {
                self.rows[i].derived = false;
            }
            self.show_error(ui, ResolutionField::Min(i));
            self.show_error(ui, ResolutionField::Max(i));
        }
        // The near-surface refinement ORION adds so these levels are reached
        // (`case_writer::near_surface_refinement`): shown, never applied unseen.
        let shell = self.near_surface_refinement();
        if !shell.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{NEAR_SURFACE_LABEL}: {}",
                    shell_text(&shell, unit)
                ));
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "mesh.near_surface");
            });
        }

        // Epic hjPfSiw: distance refinement shells (TOR-02-ejYjM26, TOR-02-YpaSDLh), per
        // surface, off by default, merged with the automatic block above.
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(ui_text::tr!("mesh_resolution.refinement_shells"));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.shells");
        });
        if ui
            .checkbox(
                &mut self.shells_on,
                ui_text::tr!("mesh_resolution.use_refinement_shells"),
            )
            .on_hover_text(ui_text::tr!(
                "mesh_resolution.refine_the_cells_near_each_surface"
            ))
            .changed()
        {
            self.error = None;
        }
        if !self.shells_on {
            ui.label(ui_text::tr!("mesh_resolution.refinement_shells_off"));
        }
        if let Some(chord) = self.chord() {
            ui.label(ui_text::tr!(
                "mesh_resolution.chord_the_geometry_s_x_extent",
                chord = format_length(chord),
                unit = unit
            ));
        }
        if self.shells_on {
            ui.weak(ui_text::tr!(
                "mesh_resolution.shells_apply_to_the_geometry_as",
                MAX_SHELLS = MAX_SHELLS
            ));
            ui.horizontal_wrapped(|ui| {
                Self::text_field(
                    ui,
                    &ui_text::tr!("mesh_resolution.shell_inner_distance", unit = unit),
                    &mut self.shell_inner,
                    ResolutionField::ShellInner,
                    focus,
                    72.0,
                );
            });
            self.show_error(ui, ResolutionField::ShellInner);
            ui.horizontal_wrapped(|ui| {
                Self::text_field(
                    ui,
                    ui_text::tr!("mesh_resolution.growth_ratio"),
                    &mut self.shell_ratio,
                    ResolutionField::ShellRatio,
                    focus,
                    48.0,
                );
            });
            self.show_error(ui, ResolutionField::ShellRatio);
            ui.horizontal_wrapped(|ui| {
                Self::text_field(
                    ui,
                    ui_text::tr!("mesh_resolution.shell_count"),
                    &mut self.shell_count,
                    ResolutionField::ShellCount,
                    focus,
                    32.0,
                );
            });
            self.show_error(ui, ResolutionField::ShellCount);
            for line in self.shell_lines(unit) {
                ui.label(line);
            }
        }

        // TOR-02-MJCfHfs / TOR-02-5mrbAla: refinement zones.
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(ui_text::tr!("mesh_resolution.refinement_zones"));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.zones");
        });
        if self.boxes.is_empty() && self.zones.is_empty() {
            ui.weak(ZONES_EMPTY_TEXT);
        }
        let box_bounds = self
            .context
            .as_ref()
            .map(|c| c.boxes.clone())
            .unwrap_or_default();
        for i in 0..self.boxes.len() {
            ui.horizontal(|ui| {
                ui.label(ui_text::tr!("mesh_resolution.geometry_box_box", i = i + 1));
                if let Some((min, max)) = box_bounds.get(i) {
                    ui.weak(ui_text::tr!(
                        "mesh_resolution.from_to",
                        value = min[0],
                        value2 = min[1],
                        value3 = min[2],
                        value4 = max[0],
                        value5 = max[1],
                        value6 = max[2],
                        unit = unit
                    ));
                }
                if Self::text_field(
                    ui,
                    ui_text::tr!("mesh_resolution.level"),
                    &mut self.boxes[i].level,
                    ResolutionField::BoxLevel(i),
                    focus,
                    32.0,
                ) {
                    self.boxes[i].is_default = false;
                }
                if self.boxes[i].is_default {
                    ui.weak(ui_text::tr!(
                        "mesh_resolution.default",
                        DEFAULT_BOX_ZONE_LEVEL = DEFAULT_BOX_ZONE_LEVEL
                    ));
                }
            });
            self.show_error(ui, ResolutionField::BoxLevel(i));
        }
        let mut remove = None;
        for i in 0..self.zones.len() {
            let name = self.zone_name(i);
            let kind = self.zones[i].kind;
            ui.horizontal_wrapped(|ui| {
                ui.label(&name);
                for (c, label) in kind.coordinate_labels().iter().enumerate() {
                    Self::text_field(
                        ui,
                        &format!("{label} ({unit})"),
                        &mut self.zones[i].coordinates[c],
                        ResolutionField::ZoneCoordinate(i, c),
                        if c == 0 && focus == Some(ResolutionField::ZoneCoordinates(i)) {
                            Some(ResolutionField::ZoneCoordinate(i, 0))
                        } else {
                            focus
                        },
                        56.0,
                    );
                }
                let pick_targets: Vec<crate::picking::PickTarget> = match kind {
                    ZoneKind::Box => vec![crate::picking::PickTarget::ZoneBox(i)],
                    ZoneKind::Sphere => {
                        vec![crate::picking::PickTarget::ZoneCoordinates { zone: i, slot: 0 }]
                    }
                    ZoneKind::Cylinder => (0..2)
                        .map(|slot| crate::picking::PickTarget::ZoneCoordinates { zone: i, slot })
                        .collect(),
                    ZoneKind::ClosedSurface => Vec::new(),
                };
                for target in pick_targets {
                    if crate::picking::pick_button(ui, target, self.pick_armed) {
                        self.pick_request = Some(target);
                    }
                }
                if kind.has_radius() {
                    Self::text_field(
                        ui,
                        &ui_text::tr!("mesh_resolution.radius", unit = unit),
                        &mut self.zones[i].radius,
                        ResolutionField::ZoneRadius(i),
                        focus,
                        56.0,
                    );
                }
                if kind == ZoneKind::ClosedSurface {
                    let shown = self.zones[i]
                        .source
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| {
                            ui_text::tr!("mesh_resolution.no_file_chosen").to_string()
                        });
                    ui.label(shown);
                    if ui
                        .add(egui::Button::new(ui_text::tr!("mesh_resolution.browse")))
                        .on_hover_text(ui_text::tr!("mesh_resolution.choose_a_closed_stl_surface"))
                        .clicked()
                    {
                        action.browse_zone = Some(i);
                    }
                }
                Self::text_field(
                    ui,
                    ui_text::tr!("mesh_resolution.level"),
                    &mut self.zones[i].level,
                    ResolutionField::ZoneLevel(i),
                    focus,
                    32.0,
                );
                if ui
                    .button(ui_text::tr!("mesh_resolution.remove"))
                    .on_hover_text(ui_text::tr!(
                        "mesh_resolution.remove_this_refinement_zone_asks_first"
                    ))
                    .clicked()
                {
                    self.pending_remove = Some(i);
                    self.remove_needs_focus = true;
                }
            });
            // UX Baseline "Destructive actions": removing a zone discards its fields, so it is
            // confirmed first; Cancel is the default and Escape cancels.
            if self.pending_remove == Some(i) {
                ui.horizontal(|ui| {
                    ui.label(ui_text::tr!(
                        "mesh_resolution.remove_its_settings_will_be_discarded",
                        name = name
                    ));
                    let cancel = ui
                        .button(ui_text::tr!("mesh_resolution.cancel"))
                        .on_hover_text(ui_text::tr!("mesh_resolution.keep_the_zone_escape"));
                    if self.remove_needs_focus {
                        cancel.request_focus();
                        self.remove_needs_focus = false;
                    }
                    let escape = ui.input(|inp| inp.key_pressed(egui::Key::Escape));
                    if cancel.clicked() || escape {
                        self.pending_remove = None;
                    } else if ui
                        .button(ui_text::tr!("mesh_resolution.remove_zone"))
                        .on_hover_text(ui_text::tr!(
                            "mesh_resolution.discard_this_zone_and_its_settings"
                        ))
                        .clicked()
                    {
                        remove = Some(i);
                        self.pending_remove = None;
                    }
                });
            }
            for field in [
                ResolutionField::ZoneCoordinates(i),
                ResolutionField::ZoneRadius(i),
                ResolutionField::ZoneLevel(i),
                ResolutionField::Zone(i),
            ] {
                self.show_error(ui, field);
            }
        }
        if let Some(i) = remove {
            self.zones.remove(i);
            self.error = None;
        }
        let add_zone = ui.menu_button(ui_text::tr!("mesh_resolution.add_zone"), |ui| {
            for kind in ZoneKind::ALL {
                if ui
                    .button(kind.label())
                    .on_hover_text(ui_text::tr!(
                        "mesh_resolution.add_a_refinement_zone",
                        label = kind.label()
                    ))
                    .clicked()
                {
                    self.add_zone(kind);
                    ui.close_menu();
                }
            }
        });
        add_zone
            .response
            .on_hover_text(ui_text::tr!("mesh_resolution.add_a_refinement_zone_a_box"));
        action
    }
}

/// "level 6 within 15.625 mm, level 5 within 31.25 mm, …" — the near-surface refinement as S-02
/// and the change history state it.
pub fn shell_text(shell: &[(f64, u32)], unit: &str) -> String {
    shell
        .iter()
        .map(|(d, k)| {
            ui_text::tr!(
                "mesh_resolution.level_within",
                k = k,
                d = format_length(*d),
                unit = unit
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// How a surface region is named on screen: faces no patch names are "(unnamed faces)".
pub fn display_patch(patch: &str) -> &str {
    if patch == UNNAMED_REGION {
        ui_text::tr!("mesh_resolution.unnamed_faces")
    } else {
        patch
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use geometry::patch::Patch;

    /// The wing box reference case (docs/requirements/fixtures/wing-box.md).
    pub(crate) fn wing_box() -> (TriangleMesh, PatchSet, DomainBox) {
        let (x, y, z) = (1000.0f32, 100.0f32, 200.0f32);
        let mesh = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [x, 0.0, 0.0],
                [x, y, 0.0],
                [0.0, y, 0.0],
                [0.0, 0.0, z],
                [x, 0.0, z],
                [x, y, z],
                [0.0, y, z],
            ],
            triangles: vec![
                [0, 2, 1],
                [0, 3, 2],
                [4, 5, 6],
                [4, 6, 7],
                [0, 1, 5],
                [0, 5, 4],
                [1, 2, 6],
                [1, 6, 5],
                [2, 3, 7],
                [2, 7, 6],
                [3, 0, 4],
                [3, 4, 7],
            ],
        };
        let patches = PatchSet {
            patches: vec![Patch {
                name: "wing".to_string(),
                face_indices: (0..12).collect(),
                kind: Default::default(),
            }],
        };
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        (mesh, patches, domain)
    }

    fn synced() -> ResolutionPanel {
        let (mesh, patches, domain) = wing_box();
        let mut panel = ResolutionPanel::default();
        panel.sync(&mesh, &domain, &patches, &[]);
        panel
    }

    /// MSH-18: before meshing, the panel estimates the cell count from the same calculation the
    /// cell limit uses, and the memory from it; a finer base cell size raises both, and no
    /// estimate is shown while a field does not parse.
    #[test]
    fn test_msh_18_cell_count_and_memory_estimated_before_meshing() {
        let mut panel = synced();
        let coarse = panel
            .size_estimate()
            .expect("an estimate once the geometry is known");
        let settings = panel.parse(LayerSettings::default(), false).unwrap();
        let (domain_min, domain_max) = panel.domain().unwrap();
        let context = panel.context.as_ref().unwrap();
        let expected = meshing::refinement_shells::estimate_cells(
            context.body_min,
            context.body_max,
            domain_min,
            domain_max,
            500.0,
            &meshing::refinement_shells::distance_levels(&settings),
        );
        assert_eq!(coarse.cells, expected);
        assert_eq!(
            coarse.memory_gb,
            expected / 1.0e6 * MESH_GB_PER_MILLION_CELLS
        );
        assert!(coarse.text().starts_with("Estimated mesh: about "));
        assert!(coarse.text().contains(" cells before layers, about "));

        panel.base = "250".to_string();
        let fine = panel.size_estimate().unwrap();
        assert!(fine.cells > coarse.cells && fine.memory_gb > coarse.memory_gb);

        panel.base = "abc".to_string();
        assert_eq!(panel.size_estimate(), None);
    }

    #[test]
    fn test_msh_18_estimate_text_groups_thousands() {
        let e = MeshSizeEstimate::from_cells(1_250_000.4);
        assert_eq!(
            e.text(),
            "Estimated mesh: about 1,250,000 cells before layers, about 2.5 GB of memory to mesh"
        );
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
    }

    /// TOR-02-uCWaKpo: with nothing changed, the panel shows the derived 500 mm base and `wing`
    /// levels 6/6, all marked derived.
    #[test]
    fn test_tor_02_ucwakpo_sync_fills_derived_defaults() {
        let panel = synced();
        assert_eq!(panel.base, "500");
        assert!(panel.base_derived);
        assert_eq!(
            panel.rows,
            vec![LevelRow {
                patch: "wing".to_string(),
                min: "6".to_string(),
                max: "6".to_string(),
                derived: true,
            }]
        );
    }

    /// MSH-30: the blade preset gives each blade surface its levels and each tip finer ones,
    /// leaves other surfaces alone, marks the rows as set by the user, and says when nothing is
    /// named like a blade.
    #[test]
    fn test_msh_30_blade_preset_sets_a_level_for_each_blade_surface() {
        let row = |patch: &str| LevelRow {
            patch: patch.to_string(),
            min: "2".to_string(),
            max: "3".to_string(),
            derived: true,
        };
        let mut panel = synced();
        panel.rows = vec![row("hub"), row("blade1"), row("blade2"), row("blade1_tip")];
        assert_eq!(panel.apply_blade_preset(), 3);
        let levels = |i: usize| (panel.rows[i].min.clone(), panel.rows[i].max.clone());
        assert_eq!(levels(0), ("2".to_string(), "3".to_string()));
        assert!(panel.rows[0].derived && !panel.rows[1].derived);
        assert_eq!(levels(1), ("4".to_string(), "5".to_string()));
        assert_eq!(levels(2), levels(1));
        assert_eq!(levels(3), ("5".to_string(), "6".to_string()));
        assert!(panel
            .preset_note
            .as_ref()
            .unwrap()
            .contains("2 blade surface(s)"));

        let mut none = synced();
        assert_eq!(none.apply_blade_preset(), 0);
        assert_eq!(none.preset_note.as_deref(), Some(BLADE_PRESET_NONE.get()));
    }

    /// TOR-02-92ZLqEt: a 250 mm base shows the achieved 250.0 / 248.1 / 249.4 mm sizes.
    #[test]
    fn test_tor_02_92zlqet_achieved_size_for_250mm() {
        let mut panel = synced();
        panel.base = "250".to_string();
        panel.base_derived = false;
        let [x, y, z] = panel.achieved_cell_size().unwrap();
        assert_eq!(format!("{x:.1} {y:.1} {z:.1}"), "250.0 248.1 249.4");
    }

    /// PR #86 re-review: a re-imported mesh with the same vertex/triangle counts and patches but
    /// different coordinates (here the wing box scaled ×2) has a new `mesh_revision`, so the
    /// per-frame `sync_cached` re-reads it: the bounding box, the derived base, and the achieved
    /// sizes follow the new geometry.
    #[test]
    fn test_tor_02_ucwakpo_same_counts_new_revision_recomputes_geometry() {
        let (mesh, patches, domain) = wing_box();
        let mut panel = ResolutionPanel::default();
        panel.sync_cached(&mesh, 1, &domain, &patches, &[]);
        assert_eq!(panel.base, "500");
        let before = panel.achieved_cell_size().unwrap();

        let mut scaled = mesh.clone();
        for v in &mut scaled.vertices {
            for c in v.iter_mut() {
                *c *= 2.0;
            }
        }
        assert_eq!(scaled.vertices.len(), mesh.vertices.len());
        assert_eq!(scaled.triangles.len(), mesh.triangles.len());
        panel.sync_cached(&scaled, 2, &domain, &patches, &[]);
        assert_eq!(panel.base, "1000");
        let after = panel.achieved_cell_size().unwrap();
        assert_ne!(before, after);
        let (domain_min, domain_max) = panel.domain().unwrap();
        let (want_min, want_max) = domain_bounds(&scaled, &domain);
        assert_eq!((domain_min, domain_max), (want_min, want_max));

        // The plain `sync` (used by Mesh) always reads the geometry, whatever the cache holds.
        panel.sync(&mesh, &domain, &patches, &[]);
        assert_eq!(panel.base, "500");
    }

    /// A user-set value survives a re-sync; a derived one follows the geometry and base.
    #[test]
    fn test_sync_keeps_user_values() {
        let (mesh, patches, domain) = wing_box();
        let mut panel = synced();
        panel.base = "250".to_string();
        panel.base_derived = false;
        panel.sync(&mesh, &domain, &patches, &[]);
        assert_eq!(panel.base, "250");
        // Derived levels re-derived for the user's base: 250 / 2^5 = 7.8 mm ≤ 10 mm.
        assert_eq!(panel.rows[0].max, "5");
        panel.rows[0].max = "7".to_string();
        panel.rows[0].derived = false;
        panel.sync(&mesh, &domain, &patches, &[]);
        assert_eq!(panel.rows[0].max, "7");
    }

    /// TOR-02-YcWdTQp: each invalid field is named with the exact text.
    #[test]
    fn test_tor_02_ycwdtqp_parse_names_invalid_field() {
        let mut panel = synced();
        panel.base = "0".to_string();
        assert_eq!(
            panel.parse(LayerSettings::default(), true),
            Err((
                ResolutionField::Base,
                "Base cell size must be greater than 0. Enter a positive size.".to_string()
            ))
        );
        panel.base = "250".to_string();
        panel.rows[0].min = "6".to_string();
        panel.rows[0].max = "4".to_string();
        assert_eq!(
            panel.parse(LayerSettings::default(), true),
            Err((
                ResolutionField::Min(0),
                "Min level for 'wing' is above its Max level. Set a Min level of at most 4."
                    .to_string()
            ))
        );
        panel.rows[0].min = "5".to_string();
        panel.rows[0].max = "11".to_string();
        assert_eq!(
            panel.parse(LayerSettings::default(), true),
            Err((
                ResolutionField::Max(0),
                "Refinement level for 'wing' must be from 0 to 10. Enter a level from 0 to 10."
                    .to_string()
            ))
        );
    }

    /// TOR-02-vxorSeC: a zone level of 11 names the zone.
    #[test]
    fn test_tor_02_vxorsec_zone_level_11() {
        let mut panel = synced();
        panel.add_zone(ZoneKind::Box);
        panel.zones[0].coordinates = ["3000", "-1000", "-1000", "5000", "1000", "1000"]
            .map(String::from)
            .to_vec();
        panel.zones[0].level = "11".to_string();
        assert_eq!(
            panel.parse(LayerSettings::default(), true),
            Err((
                ResolutionField::ZoneLevel(0),
                "Refinement level for zone 'Box 1' must be from 0 to 10. Enter a level from 0 \
                 to 10."
                    .to_string()
            ))
        );
    }

    /// TOR-02-vxorSeC (PR #86 review): a radius that is not a number is named as such, not
    /// read as 0 and reported as "must be greater than 0".
    #[test]
    fn test_tor_02_vxorsec_radius_not_a_number() {
        let mut panel = synced();
        panel.add_zone(ZoneKind::Sphere);
        panel.zones[0].coordinates = ["500", "50", "100"].map(String::from).to_vec();
        panel.zones[0].radius = "abc".to_string();
        panel.zones[0].level = "3".to_string();
        assert_eq!(
            panel.parse(LayerSettings::default(), true),
            Err((
                ResolutionField::ZoneRadius(0),
                "Radius of zone 'Sphere 1' must be a number. Enter a positive radius.".to_string()
            ))
        );
    }

    /// TOR-02-uCWaKpo: the change-history text marks each value's origin.
    #[test]
    fn test_tor_02_ucwakpo_history_description_tags_values() {
        let panel = synced();
        let settings = panel.parse(LayerSettings::default(), true).unwrap();
        assert_eq!(
            ResolutionPanel::history_description(&settings, "mm"),
            "Mesh run resolution: base cell size 500 mm (geometry-derived default); 'wing' Min \
             level 6 and Max level 6 (geometry-derived default); near-surface refinement added \
             automatically: level 6 within 15.625 mm, level 5 within 31.25 mm, level 4 within \
             62.5 mm, level 3 within 125 mm, level 2 within 250 mm, level 1 within 500 mm; Refinement shells: off"
        );
    }

    /// A pre-issue-#55 project's single user-set level pair carries over as user values.
    #[test]
    fn test_legacy_levels_carry_over() {
        let (mesh, patches, domain) = wing_box();
        let legacy: MeshSettings =
            serde_json::from_str(r#"{"surface_level_min":2,"surface_level_max":4}"#).unwrap();
        let mut panel = ResolutionPanel::from_settings(&legacy);
        panel.sync(&mesh, &domain, &patches, &[]);
        assert_eq!(panel.rows[0].min, "2");
        assert_eq!(panel.rows[0].max, "4");
        assert!(!panel.rows[0].derived);
        assert!(panel.base_derived);
    }

    /// Issue #100 (TOR-02-5mrbAla): moving or resizing an S-01 box, with the box count and
    /// the geometry unchanged, refreshes the bounds the panel shows on the next per-frame
    /// sync. Before, the change probe held only the box count, so the old bounds stayed.
    #[test]
    fn test_issue_100_moved_or_resized_box_refreshes_its_bounds() {
        let (mesh, patches, domain) = wing_box();
        let mut panel = ResolutionPanel::default();
        let mut boxes = [RefinementBox {
            center: [500.0, 50.0, 100.0],
            half_extents: [1000.0, 500.0, 500.0],
        }];
        panel.sync_cached(&mesh, 7, &domain, &patches, &boxes);
        let shown = |panel: &ResolutionPanel| panel.context.as_ref().unwrap().boxes.clone();
        assert_eq!(
            shown(&panel),
            vec![([-500.0, -450.0, -400.0], [1500.0, 550.0, 600.0])]
        );

        boxes[0].center[0] += 250.0;
        panel.sync_cached(&mesh, 7, &domain, &patches, &boxes);
        assert_eq!(
            shown(&panel),
            vec![([-250.0, -450.0, -400.0], [1750.0, 550.0, 600.0])],
            "moved"
        );

        boxes[0].half_extents[2] = 100.0;
        panel.sync_cached(&mesh, 7, &domain, &patches, &boxes);
        assert_eq!(
            shown(&panel),
            vec![([-250.0, -450.0, 0.0], [1750.0, 550.0, 200.0])],
            "resized"
        );
    }

    /// TOR-02-5mrbAla: an S-01 box gets a level field showing the default until edited.
    #[test]
    fn test_tor_02_5mrbala_box_level_default_until_edited() {
        let (mesh, patches, domain) = wing_box();
        let mut panel = ResolutionPanel::default();
        panel.sync(
            &mesh,
            &domain,
            &patches,
            &[RefinementBox::around_mesh(&mesh)],
        );
        assert_eq!(panel.boxes, vec![BoxLevelDraft::default()]);
        assert_eq!(panel.boxes[0].level, "2");
        let s = panel.parse(LayerSettings::default(), true).unwrap();
        assert_eq!(s.geometry_box_levels, vec![None]);
        panel.boxes[0].level = "3".to_string();
        panel.boxes[0].is_default = false;
        let s = panel.parse(LayerSettings::default(), true).unwrap();
        assert_eq!(s.geometry_box_levels, vec![Some(3)]);
    }
}
