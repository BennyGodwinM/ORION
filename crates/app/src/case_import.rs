//! PRJ-06: imports an existing OpenFOAM case folder as an ORION project.
//!
//! The case folder is copied verbatim into the new project's case folder (decomposed
//! `processor<N>` folders and symbolic links are left out), so it runs as it did. What ORION
//! understands of it is also read into the project: the surfaces in `constant/triSurface` or
//! `constant/geometry` become the geometry, `constant/polyMesh` is the mesh (with its patches),
//! and the solver, turbulence model, fluid, inflow, run controls, schemes and patch roles go
//! into Case Setup. The report says which parts were recognised and what was kept as it is.

use crate::project::{self, Units};
use crate::project_state::ProjectState;
use case_writer::preflight::{mesh_patches, CaseDict, MeshPatch};
use case_writer::wizard_state::{
    PatchAssignment, PatchRole, SolverFamily, TurbulenceModel, WizardState,
};
use geometry::mesh::TriangleMesh;
use geometry::patch::{Patch, PatchKind, PatchSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The menu item and command-palette entry.
pub const IMPORT_CASE_LABEL: &str = "Import OpenFOAM Case…";

/// One of the three parts PRJ-06 counts: geometry, mesh, settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub found: bool,
    pub detail: String,
}

/// What an import did.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportReport {
    pub project_name: String,
    pub project_file: PathBuf,
    pub geometry: Part,
    pub mesh: Part,
    pub settings: Part,
    /// What was kept as it is, left out, or still needs the user.
    pub notes: Vec<String>,
}

impl ImportReport {
    /// How many of geometry, mesh and settings were recognised (PRJ-06.1).
    pub fn recognised(&self) -> usize {
        [&self.geometry, &self.mesh, &self.settings]
            .iter()
            .filter(|p| p.found)
            .count()
    }

    /// The report as shown in the window and printed by `orion import-case`.
    pub fn lines(&self) -> Vec<String> {
        let part = |name: &str, p: &Part| {
            let status = if p.found { "found" } else { "not found" };
            format!("{name}: {status}. {}", p.detail)
        };
        let mut lines = vec![
            format!("Recognised {} of 3 parts.", self.recognised()),
            part("Geometry", &self.geometry),
            part("Mesh", &self.mesh),
            part("Settings", &self.settings),
        ];
        lines.extend(self.notes.iter().cloned());
        lines
    }
}

/// A project name made from the case folder's name (characters a project name cannot hold
/// become `_`).
pub fn default_name(source: &Path) -> String {
    let stem = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').to_string();
    if cleaned.is_empty() {
        "Imported case".to_string()
    } else {
        cleaned
    }
}

/// `default_name`, with `-2`, `-3`, … while a project or case folder of that name is in `parent`.
pub fn free_name(parent: &Path, wanted: &str) -> String {
    let taken = |name: &str| {
        project_store::project_file::project_exists(parent, name)
            || project::case_dir(parent, name).exists()
            || !project::leftover_files(parent, name).is_empty()
    };
    let mut name = wanted.to_string();
    let mut n = 2;
    while taken(&name) {
        name = format!("{wanted}-{n}");
        n += 1;
    }
    name
}

