//! Derived quantities Post-Processing can display on top of the raw `U`/`p` fields:
//! Mach number, total pressure, vorticity, Q-criterion, wall shear stress, and y+.
//! TOR-05-qfryvEN, PST-06.
//!
//! **Gradient approximation (Key Decision):** vorticity and Q-criterion need the velocity
//! gradient tensor. Rather than a flux-based Green-Gauss reconstruction (which needs a face
//! value at every face, including boundary faces with no stored boundary-condition type here),
//! each gradient component is a directional divided difference along the dominant axis of each
//! `cell_neighbours` link: a central difference when both a "+axis" and "-axis" neighbour exist,
//! and a one-sided difference when only one does. A one-sided divided difference of a truly
//! affine (linear) field is exact regardless of step size — unlike a flux-balance
//! reconstruction, it needs no boundary face value at all — so this is exact for the
//! locally-affine reference fields this epic's TOR is verified against, and a reasonable
//! approximation for the smoothly-varying fields real post-processing displays, on the
//! structured/near-structured hex meshes this MVP's `snappyHexMesh` produces.
//!
//! **No silent zero gradients:** an axis along which the mesh has no neighbour link anywhere
//! (`resolved_axes` — a one-cell-thick 2D/1D case, whose `empty` direction OpenFOAM itself
//! never differentiates) has a zero gradient by definition. A cell with no neighbour along an
//! axis the mesh *does* resolve, or an out-of-range index, is a `GradientError` — never a
//! guessed zero.
//!
//! **Computed off the UI thread:** `compute_derived_fields` evaluates the wall fields once per
//! load on the background case loader's thread (`case_loader::load_case`); each cell field
//! (`CellField`) is computed by `compute_cell_field` on a background thread the first time the
//! user selects it (PST-16: 8 bytes a cell each, so none is held until asked for). The screen
//! only ever displays stored values (UX Baseline "Responsiveness budget": UI frame time under
//! 50 ms).

use crate::field_reader::{FieldData, FieldValue, ResultFields};
use crate::poly_mesh::{PolyMesh, WallFace};
use crate::PostProcessingError;
use std::sync::atomic::{AtomicBool, Ordering};

/// The unit label `field_reader::unit_label` gives kinematic pressure (`[0 2 -2 0 0 0 0]`).
pub const KINEMATIC_PRESSURE_UNIT: &str = "m²/s²";

/// TOR-05-qfryvEN: total (kinematic) pressure — static kinematic pressure plus dynamic head.
pub fn total_pressure(p: f64, u: [f64; 3]) -> f64 {
    p + 0.5 * (u[0] * u[0] + u[1] * u[1] + u[2] * u[2])
}

/// Why a gradient could not be formed at a cell — reported, never replaced by zero.
#[derive(Clone, Debug, PartialEq)]
pub enum GradientError {
    /// The cell index has no centre or no value.
    CellOutOfRange { cell: usize },
    /// A recorded neighbour of `cell` has no centre or no value.
    NeighbourOutOfRange { cell: usize, neighbour: usize },
    /// The mesh resolves `axis`, but `cell` has no neighbour along it.
    NoNeighbourAlongAxis { cell: usize, axis: usize },
}

impl std::fmt::Display for GradientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GradientError::CellOutOfRange { cell } => {
                write!(
                    f,
                    "cell {cell} has no centre or value in the loaded mesh/fields"
                )
            }
            GradientError::NeighbourOutOfRange { cell, neighbour } => write!(
                f,
                "cell {cell} lists neighbour {neighbour}, which is not in the loaded mesh/fields"
            ),
            GradientError::NoNeighbourAlongAxis { cell, axis } => write!(
                f,
                "cell {cell} has no neighbour along {} although the mesh is resolved along it",
                ["x", "y", "z"][*axis]
            ),
        }
    }
}

fn dominant_axis(d: [f64; 3]) -> Option<usize> {
    (0..3).max_by(|&a, &b| d[a].abs().total_cmp(&d[b].abs()))
}

/// Which axes the mesh resolves: `true` when at least one neighbour link anywhere in the mesh
/// is dominant along that axis. An unresolved axis is a one-cell-thick (2D/1D) direction.
pub fn resolved_axes(poly_mesh: &PolyMesh) -> [bool; 3] {
    let mut resolved = [false; 3];
    for (cell, neighbours) in poly_mesh.cell_neighbours.iter().enumerate() {
        let Some(c) = poly_mesh.cell_centers.get(cell) else {
            continue;
        };
        for &n in neighbours {
            let Some(nc) = poly_mesh.cell_centers.get(n as usize) else {
                continue;
            };
            if let Some(axis) = dominant_axis([nc[0] - c[0], nc[1] - c[1], nc[2] - c[2]]) {
                resolved[axis] = true;
            }
        }
    }
    resolved
}

