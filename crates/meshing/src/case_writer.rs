//! Writes the minimal OpenFOAM case files `blockMesh`, `snappyHexMesh`, and `checkMesh` need to
//! run — no prior epic writes any OpenFOAM case file yet (`docs/architecture.md`: "Not built
//! yet: ... any OpenFOAM case-file reader or writer"). `fvSchemes`/`fvSolution` are written in
//! their minimal meshing form: `snappyHexMesh` and `checkMesh` construct an `fvMesh`, which reads
//! both (issue #54: without them real v2406 aborts snappyHexMesh). Case Setup Wizard later
//! overwrites both with the solver's versions.
//!
//! The dict text has been run on the real WSL2 backend (2026-11-19, issue #54 and the PR #56
//! review): blockMesh, decomposePar, `snappyHexMesh -parallel -overwrite` with layers,
//! reconstructParMesh, and `checkMesh -allGeometry` all complete on ESI v2406 and OpenFOAM 11.
//! Ongoing confirmation is the project's nightly/weekly validation gate (`CLAUDE.md`'s
//! Verification & Quality Gates); the tests here check the generator writes the expected
//! *values* into the files.

use crate::refinement_zone::{RefinementZone, ZoneShape, DEFAULT_BOX_ZONE_LEVEL};
use geometry::domain::{DomainBox, RefinementBox};
use geometry::mesh::TriangleMesh;
use geometry::patch::{PatchKind, PatchSet};
use std::path::Path;

/// `nCellsBetweenLevels` in `snappyHexMeshDict` — the transition buffer (in cells of each
/// level) between refinement levels. Pinned by the wing box reference case
/// (`docs/requirements/fixtures/wing-box.md`, TOR-02-MJCfHfs).
pub const N_CELLS_BETWEEN_LEVELS: u32 = 3;

/// PRJ/GEO-08, MSH-06: the six faces of the background domain box, each written by
/// `blockMeshDict` as its own patch, so each can get its own boundary condition (an inlet
/// upstream, an outlet downstream, freestream or symmetry on the sides, `empty` front and back
/// for a 2D case). The flow runs along +X (the wake side, `DomainBox`), so the −X face is the
/// inlet and the +X face the outlet. Names carry a `domain` prefix so they never clash with a
/// patch named on the geometry. Each entry: name, the vertex quad (outward), and the role the
/// Case Setup Wizard pre-selects for it (`DomainFace::default_role`).
pub const DOMAIN_FACES: [DomainFace; 6] = [
    DomainFace {
        name: "domainInlet",
        quad: [3, 0, 4, 7],
        kind: DomainFaceKind::Inlet,
    },
    DomainFace {
        name: "domainOutlet",
        quad: [1, 2, 6, 5],
        kind: DomainFaceKind::Outlet,
    },
    DomainFace {
        name: "domainYMin",
        quad: [0, 1, 5, 4],
        kind: DomainFaceKind::Side,
    },
    DomainFace {
        name: "domainYMax",
        quad: [2, 3, 7, 6],
        kind: DomainFaceKind::Side,
    },
    DomainFace {
        name: "domainZMin",
        quad: [0, 3, 2, 1],
        kind: DomainFaceKind::Side,
    },
    DomainFace {
        name: "domainZMax",
        quad: [4, 5, 6, 7],
        kind: DomainFaceKind::Side,
    },
];

/// One face of the background domain box (`DOMAIN_FACES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DomainFace {
    pub name: &'static str,
    pub quad: [u8; 4],
    pub kind: DomainFaceKind,
}

/// Where a domain face sits relative to the flow, which decides the role pre-selected for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainFaceKind {
    /// Upstream (−X).
    Inlet,
    /// Downstream (+X).
    Outlet,
    /// Parallel to the flow (±Y, ±Z).
    Side,
    /// GEO-12: the half-space domain's symmetry plane (its type is fixed by the mesh).
    Symmetry,
}

/// GEO-12: the cylinder domain's single curved far-field wall.
pub const DOMAIN_FARFIELD_PATCH: &str = "domainFarfield";

/// GEO-12: the half-space domain's symmetry-plane face (the box's lower Y face).
pub const DOMAIN_SYMMETRY_PATCH: &str = "domainSymmetryPlane";

/// Whether `name` is one of the domain's own patches (any shape).
pub fn is_domain_patch(name: &str) -> bool {
    DOMAIN_FACES.iter().any(|f| f.name == name)
        || name == DOMAIN_FARFIELD_PATCH
        || name == DOMAIN_SYMMETRY_PATCH
}

/// GEO-12: where a domain patch sits relative to the flow, by name, for any domain shape.
pub fn domain_patch_kind(name: &str) -> Option<DomainFaceKind> {
    if let Some(f) = DOMAIN_FACES.iter().find(|f| f.name == name) {
        return Some(f.kind);
    }
    match name {
        DOMAIN_FARFIELD_PATCH => Some(DomainFaceKind::Side),
        DOMAIN_SYMMETRY_PATCH => Some(DomainFaceKind::Symmetry),
        _ => None,
    }
}

/// GEO-12: the patches `blockMeshDict` writes for a domain of `shape`, each with its OpenFOAM
/// patch type, in the order written. A box has six (inlet, outlet, four far-field faces); a
/// cylinder three (inlet, outlet, far-field wall); a half-space the box's six with the lower
/// Y face a `symmetryPlane`.
pub fn domain_patches(shape: geometry::domain::DomainShape) -> Vec<(&'static str, &'static str)> {
    use geometry::domain::DomainShape;
    match shape {
        DomainShape::Box => DOMAIN_FACES.iter().map(|f| (f.name, "patch")).collect(),
        DomainShape::Cylinder => vec![
            (DOMAIN_FACES[0].name, "patch"),
            (DOMAIN_FACES[1].name, "patch"),
            (DOMAIN_FARFIELD_PATCH, "patch"),
        ],
        DomainShape::HalfSpace => DOMAIN_FACES
            .iter()
            .map(|f| {
                if f.name == "domainYMin" {
                    (DOMAIN_SYMMETRY_PATCH, "symmetryPlane")
                } else {
                    (f.name, "patch")
                }
            })
            .collect(),
    }
}

/// Issue #38: the project's length unit; every length this writer emits is converted to metres
/// with it. Defined in `case_writer::units` (Epic KkBQccl: the Case Setup Wizard needs the same
/// table) and re-exported here so `meshing::case_writer::LengthUnit` keeps working.
pub use case_writer::units::LengthUnit;

/// Issue #38 review: the comment line `write_case` puts in every `blockMeshDict` it writes —
/// the case's own record that its lengths (and so the mesh `blockMesh`/`snappyHexMesh` build
/// from it) are in metres. A case meshed before issue #38 has no such line: in a millimetre or
/// inch project its mesh is in the geometry's unit, so reading it back as metres would put
/// every highlighted cell 1000× (or 39.37×) off. OpenFOAM ignores the comment.
pub const SI_LENGTHS_MARKER: &str =
    "// ORION: every length in this case is in metres (converted from the project's unit).";

/// `SI_LENGTHS_MARKER` as cases written before the rename to ORION (StokesFOAM) carry it.
pub const LEGACY_SI_LENGTHS_MARKER: &str =
    "// StokesFOAM: every length in this case is in metres (converted from the project's unit).";

/// Issue #38 review: whether the case's mesh can be read back as metres for a project in
/// `unit`. A case `write_case` wrote carries `SI_LENGTHS_MARKER`; an older case without it is
/// still SI in a metre project (it was written in the geometry's unit, which was metres) but
/// not in a millimetre or inch project. `Err` names the problem; the caller adds the next step
/// (re-mesh).
pub fn check_case_lengths_are_si(case_dir: &Path, unit: LengthUnit) -> Result<(), String> {
    if unit == LengthUnit::Metre {
        return Ok(());
    }
    let path = case_dir.join("system/blockMeshDict");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        // Issue #62: a case with a mesh but no blockMeshDict (an imported mesh, or one
        // ORION did not write) has no record of its length unit: say what is missing, not
        // just "could not read".
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(ui_text::tr!(
                "meshing.case_writer.this_mesh_has_no_system_blockmeshdict",
                label = unit.label()
            ));
        }
        Err(e) => return Err(crate::foam_files::read_error(&path, &e)),
    };
    if text
        .lines()
        .any(|l| [SI_LENGTHS_MARKER, LEGACY_SI_LENGTHS_MARKER].contains(&l.trim()))
    {
        Ok(())
    } else {
        Err(ui_text::tr!("meshing.case_writer.this_mesh_was_written_before_orion").to_string())
    }
}

/// A patch name becomes a bareword in `snappyHexMeshDict` (`refinementSurfaces { <name> { ... } }`)
/// with no quoting — an unchecked name containing `{`, `}`, `;`, or a newline could inject
/// arbitrary dict syntax into the generated file. Patch names are user input (typed into the
/// "Name as patch…" dialog) and, once a project round-trips through a save/load, untrusted file
/// input too, so this is checked here — the point that actually writes the dict — rather than
/// relying only on the caller to have validated it first. OpenFOAM's own word syntax is the
/// standard this follows: starts with a letter or underscore, then letters/digits/underscores.
pub fn is_valid_openfoam_word(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// MSH-09 (TOR-02-lPT1Yub): one surface region's refinement levels —
/// `refinementSurfaces { geometryShape { regions { <patch> { level (<min> <max>); } } } }`. `min`
/// applies over the whole region, `max` where the surface feature angle exceeds
/// `resolveFeatureAngle` (sharp features).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PatchLevels {
    /// The named patch, or `UNNAMED_REGION` for faces no patch names.
    pub patch: String,
    pub min: u32,
    pub max: u32,
    /// TOR-02-uCWaKpo: still the geometry-derived default (shown labelled as such on S-02, and
    /// recorded as such in the change history); `false` once the user has set it.
    #[serde(default)]
    pub derived: bool,
}

/// User-adjustable snappyHexMesh settings — the resolution (MSH-09/10, issue #55), the values a
/// Suggested Fix (TOR-02-tJ0k0k0) changes before re-meshing, and the boundary-layer settings
/// (TOR-02-u3UOhXx) shown on the Mesh Workspace. Every length is in the project's length unit.
///
/// There is no silent default resolution: `write_case` refuses settings with no base cell size
/// or with a surface region that has no levels. The values the Mesh Workspace fills in from the
/// geometry (`resolution_defaults`) are shown, labelled, and recorded before any run uses them.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MeshSettings {
    /// TOR-02-92ZLqEt: the global base (background) cell size.
    #[serde(default)]
    pub base_cell_size: Option<f64>,
    /// TOR-02-uCWaKpo: `base_cell_size` is still the geometry-derived default.
    #[serde(default)]
    pub base_cell_size_derived: bool,
    /// TOR-02-lPT1Yub: one entry per surface region written to the STL.
    #[serde(default)]
    pub surface_levels: Vec<PatchLevels>,
    /// TOR-02-MJCfHfs: user-added refinement zones.
    #[serde(default)]
    pub zones: Vec<RefinementZone>,
    /// TOR-02-5mrbAla: the level of each Geometry Workspace refinement box, in the same
    /// order; `None` = still the shown default (`DEFAULT_BOX_ZONE_LEVEL`).
    #[serde(default)]
    pub geometry_box_levels: Vec<Option<u32>>,
    /// TOR-02-u3UOhXx: boundary-layer addition on every wall patch (`addLayers true`).
    #[serde(default)]
    pub layers: LayerSettings,
    /// MSH-12 (epic hjPfSiw): the distance refinement shells; `None` is "Refinement shells: off",
    /// which is also what a project saved before shells existed loads as.
    #[serde(default)]
    pub shells: Option<crate::refinement_shells::ShellSettings>,
    /// GEO-10: the feature-edge angle, degrees — an edge whose two faces' normals differ by
    /// more is written to `constant/triSurface/geometry.eMesh` for snappyHexMesh to snap to.
    /// `None` is the declared default (`geometry::features::DEFAULT_FEATURE_ANGLE_DEG`, shown
    /// labelled on the Mesh Workspace), which is also what an older project loads as.
    #[serde(default)]
    pub feature_angle_deg: Option<f64>,
    /// MSH-03: which of snappyHexMesh's three stages run. All on by default, which is also what
    /// a project saved before the switches existed loads as.
    #[serde(default)]
    pub stages: SnappyStages,
    /// MSH-04: after meshing, convert the cells to polyhedra with `polyDualMesh` (off by
    /// default, which is also what an older project loads as).
    #[serde(default)]
    pub polyhedral: bool,
    /// MSH-26 / MSH-27: the rotating (MRF) zone; `None` is no rotor, which is also what an
    /// older project loads as.
    #[serde(default)]
    pub rotor_zone: Option<crate::rotor_zone::RotorZone>,
    /// MSH-28 / MSH-29: the rotating zones with an AMI interface (true transient rotor-stator
    /// motion); none is also what an older project loads as. Not used together with
    /// `rotor_zone` (a steady MRF zone) or `polyhedral`.
    #[serde(default)]
    pub ami_zones: Vec<crate::ami::AmiZone>,
    /// MSH-16: refine the mesh while the solver runs (`dynamicRefineFvMesh`); `None` is off,
    /// which is also what an older project loads as. Not used together with `ami_zones`: both
    /// write `constant/dynamicMeshDict`.
    #[serde(default)]
    pub adaptive: Option<crate::adaptive::AdaptiveRefinement>,
    /// Project files written before issue #55 held one level pair for every surface. Read so
    /// the Mesh Workspace can carry those user-set levels over to each patch
    /// (`MeshSettings::legacy_levels`). Written again only while they have not been carried
    /// over yet (ARC-08.2: a save before the Mesh tab is shown keeps them).
    #[serde(
        default,
        rename = "surface_level_min",
        skip_serializing_if = "Option::is_none"
    )]
    pub legacy_level_min: Option<u32>,
    #[serde(
        default,
        rename = "surface_level_max",
        skip_serializing_if = "Option::is_none"
    )]
    pub legacy_level_max: Option<u32>,
    /// MSH-35: after the quality check, also write the mesh as VTK for ParaView with
    /// `foamToVTK` (`runner::MeshStage::FoamToVtk`). Off by default, which is also what an older
    /// project loads as.
    #[serde(default)]
    pub export_vtk: bool,
    /// MSH-34: the snappyHexMesh controls a Suggested Fix may change. The defaults are the
    /// values ORION always wrote, which is also what an older project loads as.
    #[serde(default)]
    pub tuning: SnappyTuning,
}

/// MSH-34: the `snapControls`, `addLayersControls` and `meshQualityControls` entries that the
/// Suggested Fix rule table (`suggested_fix`) can raise or relax. Every value is written to
/// `snappyHexMeshDict` as is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SnappyTuning {
    /// `snapControls.nSmoothPatch`: patch smoothing iterations before snapping.
    pub n_smooth_patch: u32,
    /// `snapControls.nSolveIter`: mesh displacement relaxation iterations.
    pub n_solve_iter: u32,
    /// `snapControls.nRelaxIter`: snapping relaxation iterations.
    pub n_relax_iter: u32,
    /// `snapControls.nFeatureSnapIter`: feature-edge snapping iterations.
    pub n_feature_snap_iter: u32,
    /// `addLayersControls.featureAngle`, degrees: layers are not extruded where the surface
    /// bends by more than this.
    pub layer_feature_angle_deg: u32,
    /// `addLayersControls.nRelaxIter`: relaxation iterations of the layer mesh motion.
    pub layer_relax_iter: u32,
    /// Writes `nRelaxedIter` and a `relaxed` sub-dictionary (`RELAXED_QUALITY_CONTROLS`):
    /// after that many layer iterations snappyHexMesh judges layers by the relaxed limits.
    pub relaxed_quality: bool,
}

impl Default for SnappyTuning {
    fn default() -> Self {
        SnappyTuning {
            n_smooth_patch: 3,
            n_solve_iter: 30,
            n_relax_iter: 5,
            n_feature_snap_iter: 10,
            layer_feature_angle_deg: 60,
            layer_relax_iter: 3,
            relaxed_quality: false,
        }
    }
}

/// MSH-34: the layer iteration after which the relaxed limits apply. 0: from the first. Real
/// v2406 runs stop adding layers after 4-6 iterations (no more faces removed), so the 20 of
/// the OpenFOAM tutorials never reached the relaxed limits (star prism: 88.3 % before and after);
/// with 0 the same case gets 94.9 %.
pub const RELAXED_AFTER_LAYER_ITERATIONS: u32 = 0;

/// MSH-34: the `relaxed` sub-dictionary of `meshQualityControls`. Only limits that ORION's
/// mesh gate treats as advisory are relaxed (twist, determinant, interpolation weight,
/// concavity); non-orthogonality (70), skewness (4) and volume ratio (0.01) stay as written,
/// so a relaxed layer mesh is never one the gate fails.
pub const RELAXED_QUALITY_CONTROLS: &str = "    relaxed\n    {\n        minTwist 0.01;\n        minDeterminant 0.0001;\n        minFaceWeight 0.02;\n        maxConcave 85;\n    }\n";

/// MSH-03: the three snappyHexMesh stages, each switched on or off by the user
/// (`castellatedMesh`, `snap`, `addLayers` in `snappyHexMeshDict`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SnappyStages {
    #[serde(default = "stage_on")]
    pub castellated: bool,
    #[serde(default = "stage_on")]
    pub snap: bool,
    #[serde(default = "stage_on")]
    pub add_layers: bool,
}

fn stage_on() -> bool {
    true
}

impl Default for SnappyStages {
    fn default() -> Self {
        Self {
            castellated: true,
            snap: true,
            add_layers: true,
        }
    }
}

impl SnappyStages {
    /// Snapping and layer addition work on the castellated mesh, so either needs castellation.
    /// All three off is allowed: the mesh is then the blockMesh background mesh.
    pub fn validate(&self) -> Result<(), String> {
        if !self.castellated && (self.snap || self.add_layers) {
            return Err(
                ui_text::tr!("meshing.case_writer.snapping_and_layer_addition_need_the")
                    .to_string(),
            );
        }
        Ok(())
    }

    fn flag(on: bool) -> &'static str {
        if on {
            "true"
        } else {
            "false"
        }
    }
}

/// TOR-02-u3UOhXx: the `addLayersControls` values written for every wall patch. Thicknesses
/// are relative to the local surface cell size (`relativeSizes true`), so they are
/// dimensionless. The declared defaults (`LayerSettings::default`) are shown on the Mesh
/// Workspace as editable fields with a "Default:" note — never applied unseen — and every value
/// is validated (`validate`) before a dict is written.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LayerSettings {
    /// `nSurfaceLayers` for each wall patch: the full number of prism layers requested.
    pub n_surface_layers: u32,
    /// `expansionRatio`: thickness growth from one layer to the next.
    pub expansion_ratio: f64,
    /// `finalLayerThickness`: the outermost layer's thickness relative to the adjacent cell.
    pub final_layer_thickness: f64,
    /// `minThickness`: below this (relative) overall thickness a face gets no layers.
    pub min_thickness: f64,
    /// MSH-13: an absolute first-layer thickness in metres (from the y-plus calculator). When
    /// set, layers are sized absolutely (`relativeSizes false`, `firstLayerThickness` with
    /// `expansionRatio`, and `minThickness` one first layer) instead of relative to the cell.
    #[serde(default)]
    pub first_layer_thickness_m: Option<f64>,
}