/// Imports the case folder `source` as project `name` in the folder `parent`. `base` is the
/// state of a new project. Nothing outside `parent` is written, and `source` is only read.
/// An error names the problem and the next action.
pub fn import_case(
    source: &Path,
    parent: &Path,
    name: &str,
    base: ProjectState,
) -> Result<ImportReport, String> {
    if !source.join("system/controlDict").is_file() {
        return Err(
            "This folder is not an OpenFOAM case: it has no system/controlDict. Choose \
                    the case folder that holds the system and constant folders."
                .to_string(),
        );
    }
    if let Some(problem) = project::name_problem(name) {
        return Err(problem);
    }
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if real(parent).starts_with(real(source)) {
        return Err(
            "The project cannot be put inside the case folder it imports. Choose a folder \
             outside the case."
                .to_string(),
        );
    }
    let case_dir = project::case_dir(parent, name);
    if case_dir.exists() {
        return Err(format!(
            "A case folder for '{name}' is already there. Choose another name or folder."
        ));
    }
    let project_file = project::create(parent, name, Units::Meters).map_err(|e| {
        format!("The project could not be created ({e}). Choose another name or folder.")
    })?;
    let result = fill_project(source, &case_dir, &project_file, name, base);
    if result.is_err() {
        // Both were made by this call: a failed import leaves nothing behind.
        let _ = std::fs::remove_dir_all(&case_dir);
        let _ = std::fs::remove_file(&project_file);
    }
    result
}

fn fill_project(
    source: &Path,
    case_dir: &Path,
    project_file: &Path,
    name: &str,
    mut state: ProjectState,
) -> Result<ImportReport, String> {
    let mut notes = Vec::new();
    let skipped = copy_case(source, case_dir).map_err(|e| {
        format!("The case could not be copied ({e}). Check the disk space and that both folders can be used.")
    })?;
    if skipped.processors > 0 {
        notes.push(format!(
            "Left out {} processor folder(s) of a parallel run. If they hold a newer mesh, run \
             reconstructParMesh -constant in the case and import it again.",
            skipped.processors
        ));
    }
    if skipped.links > 0 {
        notes.push(format!(
            "Left out {} symbolic link(s): replace them with the files they point to if the case \
             needs them.",
            skipped.links
        ));
    }
    if !case_dir.join("0").is_dir() && case_dir.join("0.orig").is_dir() {
        copy_case(&case_dir.join("0.orig"), &case_dir.join("0"))
            .map_err(|e| format!("0.orig could not be copied to 0 ({e}). Check the disk space."))?;
        notes.push("Copied 0.orig to 0, the start fields the solver reads.".to_string());
    }

    let geometry = read_geometry(case_dir, &mut state, &mut notes);
    let (mesh, patches) = read_mesh(case_dir, &mut notes);
    let settings = read_settings(case_dir, &patches, &mut state.case_setup.wizard, &mut notes);

    state.project = Some(project::Project {
        name: name.to_string(),
        units: Units::Meters,
    });
    state.history_files = None;
    // The case already holds its files: Run is open, and Undo does not write them again.
    state.case_setup.solved = true;
    state.case_setup.written_stamp = Some(crate::case_files::setup_stamp(case_dir));
    state.validate().map_err(|e| {
        format!("The case was read but could not be kept in a project ({e}). Report this problem.")
    })?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    project_store::autosave::save_stamped(project_file, &state, now).map_err(|e| {
        format!("The project could not be saved ({e}). Check the folder is writable.")
    })?;

    Ok(ImportReport {
        project_name: name.to_string(),
        project_file: project_file.to_path_buf(),
        geometry,
        mesh,
        settings,
        notes,
    })
}

#[derive(Default)]
struct Skipped {
    processors: usize,
    links: usize,
}

fn copy_case(source: &Path, dest: &Path) -> std::io::Result<Skipped> {
    fn walk(from: &Path, to: &Path, top: bool, skipped: &mut Skipped) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name();
            if top && kind.is_dir() && name.to_string_lossy().starts_with("processor") {
                skipped.processors += 1;
            } else if kind.is_symlink() {
                skipped.links += 1;
            } else if kind.is_dir() {
                walk(&entry.path(), &to.join(&name), false, skipped)?;
            } else if kind.is_file() {
                std::fs::copy(entry.path(), to.join(&name))?;
            }
        }
        Ok(())
    }
    let mut skipped = Skipped::default();
    walk(source, dest, true, &mut skipped)?;
    Ok(skipped)
}

/// The most bytes a surface file may expand to.
const MAX_SURFACE_BYTES: u64 = 1 << 30;