/// The divided-difference gradient at `cell` of the field `value_of` (cell index → value),
/// using only `cell_neighbours` connectivity — see this module's Key Decision. `value_of`
/// reads straight from the caller's storage, so no per-cell copy of the field is made.
fn gradient_with(
    cell: usize,
    poly_mesh: &PolyMesh,
    resolved: [bool; 3],
    value_of: impl Fn(usize) -> Option<f64>,
) -> Result<[f64; 3], GradientError> {
    let center = *poly_mesh
        .cell_centers
        .get(cell)
        .ok_or(GradientError::CellOutOfRange { cell })?;
    let value = value_of(cell).ok_or(GradientError::CellOutOfRange { cell })?;
    let neighbours = poly_mesh
        .cell_neighbours
        .get(cell)
        .ok_or(GradientError::CellOutOfRange { cell })?;
    let mut pos: [Option<(f64, f64)>; 3] = [None; 3];
    let mut neg: [Option<(f64, f64)>; 3] = [None; 3];
    for &n in neighbours {
        let n = n as usize;
        let (Some(&neighbour_center), Some(neighbour_value)) =
            (poly_mesh.cell_centers.get(n), value_of(n))
        else {
            return Err(GradientError::NeighbourOutOfRange { cell, neighbour: n });
        };
        let d = [
            neighbour_center[0] - center[0],
            neighbour_center[1] - center[1],
            neighbour_center[2] - center[2],
        ];
        let Some(axis) = dominant_axis(d) else {
            continue;
        };
        if d[axis] > 0.0 {
            pos[axis] = Some((d[axis], neighbour_value));
        } else if d[axis] < 0.0 {
            neg[axis] = Some((d[axis], neighbour_value));
        }
    }
    let mut grad = [0.0_f64; 3];
    for (axis, slot) in grad.iter_mut().enumerate() {
        *slot = match (pos[axis], neg[axis]) {
            (Some((dp, vp)), Some((dn, vn))) => (vp - vn) / (dp - dn),
            (Some((dp, vp)), None) => (vp - value) / dp,
            (None, Some((dn, vn))) => (vn - value) / dn,
            (None, None) if !resolved[axis] => 0.0,
            (None, None) => return Err(GradientError::NoNeighbourAlongAxis { cell, axis }),
        };
    }
    Ok(grad)
}

/// The divided-difference gradient of one scalar field at `cell` (see `gradient_with`).
pub fn scalar_gradient(
    cell: usize,
    poly_mesh: &PolyMesh,
    resolved: [bool; 3],
    values: &[f64],
) -> Result<[f64; 3], GradientError> {
    gradient_with(cell, poly_mesh, resolved, |i| values.get(i).copied())
}

fn reconstruct_with(
    point: [f64; 3],
    cell: usize,
    poly_mesh: &PolyMesh,
    resolved: [bool; 3],
    value_of: impl Fn(usize) -> Option<f64>,
) -> Result<f64, GradientError> {
    let centre = *poly_mesh
        .cell_centers
        .get(cell)
        .ok_or(GradientError::CellOutOfRange { cell })?;
    let value = value_of(cell).ok_or(GradientError::CellOutOfRange { cell })?;
    let grad = gradient_with(cell, poly_mesh, resolved, value_of)?;
    Ok(value
        + grad[0] * (point[0] - centre[0])
        + grad[1] * (point[1] - centre[1])
        + grad[2] * (point[2] - centre[2]))
}

/// TOR-05-z7SkUGs: a scalar field's value at an arbitrary `point`, reconstructed linearly from
/// `cell` (the caller passes the cell whose centre is nearest the point — on the hex meshes
/// this MVP produces, the cell containing it): `phi(x) = phi_c + grad(phi)_c . (x - x_c)`,
/// with this module's divided-difference gradient. Exact for an affine field, and the standard
/// second-order cell-centred reconstruction otherwise.
pub fn reconstruct_scalar_at(
    point: [f64; 3],
    cell: usize,
    poly_mesh: &PolyMesh,
    resolved: [bool; 3],
    values: &[f64],
) -> Result<f64, GradientError> {
    reconstruct_with(point, cell, poly_mesh, resolved, |i| values.get(i).copied())
}

/// `reconstruct_scalar_at`, component by component, for a vector field (read in place).
pub fn reconstruct_vector_at(
    point: [f64; 3],
    cell: usize,
    poly_mesh: &PolyMesh,
    resolved: [bool; 3],
    values: &[[f64; 3]],
) -> Result<[f64; 3], GradientError> {
    let mut out = [0.0; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = reconstruct_with(point, cell, poly_mesh, resolved, |c| {
            values.get(c).map(|v| v[i])
        })?;
    }
    Ok(out)
}

/// The velocity-gradient (Jacobian) tensor at `cell`: `jacobian[i][j]` is `d(U_i)/d(x_j)`.
/// Reads each component in place — no copy of the velocity field per cell.
pub fn velocity_jacobian(
    cell: usize,
    poly_mesh: &PolyMesh,
    resolved: [bool; 3],
    velocities: &[[f64; 3]],
) -> Result<[[f64; 3]; 3], GradientError> {
    let mut jacobian = [[0.0_f64; 3]; 3];
    for (i, component) in jacobian.iter_mut().enumerate() {
        *component = gradient_with(cell, poly_mesh, resolved, |c| {
            velocities.get(c).map(|v| v[i])
        })?;
    }
    Ok(jacobian)
}

/// TOR-05-qfryvEN: one wall face's derived values, with where the face is — so a readout can
/// name the wall face nearest a picked point.
#[derive(Clone, Debug, PartialEq)]
pub struct WallFaceSample {
    pub patch: String,
    /// The face's 0-based position within its patch.
    pub index_in_patch: usize,
    pub centre: [f64; 3],
    /// Kinematic wall shear stress `tau_w / rho`, m²/s².
    pub tau_w: f64,
    /// Dimensionless.
    pub y_plus: f64,
}