/// MSH-13: the largest absolute first-layer thickness accepted, metres.
pub const MAX_FIRST_LAYER_THICKNESS_M: f64 = 1.0;

/// TOR-02-u3UOhXx declared defaults: 3 layers, growth 1.2, final layer 0.3 and minimum 0.1 of
/// the local cell size — the `expansionRatio`/`finalLayerThickness`/`minThickness` values of
/// OpenFOAM's own `incompressible/simpleFoam/motorBike` tutorial `snappyHexMeshDict` (v2406 and
/// OpenFOAM 11), with three layers rather than its one so a wall has a resolved near-wall
/// profile to grade.
impl Default for LayerSettings {
    fn default() -> Self {
        Self {
            n_surface_layers: 3,
            expansion_ratio: 1.2,
            final_layer_thickness: 0.3,
            min_thickness: 0.1,
            first_layer_thickness_m: None,
        }
    }
}

/// Upper bounds on the layer settings — beyond these snappyHexMesh either cannot extrude or the
/// value can only have come from a corrupt or hand-edited project file.
pub const MAX_SURFACE_LAYERS: u32 = 50;
pub const MAX_EXPANSION_RATIO: f64 = 3.0;

impl LayerSettings {
    /// Every value finite and in range, or the problem named with its fix.
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_SURFACE_LAYERS).contains(&self.n_surface_layers) {
            return Err(ui_text::tr!(
                "meshing.case_writer.the_number_of_boundary_layers_must",
                n_surface_layers = self.n_surface_layers,
                MAX_SURFACE_LAYERS = MAX_SURFACE_LAYERS
            ));
        }
        if !(self.expansion_ratio.is_finite()
            && (1.0..=MAX_EXPANSION_RATIO).contains(&self.expansion_ratio))
        {
            return Err(ui_text::tr!(
                "meshing.case_writer.the_layer_expansion_ratio_must_be",
                expansion_ratio = self.expansion_ratio,
                MAX_EXPANSION_RATIO = MAX_EXPANSION_RATIO
            ));
        }
        if !(self.final_layer_thickness.is_finite()
            && self.final_layer_thickness > 0.0
            && self.final_layer_thickness <= 1.0)
        {
            return Err(ui_text::tr!(
                "meshing.case_writer.the_final_layer_thickness_must_be",
                final_layer_thickness = self.final_layer_thickness
            ));
        }
        if !(self.min_thickness.is_finite()
            && self.min_thickness > 0.0
            && self.min_thickness <= self.final_layer_thickness)
        {
            return Err(ui_text::tr!(
                "meshing.case_writer.the_minimum_layer_thickness_must_be",
                min_thickness = self.min_thickness,
                final_layer_thickness = self.final_layer_thickness
            ));
        }
        if let Some(t) = self.first_layer_thickness_m {
            if !(t.is_finite() && t > 0.0 && t <= MAX_FIRST_LAYER_THICKNESS_M) {
                return Err(ui_text::tr!(
                    "meshing.case_writer.the_first_layer_thickness_m_must",
                    t = t,
                    MAX_FIRST_LAYER_THICKNESS_M = MAX_FIRST_LAYER_THICKNESS_M
                ));
            }
        }
        Ok(())
    }
}

/// The highest surface refinement level ORION will write. Each level halves the cell size
/// (8x the cells in 3D), so a level above this is never a sensible request — it comes only from a
/// corrupt or hand-edited project file and would make snappyHexMesh exhaust memory.
pub const MAX_SURFACE_LEVEL: u32 = 10;

/// The highest background cell count ORION will write along one axis. A base cell size so
/// small that one axis needs more is a mistyped value (or a hand-edited project file), not a
/// mesh any workstation could build.
pub const MAX_BACKGROUND_CELLS_PER_AXIS: u64 = 5000;

/// GEO-10: the feature edge angle must be strictly between 0 and 180 degrees.
pub fn check_feature_angle(degrees: f64) -> Result<(), String> {
    if degrees > 0.0 && degrees < 180.0 {
        return Ok(());
    }
    Err(ui_text::tr!(
        "meshing.case_writer.the_feature_edge_angle_must_be",
        degrees = degrees
    ))
}

/// TOR-02-YcWdTQp: the base-cell-size message (shown next to the "Base cell size" field).
pub const BASE_CELL_SIZE_PROBLEM: ui_text::Text =
    ui_text::text!("meshing.case_writer.base_cell_size_problem");

/// TOR-02-YcWdTQp: the message for a level outside 0–`MAX_SURFACE_LEVEL`.
pub fn level_range_problem(patch: &str) -> String {
    ui_text::tr!(
        "meshing.case_writer.refinement_level_for_must_be_from",
        patch = patch,
        MAX_SURFACE_LEVEL = MAX_SURFACE_LEVEL
    )
}

/// TOR-02-YcWdTQp: the message for a Min level above the Max level.
pub fn min_above_max_problem(patch: &str, max: u32) -> String {
    ui_text::tr!(
        "meshing.case_writer.min_level_for_is_above_its",
        patch = patch,
        max = max
    )
}

impl MeshSettings {
    /// MSH-28 / MSH-29: the problems with the rotating (AMI) zones, with the fix, or `Ok`.
    pub fn validate_ami(&self) -> Result<(), String> {
        if let Some(adaptive) = &self.adaptive {
            adaptive.validate()?;
            if !self.ami_zones.is_empty() {
                return Err(ui_text::tr!(
                    "meshing.case_writer.adaptive_refinement_and_rotating_ami"
                )
                .into());
            }
        }
        if self.ami_zones.is_empty() {
            return Ok(());
        }
        if self.rotor_zone.is_some() {
            return Err(ui_text::tr!("meshing.case_writer.a_steady_rotating_zone_mrf_and").into());
        }
        if self.polyhedral {
            return Err(ui_text::tr!(
                "meshing.case_writer.polyhedral_conversion_is_on_with_rotating"
            )
            .into());
        }
        crate::ami::validate_all(&self.ami_zones)
    }

    /// The AMI zones with their lengths converted from the project's unit to metres, which is
    /// what the case holds (rounded to a nanometre so a conversion's noise is not written).
    pub fn ami_zones_in_metres(&self, unit: LengthUnit) -> Vec<crate::ami::AmiZone> {
        let to_m = |v: f64| (unit.to_metres(v) * 1e9).round() / 1e9;
        self.ami_zones
            .iter()
            .map(|a| {
                let mut a = a.clone();
                a.zone.origin = a.zone.origin.map(to_m);
                a.zone.radius = to_m(a.zone.radius);
                a.zone.extent = to_m(a.zone.extent);
                a
            })
            .collect()
    }

    /// Rejects settings no valid project can hold: no or a non-positive base cell size, a level
    /// above `MAX_SURFACE_LEVEL`, `min` above `max`, an unmeshable zone level, or an
    /// out-of-range layer setting. (Zone geometry is checked against the domain by
    /// `RefinementZone::validate`, which needs it.)
    pub fn validate(&self) -> Result<(), String> {
        if self.base_cell_size.is_none() {
            return Err(ui_text::tr!("meshing.case_writer.the_mesh_has_no_base_cell").to_string());
        }
        self.validate_stored()
    }

    /// `validate` for settings read from a project file: a project saved before issue #55 (or
    /// before its geometry was imported) has no base cell size yet — the Mesh Workspace fills
    /// one in, shown and labelled, before any run. Every value that is present is checked.
    pub fn validate_stored(&self) -> Result<(), String> {
        if let Some(b) = self.base_cell_size {
            if !(b.is_finite() && b > 0.0) {
                return Err(BASE_CELL_SIZE_PROBLEM.to_string());
            }
        }
        if let (Some(min), Some(max)) = (self.legacy_level_min, self.legacy_level_max) {
            if max > MAX_SURFACE_LEVEL || min > max {
                return Err(ui_text::tr!(
                    "meshing.case_writer.the_saved_surface_refinement_level_range",
                    min = min,
                    max = max
                ));
            }
        }
        for levels in &self.surface_levels {
            if levels.min > MAX_SURFACE_LEVEL || levels.max > MAX_SURFACE_LEVEL {
                return Err(level_range_problem(&levels.patch));
            }
            if levels.min > levels.max {
                return Err(min_above_max_problem(&levels.patch, levels.max));
            }
        }
        for (i, zone) in self.zones.iter().enumerate() {
            if zone.level > MAX_SURFACE_LEVEL {
                return Err(crate::refinement_zone::level_problem(
                    &crate::refinement_zone::display_name(&self.zones, i),
                ));
            }
        }
        for (i, level) in self.geometry_box_levels.iter().enumerate() {
            if level.is_some_and(|l| l > MAX_SURFACE_LEVEL) {
                return Err(crate::refinement_zone::level_problem(&ui_text::tr!(
                    "meshing.case_writer.geometry_box",
                    i = i + 1
                )));
            }
        }
        if let Some(shells) = &self.shells {
            shells.validate().map_err(|p| p.message)?;
            if let Some((patch, max_level)) = crate::refinement_shells::surface_max_level(self) {
                shells
                    .check_level(patch, max_level)
                    .map_err(|p| p.message)?;
            }
        }
        self.stages.validate()?;
        self.layers.validate()
    }

    /// The levels written for surface region `patch`, if the settings hold any.
    /// GEO-10: the feature-edge angle in use, degrees.
    pub fn feature_angle(&self) -> f64 {
        self.feature_angle_deg
            .unwrap_or(geometry::features::DEFAULT_FEATURE_ANGLE_DEG)
    }

    pub fn levels_for(&self, patch: &str) -> Option<&PatchLevels> {
        self.surface_levels.iter().find(|l| l.patch == patch)
    }

    /// A pre-issue-#55 project's single user-set level pair, if it had one.
    pub fn legacy_levels(&self) -> Option<(u32, u32)> {
        Some((self.legacy_level_min?, self.legacy_level_max?))
    }

    /// The level written for the S-01 refinement box `index`.
    pub fn geometry_box_level(&self, index: usize) -> u32 {
        self.geometry_box_levels
            .get(index)
            .copied()
            .flatten()
            .unwrap_or(DEFAULT_BOX_ZONE_LEVEL)
    }
}

/// TOR-02-uCWaKpo / TOR-02-lPT1Yub (issue #55, seen on real v2406): the near-surface
/// refinement ORION adds so the surface levels are reached. Each entry is (distance, level):
/// cells whose centre is within the distance of the geometry surface are refined to the level.
/// Distances are in the project's unit, finest level first.
///
/// Why it exists: snappyHexMesh finds a surface only where the segment between two
/// neighbouring cell centres crosses it. After one split, a body thinner than the background
/// cells (the 100 mm wing at a 500 mm base) can fall between every child segment; refinement
/// then stops and the body is lost. One parent-cell size per level (base ÷ 2^(k−1) for level
/// k), up to the lowest surface Min level, finds the surface at every level. The levels the
/// user set are unchanged.
///
/// It is not hidden: the Mesh Workspace lists it under "Surface refinement" as added
/// automatically, and each run's change-history entry records it. Empty when no surface asks
/// for a level above 0.
pub fn near_surface_refinement(settings: &MeshSettings) -> Vec<(f64, u32)> {
    let Some(base) = settings.base_cell_size else {
        return Vec::new();
    };
    let level_min = settings
        .surface_levels
        .iter()
        .map(|l| l.min)
        .min()
        .unwrap_or(0);
    (1..=level_min)
        .rev()
        .map(|k| (base / f64::from(1u32 << (k - 1)), k))
        .collect()
}

/// The background domain box, in the project unit, exactly as `blockMeshDict` writes it: the
/// geometry's bounding box expanded upstream/downstream along X (the chord axis), with a flat
/// upstream-sized margin on Y and Z.
pub fn domain_bounds(mesh: &TriangleMesh, domain: &DomainBox) -> ([f64; 3], [f64; 3]) {
    use geometry::domain::DomainShape;
    let bbox = mesh.bounding_box();
    let (upstream, downstream) = domain.dimensions(bbox.extent(0) as f64);
    let lo = bbox.min.map(f64::from);
    let hi = bbox.max.map(f64::from);
    let mut min = [lo[0] - upstream, lo[1] - upstream, lo[2] - upstream];
    let mut max = [hi[0] + downstream, hi[1] + upstream, hi[2] + upstream];
    match domain.shape {
        DomainShape::Box => {}
        DomainShape::HalfSpace => min[1] = lo[1],
        DomainShape::Cylinder => {
            let (c, r) = cylinder_geometry(mesh, domain);
            min[1] = c[0] - r;
            max[1] = c[0] + r;
            min[2] = c[1] - r;
            max[2] = c[1] + r;
        }
    }
    (min, max)
}

/// GEO-12: the cylinder domain's axis position (Y, Z) and radius, project unit.
pub fn cylinder_geometry(mesh: &TriangleMesh, domain: &DomainBox) -> ([f64; 2], f64) {
    let bbox = mesh.bounding_box();
    let centre = [
        (f64::from(bbox.min[1]) + f64::from(bbox.max[1])) / 2.0,
        (f64::from(bbox.min[2]) + f64::from(bbox.max[2])) / 2.0,
    ];
    (centre, f64::from(domain.cylinder_radius(&bbox)))
}

/// TOR-02-EOJS2ka: the cell-limit refusal for the refinement shells of `settings` on `mesh` in
/// `domain`, or `Ok` with shells off or within the limit. `write_case` runs it on every route (the
/// Mesh Workspace, a headless or scripted mesh), before any file is written; the Mesh Workspace
/// also runs it first to show its banner. A shell setting without a base cell size is an error,
/// never a skipped check.
pub fn check_shell_cell_limit(
    mesh: &TriangleMesh,
    domain: &DomainBox,
    settings: &MeshSettings,
) -> Result<(), String> {
    if settings.shells.is_none() {
        return Ok(());
    }
    let base = settings
        .base_cell_size
        .ok_or_else(|| BASE_CELL_SIZE_PROBLEM.to_string())?;
    let bbox = mesh.bounding_box();
    let (domain_min, domain_max) = domain_bounds(mesh, domain);
    let estimate = crate::refinement_shells::estimate_cells(
        bbox.min.map(f64::from),
        bbox.max.map(f64::from),
        domain_min,
        domain_max,
        base,
        &crate::refinement_shells::distance_levels(settings),
    );
    match crate::refinement_shells::cell_limit_problem(estimate) {
        Some(problem) => Err(problem),
        None => Ok(()),
    }
}

/// TOR-02-92ZLqEt: the background cell count along each axis — the domain length divided by
/// the base cell size, rounded up — and the achieved cell size (length ÷ count), so no
/// background cell edge is longer than `base`. `Err` names an unusable base size or domain.
pub fn background_cells(
    min: [f64; 3],
    max: [f64; 3],
    base: f64,
) -> Result<([u32; 3], [f64; 3]), String> {
    if !(base.is_finite() && base > 0.0) {
        return Err(BASE_CELL_SIZE_PROBLEM.to_string());
    }
    let mut counts = [0u32; 3];
    let mut sizes = [0.0f64; 3];
    for a in 0..3 {
        let length = max[a] - min[a];
        if !(length.is_finite() && length > 0.0) {
            return Err(ui_text::tr!(
                "meshing.case_writer.the_domain_has_no_length_along",
                a = ["X", "Y", "Z"][a]
            ));
        }
        let n = (length / base).ceil().max(1.0);
        if n > MAX_BACKGROUND_CELLS_PER_AXIS as f64 {
            return Err(ui_text::tr!(
                "meshing.case_writer.a_base_cell_size_of_needs",
                base = base,
                n = n,
                a = ["X", "Y", "Z"][a],
                MAX_BACKGROUND_CELLS_PER_AXIS = MAX_BACKGROUND_CELLS_PER_AXIS
            ));
        }
        counts[a] = n as u32;
        sizes[a] = length / n;
    }
    Ok((counts, sizes))
}

/// The surface regions `write_case` writes to the STL, in order: each named patch that owns at
/// least one face, then `UNNAMED_REGION` when some faces have no patch. Each needs an entry in
/// `MeshSettings::surface_levels`.
pub fn surface_regions(mesh: &TriangleMesh, patches: &PatchSet) -> Vec<String> {
    let (owner, used) = face_owners(mesh, patches);
    let mut regions: Vec<String> = used.into_iter().map(str::to_string).collect();
    if owner.contains(&None) {
        regions.push(UNNAMED_REGION.to_string());
    }
    regions
}

/// The named patches that own at least one face — the patches the "Named patches" mesh check
/// (TOR-02-EioUsOx) requires to end up with faces.
pub fn named_patches_with_faces(mesh: &TriangleMesh, patches: &PatchSet) -> Vec<String> {
    face_owners(mesh, patches)
        .1
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// TOR-02-nR3Jm1M: the first patch named on the Geometry Workspace whose faces are not
/// strictly inside the domain box — such a patch would lie on or outside the domain boundary,
/// so the mesh would not contain it.
pub fn patch_outside_domain(
    mesh: &TriangleMesh,
    patches: &PatchSet,
    domain: &DomainBox,
) -> Option<String> {
    let (dmin, dmax) = domain_bounds(mesh, domain);
    let (owner, used) = face_owners(mesh, patches);
    for name in used {
        let mut inside = true;
        for (face, o) in owner.iter().enumerate() {
            let Some(pi) = o else { continue };
            if patches.patches[*pi].name != name {
                continue;
            }
            for &vi in &mesh.triangles[face] {
                let v = mesh.vertices[vi as usize].map(f64::from);
                // A half-space's symmetry plane touches the body's lowest point on purpose.
                let on_ground_ok = domain.shape == geometry::domain::DomainShape::HalfSpace;
                if (0..3).any(|a| {
                    (v[a] <= dmin[a] && !(a == 1 && on_ground_ok && v[a] == dmin[a]))
                        || v[a] >= dmax[a]
                }) {
                    inside = false;
                }
            }
        }
        if !inside {
            return Some(name.to_string());
        }
    }
    None
}

/// TOR-02-nR3Jm1M: the message shown when the domain does not enclose `patch`.
pub fn patch_outside_domain_problem(patch: &str) -> String {
    ui_text::tr!(
        "meshing.case_writer.cannot_mesh_patch_lies_on_or",
        patch = patch
    )
}

/// The STL solid (snappyHexMesh surface region) holding faces no Geometry Workspace patch names.
pub const UNNAMED_REGION: &str = "geometry";

/// Which named patch (if any) each triangle belongs to — a later naming of the same face wins,
/// as it does on screen. Returns the patch names that own at least one face, in naming order.
pub(crate) fn face_owners<'a>(
    mesh: &TriangleMesh,
    patches: &'a PatchSet,
) -> (Vec<Option<usize>>, Vec<&'a str>) {
    let mut owner = vec![None; mesh.triangles.len()];
    for (pi, patch) in patches.patches.iter().enumerate() {
        for &face in &patch.face_indices {
            if let Some(slot) = owner.get_mut(face as usize) {
                *slot = Some(pi);
            }
        }
    }
    let mut used: Vec<&str> = Vec::new();
    for (pi, patch) in patches.patches.iter().enumerate() {
        if owner.contains(&Some(pi)) && !used.contains(&patch.name.as_str()) {
            used.push(&patch.name);
        }
    }
    (owner, used)
}