fn surface_kind(file_name: &str) -> Option<(&str, &str)> {
    let lower = file_name.to_ascii_lowercase();
    let cut = if lower.ends_with(".gz") {
        file_name.len() - 3
    } else {
        file_name.len()
    };
    let (stem, extension) = file_name[..cut].rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "stl" | "stlb" => Some((stem, "stl")),
        "obj" => Some((stem, "obj")),
        _ => None,
    }
}

fn read_surface(path: &Path, format: &str) -> Result<TriangleMesh, String> {
    let mut bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut plain = Vec::new();
        flate2::read::MultiGzDecoder::new(bytes.as_slice())
            .take(MAX_SURFACE_BYTES)
            .read_to_end(&mut plain)
            .map_err(|e| e.to_string())?;
        bytes = plain;
    }
    if format == "obj" {
        geometry::obj::parse_bytes(&bytes).map_err(|e| e.to_string())
    } else {
        geometry::stl::parse_bytes(&bytes).map_err(|e| e.to_string())
    }
}

fn patch_name(stem: &str, taken: &[Patch]) -> String {
    let mut name: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if name.chars().next().is_none_or(|c| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    let mut unique = name.clone();
    let mut n = 2;
    while taken.iter().any(|p| p.name == unique) {
        unique = format!("{name}_{n}");
        n += 1;
    }
    unique
}

fn read_geometry(case_dir: &Path, state: &mut ProjectState, notes: &mut Vec<String>) -> Part {
    let mut files = Vec::new();
    for folder in ["constant/triSurface", "constant/geometry"] {
        let Ok(entries) = std::fs::read_dir(case_dir.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if surface_kind(&name).is_some() && entry.path().is_file() {
                files.push((name, entry.path()));
            }
        }
    }
    files.sort();
    let mut all = TriangleMesh {
        vertices: Vec::new(),
        triangles: Vec::new(),
    };
    let mut patches: Vec<Patch> = Vec::new();
    let mut read = Vec::new();
    for (file, path) in &files {
        let Some((stem, format)) = surface_kind(file) else {
            continue;
        };
        match read_surface(path, format) {
            Ok(mesh) => {
                let first_vertex = all.vertices.len() as u32;
                let first_face = all.triangles.len() as u32;
                all.vertices.extend_from_slice(&mesh.vertices);
                all.triangles
                    .extend(mesh.triangles.iter().map(|t| t.map(|i| i + first_vertex)));
                patches.push(Patch {
                    name: patch_name(stem, &patches),
                    face_indices: (first_face..all.triangles.len() as u32).collect(),
                    kind: PatchKind::default(),
                });
                read.push(file.clone());
            }
            Err(e) => notes.push(format!(
                "The surface {file} could not be read ({e}); it is kept in the case as it is."
            )),
        }
    }
    if all.triangles.is_empty() {
        let snappy = case_dir.join("system/snappyHexMeshDict").is_file();
        return Part {
            found: false,
            detail: if snappy {
                "No STL or OBJ surface is in constant/triSurface or constant/geometry. Copy the \
                 surfaces that system/snappyHexMeshDict names into the case (an Allrun script \
                 often does this) and import it again."
                    .to_string()
            } else {
                "The case has no STL or OBJ surface; its shape is in the mesh or blockMeshDict."
                    .to_string()
            },
        };
    }
    let detail = format!(
        "{} surface(s) with {} triangles: {}.",
        read.len(),
        all.triangles.len(),
        read.join(", ")
    );
    state.geometry.watertight_loop_count =
        geometry::watertight::watertight_report(&all).open_edge_loops;
    state.geometry.imported_file_name = Some(read.join(", "));
    state.geometry.imported_mesh = Some(Arc::new(all));
    state.geometry.patches = PatchSet { patches };
    Part {
        found: true,
        detail,
    }
}

fn read_mesh(case_dir: &Path, notes: &mut Vec<String>) -> (Part, Vec<MeshPatch>) {
    let poly = case_dir.join("constant/polyMesh");
    let has = |file: &str| poly.join(file).is_file() || poly.join(format!("{file}.gz")).is_file();
    let complete = ["points", "faces", "owner", "neighbour", "boundary"]
        .iter()
        .all(|f| has(f));
    let dictionaries: Vec<&str> = ["system/blockMeshDict", "system/snappyHexMeshDict"]
        .into_iter()
        .filter(|f| case_dir.join(f).is_file())
        .collect();
    let patches = std::fs::read_to_string(poly.join("boundary"))
        .map(|t| mesh_patches(&t))
        .unwrap_or_default();
    if !dictionaries.is_empty() {
        notes.push(format!(
            "Kept as it is: {}. Mesh on the Mesh tab writes ORION's own mesh dictionaries over \
             them.",
            dictionaries.join(", ")
        ));
    }
    if !complete {
        let detail = if dictionaries.is_empty() {
            "The case has no constant/polyMesh and no mesh dictionary. Make the mesh and import \
             the case again."
                .to_string()
        } else {
            format!(
                "The case has no constant/polyMesh yet; its mesh settings ({}) are kept. Make the \
                 mesh (for example with the case's Allrun script) and import it again.",
                dictionaries.join(", ")
            )
        };
        return (
            Part {
                found: false,
                detail,
            },
            Vec::new(),
        );
    }
    let cells = meshing::poly_topology::PolyTopology::load(case_dir)
        .map(|t| format!("{} cells, ", t.n_cells()))
        .unwrap_or_default();
    notes.push(
        "The mesh has not been checked yet: click Check mesh only on the Mesh tab to open Case \
         Setup."
            .to_string(),
    );
    (
        Part {
            found: true,
            detail: format!(
                "constant/polyMesh with {cells}{} boundary patches.",
                patches.len()
            ),
        },
        patches,
    )
}

fn number(text: Option<String>) -> Option<f64> {
    text.and_then(|t| t.parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

/// A uniform `internalField` as numbers (one for a scalar, three for a vector).
fn uniform(dict: &CaseDict, path: &[&str]) -> Option<Vec<f64>> {
    let words = dict.words(path)?;
    let (first, rest) = words.split_first()?;
    if first != "uniform" {
        return None;
    }
    rest.iter().map(|w| w.parse().ok()).collect()
}

/// A value rounded to 6 significant figures, as text.
fn short(value: f64) -> String {
    format!("{value:.5e}")
        .parse::<f64>()
        .unwrap_or(value)
        .to_string()
}

fn family_of(
    application: &str,
    module: Option<&str>,
    les: bool,
    laminar: bool,
    steady: bool,
) -> Option<SolverFamily> {
    use SolverFamily::*;
    let application = match (application, module) {
        ("foamRun", Some("incompressibleFluid")) if steady => "simpleFoam",
        ("foamRun", Some("incompressibleFluid")) if laminar => "icoFoam",
        ("foamRun", Some("incompressibleFluid")) => "pimpleFoam",
        ("foamRun", Some("fluid")) if steady => "rhoSimpleFoam",
        ("foamRun", Some("fluid")) => "rhoPimpleFoam",
        ("foamRun", Some("shockFluid")) => "rhoCentralFoam",
        ("foamRun", Some("incompressibleVoF")) => "interFoam",
        ("foamRun", Some("multicomponentFluid")) => "reactingFoam",
        (other, _) => other,
    };
    match application {
        "simpleFoam" if !laminar => Some(SteadyIncompressibleRans),
        "pimpleFoam" if les => Some(TransientIncompressibleLes),
        "pimpleFoam" if !laminar => Some(TransientIncompressibleRans),
        "icoFoam" => Some(TransientIncompressibleLaminar),
        "rhoSimpleFoam" if !laminar => Some(SteadyCompressibleRans),
        "rhoPimpleFoam" if !laminar => Some(TransientCompressibleRans),
        "rhoCentralFoam" => Some(TransientDensityBasedLaminar),
        "buoyantPimpleFoam" => Some(TransientBuoyantRans),
        "interFoam" => Some(TransientVofLaminar),
        "reactingFoam" => Some(TransientReactingLaminar),
        _ => None,
    }
}

/// The role a patch's velocity condition states, or `None` when it states none of Case Setup's.
fn role_of(patch: &MeshPatch, kind: &str, value: &[String]) -> Option<PatchRole> {
    let wall = patch.patch_type == "wall";
    let moving = value
        .iter()
        .filter_map(|w| w.parse::<f64>().ok())
        .any(|v| v != 0.0);
    match kind {
        "noSlip" if wall => Some(PatchRole::Wall),
        "fixedValue" | "movingWallVelocity" | "rotatingWallVelocity" if wall => {
            Some(PatchRole::Wall)
        }
        "fixedValue" if moving => Some(PatchRole::Inlet),
        "inletOutlet" | "zeroGradient" | "pressureInletOutletVelocity" if !wall => {
            Some(PatchRole::Outlet)
        }
        "freestreamVelocity" | "freestream" if !wall => Some(PatchRole::Freestream),
        _ => None,
    }
}

fn read_settings(
    case_dir: &Path,
    patches: &[MeshPatch],
    wizard: &mut WizardState,
    notes: &mut Vec<String>,
) -> Part {
    let read = |relative: &str| CaseDict::read(case_dir, relative);
    let Some(control) = read("system/controlDict") else {
        return Part {
            found: false,
            detail: "system/controlDict could not be read; it must be plain text. Fix it and \
                     import the case again."
                .to_string(),
        };
    };
    let application = control.text(&["application"]).unwrap_or_default();
    let module = control.text(&["solver"]);
    let turbulence =
        read("constant/turbulenceProperties").or_else(|| read("constant/momentumTransport"));
    let simulation = turbulence
        .as_ref()
        .and_then(|d| d.text(&["simulationType"]))
        .unwrap_or_default();
    let model = turbulence.as_ref().and_then(|d| {
        d.text(&["RAS", "RASModel"])
            .or_else(|| d.text(&["RAS", "model"]))
    });
    let schemes = read("system/fvSchemes");
    let steady = schemes
        .as_ref()
        .and_then(|d| d.text(&["ddtSchemes", "default"]))
        .is_some_and(|s| s == "steadyState");

    let mut found = vec![format!(
        "solver {}",
        module.as_deref().unwrap_or(application.as_str())
    )];
    let family = family_of(
        &application,
        module.as_deref(),
        simulation == "LES",
        simulation == "laminar",
        steady,
    );
    match family {
        Some(family) => {
            wizard.solver_family = Some(family);
            wizard.physics = Some(family.physics_answers());
        }
        None => notes.push(format!(
            "Case Setup has no solver family for '{}'; the case runs as it is, and Solve on Case \
             Setup would change its solver.",
            module.as_deref().unwrap_or(application.as_str())
        )),
    }
    if let Some(model) = &model {
        match TurbulenceModel::from_name(model) {
            Some(known) => {
                wizard.schemes.turbulence_model = known;
                found.push(format!("turbulence model {model}"));
            }
            None => notes.push(format!(
                "Case Setup does not have the turbulence model {model}; the case keeps it."
            )),
        }
    }

    let nu = read("constant/transportProperties")
        .or_else(|| read("constant/physicalProperties"))
        .and_then(|d| d.words(&["nu"]))
        // The value is last: `nu 1.5e-05;` or `nu nu [0 2 -1 0 0 0 0] 1.5e-05;`.
        .and_then(|w| number(w.last().cloned()));
    if let Some(nu) = nu {
        wizard.kinematic_viscosity_text = nu.to_string();
        found.push(format!("viscosity {nu} m²/s"));
    }

    let velocity = read("0/U");
    let mut speed = None;
    if let Some(u) = velocity
        .as_ref()
        .and_then(|d| uniform(d, &["internalField"]))
    {
        if let [x, y, z] = u[..] {
            let magnitude = (x * x + y * y + z * z).sqrt();
            if magnitude > 0.0 {
                speed = Some(magnitude);
                wizard.inlet_velocity_text = short(magnitude);
                found.push(format!("inflow {} m/s", short(magnitude)));
                if x > 0.0 {
                    wizard.controls.angle_of_attack_text = short(z.atan2(x).to_degrees() + 0.0);
                    wizard.controls.sideslip_text =
                        short((y / magnitude).asin().to_degrees() + 0.0);
                } else {
                    notes.push(
                        "The flow does not go towards +x; set the flow angles in Case Setup."
                            .to_string(),
                    );
                }
            }
        }
    }
    let scalar = |field: &str| {
        read(&format!("0/{field}"))
            .and_then(|d| uniform(&d, &["internalField"]))
            .and_then(|v| v.first().copied())
            .filter(|v| *v > 0.0)
    };
    if let (Some(k), Some(speed)) = (scalar("k"), speed) {
        wizard.turbulence_intensity_text = short((2.0 * k / 3.0).sqrt() / speed * 100.0);
        const C_MU: f64 = 0.09;
        let length = scalar("omega")
            .map(|omega| k.sqrt() / (C_MU.powf(0.25) * omega))
            .or_else(|| scalar("epsilon").map(|eps| C_MU.powf(0.75) * k.powf(1.5) / eps));
        if let Some(length) = length {
            wizard.turbulence_length_scale_text = short(length);
        }
    }

    let transient = family.is_some_and(SolverFamily::is_transient);
    let entry = |key: &str| number(control.text(&[key])).map(|v| v.to_string());
    if let Some(end) = entry("endTime") {
        found.push(format!("end time {end}"));
        if transient {
            wizard.controls.end_time_text = end;
        } else {
            wizard.controls.iterations_text = end;
        }
    }
    if transient {
        if let Some(step) = entry("deltaT") {
            wizard.controls.time_step_text = step;
        }
        if let Some(interval) = entry("writeInterval") {
            wizard.controls.write_interval_text = interval;
        }
        if let Some(co) = entry("maxCo") {
            wizard.controls.max_courant_text = co;
        }
        wizard.controls.adjust_time_step =
            control.text(&["adjustTimeStep"]).as_deref() == Some("yes");
    }

    if let Some(schemes) = &schemes {
        let pairs = [
            (["divSchemes", "div(phi,U)"], &mut wizard.schemes.div_scheme),
            (["gradSchemes", "default"], &mut wizard.schemes.grad_scheme),
            (
                ["laplacianSchemes", "default"],
                &mut wizard.schemes.laplacian_scheme,
            ),
        ];
        for (path, target) in pairs {
            if let Some(value) = schemes.text(&path) {
                *target = value;
            }
        }
    }
    if let Some(solution) = read("system/fvSolution") {
        let c = &mut wizard.controls;
        c.simplec = matches!(
            solution.text(&["SIMPLE", "consistent"]).as_deref(),
            Some("yes" | "true" | "on")
        );
        for (path, target) in [
            (["SIMPLE", "residualControl", "p"], &mut c.residual_p_text),
            (["SIMPLE", "residualControl", "U"], &mut c.residual_u_text),
            (
                ["relaxationFactors", "fields", "p"],
                &mut c.relaxation_p_text,
            ),
            (
                ["relaxationFactors", "equations", "U"],
                &mut c.relaxation_u_text,
            ),
        ] {
            if let Some(value) = number(solution.text(&path)) {
                *target = value.to_string();
            }
        }
    }

    let mut unassigned = Vec::new();
    wizard.patch_roles = patches
        .iter()
        .filter(|p| !p.patch_type.starts_with("processor"))
        // A project holds only names of letters, digits and underscores; the mesh and the
        // fields keep the others.
        .filter(|p| case_writer::is_valid_openfoam_word(&p.name))
        .map(|p| {
            let condition = velocity.as_ref().and_then(|d| d.boundary_condition(p));
            let row = PatchAssignment {
                patch_name: p.name.clone(),
                mesh_patch_type: Some(p.patch_type.clone()),
                role: condition
                    .as_ref()
                    .and_then(|(kind, value)| role_of(p, kind, value)),
                velocity_condition: None,
                pressure_condition: None,
            };
            if row.role.is_none() && row.constraint_type().is_none() {
                unassigned.push(p.name.clone());
            }
            row
        })
        .collect();
    let unnamed = patches
        .iter()
        .filter(|p| !case_writer::is_valid_openfoam_word(&p.name))
        .count();
    if unnamed > 0 {
        notes.push(format!(
            "{unnamed} patch name(s) hold characters such as - : or %. The case keeps them, but \
             Case Setup cannot set their roles."
        ));
    }
    if !patches.is_empty() {
        found.push(format!(
            "roles for {} of {} patches",
            wizard
                .patch_roles
                .iter()
                .filter(|r| r.role.is_some())
                .count(),
            patches.len()
        ));
    }
    if !unassigned.is_empty() {
        notes.push(format!(
            "No Case Setup role fits these patches, which keep their conditions: {}.",
            unassigned.join(", ")
        ));
    }

    // The case's own files stay what Solve writes, until the user reverts one.
    let mut kept = Vec::new();
    for relative in crate::case_files::SETUP_FILES {
        if relative == "system/controlDict" {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(case_dir.join(relative)) else {
            continue;
        };
        if case_writer::dict_syntax::check(&text).is_ok() {
            wizard.raw_overrides.insert(relative.to_string(), text);
            kept.push(relative);
        }
    }
    if !kept.is_empty() {
        notes.push(format!(
            "Kept as they are: {}. Solve on Case Setup writes these files, not ones made from the \
             Case Setup values; to use the values, choose Revert to generated for a file under \
             Generated files.",
            kept.join(", ")
        ));
    }
    notes.push(
        "Run solves the case as imported. Its function objects and other dictionaries are kept."
            .to_string(),
    );
    wizard.reference_lengths_in_project_unit = true;
    Part {
        found: true,
        detail: format!("Read {}.", found.join(", ")),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small case of real OpenFOAM v2406 files: the motorBike tutorial's settings and
    /// `0.orig` (with its `#include`s and `motorBikeGroup`), a mesh made by `blockMesh` and a
    /// surface written by `surfaceMeshExtract`, gzip-compressed as the tutorial's is.
    pub(crate) fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import_case")
    }

    fn scratch(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-prj06-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn import(source: &Path, parent: &Path) -> (ImportReport, ProjectState) {
        let report = import_case(source, parent, "Bike", ProjectState::default()).unwrap();
        let (state, _) =
            project_store::autosave::load_stamped::<ProjectState>(&report.project_file).unwrap();
        (report, state)
    }

    #[test]
    fn test_prj_06_geometry_mesh_and_settings_are_found() {
        let dir = scratch("found");
        let (report, state) = import(&fixture(), &dir);
        assert_eq!(report.recognised(), 3, "{:#?}", report.lines());
        assert_eq!(state.geometry.imported_mesh.unwrap().triangles.len(), 8);
        assert_eq!(state.geometry.patches.patches[0].name, "bike");
        let wizard = state.case_setup.wizard;
        assert_eq!(
            wizard.solver_family,
            Some(SolverFamily::SteadyIncompressibleRans)
        );
        assert_eq!(wizard.schemes.turbulence_model, TurbulenceModel::KOmegaSst);
        assert_eq!(wizard.kinematic_viscosity_text, "0.000015");
        assert_eq!(wizard.inlet_velocity_text, "20");
        assert_eq!(wizard.controls.iterations_text, "500");
        let role = |name: &str| {
            wizard
                .patch_roles
                .iter()
                .find(|r| r.patch_name == name)
                .unwrap()
                .role
        };
        assert_eq!(role("inlet"), Some(PatchRole::Inlet));
        assert_eq!(role("outlet"), Some(PatchRole::Outlet));
        assert_eq!(role("lowerWall"), Some(PatchRole::Wall));
        // Covered by the group entry `motorBikeGroup`.
        assert_eq!(role("motorBike_a"), Some(PatchRole::Wall));
        // Slip is not one of Case Setup's roles.
        assert_eq!(role("upperWall"), None);
        assert!(state.case_setup.solved);

        // The case is copied verbatim, with the start fields made from 0.orig.
        let case = dir.join("Bike.case");
        for file in ["system/controlDict", "0.orig/U", "constant/polyMesh/faces"] {
            assert_eq!(
                std::fs::read(case.join(file)).unwrap(),
                std::fs::read(fixture().join(file)).unwrap(),
                "{file}"
            );
        }
        assert!(case.join("0/include/fixedInlet").is_file());
        assert_eq!(
            wizard.raw_overrides["0/U"],
            std::fs::read_to_string(case.join("0/U")).unwrap()
        );
        // The pre-run check follows the fields' #include files.
        assert_eq!(case_writer::preflight::check_case(&case), Vec::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_prj_06_a_case_without_surfaces_or_mesh_says_what_to_do() {
        let dir = scratch("parts");
        let source = dir.join("source");
        std::fs::create_dir_all(source.join("processor0")).unwrap();
        for file in ["system/controlDict", "system/blockMeshDict"] {
            std::fs::create_dir_all(source.join(file).parent().unwrap()).unwrap();
            std::fs::copy(fixture().join(file), source.join(file)).unwrap();
        }
        let (report, state) = import(&source, &dir);
        assert_eq!(report.recognised(), 1, "{:#?}", report.lines());
        assert!(report.settings.found);
        assert!(report.mesh.detail.contains("system/blockMeshDict"));
        assert!(report
            .lines()
            .iter()
            .any(|l| l.contains("processor folder")));
        assert!(!dir.join("Bike.case/processor0").exists());
        assert!(state.geometry.imported_mesh.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_prj_06_refusals_name_the_next_action_and_leave_nothing_behind() {
        let dir = scratch("refused");
        let refused = |source: &Path, parent: &Path| {
            import_case(source, parent, "Bike", ProjectState::default()).unwrap_err()
        };
        assert!(refused(&dir, &dir).contains("Choose the case folder"));
        assert!(refused(&fixture(), &fixture().join("constant")).contains("outside the case"));
        std::fs::create_dir_all(dir.join("Bike.case")).unwrap();
        assert!(refused(&fixture(), &dir).contains("Choose another name"));
        assert!(!dir.join("Bike.orion.json").exists());
        assert_eq!(free_name(&dir, "Bike"), "Bike-2");
        assert_eq!(default_name(Path::new("/a/b/motor:Bike.")), "motor_Bike");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PRJ-06: a mesh patch name a project cannot hold (the motorBike tutorial has them) does
    /// not stop the import.
    #[test]
    fn test_prj_06_patch_names_with_punctuation_are_kept_in_the_case() {
        let dir = scratch("names");
        let source = dir.join("source");
        copy_case(&fixture(), &source).unwrap();
        {
            let path = source.join("constant/polyMesh/boundary");
            let text = std::fs::read_to_string(&path).unwrap();
            std::fs::write(&path, text.replace("motorBike_a", "motorBike_a:001%1")).unwrap();
        }
        let (report, state) = import(&source, &dir);
        assert_eq!(report.recognised(), 3);
        assert!(report.lines().iter().any(|l| l.contains("1 patch name(s)")));
        assert_eq!(state.case_setup.wizard.patch_roles.len(), 5);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