/// TOR-05-qfryvEN: the wall-based derived fields, evaluated once per load. Each is either its
/// values or a message naming why it is unavailable and what to do — never a silent default.
/// The four cell fields (`CellField`) are not here: they take 8 bytes a cell each, so they are
/// computed when first selected (PST-16) by `compute_cell_field`.
#[derive(Clone, Debug, PartialEq)]
pub struct DerivedFields {
    /// Wall shear stress and y+ per wall face, every wall patch in name order.
    pub wall: Result<Vec<WallFaceSample>, String>,
    /// PST-07: how `wall`'s y+ was found. The case loader replaces the estimate with
    /// OpenFOAM's own formula (`y_plus::case_y_plus`) wherever the case allows.
    pub y_plus_method: YPlusMethod,
}

/// PST-16: a per-cell derived field the field selector lists; one is computed (on a background
/// thread, `compute_cell_field`) only when the user selects it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CellField {
    /// PST-06: local Mach number per cell, `|U| / sqrt(gamma R T)` (see `mach_numbers`).
    Mach,
    /// Kinematic total pressure per cell, m²/s².
    TotalPressure,
    /// Vorticity magnitude per cell, 1/s.
    Vorticity,
    /// Q-criterion per cell, 1/s².
    QCriterion,
}

/// PST-07: where the y+ shown came from.
#[derive(Clone, Debug, PartialEq)]
pub enum YPlusMethod {
    /// Every wall patch's y+ is what OpenFOAM's yPlus function object computes.
    OpenFoam,
    /// Some or all patches use the laminar estimate `y sqrt(nu |U|/y) / nu`; the text names
    /// which and why.
    Estimate(String),
}

/// The next action shown with any "nu unavailable" message.
pub const NU_UNAVAILABLE: &str = "unavailable: no valid kinematic viscosity (nu > 0) was found \
     in constant/transportProperties or constant/physicalProperties. Add `nu [0 2 -1 0 0 0 0] \
     <value>;` to constant/transportProperties (OpenFOAM v2406) or \
     constant/physicalProperties (OpenFOAM 11), then click Reload Results.";

const NO_U_CELL_VALUES: &str = "unavailable: the final time directory has no per-cell vector \
     field U. Re-run the solver to completion, then click Reload Results.";

/// The cell-based field `name` when it is stored for at least `n` cells (or uniform).
fn per_cell<'a>(fields: &'a ResultFields, name: &str, n: usize) -> Option<&'a FieldData> {
    let data = fields.fields.get(name)?;
    data.count().is_none_or(|c| c >= n).then_some(data)
}

/// The velocity at `cell`, `None` when `U` is not a vector field covering it.
fn velocity_at(fields: &ResultFields, cell: usize) -> Option<[f64; 3]> {
    match fields.fields.get("U")?.value_at(cell)? {
        FieldValue::Vector(v) => Some(v),
        FieldValue::Scalar(_) => None,
    }
}

/// Whether `U` is a vector field with a value for each of `n` cells.
fn has_cell_velocity(fields: &ResultFields, n: usize) -> bool {
    matches!(
        per_cell(fields, "U", n),
        Some(FieldData::Uniform(FieldValue::Vector(_))) | Some(FieldData::Vectors(_))
    )
}

/// TOR-05-qfryvEN: computes the wall shear stress and y+ of every wall face from the loaded
/// mesh and raw fields, O(wall faces). Runs on the case loader's background thread. The cell
/// fields are computed later, one at a time (`compute_cell_field`, PST-16).
pub fn compute_derived_fields(
    poly_mesh: &PolyMesh,
    fields: &ResultFields,
    nu: Option<f64>,
) -> DerivedFields {
    let n = poly_mesh.cell_centers.len();
    let wall = if !has_cell_velocity(fields, n) {
        Err(NO_U_CELL_VALUES.to_string())
    } else {
        nu.ok_or_else(|| NU_UNAVAILABLE.to_string()).and_then(|nu| {
            let mut samples = Vec::new();
            for (patch, faces) in &poly_mesh.wall_faces {
                for (index_in_patch, wf) in faces.iter().enumerate() {
                    let u_cell = velocity_at(fields, wf.owner_cell).ok_or_else(|| {
                        format!(
                            "unavailable: wall face {index_in_patch} of patch '{patch}' names \
                                 owner cell {}, which is not in the mesh. Re-mesh the case on the \
                                 Mesh tab, then click Reload Results.",
                            wf.owner_cell
                        )
                    })?;
                    let sample = wall_shear_and_y_plus(u_cell, wf, nu).map_err(|e| {
                        format!(
                            "unavailable at wall face {index_in_patch} of patch '{patch}': \
                                 {e}. Re-mesh the case on the Mesh tab, then click Reload Results."
                        )
                    })?;
                    samples.push(WallFaceSample {
                        patch: patch.clone(),
                        index_in_patch,
                        centre: wf.centre,
                        tau_w: sample.tau_w,
                        y_plus: sample.y_plus,
                    });
                }
            }
            Ok(samples)
        })
    };
    DerivedFields {
        wall,
        y_plus_method: YPlusMethod::Estimate(
            "y+ is the laminar estimate from the wall-adjacent velocity".into(),
        ),
    }
}