/// Writes `mesh` as an ASCII STL with one `solid` per named patch (and `UNNAMED_REGION` for the
/// rest) — snappyHexMesh reads each solid as a surface region, which `snappyHexMeshDict` names
/// as that patch. Each vertex is written in metres (`unit.to_metres`, issue #38).
fn write_patch_stl(
    mesh: &TriangleMesh,
    patches: &PatchSet,
    unit: LengthUnit,
    path: &Path,
) -> std::io::Result<()> {
    use std::io::Write;
    let (owner, _) = face_owners(mesh, patches);
    let mut solids: Vec<(String, Vec<usize>)> = Vec::new();
    for (face, owner) in owner.iter().enumerate() {
        let name = match owner {
            Some(pi) => patches.patches[*pi].name.clone(),
            None => UNNAMED_REGION.to_string(),
        };
        match solids.iter_mut().find(|(n, _)| *n == name) {
            Some((_, faces)) => faces.push(face),
            None => solids.push((name, vec![face])),
        }
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    for (name, faces) in &solids {
        // not-ui-text: STL file syntax
        writeln!(out, "solid {name}")?;
        for &face in faces {
            // not-ui-text: STL file syntax
            writeln!(out, "facet normal 0 0 0\n  outer loop")?;
            for i in mesh.triangles[face] {
                let [x, y, z] = mesh.vertices[i as usize].map(|c| unit.to_written_metres(c as f64));
                // not-ui-text: STL file syntax
                writeln!(out, "    vertex {x} {y} {z}")?;
            }
            // not-ui-text: STL file syntax
            writeln!(out, "  endloop\nendfacet")?;
        }
        // not-ui-text: STL file syntax
        writeln!(out, "endsolid {name}")?;
    }
    out.flush()
}

/// Writes the meshing case. `mesh`, `refinement_boxes`, and `material_point` are in `unit` (the
/// project's length unit); issue #38: every length OpenFOAM reads — the STL's vertices, the
/// background block's vertices, the refinement boxes, and `locationInMesh` — is converted with
/// the same `unit.to_metres` and written in metres under `blockMeshDict`'s `scale 1`, so the case
/// is SI (forces, coefficients, and y+ all assume it) and every length still shares one
/// coordinate system. `material_point` must be finite.
/// (MSH-01: the hex-dominant mesh type, snappyHexMesh.)
/// FAA-05: the same inputs give byte-identical files.
#[allow(clippy::too_many_arguments)]
pub fn write_case(
    case_dir: &Path,
    mesh: &TriangleMesh,
    unit: LengthUnit,
    domain: &DomainBox,
    refinement_boxes: &[RefinementBox],
    patches: &PatchSet,
    material_point: [f32; 3],
    settings: &MeshSettings,
) -> std::io::Result<()> {
    if material_point.iter().any(|c| !c.is_finite()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            ui_text::tr!("meshing.case_writer.the_material_point_has_a_coordinate"),
        ));
    }
    // Issue #83 review: no silent fallback for a domain or S-01 box that cannot be meshed.
    if let Some(problem) = domain
        .upstream_problem()
        .or_else(|| domain.downstream_problem())
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            ui_text::tr!(
                "meshing.case_writer.domain_refinement_geometry_workspace",
                problem = problem
            ),
        ));
    }
    for (i, b) in refinement_boxes.iter().enumerate() {
        if let Some(problem) = b.problem(i + 1) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                ui_text::tr!(
                    "meshing.case_writer.domain_refinement_geometry_workspace",
                    problem = problem
                ),
            ));
        }
    }
    settings
        .validate()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    if let Some(zone) = &settings.rotor_zone {
        zone.validate()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    }
    settings
        .validate_ami()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    // Epic hjPfSiw review: the cell-limit refusal holds on every route that writes a case.
    check_shell_cell_limit(mesh, domain, settings)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    if patches.patches.iter().any(|p| p.name == UNNAMED_REGION) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            ui_text::tr!(
                "meshing.case_writer.patch_name_is_reserved_for_faces",
                UNNAMED_REGION = UNNAMED_REGION
            ),
        ));
    }
    // The blockMesh background's six outer patches are `DOMAIN_FACES`; a surface patch with one
    // of those names would make snappyHexMesh merge the body's faces into a far-field patch (and
    // grow layers on the outer boundary).
    if let Some(p) = patches.patches.iter().find(|p| is_domain_patch(&p.name)) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            ui_text::tr!(
                "meshing.case_writer.patch_name_is_reserved_for_the",
                p = p.name
            ),
        ));
    }
    for patch in &patches.patches {
        if !is_valid_openfoam_word(&patch.name) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                ui_text::tr!(
                    "meshing.case_writer.patch_name_is_not_a_valid",
                    patch = patch.name
                ),
            ));
        }
    }

    let invalid = |msg: String| std::io::Error::new(std::io::ErrorKind::InvalidInput, msg);

    let feature_angle = settings.feature_angle();
    check_feature_angle(feature_angle).map_err(invalid)?;

    // Issue #55: no silent defaults — every surface region needs its own levels.
    let regions = surface_regions(mesh, patches);
    let mut region_levels = Vec::with_capacity(regions.len());
    for region in &regions {
        let levels = settings.levels_for(region).ok_or_else(|| {
            invalid(ui_text::tr!(
                "meshing.case_writer.the_mesh_settings_have_no_refinement",
                region = region
            ))
        })?;
        region_levels.push(levels.clone());
    }
    // GEO-08: each region's patch type, as the user set it (faces no patch names are a wall).
    let region_kinds: Vec<PatchKind> = regions
        .iter()
        .map(|region| {
            patches
                .patches
                .iter()
                .find(|p| p.name.trim() == region.as_str())
                .map_or(PatchKind::Wall, |p| p.kind)
        })
        .collect();

    let (dmin, dmax) = domain_bounds(mesh, domain);
    let base = settings
        .base_cell_size
        .expect("validate() rejects settings with no base cell size");
    let (counts, _) = background_cells(dmin, dmax, base).map_err(invalid)?;

    // TOR-02-vxorSeC: every zone checked against the domain before anything is written; a
    // closed surface is loaded once here and re-written below.
    let mut zone_surfaces = Vec::with_capacity(settings.zones.len());
    for (i, zone) in settings.zones.iter().enumerate() {
        let name = crate::refinement_zone::display_name(&settings.zones, i);
        let surface = zone
            .validate(&name, (dmin, dmax))
            .map_err(|p| invalid(p.message))?;
        zone_surfaces.push(surface);
    }

    std::fs::create_dir_all(case_dir.join("system"))?;
    std::fs::create_dir_all(case_dir.join("constant/triSurface"))?;

    std::fs::write(case_dir.join("system/controlDict"), control_dict_text())?;
    std::fs::write(case_dir.join("system/fvSchemes"), fv_schemes_text())?;
    std::fs::write(case_dir.join("system/fvSolution"), fv_solution_text())?;
    std::fs::write(
        case_dir.join("system/blockMeshDict"),
        block_mesh_dict_text_for(mesh, domain, dmin, dmax, counts, unit),
    )?;
    let box_levels: Vec<u32> = (0..refinement_boxes.len())
        .map(|i| settings.geometry_box_level(i))
        .collect();
    std::fs::write(
        case_dir.join("system/snappyHexMeshDict"),
        snappy_hex_mesh_dict_text(
            refinement_boxes,
            &box_levels,
            &settings.zones,
            &region_levels,
            &region_kinds,
            material_point,
            settings,
            unit,
        ),
    )?;

    write_patch_stl(
        mesh,
        patches,
        unit,
        &case_dir.join("constant/triSurface/geometry.stl"),
    )?;
    // GEO-10: the feature edges snappyHexMesh snaps to, in metres.
    std::fs::write(
        case_dir
            .join("constant/triSurface/")
            .join(FEATURE_EDGE_FILE),
        feature_edge_mesh_text(mesh, feature_angle, unit),
    )?;
    // A closed-surface zone's STL is re-written from the parsed triangles, in metres, under a
    // generated name — never the user's file name or path.
    for (i, surface) in zone_surfaces.iter().enumerate() {
        if let Some(surface) = surface {
            let mut si = surface.clone();
            for v in &mut si.vertices {
                *v = v.map(|c| unit.to_written_metres(c as f64));
            }
            geometry::stl::write(
                &si,
                &case_dir.join(format!("constant/triSurface/zone{i}.stl")),
            )
            .map_err(|e| std::io::Error::other(format!("{e:?}")))?;
        }
    }

    // MSH-26 / MSH-27: the rotor's lengths are in the project's unit; the case is in metres.
    if let Some(zone) = &settings.rotor_zone {
        let mut metres = zone.clone();
        // Rounded to a nanometre so a conversion's rounding noise is not written.
        let to_m = |v: f64| (unit.to_metres(v) * 1e9).round() / 1e9;
        metres.origin = zone.origin.map(to_m);
        metres.radius = to_m(zone.radius);
        metres.extent = to_m(zone.extent);
        metres
            .write_files(case_dir)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    }

    // MSH-16: the adaptive refinement controls.
    if let Some(adaptive) = &settings.adaptive {
        adaptive
            .write_file(case_dir)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    }

    // MSH-28 / MSH-29: the rotating zones' interface patches and motion.
    if !settings.ami_zones.is_empty() {
        crate::ami::write_files(&settings.ami_zones_in_metres(unit), case_dir)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    }

    Ok(())
}

/// GEO-10: the feature-edge file `snappyHexMeshDict` names, in `constant/triSurface`.
pub const FEATURE_EDGE_FILE: &str = "geometry.eMesh";

/// GEO-10: `mesh`'s feature edges at `angle_deg` as an OpenFOAM `featureEdgeMesh` (the format
/// `surfaceFeatureExtract` / `surfaceFeatures` write; both OpenFOAM v2406 and 11 read it): the
/// used points (in metres) and the edges between them. Written directly, so neither version's
/// own extraction utility (they differ in name and dictionary) is needed.
pub fn feature_edge_mesh_text(mesh: &TriangleMesh, angle_deg: f64, unit: LengthUnit) -> String {
    let edges = geometry::features::feature_edges(mesh, angle_deg);
    let mut index_of = std::collections::BTreeMap::new();
    let mut points = String::new();
    let mut edge_text = String::new();
    for edge in &edges {
        let [a, b] = edge.map(|v| {
            let next = index_of.len();
            *index_of.entry(v).or_insert_with(|| {
                let [x, y, z] = mesh.vertices[v as usize].map(|c| unit.to_written_metres(c as f64));
                points.push_str(&format!("({x} {y} {z})\n"));
                next
            })
        });
        edge_text.push_str(&format!("({a} {b})\n"));
    }
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       featureEdgeMesh;\n    object      {FEATURE_EDGE_FILE};\n}}\n\n\
         // points:\n{}\n(\n{points})\n\n// edges:\n{}\n(\n{edge_text})\n",
        index_of.len(),
        edges.len(),
    )
}

fn foam_file_header(object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      {object};\n}}\n\n"
    )
}

/// MSH-05: writes the `system/controlDict`, `fvSchemes` and `fvSolution` that a mesh converter
/// (`gmshToFoam`, `fluentMeshToFoam`) and `checkMesh` need, each only where the case has none,
/// so an imported mesh works in a fresh case and never replaces Case Setup's files.
pub fn write_mesh_system_files_if_missing(case_dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(case_dir.join("system"))?;
    for (name, text) in [
        ("controlDict", control_dict_text()),
        ("fvSchemes", fv_schemes_text()),
        ("fvSolution", fv_solution_text()),
    ] {
        let path = case_dir.join("system").join(name);
        if !path.exists() {
            std::fs::write(path, text)?;
        }
    }
    Ok(())
}

fn control_dict_text() -> String {
    // `endTime` is 1000, not 1: `blockMesh`/`snappyHexMesh`/`checkMesh` (this crate's own job)
    // never read it, but Epic YptOlU9's `simpleFoam` run does — residualControl (written by
    // `case-writer::dict_writer`) makes it exit on its own once converged, well before 1000.
    format!(
        "{}startFrom       latestTime;\nstopAt          endTime;\nendTime         1000;\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   1;\n",
        foam_file_header("controlDict")
    )
}

/// TOR-02-yyvFKQN (issue #54): the minimal `fvSchemes` that `snappyHexMesh` and `checkMesh`
/// need to construct an `fvMesh`. This is the OpenFOAM motorBike tutorial's meshing set. Case Setup
/// (`case-writer::dict_writer`, `system/fvSchemes`) later overwrites it with the solver's schemes.
fn fv_schemes_text() -> String {
    format!(
        "{}ddtSchemes\n{{\n    default         steadyState;\n}}\n\n\
         gradSchemes\n{{\n    default         Gauss linear;\n}}\n\n\
         divSchemes\n{{\n    default         none;\n}}\n\n\
         laplacianSchemes\n{{\n    default         Gauss linear corrected;\n}}\n\n\
         interpolationSchemes\n{{\n    default         linear;\n}}\n\n\
         snGradSchemes\n{{\n    default         corrected;\n}}\n\n\
         wallDist\n{{\n    method          meshWave;\n}}\n",
        foam_file_header("fvSchemes")
    )
}

/// TOR-02-yyvFKQN (issue #54): the minimal `fvSolution` the meshing utilities need to construct
/// an `fvMesh`; they solve no equations. Case Setup overwrites it with the solver's settings.
fn fv_solution_text() -> String {
    format!("{}solvers\n{{\n}}\n", foam_file_header("fvSolution"))
}

/// The background block: the domain box (`domain_bounds`, project unit) split into `counts`
/// cells (TOR-02-92ZLqEt). Each vertex coordinate is converted to metres (issue #38) — `scale 1`
/// means OpenFOAM reads it as is.
fn block_mesh_dict_text(
    min: [f64; 3],
    max: [f64; 3],
    counts: [u32; 3],
    unit: LengthUnit,
) -> String {
    block_mesh_dict_text_shaped(min, max, counts, unit, geometry::domain::DomainShape::Box)
}

fn block_mesh_dict_text_shaped(
    min: [f64; 3],
    max: [f64; 3],
    counts: [u32; 3],
    unit: LengthUnit,
    shape: geometry::domain::DomainShape,
) -> String {
    let m = |v: f64| unit.to_written_metres(v);
    let (x_min, y_min, z_min) = (m(min[0]), m(min[1]), m(min[2]));
    let (x_max, y_max, z_max) = (m(max[0]), m(max[1]), m(max[2]));
    let [nx, ny, nz] = counts;

    format!(
        "{header}{marker}\nscale   1;\n\n\
         vertices\n(\n    ({x_min} {y_min} {z_min})\n    ({x_max} {y_min} {z_min})\n    ({x_max} {y_max} {z_min})\n    ({x_min} {y_max} {z_min})\n    ({x_min} {y_min} {z_max})\n    ({x_max} {y_min} {z_max})\n    ({x_max} {y_max} {z_max})\n    ({x_min} {y_max} {z_max})\n);\n\n\
         blocks\n(\n    hex (0 1 2 3 4 5 6 7) ({nx} {ny} {nz}) simpleGrading (1 1 1)\n);\n\n\
         edges\n(\n);\n\n\
         boundary\n(\n{boundary});\n",
        header = foam_file_header("blockMeshDict"),
        marker = SI_LENGTHS_MARKER,
        boundary = domain_boundary_text_for(shape),
    )
}

/// The `boundary` entries of `blockMeshDict`: one `type patch` per domain face
/// (`DOMAIN_FACES`). The Case Setup Wizard sets each one's boundary condition. A half-space
/// writes its lower Y face as the `symmetryPlane` patch `DOMAIN_SYMMETRY_PATCH`.
fn domain_boundary_text_for(shape: geometry::domain::DomainShape) -> String {
    let patches = domain_patches(shape);
    DOMAIN_FACES
        .iter()
        .zip(patches)
        .map(|(f, (name, patch_type))| {
            let [a, b, c, d] = f.quad;
            format!(
                "    {name}\n    {{\n        type {patch_type};\n        faces\n        (\n            \
                 ({a} {b} {c} {d})\n        );\n    }}\n",
            )
        })
        .collect()
}

/// GEO-12: the `blockMeshDict` of the background domain of `domain.shape` — the box (or
/// half-space) of `block_mesh_dict_text`, or the five-block cylinder of
/// `cylinder_block_mesh_dict_text`.
fn block_mesh_dict_text_for(
    mesh: &TriangleMesh,
    domain: &DomainBox,
    min: [f64; 3],
    max: [f64; 3],
    counts: [u32; 3],
    unit: LengthUnit,
) -> String {
    use geometry::domain::DomainShape;
    match domain.shape {
        DomainShape::Box => block_mesh_dict_text(min, max, counts, unit),
        DomainShape::HalfSpace => {
            block_mesh_dict_text_shaped(min, max, counts, unit, DomainShape::HalfSpace)
        }
        DomainShape::Cylinder => {
            let (centre, radius) = cylinder_geometry(mesh, domain);
            cylinder_block_mesh_dict_text(min[0], max[0], centre, radius, counts, unit)
        }
    }
}