/// How often (in cells) the per-cell loops look at the cancel flag.
const CANCEL_CHECK_CELLS: usize = 1 << 16;

/// The `Err` of `compute_cell_field` when `cancel` was set: the caller drops it, shows nothing.
pub const CELL_FIELD_CANCELLED: &str = "cancelled";

/// PST-16: one per-cell derived field, from the loaded mesh and raw fields. Called when the
/// user first selects the field, on a background thread; the values are 8 bytes a cell and are
/// kept for the case's loaded time. Vorticity and Q are formed in one pass over the cells split
/// over the cores, so the 72-byte velocity gradients are never held for the whole mesh.
pub fn compute_cell_field(
    poly_mesh: &PolyMesh,
    fields: &ResultFields,
    gas: Option<Result<IdealGas, String>>,
    field: CellField,
    cancel: &AtomicBool,
) -> Result<Vec<f64>, String> {
    let n = poly_mesh.cell_centers.len();
    let u = || {
        fields
            .vector_slice("U", n)
            .ok_or_else(|| NO_U_CELL_VALUES.to_string())
    };
    match field {
        CellField::Mach => mach_numbers(&u()?, fields, n, gas),
        CellField::TotalPressure => {
            let unit = fields.unit("p");
            if unit != KINEMATIC_PRESSURE_UNIT {
                return Err(format!(
                    "unavailable: p is in {unit}, not kinematic pressure \
                     ({KINEMATIC_PRESSURE_UNIT}); total pressure p + ½|U|² is defined here for \
                     incompressible (kinematic) solvers only, and this case has no density \
                     field to convert it. Open a case solved with an incompressible solver such \
                     as simpleFoam."
                ));
            }
            let u = u()?;
            let p = fields.scalar_slice("p", n).ok_or_else(|| {
                "unavailable: the final time directory has no per-cell scalar field p. Re-run \
                 the solver to completion, then click Reload Results."
                    .to_string()
            })?;
            Ok(p.iter()
                .zip(u.iter())
                .map(|(p, u)| total_pressure(*p, *u))
                .collect())
        }
        CellField::Vorticity | CellField::QCriterion => {
            let u = u()?;
            let resolved = resolved_axes(poly_mesh);
            let want_q = field == CellField::QCriterion;
            let parts = std::thread::available_parallelism().map_or(1, usize::from);
            let chunk = n.div_ceil(parts).max(1);
            let results: Vec<_> = std::thread::scope(|scope| {
                let u = &u;
                let handles: Vec<_> = (0..n)
                    .step_by(chunk)
                    .map(|start| {
                        scope.spawn(move || {
                            let end = (start + chunk).min(n);
                            let mut values = Vec::with_capacity(end - start);
                            for cell in start..end {
                                if cell % CANCEL_CHECK_CELLS == 0 && cancel.load(Ordering::Relaxed)
                                {
                                    return Ok(None);
                                }
                                let j = velocity_jacobian(cell, poly_mesh, resolved, u)?;
                                values.push(if want_q {
                                    q_criterion(j)
                                } else {
                                    vorticity_magnitude(j)
                                });
                            }
                            Ok::<_, GradientError>(Some(values))
                        })
                    })
                    .collect();
                handles.into_iter().map(|h| h.join()).collect()
            });
            let mut values = Vec::with_capacity(n);
            for part in results {
                match part.unwrap_or_else(|p| std::panic::resume_unwind(p)) {
                    Ok(Some(v)) => values.extend(v),
                    Ok(None) => return Err(CELL_FIELD_CANCELLED.to_string()),
                    Err(e) => {
                        // The first failing cell in cell order is the one reported.
                        return Err(format!(
                            "unavailable: the velocity gradient could not be formed ({e}). \
                             Re-mesh the case on the Mesh tab, re-run it, then click Reload \
                             Results."
                        ));
                    }
                }
            }
            Ok(values)
        }
    }
}

/// The universal gas constant, J/(kmol K) (OpenFOAM's `RR`).
pub const UNIVERSAL_GAS_CONSTANT: f64 = 8_314.462_618;

/// PST-06: a perfect gas's specific gas constant and ratio of specific heats, read from the
/// case's thermophysical properties.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdealGas {
    /// J/(kg K).
    pub r: f64,
    pub gamma: f64,
}

impl IdealGas {
    /// The speed of sound at `t` kelvin, m/s.
    pub fn speed_of_sound(&self, t: f64) -> f64 {
        (self.gamma * self.r * t).sqrt()
    }
}

/// The last number of the first entry named `key` (`molWeight 28.9;`, `Cp 1005;`).
fn entry_value(cleaned: &str, key: &str) -> Option<f64> {
    cleaned.split(';').find_map(|statement| {
        let statement = statement.rsplit(['{', '}']).next().unwrap_or(statement);
        let mut words = statement.split_whitespace();
        if words.next()? != key {
            return None;
        }
        words.last()?.parse().ok()
    })
}

/// PST-06: the gas of a `constant/thermophysicalProperties` (or OpenFOAM 11
/// `constant/physicalProperties`) text: `molWeight` and `Cp` (hConst) or `Cv` (eConst), so
/// `R = RR / molWeight` and `gamma = Cp / (Cp - R)`. An error names what is missing.
pub fn parse_ideal_gas(text: &str) -> Result<IdealGas, String> {
    let cleaned = crate::poly_mesh::strip_comments(text);
    let w = entry_value(&cleaned, "molWeight")
        .filter(|w| *w > 0.0 && w.is_finite())
        .ok_or("it has no positive molWeight")?;
    let r = UNIVERSAL_GAS_CONSTANT / w;
    let gamma = match (entry_value(&cleaned, "Cp"), entry_value(&cleaned, "Cv")) {
        (Some(cp), _) if cp > r && cp.is_finite() => cp / (cp - r),
        (_, Some(cv)) if cv > 0.0 && cv.is_finite() => (cv + r) / cv,
        _ => return Err("it has no Cp above R (or positive Cv)".into()),
    };
    Ok(IdealGas { r, gamma })
}

/// PST-06: reads the case's gas. `None` when the case has no thermophysical properties (an
/// incompressible case); `Some(Err)` when the file is there but does not give a perfect gas.
pub fn read_case_ideal_gas(case_dir: &std::path::Path) -> Option<Result<IdealGas, String>> {
    let mut found = None;
    for file in [
        "constant/thermophysicalProperties",
        "constant/physicalProperties",
    ] {
        let Ok(text) = std::fs::read_to_string(case_dir.join(file)) else {
            continue;
        };
        match parse_ideal_gas(&text) {
            Ok(gas) => return Some(Ok(gas)),
            // OpenFOAM 11 keeps an incompressible case's nu in physicalProperties too.
            Err(e) if text.contains("thermoType") => found = Some(Err(format!("{file}: {e}"))),
            Err(_) => {}
        }
    }
    found
}

/// PST-06: local Mach number per cell. With a temperature field `T` (K) and the case's gas:
/// `|U| / sqrt(gamma R T)`; otherwise a Mach field `Ma` the solver wrote is shown as written.
/// An incompressible case (no `T`, no `Ma`) has no speed of sound: the error says so.
pub fn mach_numbers(
    u: &[[f64; 3]],
    fields: &ResultFields,
    n: usize,
    gas: Option<Result<IdealGas, String>>,
) -> Result<Vec<f64>, String> {
    let t = fields.scalar_slice("T", n);
    match (t, gas) {
        (Some(t), Some(Ok(gas))) => u
            .iter()
            .zip(t.iter())
            .enumerate()
            .map(|(cell, (u, t))| {
                if *t > 0.0 && t.is_finite() {
                    Ok((u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt() / gas.speed_of_sound(*t))
                } else {
                    Err(format!(
                        "unavailable: T is {t} K in cell {cell}, not a positive temperature. \
                         Re-run the solver to completion, then click Reload Results."
                    ))
                }
            })
            .collect(),
        (t, gas) => {
            if let Some(ma) = fields.scalar_values("Ma", n) {
                return Ok(ma);
            }
            Err(match (t, gas) {
                (Some(_), Some(Err(e))) => format!(
                    "unavailable: the gas could not be read ({e}). Give the mixture's \
                     molWeight and Cp (or Cv) in constant/thermophysicalProperties, then click \
                     Reload Results."
                ),
                (Some(_), _) => "unavailable: the case has T but no \
                     constant/thermophysicalProperties giving molWeight and Cp. Add them, then \
                     click Reload Results."
                    .to_string(),
                (None, _) => "unavailable: this case has no temperature field T, so it has no \
                     speed of sound (an incompressible solver). Mach number needs a \
                     compressible solver such as rhoSimpleFoam."
                    .to_string(),
            })
        }
    }
}

/// `curl(U) = (dw/dy - dv/dz, du/dz - dw/dx, dv/dx - du/dy)`, as a magnitude.
pub fn vorticity_magnitude(jacobian: [[f64; 3]; 3]) -> f64 {
    let wx = jacobian[2][1] - jacobian[1][2];
    let wy = jacobian[0][2] - jacobian[2][0];
    let wz = jacobian[1][0] - jacobian[0][1];
    (wx * wx + wy * wy + wz * wz).sqrt()
}

/// `Q = 1/2 (||Omega||^2 - ||S||^2)`, the velocity-gradient tensor split into its symmetric
/// (strain-rate `S`) and antisymmetric (rotation-rate `Omega`) parts, Frobenius norm squared.
pub fn q_criterion(jacobian: [[f64; 3]; 3]) -> f64 {
    let mut s_norm_sq = 0.0;
    let mut omega_norm_sq = 0.0;
    for (i, row) in jacobian.iter().enumerate() {
        for (j, &dij) in row.iter().enumerate() {
            let dji = jacobian[j][i];
            let s = 0.5 * (dij + dji);
            let omega = 0.5 * (dij - dji);
            s_norm_sq += s * s;
            omega_norm_sq += omega * omega;
        }
    }
    0.5 * (omega_norm_sq - s_norm_sq)
}

/// Parses an `nu [dims] <value>;` entry — the kinematic viscosity wall shear stress and y+
/// need, from either `constant/transportProperties` (OpenFOAM v2406) or
/// `constant/physicalProperties` (OpenFOAM 11 — see `read_case_kinematic_viscosity`). `[dims]`
/// is optional (plain `nu <value>;` also parses). A non-positive value is rejected — `nu` is
/// always a positive physical quantity, and a silent fallback could otherwise mask a malformed
/// file as a measured zero (`CLAUDE.md`: "No Silent Fallbacks").
pub fn parse_kinematic_viscosity(text: &str) -> Result<f64, PostProcessingError> {
    let cleaned = crate::poly_mesh::strip_comments(text);
    for line in cleaned.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("nu") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) && !rest.starts_with('[') {
            continue; // e.g. a different key merely starting with "nu" (none exist here, but be safe)
        }
        let rest = rest.trim_end_matches(';').trim();
        let value_text = match rest.rfind(']') {
            Some(idx) => rest[idx + 1..].trim(),
            None => rest,
        };
        let value = value_text
            .parse::<f64>()
            .map_err(|_| PostProcessingError::Incomplete)?;
        return if value > 0.0 {
            Ok(value)
        } else {
            Err(PostProcessingError::Incomplete)
        };
    }
    Err(PostProcessingError::Incomplete)
}