/// GEO-12: a cylinder along +X from `x0` to `x1`, axis through `centre` (Y, Z), as a five-block
/// O-grid: a square core of half-width `radius / 2` and four outer blocks whose far sides are
/// `arc` edges on the circle. Patches: `domainInlet` (x0 end), `domainOutlet` (x1 end),
/// `domainFarfield` (the curved wall). The cell counts across the section follow the larger of
/// the background Y and Z counts; along the axis the X count.
pub fn cylinder_block_mesh_dict_text(
    x0: f64,
    x1: f64,
    centre: [f64; 2],
    radius: f64,
    counts: [u32; 3],
    unit: LengthUnit,
) -> String {
    let m = |v: f64| unit.to_written_metres(v);
    let n = counts[1].max(counts[2]);
    let core = n.div_ceil(2).max(1);
    let nx = counts[0];
    let a = radius / 2.0;
    let c = radius / std::f64::consts::SQRT_2;
    let [cy, cz] = centre;
    // Section points, counter-clockwise in (Y, Z) starting at the lower-left (225°).
    let inner = [(-a, -a), (a, -a), (a, a), (-a, a)];
    let outer = [(-c, -c), (c, -c), (c, c), (-c, c)];
    let mut vertices = String::new();
    for x in [x0, x1] {
        for ring in [&inner, &outer] {
            for (y, z) in ring {
                vertices.push_str(&format!("    ({} {} {})\n", m(x), m(cy + y), m(cz + z)));
            }
        }
    }
    // Vertex ids: x0 inner 0-3, x0 outer 4-7, x1 inner 8-11, x1 outer 12-15.
    let mut blocks =
        // not-ui-text: OpenFOAM dictionary text
        format!("    hex (0 1 2 3 8 9 10 11) ({core} {core} {nx}) simpleGrading (1 1 1)\n");
    for k in 0..4usize {
        let k1 = (k + 1) % 4;
        blocks.push_str(&format!(
            // not-ui-text: OpenFOAM dictionary text
            "    hex ({} {} {} {} {} {} {} {}) ({core} {core} {nx}) simpleGrading (1 1 1)\n",
            4 + k,
            4 + k1,
            k1,
            k,
            12 + k,
            12 + k1,
            8 + k1,
            8 + k
        ));
    }
    // Arc mid-points on the circle: bottom (−Z), +Y, top (+Z), −Y.
    let mids = [(0.0, -radius), (radius, 0.0), (0.0, radius), (-radius, 0.0)];
    let mut edges = String::new();
    for (k, (my, mz)) in mids.iter().enumerate() {
        let k1 = (k + 1) % 4;
        for (layer, x) in [(4, x0), (12, x1)] {
            edges.push_str(&format!(
                // not-ui-text: OpenFOAM dictionary text
                "    arc {} {} ({} {} {})\n",
                layer + k,
                layer + k1,
                m(x),
                m(cy + my),
                m(cz + mz)
            ));
        }
    }
    let inlet: String = std::iter::once("(0 3 2 1)".to_string())
        .chain((0..4).map(|k| format!("({} {} {} {})", 4 + k, k, (k + 1) % 4, 4 + (k + 1) % 4)))
        .map(|f| format!("            {f}\n"))
        .collect();
    let outlet: String = std::iter::once("(8 9 10 11)".to_string())
        .chain((0..4).map(|k| {
            format!(
                "({} {} {} {})",
                12 + k,
                12 + (k + 1) % 4,
                8 + (k + 1) % 4,
                8 + k
            )
        }))
        .map(|f| format!("            {f}\n"))
        .collect();
    let farfield: String = (0..4)
        .map(|k| {
            let k1 = (k + 1) % 4;
            format!(
                "            ({} {} {} {})\n",
                4 + k,
                4 + k1,
                12 + k1,
                12 + k
            )
        })
        .collect();
    let patch = |name: &str, faces: &str| {
        format!(
            "    {name}\n    {{\n        type patch;\n        faces\n        (\n{faces}        );\n    }}\n"
        )
    };
    format!(
        "{header}{marker}\nscale   1;\n\nvertices\n(\n{vertices});\n\n\
         blocks\n(\n{blocks});\n\nedges\n(\n{edges});\n\n\
         boundary\n(\n{inlet_p}{outlet_p}{far_p});\n",
        header = foam_file_header("blockMeshDict"),
        marker = SI_LENGTHS_MARKER,
        inlet_p = patch(DOMAIN_FACES[0].name, &inlet),
        outlet_p = patch(DOMAIN_FACES[1].name, &outlet),
        far_p = patch(DOMAIN_FARFIELD_PATCH, &farfield),
    )
}

/// The `snappyHexMeshDict` text. `wall_patches` are the named patches that own faces (each a
/// `wall`, each getting boundary layers); `has_unnamed_faces` adds the `UNNAMED_REGION` wall for
/// faces no patch names. All three phases are switched on (`castellatedMesh`/`snap`/
/// `addLayers true`), `locationInMesh` is the validated material point, and every keyword each
/// phase requires in v2406 and OpenFOAM 11 is present (values beyond the user's settings follow
/// the `incompressible/simpleFoam/motorBike` tutorial dict of both versions).
#[allow(clippy::too_many_arguments)]
fn snappy_hex_mesh_dict_text(
    refinement_boxes: &[RefinementBox],
    box_levels: &[u32],
    zones: &[RefinementZone],
    region_levels: &[PatchLevels],
    region_kinds: &[PatchKind],
    material_point: [f32; 3],
    settings: &MeshSettings,
    unit: LengthUnit,
) -> String {
    // Issue #38: every coordinate below is converted from the geometry's unit to metres.
    let m = |v: f64| unit.to_written_metres(v);
    let p3 = |p: [f64; 3]| format!("({} {} {})", m(p[0]), m(p[1]), m(p[2]));
    let mut shapes = String::new();
    let mut regions = String::new();
    let add_region = |key: &str, level: u32, regions: &mut String| {
        regions.push_str(&format!(
            "        {key}\n        {{\n            mode inside;\n            levels ((1e15 {level}));\n        }}\n"
        ));
    };
    // TOR-02-5mrbAla: each S-01 refinement box is a box zone with its own level.
    for (i, rb) in refinement_boxes.iter().enumerate() {
        let (c, h) = (rb.center.map(f64::from), rb.half_extents.map(f64::from));
        let min = [c[0] - h[0], c[1] - h[1], c[2] - h[2]];
        let max = [c[0] + h[0], c[1] + h[1], c[2] + h[2]];
        let key = format!("geometryBox{i}");
        shapes.push_str(&format!(
            "    {key}\n    {{\n        type searchableBox;\n        min {};\n        max {};\n    }}\n",
            p3(min),
            p3(max)
        ));
        add_region(&key, box_levels[i], &mut regions);
    }
    // TOR-02-MJCfHfs: user zones, under generated keys only.
    for (i, zone) in zones.iter().enumerate() {
        let key = format!("zone{i}");
        let entry = match &zone.shape {
            ZoneShape::Box { min, max } => format!(
                "    {key}\n    {{\n        type searchableBox;\n        min {};\n        max {};\n    }}\n",
                p3(*min),
                p3(*max)
            ),
            ZoneShape::Sphere { centre, radius } => format!(
                "    {key}\n    {{\n        type searchableSphere;\n        centre {};\n        radius {};\n    }}\n",
                p3(*centre),
                m(*radius)
            ),
            ZoneShape::Cylinder {
                point1,
                point2,
                radius,
            } => format!(
                "    {key}\n    {{\n        type searchableCylinder;\n        point1 {};\n        point2 {};\n        radius {};\n    }}\n",
                p3(*point1),
                p3(*point2),
                m(*radius)
            ),
            ZoneShape::ClosedSurface { .. } => format!(
                "    {key}.stl\n    {{\n        type triSurfaceMesh;\n        name {key};\n    }}\n"
            ),
        };
        shapes.push_str(&entry);
        add_region(&key, zone.level, &mut regions);
    }

    // TOR-02-lPT1Yub: each surface region gets its own level pair. The surface-wide level is
    // the lowest of them, so it never refines a region beyond what that region asked for.
    let level_min = region_levels.iter().map(|l| l.min).min().unwrap_or(0);
    let level_max = region_levels.iter().map(|l| l.max).min().unwrap_or(0);
    // See `near_surface_refinement` (shown on S-02 and recorded with each run) and
    // `refinement_shells::distance_levels`: the automatic block merged with the user shells.
    let shell = crate::refinement_shells::distance_levels(settings);
    let max_global_cells = crate::refinement_shells::MAX_GLOBAL_CELLS;
    if !shell.is_empty() {
        let levels: Vec<String> = shell
            .iter()
            .map(|(d, k)| format!("({} {k})", m(*d)))
            .collect();
        regions.push_str(&format!(
            "        geometryShape\n        {{\n            mode distance;\n            levels ({});\n        }}\n",
            levels.join(" ")
        ));
    }
    let mut region_names = String::new();
    let mut region_level_text = String::new();
    let mut layer_entries = String::new();
    for (i, levels) in region_levels.iter().enumerate() {
        let wall = &levels.patch;
        // GEO-08: the patch type the user gave it; only walls get boundary layers.
        let kind = region_kinds.get(i).copied().unwrap_or_default();
        region_names.push_str(&format!("            {wall} {{ name {wall}; }}\n"));
        region_level_text.push_str(&format!(
            "                {wall}\n                {{\n                    level ({} {});\n                    patchInfo {{ type {}; }}\n                }}\n",
            levels.min,
            levels.max,
            kind.openfoam_type()
        ));
        if kind.has_layers() {
            layer_entries.push_str(&format!(
                "        {wall}\n        {{\n            nSurfaceLayers {};\n        }}\n",
                settings.layers.n_surface_layers
            ));
        }
    }
    // MSH-28 / MSH-29: each rotating zone's interface cylinder, refined to its own level.
    let mut ami_refinement = String::new();
    for (i, zone) in settings.ami_zones_in_metres(unit).iter().enumerate() {
        let key = format!("amiZone{i}");
        shapes.push_str(&zone.snappy_geometry(&key));
        ami_refinement.push_str(&zone.snappy_refinement(&key));
    }
    let layers = settings.layers;
    let [px, py, pz] = material_point.map(|p| m(p as f64));

    format!(
        "{header}castellatedMesh {castellated};\nsnap            {snap};\naddLayers       {add_layers};\n\n\
         geometry\n{{\n    geometry.stl\n    {{\n        type triSurfaceMesh;\n        name geometryShape;\n        regions\n        {{\n{region_names}        }}\n    }}\n{shapes}}};\n\n\
         castellatedMeshControls\n{{\n    maxLocalCells 10000000;\n    maxGlobalCells {max_global_cells};\n    minRefinementCells 10;\n    maxLoadUnbalance 0.10;\n    nCellsBetweenLevels {between};\n    features\n    (\n        {{\n            file \"{FEATURE_EDGE_FILE}\";\n            level {feature_level};\n        }}\n    );\n    refinementSurfaces\n    {{\n        geometryShape\n        {{\n            level ({level_min} {level_max});\n            patchInfo {{ type wall; }}\n            regions\n            {{\n{region_level_text}            }}\n        }}\n{ami_refinement}    }}\n    resolveFeatureAngle {resolve_feature_angle};\n    refinementRegions\n    {{\n{regions}    }}\n    locationInMesh ({px} {py} {pz});\n    allowFreeStandingZoneFaces true;\n}};\n\n\
         snapControls\n{{\n    nSmoothPatch {t_smooth};\n    tolerance 2.0;\n    nSolveIter {t_solve};\n    nRelaxIter {t_relax};\n    nFeatureSnapIter {t_feature};\n    implicitFeatureSnap true;\n    explicitFeatureSnap false;\n    multiRegionFeatureSnap false;\n}};\n\n\
         addLayersControls\n{{\n    relativeSizes {relative_sizes};\n    layers\n    {{\n{layer_entries}    }}\n{thickness_entries}    nGrow 0;\n    featureAngle {t_layer_angle};\n    slipFeatureAngle 30;\n    nRelaxIter {t_layer_relax};\n{t_relaxed_iter}    nSmoothSurfaceNormals 1;\n    nSmoothNormals 3;\n    nSmoothThickness 10;\n    maxFaceThicknessRatio 0.5;\n    maxThicknessToMedialRatio 0.3;\n    minMedialAxisAngle 90;\n    minMedianAxisAngle 90;\n    nBufferCellsNoExtrude 0;\n    nLayerIter 50;\n}};\n\n\
         meshQualityControls\n{{\n    maxNonOrtho 70;\n    maxBoundarySkewness 20;\n    maxInternalSkewness 4;\n    maxConcave 80;\n    minVol 1e-13;\n    minTetQuality 1e-15;\n    minArea -1;\n    minTwist 0.02;\n    minDeterminant 0.001;\n    minFaceWeight 0.05;\n    minVolRatio 0.01;\n    minTriangleTwist -1;\n    nSmoothScale 4;\n    errorReduction 0.75;\n{t_relaxed}}};\n\n\
         mergeTolerance 1e-6;\n",
        header = foam_file_header("snappyHexMeshDict"),
        castellated = SnappyStages::flag(settings.stages.castellated),
        snap = SnappyStages::flag(settings.stages.snap),
        add_layers = SnappyStages::flag(settings.stages.add_layers),
        between = N_CELLS_BETWEEN_LEVELS,
        // GEO-10: feature edges are refined to the finest surface level.
        feature_level = region_levels.iter().map(|l| l.max).max().unwrap_or(0),
        resolve_feature_angle = crate::suggested_fix::SHARP_FEATURE_ANGLE_DEG,
        relative_sizes = SnappyStages::flag(layers.first_layer_thickness_m.is_none()),
        thickness_entries = layer_thickness_entries(&layers),
        t_smooth = settings.tuning.n_smooth_patch,
        t_solve = settings.tuning.n_solve_iter,
        t_relax = settings.tuning.n_relax_iter,
        t_feature = settings.tuning.n_feature_snap_iter,
        t_layer_angle = settings.tuning.layer_feature_angle_deg,
        t_layer_relax = settings.tuning.layer_relax_iter,
        t_relaxed_iter = if settings.tuning.relaxed_quality {
            format!("    nRelaxedIter {RELAXED_AFTER_LAYER_ITERATIONS};\n")
        } else {
            String::new()
        },
        t_relaxed = if settings.tuning.relaxed_quality {
            RELAXED_QUALITY_CONTROLS
        } else {
            ""
        },
    )
}

/// TOR-02-u3UOhXx / MSH-13: the layer thickness entries of `addLayersControls`. Relative
/// (the default): `expansionRatio`, `finalLayerThickness`, `minThickness`, each relative to the
/// local cell. Absolute (a y-plus first layer set): `expansionRatio`, `firstLayerThickness` in
/// metres and `minThickness` of one first layer — the first-and-expansion specification both
/// OpenFOAM v2406 and OpenFOAM 11 read when `relativeSizes` is false.
fn layer_thickness_entries(layers: &LayerSettings) -> String {
    match layers.first_layer_thickness_m {
        None => format!(
            "    expansionRatio {};\n    finalLayerThickness {};\n    minThickness {};\n",
            layers.expansion_ratio, layers.final_layer_thickness, layers.min_thickness
        ),
        Some(t) => format!(
            "    expansionRatio {};\n    firstLayerThickness {t:e};\n    minThickness {t:e};\n",
            layers.expansion_ratio
        ),
    }
}

/// TOR-07-NFsnsuB: rescales every `hex (v0 … v7) (nx ny nz)` block's cell counts in a
/// `blockMeshDict` by `factor` (rounded to the nearest whole cell, never below 1) — how a
/// convergence study produces a mesh refined by a chosen ratio from the same case. Every
/// `snappyHexMesh` refinement level is relative to this background mesh, so scaling it scales
/// the whole mesh. Errors (rather than writing an unrefined copy) when the dict has no `hex`
/// block or a block's cell counts cannot be read.
pub fn rescale_block_mesh_cells(dict_text: &str, factor: f64) -> std::io::Result<String> {
    rescale_block_mesh_cells_except(dict_text, factor, None)
}

/// `rescale_block_mesh_cells`, leaving every block's cell count along local axis `keep_axis`
/// (0, 1 or 2: the hex's x1, x2, x3 directions) as it is — issue #41: a 2D case's one-cell
/// direction must stay one cell thick when the convergence study refines it.
pub fn rescale_block_mesh_cells_except(
    dict_text: &str,
    factor: f64,
    keep_axis: Option<usize>,
) -> std::io::Result<String> {
    let invalid = |msg: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, msg.to_string());
    if keep_axis.is_some_and(|k| k > 2) {
        return Err(invalid(ui_text::tr!(
            "meshing.case_writer.the_axis_to_keep_must_be"
        )));
    }
    if !(factor.is_finite() && factor > 0.0) {
        return Err(invalid(ui_text::tr!(
            "meshing.case_writer.refinement_factor_must_be_a_positive"
        )));
    }
    let mut out = String::with_capacity(dict_text.len());
    let mut rest = dict_text;
    let mut blocks = 0;
    while let Some(pos) = find_hex_keyword(rest) {
        let after_kw = pos + "hex".len();
        out.push_str(&rest[..after_kw]);
        let tail = &rest[after_kw..];
        // Vertex list `( … )`, then the cell-count list `( nx ny nz )`.
        let v_open = tail.find('(').ok_or_else(|| {
            invalid(ui_text::tr!(
                "meshing.case_writer.hex_block_has_no_vertex_list"
            ))
        })?;
        let v_close = v_open
            + tail[v_open..].find(')').ok_or_else(|| {
                invalid(ui_text::tr!(
                    "meshing.case_writer.hex_block_vertex_list_is_not"
                ))
            })?;
        let c_open = v_close
            + 1
            + tail[v_close + 1..].find('(').ok_or_else(|| {
                invalid(ui_text::tr!(
                    "meshing.case_writer.hex_block_has_no_cell_counts"
                ))
            })?;
        let c_close = c_open
            + tail[c_open..].find(')').ok_or_else(|| {
                invalid(ui_text::tr!(
                    "meshing.case_writer.hex_block_cell_counts_are_not"
                ))
            })?;
        let counts: Vec<u64> = tail[c_open + 1..c_close]
            .split_whitespace()
            .map(|s| s.parse::<u64>())
            .collect::<Result<_, _>>()
            .map_err(|_| {
                invalid(ui_text::tr!(
                    "meshing.case_writer.hex_block_cell_counts_are_not_2"
                ))
            })?;
        if counts.len() != 3 {
            return Err(invalid(ui_text::tr!(
                "meshing.case_writer.hex_block_must_have_exactly_three"
            )));
        }
        let scaled: Vec<String> = counts
            .iter()
            .enumerate()
            .map(|(axis, &n)| {
                if Some(axis) == keep_axis {
                    n.to_string()
                } else {
                    ((n as f64 * factor).round() as u64).max(1).to_string()
                }
            })
            .collect();
        out.push_str(&tail[..c_open]);
        out.push_str(&format!("({})", scaled.join(" ")));
        rest = &tail[c_close + 1..];
        blocks += 1;
    }
    if blocks == 0 {
        return Err(invalid(ui_text::tr!(
            "meshing.case_writer.blockmeshdict_has_no_hex_block_to"
        )));
    }
    out.push_str(rest);
    Ok(out)
}