/// TOR-05-qfryvEN: tries `constant/transportProperties` (OpenFOAM v2406) first, then
/// `constant/physicalProperties` (OpenFOAM 11) — `CLAUDE.md` names both versions as targets,
/// and they keep `nu` in different files. `None` (never a silent default) when neither file
/// exists or parses to a positive value.
pub fn read_case_kinematic_viscosity(case_dir: &std::path::Path) -> Option<f64> {
    for file in [
        "constant/transportProperties",
        "constant/physicalProperties",
    ] {
        if let Ok(text) = std::fs::read_to_string(case_dir.join(file)) {
            if let Ok(value) = parse_kinematic_viscosity(&text) {
                return Some(value);
            }
        }
    }
    None
}

/// TOR-05-qfryvEN's wall shear stress (kinematic, `tau_w`) and y+ at one wall face: a no-slip
/// wall is assumed, so the tangential velocity is taken to vary linearly from zero at the face
/// to the owner cell's center value — this epic's documented simplification, exact when the
/// true near-wall profile is itself locally affine (as the reference fixture's analytic field
/// is), and a first-order approximation otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallShearSample {
    pub tau_w: f64,
    pub y_plus: f64,
}

/// Refuses (rather than clamps) a non-positive wall distance or `nu`: either would otherwise
/// turn into an unbounded or meaningless value presented as a measurement.
pub fn wall_shear_and_y_plus(
    u_cell: [f64; 3],
    wall_face: &WallFace,
    nu: f64,
) -> Result<WallShearSample, String> {
    if !(wall_face.distance > 0.0 && wall_face.distance.is_finite()) {
        return Err(format!(
            "the owner cell centre is {} m from the wall face (must be > 0)",
            wall_face.distance
        ));
    }
    if !(nu > 0.0 && nu.is_finite()) {
        return Err(format!("nu = {nu} m²/s is not a positive viscosity"));
    }
    let n = wall_face.normal;
    let un = u_cell[0] * n[0] + u_cell[1] * n[1] + u_cell[2] * n[2];
    let tangential = [
        u_cell[0] - un * n[0],
        u_cell[1] - un * n[1],
        u_cell[2] - un * n[2],
    ];
    let mag = (tangential[0] * tangential[0]
        + tangential[1] * tangential[1]
        + tangential[2] * tangential[2])
        .sqrt();
    let tau_w = nu * mag / wall_face.distance;
    // `mag >= 0`, so `tau_w >= 0` and its square root is real.
    let u_tau = tau_w.sqrt();
    let y_plus = wall_face.distance * u_tau / nu;
    Ok(WallShearSample { tau_w, y_plus })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compact_mesh::CellAdjacency;

    /// PST-06: Mach number on the 10-cell fixture equals the hand calculation within 0.1 %.
    #[test]
    fn test_pst_06_mach_number_matches_a_hand_calculation_on_ten_cells() {
        use crate::field_reader::FieldData;
        let air =
            "thermoType { type hePsiThermo; }\nmixture\n{\n    specie { molWeight 28.96; }\n    \
                   thermodynamics { Cp 1004.5; Hf 0; }\n}\n";
        let gas = parse_ideal_gas(air).unwrap();
        let (_, u) = rotation_grid_fixture(30.0);
        let t: Vec<f64> = (0..10).map(|i| 250.0 + 10.0 * i as f64).collect();
        let mut fields = ResultFields::default();
        fields
            .fields
            .insert("T".into(), FieldData::Scalars(t.clone()));
        let ma = mach_numbers(&u, &fields, 10, Some(Ok(gas))).unwrap();
        for i in 0..10 {
            // By hand: R = 8314.462618 / 28.96 = 287.1016; gamma = 1004.5 / (1004.5 - R).
            let r = 8314.462618 / 28.96;
            let gamma = 1004.5 / (1004.5 - r);
            let speed = (u[i][0].powi(2) + u[i][1].powi(2)).sqrt();
            let expected = speed / (gamma * r * t[i]).sqrt();
            assert!(
                ((ma[i] - expected) / expected).abs() < 1e-3,
                "cell {i}: {} vs {expected}",
                ma[i]
            );
        }
        // One cell by hand: cell 0 centre (0.5, 0.5): |U| = 30 * sqrt(0.5) = 21.2132; T = 250 K;
        // a = sqrt(1.40000 * 287.1016 * 250) = 317.03; Ma = 0.066912.
        assert!((ma[0] - 0.066912).abs() / 0.066912 < 1e-3, "{}", ma[0]);
    }

    #[test]
    fn test_pst_06_mach_without_temperature_says_why() {
        let (_, u) = rotation_grid_fixture(1.0);
        let fields = ResultFields::default();
        let e = mach_numbers(&u, &fields, 10, None).unwrap_err();
        assert!(e.contains("no temperature field T"), "{e}");
        let mut with_ma = ResultFields::default();
        with_ma.fields.insert(
            "Ma".into(),
            crate::field_reader::FieldData::Uniform(crate::field_reader::FieldValue::Scalar(0.3)),
        );
        assert_eq!(mach_numbers(&u, &with_ma, 10, None).unwrap(), vec![0.3; 10]);
    }

    #[test]
    fn test_pst_06_gas_from_cv_and_missing_entries() {
        let g = parse_ideal_gas("molWeight 28.9; Cv 717.5;").unwrap();
        assert!((g.gamma - (717.5 + g.r) / 717.5).abs() < 1e-12);
        assert!(parse_ideal_gas("Cp 1005;")
            .unwrap_err()
            .contains("molWeight"));
        assert!(parse_ideal_gas("molWeight 28.9;")
            .unwrap_err()
            .contains("Cp"));
        // Comments are ignored.
        let g = parse_ideal_gas("// Cp 1;\nmolWeight 28.96; Cp 1004.5;").unwrap();
        assert!((g.gamma - 1.4).abs() < 1e-3);
    }

    #[test]
    fn test_total_pressure_adds_dynamic_head_to_kinematic_static_pressure() {
        assert!((total_pressure(10.0, [2.0, 0.0, 0.0]) - 12.0).abs() < 1e-12);
    }

    /// A 5x2 grid of unit cells (10 cells total — this epic's reference fixture topology),
    /// linear field `U = (-k*y, k*x, 0)` — a uniform rigid-body rotation. The divided-difference
    /// gradient should reconstruct `dv/dx = k` and `du/dy = -k` exactly in every cell, including
    /// the grid's edge cells (TOR-05-qfryvEN's "every cell ... within 0.1 percent").
    fn rotation_grid_fixture(k: f64) -> (PolyMesh, Vec<[f64; 3]>) {
        let mut cell_centers = Vec::new();
        for j in 0..2 {
            for i in 0..5 {
                cell_centers.push([i as f64 + 0.5, j as f64 + 0.5, 0.5]);
            }
        }
        let mut cell_neighbours = vec![Vec::new(); cell_centers.len()];
        let index = |i: usize, j: usize| j * 5 + i;
        for j in 0..2 {
            for i in 0..5 {
                let me = index(i, j);
                if i + 1 < 5 {
                    let other = index(i + 1, j);
                    cell_neighbours[me].push(other);
                    cell_neighbours[other].push(me);
                }
                if j + 1 < 2 {
                    let other = index(i, j + 1);
                    cell_neighbours[me].push(other);
                    cell_neighbours[other].push(me);
                }
            }
        }
        let poly_mesh = PolyMesh {
            cell_centers: cell_centers.clone(),
            cell_neighbours: CellAdjacency::from_lists(&cell_neighbours),
            wall_faces: Default::default(),
            ..Default::default()
        };
        let velocities: Vec<[f64; 3]> = cell_centers
            .iter()
            .map(|c| [-k * c[1], k * c[0], 0.0])
            .collect();
        (poly_mesh, velocities)
    }

    #[test]
    fn test_vorticity_magnitude_matches_analytic_value_in_every_cell_of_rotation_fixture() {
        let k = 2.0;
        let (poly_mesh, velocities) = rotation_grid_fixture(k);
        let expected = 2.0 * k; // curl of rigid rotation (0,0,2k).
        let resolved = resolved_axes(&poly_mesh);
        for cell in 0..poly_mesh.cell_centers.len() {
            let jacobian = velocity_jacobian(cell, &poly_mesh, resolved, &velocities).unwrap();
            let got = vorticity_magnitude(jacobian);
            assert!(
                (got - expected).abs() / expected < 0.001,
                "cell {cell}: got {got}, expected {expected}"
            );
        }
    }

    #[test]
    fn test_q_criterion_matches_analytic_value_in_every_cell_of_rotation_fixture() {
        let k = 2.0;
        let (poly_mesh, velocities) = rotation_grid_fixture(k);
        let expected = k * k; // pure rotation: Q = k^2 (zero strain).
        let resolved = resolved_axes(&poly_mesh);
        for cell in 0..poly_mesh.cell_centers.len() {
            let jacobian = velocity_jacobian(cell, &poly_mesh, resolved, &velocities).unwrap();
            let got = q_criterion(jacobian);
            assert!(
                (got - expected).abs() / expected < 0.001,
                "cell {cell}: got {got}, expected {expected}"
            );
        }
    }

    /// The 5x2 grid is one cell thick in z: z is unresolved (zero gradient by definition), x
    /// and y are resolved.
    #[test]
    fn test_resolved_axes_marks_the_one_cell_thick_direction_unresolved() {
        let (poly_mesh, _) = rotation_grid_fixture(1.0);
        assert_eq!(resolved_axes(&poly_mesh), [true, true, false]);
    }

    /// No silent zero gradient: a cell with no neighbour along an axis the mesh resolves, or a
    /// neighbour index outside the mesh, is an error naming the cell — not a zero.
    #[test]
    fn test_gradient_is_an_error_not_zero_when_a_resolved_axis_has_no_neighbour() {
        let (mut poly_mesh, velocities) = rotation_grid_fixture(1.0);
        // Cell 0 loses both its neighbours: x and y are still resolved elsewhere in the mesh.
        let mut lists = poly_mesh.cell_neighbours.to_lists();
        for list in lists.iter_mut() {
            list.retain(|&n| n != 0);
        }
        lists[0].clear();
        poly_mesh.cell_neighbours = CellAdjacency::from_lists(&lists);
        let resolved = resolved_axes(&poly_mesh);
        assert_eq!(
            velocity_jacobian(0, &poly_mesh, resolved, &velocities),
            Err(GradientError::NoNeighbourAlongAxis { cell: 0, axis: 0 })
        );

        let (mut poly_mesh, velocities) = rotation_grid_fixture(1.0);
        let mut lists = poly_mesh.cell_neighbours.to_lists();
        lists[0].push(99);
        poly_mesh.cell_neighbours = CellAdjacency::from_lists(&lists);
        assert_eq!(
            velocity_jacobian(0, &poly_mesh, [true, true, false], &velocities),
            Err(GradientError::NeighbourOutOfRange {
                cell: 0,
                neighbour: 99
            })
        );
    }

    /// A zero wall distance is refused, never clamped to a tiny positive number.
    #[test]
    fn test_wall_shear_refuses_a_zero_wall_distance() {
        let wall_face = WallFace {
            owner_cell: 0,
            normal: [0.0, -1.0, 0.0],
            distance: 0.0,
            centre: [0.0; 3],
            area: 1.0,
        };
        assert!(wall_shear_and_y_plus([1.0, 0.0, 0.0], &wall_face, 0.01).is_err());
    }

    #[test]
    fn test_parse_kinematic_viscosity_reads_value_after_dimension_brackets() {
        let text = "FoamFile\n{\n    object transportProperties;\n}\nnu              [0 2 -1 0 0 0 0] 0.01;\n";
        assert_eq!(parse_kinematic_viscosity(text), Ok(0.01));
    }

    #[test]
    fn test_parse_kinematic_viscosity_reads_bare_value_with_no_dimensions() {
        let text = "nu 0.01;\n";
        assert_eq!(parse_kinematic_viscosity(text), Ok(0.01));
    }

    /// `nu` is always positive — a zero or negative value (a malformed file, not a measured
    /// quantity) is rejected rather than silently accepted.
    #[test]
    fn test_parse_kinematic_viscosity_rejects_non_positive_values() {
        assert_eq!(
            parse_kinematic_viscosity("nu 0;\n"),
            Err(PostProcessingError::Incomplete)
        );
        assert_eq!(
            parse_kinematic_viscosity("nu -0.01;\n"),
            Err(PostProcessingError::Incomplete)
        );
    }

    fn unique_case_dir(label: &str) -> std::path::PathBuf {
        static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-derived-fields-nu-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    /// TOR-05-qfryvEN: OpenFOAM 11 cases keep `nu` in `constant/physicalProperties`, not
    /// `constant/transportProperties` — the fallback finds it there.
    #[test]
    fn test_read_case_kinematic_viscosity_falls_back_to_physical_properties() {
        let case_dir = unique_case_dir("physical-properties");
        std::fs::create_dir_all(case_dir.join("constant")).unwrap();
        std::fs::write(
            case_dir.join("constant/physicalProperties"),
            "viscosityModel constant;\nnu [0 2 -1 0 0 0 0] 0.02;\n",
        )
        .unwrap();

        assert_eq!(read_case_kinematic_viscosity(&case_dir), Some(0.02));

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_read_case_kinematic_viscosity_is_none_when_neither_file_exists() {
        let case_dir = unique_case_dir("missing");
        assert_eq!(read_case_kinematic_viscosity(&case_dir), None);
    }

    /// TOR-05-qfryvEN: a linear-to-zero-at-the-wall tangential profile — `U = (-k*y, k*x, 0)`
    /// again, with the wall at y=0 (u=0 there automatically) — makes the simplified wall model
    /// exact: analytic `tau_w = nu*k`, analytic `y_plus = distance * sqrt(nu*k) / nu`.
    #[test]
    fn test_wall_shear_and_y_plus_match_analytic_linear_profile_within_tolerance() {
        let k = 2.0;
        let nu = 0.01;
        let distance = 0.5;
        let u_cell = [-k * distance, k * 1.5, 0.0]; // cell center at (1.5, 0.5, 0.5)
        let wall_face = WallFace {
            owner_cell: 0,
            normal: [0.0, -1.0, 0.0], // outward from the domain, pointing to -y
            distance,
            centre: [1.5, 0.0, 0.5],
            area: 1.0,
        };
        let sample = wall_shear_and_y_plus(u_cell, &wall_face, nu).unwrap();

        let expected_tau_w = nu * k;
        assert!((sample.tau_w - expected_tau_w).abs() / expected_tau_w < 0.001);

        let expected_y_plus = distance * (nu * k).sqrt() / nu;
        assert!((sample.y_plus - expected_y_plus).abs() / expected_y_plus < 0.001);
    }
}