/// MSH-37: the number of cells `blockMesh` makes from `dict_text`: the sum over its `hex`
/// blocks of the product of each block's three cell counts (uniform or graded alike). Errors
/// like `rescale_block_mesh_cells` when a block cannot be read or there is none.
pub fn block_mesh_cell_count(dict_text: &str) -> std::io::Result<u64> {
    let invalid = |msg: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, msg.to_string());
    let mut rest = dict_text;
    let mut total: u64 = 0;
    let mut blocks = 0;
    while let Some(pos) = find_hex_keyword(rest) {
        let tail = &rest[pos + "hex".len()..];
        let v_open = tail.find('(').ok_or_else(|| {
            invalid(ui_text::tr!(
                "meshing.case_writer.hex_block_has_no_vertex_list"
            ))
        })?;
        let v_close = v_open
            + tail[v_open..].find(')').ok_or_else(|| {
                invalid(ui_text::tr!(
                    "meshing.case_writer.hex_block_vertex_list_is_not"
                ))
            })?;
        let c_open = v_close
            + 1
            + tail[v_close + 1..].find('(').ok_or_else(|| {
                invalid(ui_text::tr!(
                    "meshing.case_writer.hex_block_has_no_cell_counts"
                ))
            })?;
        let c_close = c_open
            + tail[c_open..].find(')').ok_or_else(|| {
                invalid(ui_text::tr!(
                    "meshing.case_writer.hex_block_cell_counts_are_not"
                ))
            })?;
        let counts: Vec<u64> = tail[c_open + 1..c_close]
            .split_whitespace()
            .map(|s| s.parse::<u64>())
            .collect::<Result<_, _>>()
            .map_err(|_| {
                invalid(ui_text::tr!(
                    "meshing.case_writer.hex_block_cell_counts_are_not_2"
                ))
            })?;
        if counts.len() != 3 {
            return Err(invalid(ui_text::tr!(
                "meshing.case_writer.hex_block_must_have_exactly_three"
            )));
        }
        total = total.saturating_add(counts.iter().product());
        rest = &tail[c_close + 1..];
        blocks += 1;
    }
    if blocks == 0 {
        return Err(invalid(ui_text::tr!(
            "meshing.case_writer.blockmeshdict_has_no_hex_block_to"
        )));
    }
    Ok(total)
}

/// Finds `hex` as a whole word (so a patch named e.g. `hexagon` is not mistaken for a block).
fn find_hex_keyword(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(i) = text[start..].find("hex") {
        let pos = start + i;
        let before_ok =
            pos == 0 || !(bytes[pos - 1].is_ascii_alphanumeric() || bytes[pos - 1] == b'_');
        let end = pos + 3;
        let after_ok =
            end >= bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
        if before_ok && after_ok {
            return Some(pos);
        }
        start = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use geometry::domain::DomainBox;

    /// MSH-37: blockMesh's cell count is the sum of each hex block's cell-count product.
    #[test]
    fn test_msh_37_block_mesh_cell_count() {
        let dict = "blocks\n(\n hex (0 1 2 3 4 5 6 7) (10 20 1) simpleGrading (1 1 1)\n \
                    hex (1 8 9 2 5 10 11 6) (5 20 1) simpleGrading (2 1 1)\n);\n\
                    boundary ( hexagon { type wall; faces ( (0 1 2 3) ); } );\n";
        assert_eq!(block_mesh_cell_count(dict).unwrap(), 300);
        assert!(block_mesh_cell_count("blocks ();").is_err());
        assert!(block_mesh_cell_count("hex (0 1 2 3 4 5 6 7) (1 2) simpleGrading").is_err());
    }

    /// Issue #62: `check_case_lengths_are_si` says what is wrong for each case a millimetre or
    /// inch project can meet: a case ORION wrote (fine), a pre-SI case (no stamp in its
    /// blockMeshDict), and a mesh with no blockMeshDict at all (an imported mesh), which was
    /// "could not read …" before. A metre project needs no stamp.
    #[test]
    fn test_issue_62_check_case_lengths_names_a_missing_block_mesh_dict() {
        let dir = std::env::temp_dir().join(format!("orion-si-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();

        // No blockMeshDict: metres still pass, mm and inch name what is missing.
        assert_eq!(check_case_lengths_are_si(&dir, LengthUnit::Metre), Ok(()));
        for (unit, label) in [(LengthUnit::Millimetre, "mm"), (LengthUnit::Inch, "in")] {
            let message = check_case_lengths_are_si(&dir, unit).unwrap_err();
            assert_eq!(
                message,
                format!(
                    "this mesh has no system/blockMeshDict, so it cannot be confirmed to be in \
                     metres. A {label} project needs metres to place it over the geometry. It is \
                     an imported mesh, or ORION did not write it"
                )
            );
            assert!(!message.contains("could not read"), "{message}");
        }

        // A pre-SI blockMeshDict (no stamp) is refused with its own message; a stamped one passes.
        let path = dir.join("system/blockMeshDict");
        std::fs::write(&path, "FoamFile {}\nconvertToMeters 1;\n").unwrap();
        let old = check_case_lengths_are_si(&dir, LengthUnit::Millimetre).unwrap_err();
        assert!(
            old.starts_with("this mesh was written before ORION converted"),
            "{old}"
        );
        std::fs::write(&path, format!("FoamFile {{}}\n{SI_LENGTHS_MARKER}\n")).unwrap();
        assert_eq!(
            check_case_lengths_are_si(&dir, LengthUnit::Millimetre),
            Ok(())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The geometry-derived resolution the Mesh Workspace fills in (issue #55) — the settings a
    /// project meshed with defaults writes.
    fn settings_for(mesh: &TriangleMesh, patches: &PatchSet) -> MeshSettings {
        let base = crate::resolution_defaults::default_base_cell_size(mesh);
        MeshSettings {
            base_cell_size: Some(base),
            base_cell_size_derived: true,
            surface_levels: crate::resolution_defaults::default_surface_levels(mesh, patches, base),
            ..MeshSettings::default()
        }
    }

    /// A closed axis-aligned box `size` long, its min corner at the origin, all faces named
    /// `body`.
    fn box_geometry(size: [f32; 3]) -> (TriangleMesh, PatchSet) {
        let [a, b, c] = size;
        let mesh = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [a, 0.0, 0.0],
                [a, b, 0.0],
                [0.0, b, 0.0],
                [0.0, 0.0, c],
                [a, 0.0, c],
                [a, b, c],
                [0.0, b, c],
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
        let mut patches = PatchSet::default();
        patches.name_patch(&(0..12).collect::<Vec<_>>(), "body");
        (mesh, patches)
    }

    /// One project's geometry, all in `unit`: box size, one refinement box (center,
    /// half-extents), and the material point.
    struct UnitCase {
        unit: LengthUnit,
        size: [f32; 3],
        refinement: ([f32; 3], [f32; 3]),
        material_point: [f32; 3],
    }

    /// The files OpenFOAM reads lengths from, as written for `case` (CR stripped: git's
    /// autocrlf may check the golden files out with CRLF).
    fn written_length_files(case: &UnitCase, label: &str) -> Vec<(&'static str, String)> {
        let dir = std::env::temp_dir().join(format!(
            "orion-case-writer-si-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let (mesh, patches) = box_geometry(case.size);
        write_case(
            &dir,
            &mesh,
            case.unit,
            &DomainBox {
                upstream_chords: 5.0,
                downstream_chords: 10.0,
                ..Default::default()
            },
            &[RefinementBox {
                center: case.refinement.0,
                half_extents: case.refinement.1,
            }],
            &patches,
            case.material_point,
            &settings_for(&mesh, &patches),
        )
        .expect("write_case");
        let files = [
            "system/blockMeshDict",
            "system/snappyHexMeshDict",
            "constant/triSurface/geometry.stl",
            // GEO-10: the feature edges are lengths too, written in metres.
            "constant/triSurface/geometry.eMesh",
        ]
        .map(|f| {
            let text = std::fs::read_to_string(dir.join(f)).expect(f);
            (f, text.replace('\r', ""))
        });
        let _ = std::fs::remove_dir_all(&dir);
        files.to_vec()
    }

    /// Compares `files` with `crates/meshing/tests/golden/issue-38/<golden>/`. Run with
    /// `ORION_BLESS_GOLDEN=1` to (re)write the golden files after an intended change.
    fn assert_matches_golden(files: &[(&str, String)], golden: &str) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/issue-38")
            .join(golden);
        for (name, text) in files {
            let path = root.join(name.rsplit('/').next().unwrap());
            if std::env::var_os("ORION_BLESS_GOLDEN")
                .or_else(|| std::env::var_os("STOKESFOAM_BLESS_GOLDEN"))
                .is_some()
            {
                std::fs::create_dir_all(&root).unwrap();
                std::fs::write(&path, text).unwrap();
            }
            let expected = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("golden file {}: {e}", path.display()))
                .replace('\r', "");
            assert_eq!(
                text,
                &expected,
                "{name} differs from golden {}",
                path.display()
            );
        }
    }

    const MM_BOX: UnitCase = UnitCase {
        unit: LengthUnit::Millimetre,
        size: [1000.0, 100.0, 200.0],
        refinement: ([500.0, 50.0, 100.0], [600.0, 100.0, 150.0]),
        material_point: [-2000.0, 50.0, 100.0],
    };
    const M_BOX: UnitCase = UnitCase {
        unit: LengthUnit::Metre,
        size: [1.0, 0.1, 0.2],
        refinement: ([0.5, 0.05, 0.1], [0.6, 0.1, 0.15]),
        material_point: [-2.0, 0.05, 0.1],
    };
    const IN_BOX: UnitCase = UnitCase {
        unit: LengthUnit::Inch,
        size: [40.0, 4.0, 8.0],
        refinement: ([20.0, 2.0, 4.0], [24.0, 4.0, 6.0]),
        material_point: [-80.0, 2.0, 4.0],
    };
    /// `IN_BOX` in metres (1 in = 0.0254 m).
    const M_BOX_OF_IN: UnitCase = UnitCase {
        unit: LengthUnit::Metre,
        size: [1.016, 0.1016, 0.2032],
        refinement: ([0.508, 0.0508, 0.1016], [0.6096, 0.1016, 0.1524]),
        material_point: [-2.032, 0.0508, 0.1016],
    };

    /// Issue #38 / TOR-01-SSU1p1F: a millimetre project's 1000 × 100 × 200 mm box writes every
    /// length OpenFOAM reads in metres — the background block spans -5 … 11 m in x (5 and 10
    /// chords of 1 m), the STL's far corner is (1 0.1 0.2), and the refinement box and
    /// `locationInMesh` are in metres — matching the golden case.
    #[test]
    fn test_issue_38_millimetre_project_writes_si_case_golden() {
        let files = written_length_files(&MM_BOX, "mm");
        let block = &files[0].1;
        assert!(block.contains("scale   1;"), "{block}");
        assert!(block.contains("    (-5 -5 -5)\n"), "{block}");
        assert!(block.contains("    (11 5.1 5.2)\n"), "{block}");
        let snappy = &files[1].1;
        assert_eq!(snappy_entry(snappy, "locationInMesh"), "(-2 0.05 0.1)");
        assert!(snappy.contains("min (-0.1 -0.05 -0.05);"), "{snappy}");
        assert!(snappy.contains("max (1.1 0.15 0.25);"), "{snappy}");
        assert!(files[2].1.contains("    vertex 1 0.1 0.2\n"));
        assert_matches_golden(&files, "box-1000x100x200mm");
    }

    /// Same physical geometry, two unit systems ⇒ the same SI case: every non-numeric token
    /// identical, every number equal to within the geometry's own storage precision. The
    /// geometry is `f32` (`TriangleMesh`), so 0.6 m is held as 0.600000024 m while 600 mm is
    /// exact; 4 f32 ulps relative is the tightest bound the inputs themselves support.
    fn assert_same_si_case(a: &[(&str, String)], b: &[(&str, String)]) {
        assert_eq!(a.len(), b.len());
        for ((name_a, text_a), (name_b, text_b)) in a.iter().zip(b) {
            assert_eq!(name_a, name_b);
            let tokens = |s: &str| -> Vec<String> {
                s.split(|c: char| c.is_whitespace() || "();{}".contains(c))
                    .filter(|w| !w.is_empty())
                    .map(str::to_string)
                    .collect()
            };
            let (ta, tb) = (tokens(text_a), tokens(text_b));
            assert_eq!(ta.len(), tb.len(), "{name_a}: token count");
            for (x, y) in ta.iter().zip(&tb) {
                match (x.parse::<f64>(), y.parse::<f64>()) {
                    (Ok(p), Ok(q)) => {
                        let tol = 4.0 * f32::EPSILON as f64 * p.abs().max(q.abs());
                        assert!((p - q).abs() <= tol, "{name_a}: {x} vs {y}");
                    }
                    _ => assert_eq!(x, y, "{name_a}"),
                }
            }
        }
    }

    /// Issue #38: the same box modelled in a metre project (1 × 0.1 × 0.2 m) writes the same
    /// SI case as the millimetre project, and its own golden case.
    #[test]
    fn test_issue_38_metre_project_writes_the_same_si_case_golden() {
        let mm = written_length_files(&MM_BOX, "mm-vs-m");
        let m = written_length_files(&M_BOX, "m");
        assert_same_si_case(&mm, &m);
        assert!(m[2].1.contains("    vertex 1 0.1 0.2\n"));
        assert_matches_golden(&m, "box-1x0.1x0.2m");
    }

    /// Issue #38: an inch project's 40 × 4 × 8 in box writes metres (1 in = 0.0254 m: the far
    /// corner is (1.016 0.1016 0.2032)) — the same case as the box modelled in metres, and the
    /// golden case.
    #[test]
    fn test_issue_38_inch_project_writes_si_case_golden() {
        let inch = written_length_files(&IN_BOX, "in");
        assert!(inch[2].1.contains("    vertex 1.016 0.1016 0.2032\n"));
        assert_eq!(
            snappy_entry(&inch[1].1, "locationInMesh"),
            "(-2.032 0.0508 0.1016)"
        );
        let m = written_length_files(&M_BOX_OF_IN, "m-of-in");
        assert_same_si_case(&inch, &m);
        assert_matches_golden(&inch, "box-40x4x8in");
    }

    /// Issue #38: the unit conversions are exact definitions, and back-conversion recovers the
    /// geometry's unit (the overlay of SI mesh points on the geometry).
    #[test]
    fn test_issue_38_length_unit_round_trips() {
        assert_eq!(LengthUnit::Millimetre.to_metres(100.0), 0.1);
        assert_eq!(LengthUnit::Metre.to_metres(0.1), 0.1);
        assert_eq!(LengthUnit::Inch.to_metres(1.0), 0.0254);
        assert_eq!(LengthUnit::Millimetre.metres_per_unit(), 1e-3);
        assert_eq!(LengthUnit::Inch.metres_per_unit(), 0.0254);
        for unit in [LengthUnit::Millimetre, LengthUnit::Metre, LengthUnit::Inch] {
            for v in [-2000.0, 0.0, 0.5, 39.37, 1234.5] {
                let back = unit.from_metres(unit.to_metres(v));
                assert!(
                    (back - v).abs() <= 1e-9 * v.abs().max(1.0),
                    "{unit:?} {v} -> {back}"
                );
            }
        }
    }

    /// The value of the single `key value;` line in `text`.
    fn snappy_entry(text: &str, key: &str) -> String {
        text.lines()
            .map(str::trim)
            .find_map(|l| l.strip_prefix(key))
            .map(|rest| rest.trim().trim_end_matches(';').to_string())
            .unwrap_or_else(|| panic!("no {key} in {text}"))
    }

    #[test]
    fn test_mesh_settings_validate_bounds_levels() {
        let with = |base: Option<f64>, min: u32, max: u32| MeshSettings {
            base_cell_size: base,
            surface_levels: vec![PatchLevels {
                patch: "wing".to_string(),
                min,
                max,
                derived: false,
            }],
            ..Default::default()
        };
        assert_eq!(with(Some(250.0), 0, MAX_SURFACE_LEVEL).validate(), Ok(()));
        // TOR-02-YcWdTQp: the exact texts S-02 shows next to the fields.
        assert_eq!(
            with(Some(250.0), 0, MAX_SURFACE_LEVEL + 1).validate(),
            Err(
                "Refinement level for 'wing' must be from 0 to 10. Enter a level from 0 to 10."
                    .to_string()
            )
        );
        assert_eq!(
            with(Some(250.0), 6, 4).validate(),
            Err(
                "Min level for 'wing' is above its Max level. Set a Min level of at most 4."
                    .to_string()
            )
        );
        assert_eq!(
            with(Some(0.0), 0, 1).validate(),
            Err("Base cell size must be greater than 0. Enter a positive size.".to_string())
        );
        assert!(with(None, 0, 1).validate().is_err());
        assert!(with(Some(f64::NAN), 0, 1).validate().is_err());
    }

    fn test_mesh() -> TriangleMesh {
        TriangleMesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
        }
    }

    /// Required plumbing for TOR-02-yyvFKQN: `write_case` produces the files `blockMesh` and
    /// `snappyHexMesh` need, with the domain box's margins and each refinement box reflected in
    /// the generated dict text.
    /// FAA-05: writing the same meshing case 10 times gives byte-identical files (STL,
    /// blockMeshDict, snappyHexMeshDict, controlDict, fvSchemes, fvSolution, ...).
    #[test]
    fn test_faa_05_meshing_case_writes_are_byte_identical() {
        fn tree(root: &Path, dir: &Path, out: &mut Vec<(std::path::PathBuf, Vec<u8>)>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    tree(root, &path, out);
                } else {
                    let rel = path.strip_prefix(root).unwrap().to_path_buf();
                    out.push((rel, std::fs::read(&path).unwrap()));
                }
            }
        }
        let mesh = test_mesh();
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let boxes = vec![RefinementBox {
            center: [0.5, 0.5, 0.0],
            half_extents: [0.5, 0.5, 0.1],
        }];
        let patches = PatchSet::default();
        let settings = settings_for(&mesh, &patches);
        let mut first = None;
        for i in 0..10 {
            let dir =
                std::env::temp_dir().join(format!("orion-faa05-mesh-{}-{i}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            write_case(
                &dir,
                &mesh,
                LengthUnit::Metre,
                &domain,
                &boxes,
                &patches,
                [-5.0, 0.5, 0.0],
                &settings,
            )
            .expect("write_case");
            let mut files = Vec::new();
            tree(&dir, &dir, &mut files);
            files.sort();
            assert!(files.len() >= 5, "{files:?}");
            match &first {
                None => first = Some(files),
                Some(f) => assert!(f == &files, "write {i} differs"),
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn test_write_case_produces_expected_dict_content() {
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let mesh = test_mesh();
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let refinement_boxes = vec![RefinementBox {
            center: [0.5, 0.5, 0.0],
            half_extents: [0.5, 0.5, 0.1],
        }];
        let patches = PatchSet::default();

        write_case(
            &dir,
            &mesh,
            LengthUnit::Metre,
            &domain,
            &refinement_boxes,
            &patches,
            [-5.0, 0.5, 0.0],
            &settings_for(&mesh, &patches),
        )
        .expect("write_case");

        let block_mesh_dict =
            std::fs::read_to_string(dir.join("system/blockMeshDict")).expect("blockMeshDict");
        // TOR-02-92ZLqEt: the 31 × 21 × 20 m domain at the derived 0.5 m base cell size.
        assert!(block_mesh_dict.contains("(62 42 40)"), "{block_mesh_dict}");

        let snappy_dict = std::fs::read_to_string(dir.join("system/snappyHexMeshDict"))
            .expect("snappyHexMeshDict");
        assert!(snappy_dict.contains("geometry.stl"));
        // TOR-02-5mrbAla: the S-01 box is a zone at the shown default level 2.
        assert!(snappy_dict.contains("    geometryBox0\n    {\n        type searchableBox;"));
        assert!(snappy_dict.contains(
            "        geometryBox0\n        {\n            mode inside;\n            levels ((1e15 2));"
        ));

        assert!(dir.join("constant/triSurface/geometry.stl").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes a case for `box_geometry([2, 1, 1])` (chord 2) in `domain` and returns its
    /// `blockMeshDict`.
    fn geo_12_block_mesh_dict(domain: &DomainBox, label: &str) -> String {
        let dir = std::env::temp_dir().join(format!("orion-geo12-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mesh, patches) = box_geometry([2.0, 1.0, 1.0]);
        write_case(
            &dir,
            &mesh,
            LengthUnit::Metre,
            domain,
            &[],
            &patches,
            [-1.0, 0.5, 0.5],
            &settings_for(&mesh, &patches),
        )
        .expect("write_case");
        let text = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        text
    }

    /// The vertex coordinates of a written `blockMeshDict`.
    fn dict_vertices(text: &str) -> Vec<[f64; 3]> {
        let body = text
            .split("vertices")
            .nth(1)
            .unwrap()
            .split(");")
            .next()
            .unwrap();
        body.lines()
            .filter_map(|l| {
                let inner = l.trim().strip_prefix('(')?.strip_suffix(')')?;
                let v: Vec<f64> = inner
                    .split_whitespace()
                    .map(|n| n.parse().unwrap())
                    .collect();
                (v.len() == 3).then(|| [v[0], v[1], v[2]])
            })
            .collect()
    }

    /// The names in a written `blockMeshDict`'s `boundary` list, with their types.
    fn dict_patches(text: &str) -> Vec<(String, String)> {
        let body = text.split("boundary\n(").nth(1).unwrap();
        let lines: Vec<&str> = body.lines().collect();
        let mut out = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            if lines.get(i + 1) == Some(&"    {") {
                let ty = lines[i + 2]
                    .trim()
                    .trim_start_matches("type ")
                    .trim_end_matches(';');
                out.push((l.trim().to_string(), ty.to_string()));
            }
        }
        out
    }

    /// GEO-12 acceptance: a domain 10 chords upstream and 20 downstream is a box with exactly
    /// those dimensions and six named faces — an inlet, an outlet and four far-field faces.
    #[test]
    fn test_geo_12_box_domain_has_exact_chord_dimensions_and_six_named_faces() {
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let text = geo_12_block_mesh_dict(&domain, "box");
        let v = dict_vertices(&text);
        assert_eq!(v.len(), 8);
        let (lo, hi) = (v[0], v[6]);
        // Chord 2: 20 upstream, 40 downstream; the body spans x 0..2, y and z 0..1, with an
        // upstream-sized margin on Y and Z.
        assert_eq!([lo[0], hi[0]], [-20.0, 42.0]);
        assert_eq!([lo[1], hi[1]], [-20.0, 21.0]);
        assert_eq!([lo[2], hi[2]], [-20.0, 21.0]);
        let names: Vec<(String, String)> = dict_patches(&text);
        let expected = [
            "domainInlet",
            "domainOutlet",
            "domainYMin",
            "domainYMax",
            "domainZMin",
            "domainZMax",
        ];
        assert_eq!(
            names.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            expected
        );
        assert!(names.iter().all(|(_, t)| t == "patch"));
        assert_eq!(
            domain_patch_kind("domainInlet"),
            Some(DomainFaceKind::Inlet)
        );
        assert_eq!(
            domain_patch_kind("domainOutlet"),
            Some(DomainFaceKind::Outlet)
        );
        assert_eq!(domain_patch_kind("domainZMax"), Some(DomainFaceKind::Side));
    }

    /// GEO-12: a cylinder domain is five blocks along the flow with arc edges on its wall, a
    /// named inlet, outlet and far-field patch, the exact length and the stated radius.
    #[test]
    fn test_geo_12_cylinder_domain_has_inlet_outlet_farfield_length_and_radius() {
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            shape: geometry::domain::DomainShape::Cylinder,
        };
        let text = geo_12_block_mesh_dict(&domain, "cyl");
        let names = dict_patches(&text);
        assert_eq!(
            names.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            ["domainInlet", "domainOutlet", "domainFarfield"]
        );
        assert_eq!(text.matches("hex (").count(), 5);
        assert_eq!(text.matches("    arc ").count(), 8);
        let v = dict_vertices(&text);
        assert_eq!(v.len(), 16);
        // Length: -20 .. 42 along X.
        let xs: Vec<f64> = v.iter().map(|p| p[0]).collect();
        assert_eq!(xs.iter().cloned().fold(f64::INFINITY, f64::min), -20.0);
        assert_eq!(xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max), 42.0);
        // Radius: half-diagonal of the body's 1 x 1 section plus 20 upstream margin; the outer
        // ring's eight vertices all lie on that circle about the body's axis (0.5, 0.5).
        let radius = 0.5_f64.hypot(0.5) + 20.0;
        for p in v.iter().filter(|p| {
            let d = (p[1] - 0.5).hypot(p[2] - 0.5);
            d > radius * 0.9
        }) {
            assert!(
                ((p[1] - 0.5).hypot(p[2] - 0.5) - radius).abs() < 1e-3,
                "{p:?}"
            );
        }
        assert_eq!(
            v.iter()
                .filter(|p| (p[1] - 0.5).hypot(p[2] - 0.5) > radius * 0.9)
                .count(),
            8
        );
        // blockMesh's own cell count: five blocks of core x core x nx cells.
        assert!(block_mesh_cell_count(&text).unwrap() > 0);
    }

    /// GEO-12: a half-space domain is the box with its lower Y face on the body's lowest point,
    /// written as the `symmetryPlane` patch.
    #[test]
    fn test_geo_12_half_space_domain_has_a_symmetry_plane_face_at_the_body() {
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            shape: geometry::domain::DomainShape::HalfSpace,
        };
        let text = geo_12_block_mesh_dict(&domain, "half");
        let v = dict_vertices(&text);
        assert_eq!([v[0][1], v[6][1]], [0.0, 21.0]);
        assert_eq!([v[0][0], v[6][0]], [-20.0, 42.0]);
        let patches = dict_patches(&text);
        assert_eq!(patches.len(), 6);
        assert!(patches.contains(&(
            "domainSymmetryPlane".to_string(),
            "symmetryPlane".to_string()
        )));
        assert!(!patches.iter().any(|(n, _)| n == "domainYMin"));
        assert!(is_domain_patch("domainSymmetryPlane") && is_domain_patch("domainFarfield"));
        assert_eq!(
            domain_patch_kind("domainSymmetryPlane"),
            Some(DomainFaceKind::Symmetry)
        );
    }

    /// MSH-30: the blade preset's levels show in the generated snappyHexMeshDict, one `level`
    /// per blade surface.
    #[test]
    fn test_msh_30_dictionary_shows_the_preset_level_of_each_blade_surface() {
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-blade-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mesh, _) = wing_fuselage();
        let mut patches = PatchSet::default();
        patches.name_patch(&[0, 1], "blade1");
        patches.name_patch(&[2, 3], "blade1_tip");
        let mut settings = settings_for(&mesh, &patches);
        for l in &mut settings.surface_levels {
            if let Some((min, max)) = crate::blade_preset::levels_for(&l.patch) {
                l.min = min;
                l.max = max;
            }
        }
        write_case(
            &dir,
            &mesh,
            LengthUnit::Metre,
            &DomainBox {
                upstream_chords: 10.0,
                downstream_chords: 20.0,
                ..Default::default()
            },
            &[],
            &patches,
            [-5.0, 0.5, 0.0],
            &settings,
        )
        .expect("write_case");
        let dict = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        assert!(
            dict.contains("blade1\n                {\n                    level (4 5);"),
            "{dict}"
        );
        assert!(
            dict.contains("blade1_tip\n                {\n                    level (5 6);"),
            "{dict}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-28 / MSH-29: rotating AMI zones in the settings write the interface cylinders into
    /// `snappyHexMeshDict` (metres, with their zones), `system/createBafflesDict` and
    /// `constant/dynamicMeshDict`; a steady MRF zone alongside, or polyhedral conversion, is
    /// refused with the fix, and nothing is written.
    #[test]
    fn test_msh_28_write_case_writes_the_ami_files_in_metres() {
        use crate::ami::AmiZone;
        use crate::rotor_zone::{Rotation, RotorZone};
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-ami-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mesh = test_mesh();
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let patches = PatchSet::default();
        let mut settings = settings_for(&mesh, &patches);
        let zone = |name: &str, x: f64, rpm: f64| {
            AmiZone::new(RotorZone {
                name: name.into(),
                origin: [x, 0.0, 500.0],
                axis: [0.0, 0.0, 1.0],
                radius: 300.0,
                extent: 400.0,
                rotation: Rotation::Rpm(rpm),
                non_rotating_patches: Vec::new(),
            })
        };
        settings.ami_zones = vec![zone("left", -500.0, 60.0), zone("right", 500.0, -60.0)];
        let write = |settings: &MeshSettings| {
            write_case(
                &dir,
                &mesh,
                LengthUnit::Millimetre,
                &domain,
                &[],
                &patches,
                [-5.0, 0.5, 0.0],
                settings,
            )
        };
        write(&settings).expect("write_case");
        let snappy = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        assert!(
            snappy.contains("amiZone0\n    {\n        type searchableCylinder;"),
            "{snappy}"
        );
        assert!(
            snappy.contains("point1 (-0.5 0 0.3);") && snappy.contains("radius 0.3;"),
            "{snappy}"
        );
        assert!(
            snappy.contains("amiZone1\n    {\n        type searchableCylinder;"),
            "{snappy}"
        );
        assert!(
            snappy.contains(
                "        amiZone0\n        {\n            level (2 2);\n            faceZone left;"
            ),
            "{snappy}"
        );
        assert!(snappy.contains("cellZone right;"), "{snappy}");
        let baffles = std::fs::read_to_string(dir.join("system/createBafflesDict")).unwrap();
        assert!(baffles.contains("name            left_AMI1;") && baffles.contains("right_AMI2"));
        let motion = std::fs::read_to_string(dir.join("constant/dynamicMeshDict")).unwrap();
        assert!(motion.contains("origin  (0.5 0 0.5)"), "{motion}");
        assert!(motion.contains("omega   -6.283185307179585"), "{motion}");

        // Refused: MRF alongside, polyhedral, a repeated name — nothing new is written.
        let _ = std::fs::remove_dir_all(&dir);
        let mut both = settings.clone();
        both.rotor_zone = Some(RotorZone {
            name: "mrf".into(),
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 1.0,
            extent: 1.0,
            rotation: Rotation::Rpm(1.0),
            non_rotating_patches: Vec::new(),
        });
        assert!(write(&both)
            .unwrap_err()
            .to_string()
            .contains("Turn one of them off"));
        let mut poly = settings.clone();
        poly.polyhedral = true;
        assert!(write(&poly)
            .unwrap_err()
            .to_string()
            .contains("Turn polyhedral"));
        let mut twice = settings.clone();
        twice.ami_zones[1].zone.name = "left".into();
        assert!(write(&twice)
            .unwrap_err()
            .to_string()
            .contains("Give each zone its own name"));
        assert!(!dir.join("system/createBafflesDict").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-16: adaptive refinement in the settings writes `constant/dynamicMeshDict` with the
    /// controls; bad controls, or AMI zones alongside, are refused with the fix.
    #[test]
    fn test_msh_16_write_case_writes_the_adaptive_dictionary() {
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-adaptive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mesh = test_mesh();
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let patches = PatchSet::default();
        let mut settings = settings_for(&mesh, &patches);
        settings.adaptive = Some(crate::adaptive::AdaptiveRefinement {
            max_cells: 80_000,
            ..Default::default()
        });
        let write = |settings: &MeshSettings| {
            write_case(
                &dir,
                &mesh,
                LengthUnit::Metre,
                &domain,
                &[],
                &patches,
                [-5.0, 0.5, 0.0],
                settings,
            )
        };
        write(&settings).expect("write_case");
        let dict = std::fs::read_to_string(dir.join("constant/dynamicMeshDict")).unwrap();
        assert!(dict.contains("dynamicRefineFvMesh;"), "{dict}");
        assert!(dict.contains("maxCells        10000;"), "{dict}");
        let _ = std::fs::remove_dir_all(&dir);

        settings.adaptive.as_mut().unwrap().buffer_layers = 0;
        assert!(write(&settings)
            .unwrap_err()
            .to_string()
            .contains("buffer layers"));
        settings.adaptive.as_mut().unwrap().buffer_layers = 1;
        settings.ami_zones = vec![crate::ami::AmiZone::new(crate::rotor_zone::RotorZone {
            name: "rotor".into(),
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 1.0,
            extent: 1.0,
            rotation: crate::rotor_zone::Rotation::Rpm(1.0),
            non_rotating_patches: Vec::new(),
        })];
        assert!(write(&settings)
            .unwrap_err()
            .to_string()
            .contains("Turn one of them off"));
        assert!(!dir.join("constant/dynamicMeshDict").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-26 / MSH-27: a rotor zone in the settings writes `system/topoSetDict` and
    /// `constant/MRFProperties`, with the lengths converted from the project's unit (millimetres
    /// here) to metres.
    #[test]
    fn test_msh_26_write_case_writes_the_rotor_files_in_metres() {
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-rotor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mesh = test_mesh();
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let patches = PatchSet::default();
        let mut settings = settings_for(&mesh, &patches);
        settings.rotor_zone = Some(crate::rotor_zone::RotorZone {
            name: "rotor".into(),
            origin: [100.0, 0.0, 500.0],
            axis: [0.0, 0.0, 1.0],
            radius: 300.0,
            extent: 400.0,
            rotation: crate::rotor_zone::Rotation::Rpm(60.0),
            non_rotating_patches: Vec::new(),
        });
        write_case(
            &dir,
            &mesh,
            LengthUnit::Millimetre,
            &domain,
            &[],
            &patches,
            [-5.0, 0.5, 0.0],
            &settings,
        )
        .expect("write_case");
        let topo = std::fs::read_to_string(dir.join("system/topoSetDict")).unwrap();
        assert!(topo.contains("p1      (0.1 0 0.3);"), "{topo}");
        assert!(topo.contains("radius  0.3;"), "{topo}");
        let mrf = std::fs::read_to_string(dir.join("constant/MRFProperties")).unwrap();
        assert!(mrf.contains("origin      (0.1 0 0.5);"), "{mrf}");
        assert!(mrf.contains("omega       6.283185307179585;"), "{mrf}");
        // A bad zone is refused before anything is written.
        settings.rotor_zone.as_mut().unwrap().radius = 0.0;
        let err = write_case(
            &dir,
            &mesh,
            LengthUnit::Millimetre,
            &domain,
            &[],
            &patches,
            [-5.0, 0.5, 0.0],
            &settings,
        )
        .unwrap_err();
        assert!(err.to_string().contains("radius"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A patch name becomes a bareword in the generated `snappyHexMeshDict` with no quoting —
    /// a name carrying dict-breaking characters (here, one that would close the enclosing block
    /// early and open a new one) must be rejected before anything is written, not interpolated.
    #[test]
    fn test_write_case_rejects_the_domain_patch_name() {
        let dir = std::env::temp_dir().join(format!(
            "orion-case-writer-domain-name-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mesh = test_mesh();
        let domain = DomainBox {
            upstream_chords: 1.0,
            downstream_chords: 1.0,
            ..Default::default()
        };
        let mut patches = PatchSet::default();
        patches.name_patch(&[0], DOMAIN_FACES[0].name);
        let err = write_case(
            &dir,
            &mesh,
            LengthUnit::Metre,
            &domain,
            &[],
            &patches,
            [-5.0, 0.5, 0.0],
            &settings_for(&mesh, &patches),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("reserved for the outer boundary"),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_write_case_rejects_patch_name_with_dict_injection_characters() {
        let dir = std::env::temp_dir().join(format!(
            "orion-case-writer-injection-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        let mesh = test_mesh();
        let domain = DomainBox {
            upstream_chords: 1.0,
            downstream_chords: 1.0,
            ..Default::default()
        };
        let mut patches = PatchSet::default();
        patches.name_patch(&[0], "inlet } }; patch { type wall");

        let result = write_case(
            &dir,
            &mesh,
            LengthUnit::Metre,
            &domain,
            &[],
            &patches,
            [-5.0, 0.5, 0.0],
            &settings_for(&mesh, &PatchSet::default()),
        );
        assert!(result.is_err());
        assert!(!dir.join("system/snappyHexMeshDict").exists());
    }

    /// TOR-02-tJ0k0k0: the surface refinement levels and feature angle come from the settings a
    /// Suggested Fix changes.
    #[test]
    fn test_snappy_dict_reflects_mesh_settings() {
        let levels = [PatchLevels {
            patch: UNNAMED_REGION.to_string(),
            min: 0,
            max: 1,
            derived: false,
        }];
        let text = snappy_hex_mesh_dict_text(
            &[],
            &[],
            &[],
            &levels,
            &[],
            [0.0, 0.0, 0.0],
            &MeshSettings::default(),
            LengthUnit::Metre,
        );
        assert!(text.contains("            level (0 1);\n"));
        assert!(text.contains("                    level (0 1);\n"));
        assert!(text.contains("    nCellsBetweenLevels 3;\n"));
        assert!(text.contains("    resolveFeatureAngle 30;\n"));
    }

    /// MSH-34: the default tuning writes the values ORION always wrote; each Suggested Fix
    /// change reaches its `snappyHexMeshDict` entry.
    #[test]
    fn test_msh_34_snappy_dict_writes_tuning() {
        let levels = [PatchLevels {
            patch: UNNAMED_REGION.to_string(),
            min: 0,
            max: 1,
            derived: false,
        }];
        let text_for = |settings: &MeshSettings| {
            snappy_hex_mesh_dict_text(
                &[],
                &[],
                &[],
                &levels,
                &[],
                [0.0, 0.0, 0.0],
                settings,
                LengthUnit::Metre,
            )
        };
        let text = text_for(&MeshSettings::default());
        for line in [
            "    nSmoothPatch 3;\n",
            "    nSolveIter 30;\n",
            "    nRelaxIter 5;\n",
            "    nFeatureSnapIter 10;\n",
            "    featureAngle 60;\n",
            "    nRelaxIter 3;\n",
        ] {
            assert!(text.contains(line), "{line}");
        }
        assert!(!text.contains("nRelaxedIter"));
        assert!(!text.contains("relaxed\n"));
        let settings = MeshSettings {
            tuning: SnappyTuning {
                n_smooth_patch: 6,
                n_solve_iter: 60,
                n_relax_iter: 10,
                n_feature_snap_iter: 20,
                layer_feature_angle_deg: 130,
                layer_relax_iter: 5,
                relaxed_quality: true,
            },
            ..MeshSettings::default()
        };
        let text = text_for(&settings);
        for line in [
            "    nSmoothPatch 6;\n",
            "    nSolveIter 60;\n",
            "    nRelaxIter 10;\n",
            "    nFeatureSnapIter 20;\n",
            "    featureAngle 130;\n",
            "    nRelaxIter 5;\n",
            "    nRelaxedIter 0;\n",
            "    relaxed\n    {\n        minTwist 0.01;",
        ] {
            assert!(text.contains(line), "{line}");
        }
        // The gate's own limits are not relaxed.
        let relaxed = &text[text.find("    relaxed\n").unwrap()..];
        assert!(!relaxed[..relaxed.find('}').unwrap()].contains("maxNonOrtho"));
    }

    /// TOR-01-g7DEJr1 (GEO-08): each region's `patchInfo` type is the type the user gave its
    /// patch, and only walls get boundary layers.
    #[test]
    fn test_tor_01_g7dejr1_region_patch_types_follow_the_users_types() {
        let levels: Vec<PatchLevels> = ["wing", "inflow", "outflow", "mirror"]
            .iter()
            .map(|p| PatchLevels {
                patch: p.to_string(),
                min: 1,
                max: 2,
                derived: false,
            })
            .collect();
        let text = snappy_hex_mesh_dict_text(
            &[],
            &[],
            &[],
            &levels,
            &PatchKind::ALL,
            [0.0, 0.0, 0.0],
            &MeshSettings::default(),
            LengthUnit::Metre,
        );
        for (name, kind) in [
            ("wing", "wall"),
            ("inflow", "patch"),
            ("outflow", "patch"),
            ("mirror", "symmetry"),
        ] {
            let block = format!(
                "                {name}\n                {{\n                    level (1 2);\n                    patchInfo {{ type {kind}; }}"
            );
            assert!(text.contains(&block), "{name}: {text}");
        }
        let layers = &text[text.find("addLayersControls").unwrap()..];
        assert!(layers.contains("        wing\n"), "the wall gets layers");
        for name in ["inflow", "outflow", "mirror"] {
            assert!(
                !layers.contains(&format!("        {name}\n")),
                "{name}: no layers"
            );
        }
    }

    /// The value of the top-level-or-nested `key value;` line inside `block` of a dict text.
    fn entry<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
        text.lines()
            .filter_map(|l| {
                let l = l.trim();
                l.strip_prefix(key)
                    .filter(|rest| rest.starts_with(char::is_whitespace))
                    .map(|rest| rest.trim().trim_end_matches(';'))
            })
            .collect()
    }

    /// A box mesh whose first two faces are named `wing` and the next two `fuselage`.
    fn wing_fuselage() -> (TriangleMesh, PatchSet) {
        let mesh = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3], [0, 1, 5], [0, 5, 4], [3, 2, 1]],
        };
        let mut patches = PatchSet::default();
        patches.name_patch(&[0, 1], "wing");
        patches.name_patch(&[2, 3], "fuselage");
        (mesh, patches)
    }

    /// GEO-10: the case carries the geometry's feature edges at the user's angle as an
    /// `.eMesh` (points in metres) that snappyHexMeshDict's `features` names; a cube in
    /// millimetres gives exactly 12 edges at 30 degrees, and a bad angle writes nothing.
    #[test]
    fn test_geo_10_feature_edges_written_and_named_in_snappy_dict() {
        let cube = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [100.0, 0.0, 0.0],
                [100.0, 100.0, 0.0],
                [0.0, 100.0, 0.0],
                [0.0, 0.0, 100.0],
                [100.0, 0.0, 100.0],
                [100.0, 100.0, 100.0],
                [0.0, 100.0, 100.0],
            ],
            triangles: [
                [0, 3, 2, 1],
                [4, 5, 6, 7],
                [0, 1, 5, 4],
                [1, 2, 6, 5],
                [2, 3, 7, 6],
                [3, 0, 4, 7],
            ]
            .iter()
            .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
            .collect(),
        };
        let text = feature_edge_mesh_text(&cube, 30.0, LengthUnit::Millimetre);
        assert!(text.contains("class       featureEdgeMesh;"));
        assert!(text.contains("// points:\n8\n("), "{text}");
        assert!(text.contains("// edges:\n12\n("), "{text}");
        assert!(text.contains("(0.1 0 0)"), "points in metres: {text}");

        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-features-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mesh, patches) = wing_fuselage();
        let settings = MeshSettings {
            feature_angle_deg: Some(45.0),
            ..settings_for(&mesh, &patches)
        };
        let domain = DomainBox {
            upstream_chords: 5.0,
            downstream_chords: 10.0,
            ..Default::default()
        };
        let write = |settings: &MeshSettings| {
            write_case(
                &dir,
                &mesh,
                LengthUnit::Metre,
                &domain,
                &[],
                &patches,
                [-2.5, 0.25, 0.75],
                settings,
            )
        };
        write(&settings).unwrap();
        let emesh =
            std::fs::read_to_string(dir.join("constant/triSurface/geometry.eMesh")).unwrap();
        assert_eq!(
            emesh,
            feature_edge_mesh_text(&mesh, 45.0, LengthUnit::Metre)
        );
        let snappy = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        assert!(snappy.contains("file \"geometry.eMesh\";"), "{snappy}");
        let max_level = settings.surface_levels.iter().map(|l| l.max).max().unwrap();
        assert!(snappy.contains(&format!("level {max_level};")), "{snappy}");

        let _ = std::fs::remove_dir_all(&dir);
        let bad = MeshSettings {
            feature_angle_deg: Some(180.0),
            ..settings_for(&mesh, &patches)
        };
        let err = write(&bad).unwrap_err();
        assert!(err.to_string().contains("feature edge angle"), "{err}");
        assert!(!dir.join("system/snappyHexMeshDict").exists());
    }

    /// MSH-03: each snappyHexMesh stage the user turns off is written `false`; snapping or
    /// layers without castellation is refused with the fix named; older projects load all on.
    #[test]
    fn test_msh_03_each_stage_can_be_switched_off() {
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-stages-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mesh, patches) = wing_fuselage();
        let write = |settings: &MeshSettings| {
            write_case(
                &dir,
                &mesh,
                LengthUnit::Metre,
                &DomainBox {
                    upstream_chords: 5.0,
                    downstream_chords: 10.0,
                    ..Default::default()
                },
                &[],
                &patches,
                [-2.5, 0.25, 0.75],
                settings,
            )
        };
        for (castellated, snap, add_layers) in [
            (true, true, false),
            (true, false, true),
            (true, false, false),
            (false, false, false),
        ] {
            let settings = MeshSettings {
                stages: SnappyStages {
                    castellated,
                    snap,
                    add_layers,
                },
                ..settings_for(&mesh, &patches)
            };
            write(&settings).unwrap();
            let text = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
            assert_eq!(
                entry(&text, "castellatedMesh"),
                vec![castellated.to_string()]
            );
            assert_eq!(entry(&text, "snap"), vec![snap.to_string()]);
            assert_eq!(entry(&text, "addLayers"), vec![add_layers.to_string()]);
        }
        let bad = MeshSettings {
            stages: SnappyStages {
                castellated: false,
                snap: true,
                add_layers: false,
            },
            ..settings_for(&mesh, &patches)
        };
        let err = write(&bad).unwrap_err().to_string();
        assert!(err.contains("Castellated mesh"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HIGH (code review) / TOR-02-LHT4CV6 / TOR-02-u3UOhXx: the written `snappyHexMeshDict`
    /// switches every phase on, uses the validated material point as `locationInMesh` (same
    /// coordinates as the STL and blockMeshDict, `scale 1`), names each patch as a surface
    /// region with `patchInfo { type wall; }`, and requests the configured layers on each wall
    /// patch with the configured, validated layer settings.
    #[test]
    fn test_snappy_dict_has_switches_location_regions_and_layers_per_wall_patch() {
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-layers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mesh, patches) = wing_fuselage();
        let settings = MeshSettings {
            layers: LayerSettings {
                n_surface_layers: 4,
                expansion_ratio: 1.15,
                final_layer_thickness: 0.4,
                min_thickness: 0.05,
                first_layer_thickness_m: None,
            },
            ..settings_for(&mesh, &patches)
        };
        write_case(
            &dir,
            &mesh,
            LengthUnit::Metre,
            &DomainBox {
                upstream_chords: 5.0,
                downstream_chords: 10.0,
                ..Default::default()
            },
            &[],
            &patches,
            [-2.5, 0.25, 0.75],
            &settings,
        )
        .unwrap();
        let text = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();

        assert_eq!(entry(&text, "castellatedMesh"), vec!["true"]);
        assert_eq!(entry(&text, "snap"), vec!["true"]);
        assert_eq!(entry(&text, "addLayers"), vec!["true"]);
        assert_eq!(entry(&text, "locationInMesh"), vec!["(-2.5 0.25 0.75)"]);
        assert_eq!(entry(&text, "nSurfaceLayers"), vec!["4", "4", "4"]);
        assert_eq!(entry(&text, "expansionRatio"), vec!["1.15"]);
        assert_eq!(entry(&text, "finalLayerThickness"), vec!["0.4"]);
        assert_eq!(entry(&text, "minThickness"), vec!["0.05"]);
        assert_eq!(entry(&text, "relativeSizes"), vec!["true"]);
        for patch in ["wing", "fuselage", UNNAMED_REGION] {
            assert!(
                text.contains(&format!("            {patch} {{ name {patch}; }}\n")),
                "{patch} region"
            );
        }
        let layers_block = &text[text.find("    layers\n").unwrap()..];
        let layers_block = &layers_block[..layers_block.find("\n    }\n").unwrap()];
        for patch in ["wing", "fuselage", UNNAMED_REGION] {
            assert!(
                layers_block.contains(&format!(
                    "        {patch}\n        {{\n            nSurfaceLayers 4;"
                )),
                "{patch} layers"
            );
        }
        // The STL carries one solid per patch region.
        let stl = std::fs::read_to_string(dir.join("constant/triSurface/geometry.stl")).unwrap();
        let solids: Vec<&str> = stl
            .lines()
            .filter_map(|l| l.strip_prefix("solid "))
            .collect();
        assert_eq!(solids, vec!["wing", "fuselage", UNNAMED_REGION]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-13: a first-layer thickness from the y-plus calculator switches the layers to
    /// absolute sizes — `relativeSizes false`, `firstLayerThickness` in metres with the
    /// expansion ratio, and `minThickness` of one first layer; no relative final thickness.
    #[test]
    fn test_msh_13_yplus_first_layer_is_written_as_absolute_layer_sizes() {
        let layers = LayerSettings {
            first_layer_thickness_m: Some(2.5e-5),
            ..Default::default()
        };
        assert_eq!(layers.validate(), Ok(()));
        let text = layer_thickness_entries(&layers);
        assert_eq!(
            text,
            "    expansionRatio 1.2;\n    firstLayerThickness 2.5e-5;\n    minThickness 2.5e-5;\n"
        );
        assert!(!text.contains("finalLayerThickness"));
        for bad in [0.0, -1.0, f64::NAN, 2.0] {
            let layers = LayerSettings {
                first_layer_thickness_m: Some(bad),
                ..Default::default()
            };
            assert!(layers
                .validate()
                .unwrap_err()
                .contains("first layer thickness"));
        }
        // Unset: the relative entries, exactly as before.
        assert_eq!(
            layer_thickness_entries(&LayerSettings::default()),
            "    expansionRatio 1.2;\n    finalLayerThickness 0.3;\n    minThickness 0.1;\n"
        );
    }

    /// No silent defaults: invalid layer settings or a non-finite material point are refused
    /// with the problem named, and nothing is written.
    #[test]
    fn test_write_case_rejects_invalid_layer_settings_and_material_point() {
        let (mesh, patches) = wing_fuselage();
        let domain = DomainBox {
            upstream_chords: 1.0,
            downstream_chords: 1.0,
            ..Default::default()
        };
        for (layers, point) in [
            (
                LayerSettings {
                    n_surface_layers: 0,
                    ..Default::default()
                },
                [-1.0, 0.0, 0.0],
            ),
            (
                LayerSettings {
                    min_thickness: 0.9,
                    ..Default::default()
                },
                [-1.0, 0.0, 0.0],
            ),
            (LayerSettings::default(), [f32::NAN, 0.0, 0.0]),
        ] {
            let dir = std::env::temp_dir().join(format!(
                "orion-case-writer-invalid-{}-{}",
                std::process::id(),
                layers.n_surface_layers
            ));
            let _ = std::fs::remove_dir_all(&dir);
            let settings = MeshSettings {
                layers,
                ..settings_for(&mesh, &patches)
            };
            let err = write_case(
                &dir,
                &mesh,
                LengthUnit::Metre,
                &domain,
                &[],
                &patches,
                point,
                &settings,
            )
            .expect_err("must be refused");
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
            assert!(!dir.join("system/snappyHexMeshDict").exists());
        }
    }

    /// Issue #83 review (no silent fallback): an S-01 box with a half-size of 0, a negative
    /// value, infinity, or NaN, or a domain chord value that is not greater than 0, is refused
    /// with the problem and its place named, and nothing is written.
    #[test]
    fn test_issue_83_write_case_refuses_invalid_box_or_domain() {
        let (mesh, patches) = wing_fuselage();
        let good_domain = DomainBox {
            upstream_chords: 1.0,
            downstream_chords: 1.0,
            ..Default::default()
        };
        let good_box = RefinementBox {
            center: [0.0, 0.0, 0.0],
            half_extents: [1.0, 1.0, 1.0],
        };
        let mut cases: Vec<(DomainBox, RefinementBox, &str)> = Vec::new();
        for bad in [0.0f32, -1.0, f32::INFINITY, f32::NAN] {
            let mut b = good_box;
            b.half_extents[2] = bad;
            cases.push((
                good_domain,
                b,
                "Box 1 half-size Z must be a number greater than 0. Enter a positive size. \
                 (Domain & Refinement, Geometry Workspace)",
            ));
        }
        for bad in [-1.0f64, f64::NAN] {
            cases.push((
                DomainBox {
                    upstream_chords: 1.0,
                    downstream_chords: bad, ..Default::default()
                },
                good_box,
                "Downstream (chords) must be a number of 0 or more. Enter 0 or a positive number of \
                 chords. (Domain & Refinement, Geometry Workspace)",
            ));
        }
        for (i, (domain, b, message)) in cases.into_iter().enumerate() {
            let dir = std::env::temp_dir().join(format!(
                "orion-case-writer-issue-83-{}-{i}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            let err = write_case(
                &dir,
                &mesh,
                LengthUnit::Metre,
                &domain,
                &[b],
                &patches,
                [-1.0, 0.0, 0.0],
                &settings_for(&mesh, &patches),
            )
            .expect_err("must be refused");
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
            assert_eq!(err.to_string(), message);
            assert!(!dir.join("system/snappyHexMeshDict").exists());
        }
    }

    #[test]
    fn test_is_valid_openfoam_word() {
        assert!(is_valid_openfoam_word("inlet"));
        assert!(is_valid_openfoam_word("_inlet_1"));
        assert!(!is_valid_openfoam_word("1inlet"));
        assert!(!is_valid_openfoam_word("inlet;patch"));
        assert!(!is_valid_openfoam_word("inlet}"));
        assert!(!is_valid_openfoam_word(""));
    }

    /// GEO-08 / MSH-06: the domain box's six faces are six patches, one face each, every one
    /// a distinct, valid name that is not a geometry patch name, with faces pointing outward.
    #[test]
    fn test_domain_box_faces_are_six_separate_patches() {
        let text = block_mesh_dict_text([0.0; 3], [1.0, 2.0, 3.0], [1, 1, 1], LengthUnit::Metre);
        for face in DOMAIN_FACES {
            let [a, b, c, d] = face.quad;
            let entry = format!(
                "    {}\n    {{\n        type patch;\n        faces\n        (\n            ({a} {b} {c} {d})\n        );",
                face.name
            );
            assert!(text.contains(&entry), "{}: {text}", face.name);
            assert!(is_domain_patch(face.name));
        }
        assert_eq!(text.matches("type patch;").count(), 6);
        assert!(!is_domain_patch("domain"));
        // Outward normals: (b - a) x (c - b) points away from the box centre.
        let v = |i: u8| -> [f64; 3] {
            let i = i as usize;
            [
                [0, 1, 1, 0, 0, 1, 1, 0][i] as f64,
                [0, 0, 1, 1, 0, 0, 1, 1][i] as f64,
                [0, 0, 0, 0, 1, 1, 1, 1][i] as f64,
            ]
        };
        for face in DOMAIN_FACES {
            let [a, b, c, _] = face.quad.map(v);
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
            let n = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let out = [a[0] - 0.5, a[1] - 0.5, a[2] - 0.5];
            let dot: f64 = (0..3).map(|k| n[k] * out[k]).sum();
            assert!(dot > 0.0, "{} points inward", face.name);
        }
    }

    /// TOR-07-NFsnsuB: a √2 refinement of the fixed 20³ background block gives 28³ (20·√2 =
    /// 28.28 → 28), and a second √2 step (factor 2) gives 40³; nothing else in the dict changes.
    #[test]
    fn test_tor_07_nfsnsub_rescale_block_mesh_cells_by_root2_and_2() {
        let original = block_mesh_dict_text(
            [-1.0, -1.0, -1.0],
            [3.0, 2.0, 2.0],
            [20, 20, 20],
            LengthUnit::Metre,
        );
        assert!(original.contains("(20 20 20)"));

        let r1 = rescale_block_mesh_cells(&original, std::f64::consts::SQRT_2).unwrap();
        assert!(r1.contains("hex (0 1 2 3 4 5 6 7) (28 28 28)"), "{r1}");
        let r2 = rescale_block_mesh_cells(&original, 2.0).unwrap();
        assert!(r2.contains("hex (0 1 2 3 4 5 6 7) (40 40 40)"), "{r2}");
        assert_eq!(
            r1.replace("(28 28 28)", "(20 20 20)"),
            original,
            "only the cell counts change"
        );
    }

    /// Issue #41: `rescale_block_mesh_cells` is now a wrapper; its output is unchanged —
    /// byte for byte what the pre-#41 implementation wrote (every count scaled, rounded, at
    /// least 1) and what the new function writes with no axis kept.
    #[test]
    fn test_issue_41_rescale_block_mesh_cells_output_unchanged() {
        let dict = "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (18 30 1) simpleGrading (1 1 1)\n    \
                    hex (1 8 9 2 5 10 11 6) (180 30 1) simpleGrading (1 1 1)\n);\n";
        let want_root2 =
            "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (25 42 1) simpleGrading (1 1 1)\n    \
                          hex (1 8 9 2 5 10 11 6) (255 42 1) simpleGrading (1 1 1)\n);\n";
        let want_two = "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (36 60 2) simpleGrading (1 1 1)\n    \
                        hex (1 8 9 2 5 10 11 6) (360 60 2) simpleGrading (1 1 1)\n);\n";
        assert_eq!(
            rescale_block_mesh_cells(dict, std::f64::consts::SQRT_2).unwrap(),
            want_root2
        );
        assert_eq!(rescale_block_mesh_cells(dict, 2.0).unwrap(), want_two);
        for factor in [std::f64::consts::SQRT_2, 2.0, 4.0, 1e-6] {
            assert_eq!(
                rescale_block_mesh_cells(dict, factor).unwrap(),
                rescale_block_mesh_cells_except(dict, factor, None).unwrap()
            );
        }
    }

    /// Issue #41: a 2D case's one-cell axis (here x3, in every block) stays at 1 while the two
    /// in-plane axes are refined; any other kept axis is left as it is too, and an axis index
    /// above 2 is an error.
    #[test]
    fn test_issue_41_kept_axis_stays_one_cell_thick() {
        let dict = "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (18 30 1) simpleGrading (1 1 1)\n    \
                    hex (1 8 9 2 5 10 11 6) (180 30 1) simpleGrading (1 1 1)\n);\n";
        let r2 = rescale_block_mesh_cells_except(dict, 2.0, Some(2)).unwrap();
        assert!(
            r2.contains("(36 60 1)") && r2.contains("(360 60 1)"),
            "{r2}"
        );
        let r4 = rescale_block_mesh_cells_except(dict, 4.0, Some(2)).unwrap();
        assert!(
            r4.contains("(72 120 1)") && r4.contains("(720 120 1)"),
            "{r4}"
        );
        let kept_x = rescale_block_mesh_cells_except(dict, 2.0, Some(0)).unwrap();
        assert!(kept_x.contains("(18 60 2)"), "{kept_x}");
        assert!(rescale_block_mesh_cells_except(dict, 2.0, Some(3)).is_err());
    }

    #[test]
    fn test_rescale_block_mesh_cells_without_hex_block_is_an_error() {
        assert!(rescale_block_mesh_cells("blocks\n(\n);\n", 2.0).is_err());
        assert!(rescale_block_mesh_cells("hex (0 1 2 3 4 5 6 7) (a b c)", 2.0).is_err());
        assert!(rescale_block_mesh_cells("hex (0 1 2 3 4 5 6 7) (2 2 2)", 0.0).is_err());
    }

    /// TOR-02-yyvFKQN / TOR-02-beIdTso (issue #54): snappyHexMesh and checkMesh construct an
    /// `fvMesh`, which reads `system/fvSchemes` and `system/fvSolution`. Without them, real
    /// OpenFOAM v2406 aborts snappyHexMesh with `cannot find file ".../system/fvSchemes"`
    /// (seen on the real WSL2 backend; the stub backend cannot catch it).
    #[test]
    fn test_tor_02_yyvfkqn_write_case_writes_fv_schemes_and_fv_solution() {
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-fv-dicts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_case(
            &dir,
            &test_mesh(),
            LengthUnit::Metre,
            &DomainBox {
                upstream_chords: 10.0,
                downstream_chords: 20.0,
                ..Default::default()
            },
            &[],
            &PatchSet::default(),
            [-5.0, 0.5, 0.0],
            &settings_for(&test_mesh(), &PatchSet::default()),
        )
        .expect("write_case");

        let schemes =
            std::fs::read_to_string(dir.join("system/fvSchemes")).expect("system/fvSchemes");
        assert!(schemes.contains("object      fvSchemes;"));
        for entry in [
            "ddtSchemes",
            "gradSchemes",
            "divSchemes",
            "laplacianSchemes",
            "interpolationSchemes",
            "snGradSchemes",
            "wallDist",
        ] {
            assert!(schemes.contains(entry), "fvSchemes is missing {entry}");
        }
        let solution =
            std::fs::read_to_string(dir.join("system/fvSolution")).expect("system/fvSolution");
        assert!(solution.contains("object      fvSolution;"));
        assert!(solution.contains("solvers"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The wing box reference case (docs/requirements/fixtures/wing-box.md): a closed box from
    /// (0,0,0) to (1000,100,200) mm, every face named `wing`, in a domain of 10 chords upstream
    /// and 20 downstream.
    fn wing_box() -> (TriangleMesh, PatchSet, DomainBox) {
        let (mesh, mut patches) = box_geometry([1000.0, 100.0, 200.0]);
        patches.patches[0].name = "wing".to_string();
        (
            mesh,
            patches,
            DomainBox {
                upstream_chords: 10.0,
                downstream_chords: 20.0,
                ..Default::default()
            },
        )
    }

    fn wing_settings(base: f64, min: u32, max: u32) -> MeshSettings {
        MeshSettings {
            base_cell_size: Some(base),
            surface_levels: vec![PatchLevels {
                patch: "wing".to_string(),
                min,
                max,
                derived: false,
            }],
            ..MeshSettings::default()
        }
    }

    fn write_wing_case(label: &str, settings: &MeshSettings) -> (std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!(
            "orion-case-writer-wing-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let (mesh, patches, domain) = wing_box();
        write_case(
            &dir,
            &mesh,
            LengthUnit::Millimetre,
            &domain,
            &[],
            &patches,
            [-5000.0, 50.0, 100.0],
            settings,
        )
        .expect("write_case");
        let snappy = std::fs::read_to_string(dir.join("system/snappyHexMeshDict"))
            .unwrap()
            .replace('\r', "");
        (dir, snappy)
    }

    /// TOR-02-92ZLqEt: the wing box domain (31000 × 20100 × 20200 mm) at a 250 mm base cell size
    /// gives ceil(L / 250) = 124 × 81 × 81 cells, an achieved size of 250.000 / 248.148 /
    /// 249.383 mm, no edge longer than 250 mm, and that count in the written blockMeshDict.
    #[test]
    fn test_tor_02_92zlqet_wing_box_base_250mm_gives_124_81_81_cells() {
        let (mesh, _, domain) = wing_box();
        let (min, max) = domain_bounds(&mesh, &domain);
        assert_eq!(min, [-10000.0, -10000.0, -10000.0]);
        assert_eq!(max, [21000.0, 10100.0, 10200.0]);
        let (counts, sizes) = background_cells(min, max, 250.0).unwrap();
        assert_eq!(counts, [124, 81, 81]);
        for (got, want) in sizes.iter().zip([250.000, 248.148, 249.383]) {
            assert!((got - want).abs() < 1e-3, "{got} vs {want}");
            assert!(*got <= 250.0);
        }
        let (dir, _) = write_wing_case("92zl", &wing_settings(250.0, 5, 5));
        let block = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(block.contains("(124 81 81)"), "{block}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-YcWdTQp: a zero or non-finite base cell size is refused with the field's text.
    #[test]
    fn test_tor_02_ycwdtqp_background_cells_refuses_bad_base() {
        for base in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                background_cells([0.0; 3], [1.0; 3], base),
                Err("Base cell size must be greater than 0. Enter a positive size.".to_string())
            );
        }
        assert!(background_cells([0.0; 3], [1.0e9; 3], 1.0).is_err());
    }

    /// TOR-02-lPT1Yub: `wing` at Min and Max level 5 is written as its own region level.
    /// MSH-09: each surface gets its own minimum and maximum level.
    #[test]
    fn test_tor_02_lpt1yub_region_levels_written_per_patch() {
        let (dir, snappy) = write_wing_case("lpt1", &wing_settings(250.0, 5, 5));
        assert!(snappy
            .contains("                wing\n                {\n                    level (5 5);"));
        // The graded near-surface shell that keeps a thin body from being lost between cell
        // centres: one parent-cell size (in metres) per level, finest first.
        assert!(
            snappy.contains(
                "        geometryShape\n        {\n            mode distance;\n            levels ((0.015625 5) (0.03125 4) (0.0625 3) (0.125 2) (0.25 1));\n        }"
            ),
            "{snappy}"
        );
        let _ = std::fs::remove_dir_all(&dir);
        // With every surface at level 0 there is nothing to grade: no shell.
        let (dir, snappy) = write_wing_case("lpt1-l0", &wing_settings(250.0, 0, 0));
        assert!(!snappy.contains("mode distance;"), "{snappy}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-UBV5rQX: shells of 100 mm / ratio 5 / 3 shells on the wing box (Max level 5) are
    /// written, with the automatic near-surface refinement, as one `mode distance` entry for the
    /// geometry holding (0.1 4) (0.5 3) (2.5 2) in metres; and with shells off the entry is the
    /// automatic one, unchanged.
    #[test]
    fn test_tor_02_ubv5rqx_shells_are_one_merged_distance_entry() {
        let mut settings = wing_settings(250.0, 5, 5);
        settings.shells = Some(crate::refinement_shells::ShellSettings {
            inner_distance: 100.0,
            growth_ratio: 5.0,
            count: 3,
        });
        let (dir, snappy) = write_wing_case("ubv5", &settings);
        let regions = snappy.split("refinementRegions").nth(1).unwrap();
        assert_eq!(regions.matches("mode distance;").count(), 1, "{regions}");
        assert_eq!(regions.matches("geometryShape").count(), 1, "{regions}");
        assert!(
            regions.contains("levels ((0.015625 5) (0.1 4) (0.5 3) (2.5 2));"),
            "{regions}"
        );
        let _ = std::fs::remove_dir_all(&dir);

        // Invalid shells are refused by validate (and so by write_case).
        settings.shells = Some(crate::refinement_shells::ShellSettings {
            inner_distance: 100.0,
            growth_ratio: 1.0,
            count: 3,
        });
        assert!(settings.validate().unwrap_err().contains("Growth ratio"));
        settings.shells = Some(crate::refinement_shells::ShellSettings {
            inner_distance: 100.0,
            growth_ratio: 5.0,
            count: 5,
        });
        settings.surface_levels[0].max = 4;
        settings.surface_levels[0].min = 4;
        assert!(settings.validate().unwrap_err().contains("Shell count 5"));
    }

    /// Epic hjPfSiw review (TOR-02-EOJS2ka): the cell-limit refusal is in `write_case`, so a
    /// headless or scripted route that skips the Mesh Workspace is refused too, with nothing
    /// written.
    #[test]
    fn test_tor_02_eojs2ka_write_case_refuses_shells_over_the_cell_limit() {
        let mut settings = wing_settings(250.0, 5, 5);
        settings.shells = Some(crate::refinement_shells::ShellSettings {
            inner_distance: 3000.0,
            growth_ratio: 2.0,
            count: 5,
        });
        let (mesh, patches, domain) = wing_box();
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-eojs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let err = write_case(
            &dir,
            &mesh,
            LengthUnit::Millimetre,
            &domain,
            &[],
            &patches,
            [-5000.0, 50.0, 100.0],
            &settings,
        )
        .unwrap_err();
        let text = err.to_string();
        assert!(
            text.starts_with("Cannot mesh: the refinement shells would make about "),
            "{text}"
        );
        assert!(text.contains("limit of 50000000 cells"), "{text}");
        assert!(!dir.join("system").exists(), "nothing written");

        // Shells with no base cell size are an error, never a skipped check.
        settings.base_cell_size = None;
        assert!(check_shell_cell_limit(&mesh, &domain, &settings).is_err());
        // Shells off, or within the limit, pass.
        settings.base_cell_size = Some(250.0);
        settings.shells = None;
        assert!(check_shell_cell_limit(&mesh, &domain, &settings).is_ok());
        settings.shells = Some(crate::refinement_shells::ShellSettings {
            inner_distance: 100.0,
            growth_ratio: 5.0,
            count: 3,
        });
        assert!(check_shell_cell_limit(&mesh, &domain, &settings).is_ok());
    }

    /// Issue #55 — no silent defaults: a surface region with no levels is refused.
    #[test]
    fn test_write_case_refuses_region_without_levels() {
        let (mesh, patches, domain) = wing_box();
        let settings = MeshSettings {
            base_cell_size: Some(250.0),
            ..MeshSettings::default()
        };
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-nolevels-{}", std::process::id()));
        let err = write_case(
            &dir,
            &mesh,
            LengthUnit::Millimetre,
            &domain,
            &[],
            &patches,
            [-5000.0, 50.0, 100.0],
            &settings,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("no refinement levels for surface 'wing'"));
        assert!(!dir.join("system/snappyHexMeshDict").exists());
    }

    /// TOR-02-MJCfHfs: the four fixture zones are written as searchable shapes in metres, each
    /// with its own `mode inside` level, under generated keys; the closed surface's STL is
    /// re-written as `zone3.stl` in metres.
    /// MSH-10: box, sphere, cylinder and closed-surface zones, each with its own level.
    #[test]
    fn test_tor_02_mjcfhfs_zone_dict_text_per_shape() {
        let stl_dir =
            std::env::temp_dir().join(format!("orion-case-writer-zone-stl-{}", std::process::id()));
        std::fs::create_dir_all(&stl_dir).unwrap();
        let (cube, _) = box_geometry([2000.0, 2000.0, 2000.0]);
        let mut cube = cube;
        for v in &mut cube.vertices {
            *v = [v[0] + 13000.0, v[1] - 1000.0, v[2] - 1000.0];
        }
        let stl = stl_dir.join("user cube (1).stl");
        geometry::stl::write(&cube, &stl).unwrap();

        let mut settings = wing_settings(250.0, 0, 0);
        settings.zones = vec![
            RefinementZone {
                shape: ZoneShape::Box {
                    min: [3000.0, -1000.0, -1000.0],
                    max: [5000.0, 1000.0, 1000.0],
                },
                level: 2,
            },
            RefinementZone {
                shape: ZoneShape::Sphere {
                    centre: [-3000.0, 0.0, 0.0],
                    radius: 1000.0,
                },
                level: 3,
            },
            RefinementZone {
                shape: ZoneShape::Cylinder {
                    point1: [8000.0, 0.0, 0.0],
                    point2: [10000.0, 0.0, 0.0],
                    radius: 800.0,
                },
                level: 2,
            },
            RefinementZone {
                shape: ZoneShape::ClosedSurface { source: stl },
                level: 1,
            },
        ];
        let (dir, snappy) = write_wing_case("zones", &settings);
        for expected in [
            "    zone0\n    {\n        type searchableBox;\n        min (3 -1 -1);\n        max (5 1 1);\n    }",
            "    zone1\n    {\n        type searchableSphere;\n        centre (-3 0 0);\n        radius 1;\n    }",
            "    zone2\n    {\n        type searchableCylinder;\n        point1 (8 0 0);\n        point2 (10 0 0);\n        radius 0.8;\n    }",
            "    zone3.stl\n    {\n        type triSurfaceMesh;\n        name zone3;\n    }",
        ] {
            assert!(snappy.contains(expected), "missing {expected}\n{snappy}");
        }
        for (key, level) in [("zone0", 2), ("zone1", 3), ("zone2", 2), ("zone3", 1)] {
            assert!(
                snappy.contains(&format!(
                    "        {key}\n        {{\n            mode inside;\n            levels ((1e15 {level}));"
                )),
                "{key}"
            );
        }
        assert!(snappy.contains("    nCellsBetweenLevels 3;\n"));
        // Security: the user's file name never reaches the case.
        assert!(!snappy.contains("user cube"));
        let zone_stl = std::fs::read_to_string(dir.join("constant/triSurface/zone3.stl")).unwrap();
        assert!(zone_stl.contains("vertex 15 1 1"), "{zone_stl}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&stl_dir);
    }

    /// TOR-02-5mrbAla: an S-01 refinement box is written at its edited level (3), or at the
    /// shown default 2 when the user has not edited it.
    #[test]
    fn test_tor_02_5mrbala_geometry_box_level_written() {
        let (mesh, patches, domain) = wing_box();
        let boxes = [RefinementBox::around_mesh(&mesh)];
        for (levels, expected) in [(vec![], 2), (vec![Some(3)], 3)] {
            let dir = std::env::temp_dir().join(format!(
                "orion-case-writer-gbox-{expected}-{}",
                std::process::id()
            ));
            let settings = MeshSettings {
                geometry_box_levels: levels,
                ..wing_settings(250.0, 0, 0)
            };
            write_case(
                &dir,
                &mesh,
                LengthUnit::Millimetre,
                &domain,
                &boxes,
                &patches,
                [-5000.0, 50.0, 100.0],
                &settings,
            )
            .unwrap();
            let snappy = std::fs::read_to_string(dir.join("system/snappyHexMeshDict"))
                .unwrap()
                .replace('\r', "");
            assert!(snappy.contains(&format!(
                "        geometryBox0\n        {{\n            mode inside;\n            levels ((1e15 {expected}));"
            )));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// TOR-02-vxorSeC: an unmeshable zone stops `write_case` before anything is written.
    #[test]
    fn test_tor_02_vxorsec_write_case_refuses_bad_zone() {
        let (mesh, patches, domain) = wing_box();
        let mut settings = wing_settings(250.0, 0, 0);
        settings.zones = vec![RefinementZone {
            shape: ZoneShape::Box {
                min: [30000.0, 0.0, 0.0],
                max: [31000.0, 100.0, 100.0],
            },
            level: 2,
        }];
        let dir =
            std::env::temp_dir().join(format!("orion-case-writer-badzone-{}", std::process::id()));
        let err = write_case(
            &dir,
            &mesh,
            LengthUnit::Millimetre,
            &domain,
            &[],
            &patches,
            [-5000.0, 50.0, 100.0],
            &settings,
        )
        .unwrap_err();
        assert!(err.to_string().contains("lies outside the domain"));
        assert!(!dir.join("system/snappyHexMeshDict").exists());
    }

    /// TOR-02-nR3Jm1M: with the upstream distance at 0 chords, faces of `wing` lie on the domain
    /// boundary; the fixture domain encloses it strictly.
    #[test]
    fn test_tor_02_nr3jm1m_patch_outside_domain() {
        let (mesh, patches, domain) = wing_box();
        assert_eq!(patch_outside_domain(&mesh, &patches, &domain), None);
        let flush = DomainBox {
            upstream_chords: 0.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        assert_eq!(
            patch_outside_domain(&mesh, &patches, &flush).as_deref(),
            Some("wing")
        );
        assert_eq!(
            patch_outside_domain_problem("wing"),
            "Cannot mesh: patch 'wing' lies on or outside the domain boundary, so the mesh would \
             not contain it. Set the upstream and downstream distances above 0 on the Geometry \
             Workspace so the domain encloses 'wing'."
        );
    }
}
