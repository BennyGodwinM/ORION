//! NUM-03: the momentum and energy balance across the boundaries of the domain, next to the
//! mass balance of `flow_balance`.
//!
//! For a steady run the momentum that leaves through the open patches, plus the pressure force
//! of the open, symmetry and wedge patches, plus the force the fluid puts on the walls, sums to
//! zero (the control-volume momentum equation, viscous stress on the open patches neglected):
//!
//! `R = sum(rho U phi) + sum_nonwall(p A) + F_walls`
//!
//! with `A` the outward area vector of each boundary face, `phi` the flux out of the domain and
//! `F_walls` the pressure plus viscous force on the wall patches (`surface_loads` convention; the
//! viscous part only when the time directory holds a `wallShearStress` field). The imbalance is
//! `|R|` over the largest of the three terms, in percent.
//!
//! The energy balance is computed for a compressible perfect gas with constant `Cp` and adiabatic
//! walls: the flux of total enthalpy `phi (Cp T + |U|^2 / 2)` into and out of the open patches.
//! Any other case says why it was not computed and what to do.

use std::path::Path;

use crate::flow_balance::{patch_scalars, polygon_area};
use crate::poly_mesh::{parse_boundary, strip_comments};
use crate::surface_loads::{read_wall_shear_stress, VISCOUS_SIGN};

/// What a boundary face does to the balance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceKind {
    /// An inlet or outlet: carries flux.
    Open,
    /// A symmetry or wedge plane: pressure force only, no flux.
    Plane,
    /// A wall: force on the wall, no flux.
    Wall,
}

/// One boundary face as the balances need it, SI.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundaryFaceState {
    pub kind: FaceKind,
    /// Outward area vector, m2 (unit normal out of the fluid times area).
    pub area_vector: [f64; 3],
    /// Mass flow out of the domain through the face, kg/s.
    pub mass_flow: f64,
    pub velocity: [f64; 3],
    /// Pressure, Pa.
    pub pressure: f64,
    pub temperature: Option<f64>,
    /// The force of the wall shear on the wall, N (zero when there is no wallShearStress).
    pub viscous_force: [f64; 3],
}

/// The momentum balance, in newtons per component.
#[derive(Clone, Debug, PartialEq)]
pub struct MomentumBalance {
    /// Momentum flowing out of the domain through the open patches, N.
    pub flux_out: [f64; 3],
    /// Pressure force of the open, symmetry and wedge patches, N.
    pub plane_and_open_pressure: [f64; 3],
    /// Force of the fluid on the walls (pressure and, when known, viscous), N.
    pub wall_force: [f64; 3],
    /// `flux_out + plane_and_open_pressure + wall_force`, N.
    pub residual: [f64; 3],
    pub imbalance_percent: f64,
    /// Whether the wall force holds the viscous part.
    pub viscous_included: bool,
}

/// The energy balance.
#[derive(Clone, Debug, PartialEq)]
pub enum EnergyBalance {
    Computed {
        /// Total enthalpy flowing into the domain, W.
        inflow: f64,
        /// Total enthalpy flowing out of the domain, W.
        outflow: f64,
        imbalance_percent: f64,
    },
    /// The reason it was not computed and the next action.
    NotComputed(String),
}

/// All three balances' two new parts.
#[derive(Clone, Debug, PartialEq)]
pub struct DomainBalance {
    pub momentum: MomentumBalance,
    pub energy: EnergyBalance,
}

fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The momentum balance of the faces (see the module text).
pub fn momentum_balance(faces: &[BoundaryFaceState], viscous_included: bool) -> MomentumBalance {
    let mut flux_out = [0.0; 3];
    let mut pressure = [0.0; 3];
    let mut walls = [0.0; 3];
    for f in faces {
        let p_force = f.area_vector.map(|a| a * f.pressure);
        match f.kind {
            FaceKind::Open => {
                flux_out = add3(flux_out, f.velocity.map(|u| u * f.mass_flow));
                pressure = add3(pressure, p_force);
            }
            FaceKind::Plane => pressure = add3(pressure, p_force),
            FaceKind::Wall => walls = add3(walls, add3(p_force, f.viscous_force)),
        }
    }
    let residual = add3(add3(flux_out, pressure), walls);
    let largest = norm(flux_out).max(norm(pressure)).max(norm(walls));
    let imbalance_percent = if largest > 0.0 {
        norm(residual) / largest * 100.0
    } else {
        0.0
    };
    MomentumBalance {
        flux_out,
        plane_and_open_pressure: pressure,
        wall_force: walls,
        residual,
        imbalance_percent,
        viscous_included,
    }
}

/// The energy balance of the open faces for a perfect gas with constant `cp` (J/kg/K) and
/// adiabatic walls. Faces without a temperature make it not computed.
pub fn energy_balance(faces: &[BoundaryFaceState], cp: f64) -> EnergyBalance {
    let (mut inflow, mut outflow) = (0.0, 0.0);
    for f in faces.iter().filter(|f| f.kind == FaceKind::Open) {
        let Some(t) = f.temperature else {
            return EnergyBalance::NotComputed(
                "the temperature field T has no value on an open patch. Run a compressible \
                 solver that writes T, then check again."
                    .into(),
            );
        };
        let u2 = f.velocity.iter().map(|u| u * u).sum::<f64>();
        let flux = f.mass_flow * (cp * t + 0.5 * u2);
        if flux < 0.0 {
            inflow -= flux;
        } else {
            outflow += flux;
        }
    }
    let largest = inflow.max(outflow);
    EnergyBalance::Computed {
        inflow,
        outflow,
        imbalance_percent: if largest > 0.0 {
            (inflow - outflow).abs() / largest * 100.0
        } else {
            0.0
        },
    }
}

impl DomainBalance {
    /// The report lines for the momentum and energy balance, each with its imbalance in percent.
    pub fn report(&self) -> String {
        let m = &self.momentum;
        let mut out = format!(
            "Momentum balance (steady): residual ({:.4e}, {:.4e}, {:.4e}) N against momentum flux \
             ({:.4e}, {:.4e}, {:.4e}) N, open-patch pressure ({:.4e}, {:.4e}, {:.4e}) N and wall \
             force ({:.4e}, {:.4e}, {:.4e}) N{}: imbalance {:.3} percent\n",
            m.residual[0],
            m.residual[1],
            m.residual[2],
            m.flux_out[0],
            m.flux_out[1],
            m.flux_out[2],
            m.plane_and_open_pressure[0],
            m.plane_and_open_pressure[1],
            m.plane_and_open_pressure[2],
            m.wall_force[0],
            m.wall_force[1],
            m.wall_force[2],
            if m.viscous_included {
                ""
            } else {
                " (no wallShearStress field: the wall force is the pressure part only; run \
                 'postProcess -func wallShearStress -latestTime' for the viscous part)"
            },
            m.imbalance_percent
        );
        match &self.energy {
            EnergyBalance::Computed {
                inflow,
                outflow,
                imbalance_percent,
            } => out.push_str(&format!(
                "Energy balance (adiabatic walls): total enthalpy in {inflow:.4e} W, out \
                 {outflow:.4e} W: imbalance {imbalance_percent:.3} percent\n"
            )),
            EnergyBalance::NotComputed(why) => {
                out.push_str(&format!("Energy balance: not computed, {why}\n"))
            }
        }
        out
    }
}

/// A vector field's value on each face of a patch: the patch `value` (uniform or a list), else
/// the owner cell's value.
fn patch_vectors(text: &str, patch: &str, faces: usize) -> Option<Vec<[f64; 3]>> {
    let bf = text.find("boundaryField")?;
    let text = &text[bf..];
    let mut from = 0;
    let block_start = loop {
        let i = from + text[from..].find(patch)?;
        let before_ok = text[..i].ends_with(char::is_whitespace);
        let rest = text[i + patch.len()..].trim_start();
        if before_ok && rest.starts_with('{') {
            break text.len() - rest.len() + 1;
        }
        from = i + patch.len();
    };
    let block = &text[block_start..];
    let block = &block[..block.find('}')?];
    let v = block.find("value")?;
    let rest = block[v + 5..].trim_start();
    if let Some(rest) = rest.strip_prefix("uniform") {
        let end = rest.find(';')?;
        let nums: Vec<f64> = rest[..end]
            .replace(['(', ')'], " ")
            .split_whitespace()
            .map(|t| t.parse().ok())
            .collect::<Option<_>>()?;
        return (nums.len() == 3).then(|| vec![[nums[0], nums[1], nums[2]]; faces]);
    }
    let rest = rest.strip_prefix("nonuniform")?.trim_start();
    let rest = rest.strip_prefix("List<vector>")?.trim_start();
    let open = rest.find('(')?;
    let count: usize = rest[..open].trim().parse().ok()?;
    let nums: Vec<f64> = rest[open + 1..]
        .replace(['(', ')'], " ")
        .split_whitespace()
        .take(count * 3)
        .map(|t| t.parse().ok())
        .collect::<Option<_>>()?;
    (nums.len() == count * 3).then(|| nums.chunks(3).map(|c| [c[0], c[1], c[2]]).collect())
}

fn area_vector(points: &[[f64; 3]], face: &[usize]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    let a = points[face[0]];
    for w in face[1..].windows(2) {
        let (b, c) = (points[w[0]], points[w[1]]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        sum[0] += u[1] * v[2] - u[2] * v[1];
        sum[1] += u[2] * v[0] - u[0] * v[2];
        sum[2] += u[0] * v[1] - u[1] * v[0];
    }
    sum.map(|s| 0.5 * s)
}

/// `Cp` of a constant-heat-capacity thermo in `constant/thermophysicalProperties`.
fn constant_cp(case_dir: &Path) -> Option<f64> {
    let text = std::fs::read_to_string(case_dir.join("constant/thermophysicalProperties")).ok()?;
    let text = strip_comments(&text);
    if !(text.contains("hConst") || text.contains("eConst")) {
        return None;
    }
    let i = text.find("Cp")?;
    let rest = text[i + 2..].trim_start();
    let end = rest.find(';')?;
    rest[..end].trim().parse().ok()
}

/// The momentum and energy balance of the latest written time of `case_dir`. `density` converts
/// the kinematic `phi` and `p` of an incompressible solver (use 1 for a compressible solver,
/// whose `phi` is kg/s and `p` is Pa); `compressible` says the energy balance applies.
pub fn domain_balance(
    case_dir: &Path,
    density: f64,
    compressible: bool,
) -> Result<DomainBalance, String> {
    let time = crate::field_reader::find_latest_time_dir(case_dir)
        .ok_or("The case has no written result. Run the solver in the case first.")?;
    let mesh_error = |what: &str, e: crate::foam_files::FileError| {
        format!(
            "The mesh {what} could not be read ({}). Make the mesh first.",
            e.problem()
        )
    };
    let boundary_text = std::fs::read_to_string(case_dir.join("constant/polyMesh/boundary"))
        .map_err(|e| {
            format!(
                "The case has no readable constant/polyMesh/boundary ({}). Make the mesh first.",
                e.kind()
            )
        })?;
    let defs = parse_boundary(&strip_comments(&boundary_text)).map_err(|_| {
        "The mesh boundary file could not be read. Make the mesh again.".to_string()
    })?;
    let points = crate::foam_files::read_points(&case_dir.join("constant/polyMesh/points"))
        .map_err(|e| mesh_error("points", e))?;
    let faces = crate::foam_files::read_faces(&case_dir.join("constant/polyMesh/faces"))
        .map_err(|e| mesh_error("faces", e))?;
    let owner = crate::foam_files::read_labels(&case_dir.join("constant/polyMesh/owner"))
        .map_err(|e| mesh_error("owner list", e))?;
    let cells = owner.iter().copied().max().map_or(0, |m| m + 1);
    let fields = crate::field_reader::read_result_fields(&time)
        .map_err(|_| "The result fields could not be read. Run the solver again.".to_string())?;
    let p_cell = fields
        .scalar_values("p", cells)
        .ok_or("The pressure field p could not be read. Run the solver again.")?;
    let u_cell = fields
        .vector_values("U", cells)
        .ok_or("The velocity field U could not be read. Run the solver again.")?;
    let read_text = |name: &str| -> Result<String, String> {
        crate::foam_files::read_boundary_field_text(&time.join(name))
            .map(|t| strip_comments(&t))
            .map_err(|e| {
                format!(
                    "The field {name} could not be read ({}). Run the solver so that it writes {name}.",
                    e.problem()
                )
            })
    };
    let phi_text = read_text("phi")?;
    let p_text = read_text("p")?;
    let u_text = read_text("U")?;
    let t_text = time
        .join("T")
        .is_file()
        .then(|| read_text("T"))
        .transpose()?;
    let t_cell = if t_text.is_some() {
        fields.scalar_values("T", cells)
    } else {
        None
    };
    let wall_names: Vec<String> = defs
        .iter()
        .filter(|d| d.patch_type == "wall")
        .map(|d| d.name.clone())
        .collect();
    let shear = read_wall_shear_stress(&time, &wall_names)?;

    let mut states = Vec::new();
    for def in &defs {
        let kind = match def.patch_type.as_str() {
            "patch" => FaceKind::Open,
            "symmetry" | "symmetryPlane" | "wedge" => FaceKind::Plane,
            "wall" => FaceKind::Wall,
            _ => continue, // empty (2D) and cyclic patches carry no force or flux here
        };
        let range = def.start_face..def.start_face + def.n_faces;
        let n = def.n_faces;
        let p = patch_scalars(&p_text, &def.name, n);
        let u = patch_vectors(&u_text, &def.name, n);
        let phi = if kind == FaceKind::Open {
            Some(patch_scalars(&phi_text, &def.name, n).ok_or_else(|| {
                format!(
                    "The flux of patch '{}' has no readable values. Run the solver again.",
                    def.name
                )
            })?)
        } else {
            None
        };
        let t = t_text
            .as_ref()
            .and_then(|text| patch_scalars(text, &def.name, n));
        let wall_shear = shear.as_ref().and_then(|m| m.get(&def.name));
        for (k, face_index) in range.enumerate() {
            let face = faces
                .get(face_index)
                .ok_or("The mesh faces do not match the boundary file. Make the mesh again.")?;
            let cell = *owner
                .get(face_index)
                .ok_or("The mesh owner list does not match the faces. Make the mesh again.")?;
            let a = area_vector(&points, face);
            let area = polygon_area(&points, face);
            let p_face = p.as_ref().map(|v| v[k]).unwrap_or_else(|| p_cell[cell]) * density;
            let temperature = t
                .as_ref()
                .map(|v| v[k])
                .or_else(|| t_cell.as_ref().map(|v| v[cell]));
            states.push(BoundaryFaceState {
                kind,
                area_vector: a,
                mass_flow: phi.as_ref().map_or(0.0, |v| v[k] * density),
                velocity: u.as_ref().map(|v| v[k]).unwrap_or(u_cell[cell]),
                pressure: p_face,
                temperature,
                viscous_force: wall_shear.and_then(|s| s.get(k)).map_or([0.0; 3], |tau| {
                    tau.map(|t| VISCOUS_SIGN * t * density * area)
                }),
            });
        }
    }
    if !states.iter().any(|s| s.kind == FaceKind::Open) {
        return Err(
            "The case has no open patch (inlet or outlet), so there is no flow to balance.".into(),
        );
    }
    let momentum = momentum_balance(&states, shear.is_some());
    let energy = if !compressible {
        EnergyBalance::NotComputed(
            "this solver does not solve an energy equation. Use a compressible solver to get an energy balance.".into(),
        )
    } else if let Some(cp) = constant_cp(case_dir) {
        energy_balance(&states, cp)
    } else {
        EnergyBalance::NotComputed(
            "the thermophysical model is not a constant-Cp one (hConst or eConst). Set a constant-Cp thermo, or check the energy balance by hand.".into(),
        )
    };
    Ok(DomainBalance { momentum, energy })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(kind: FaceKind, a: [f64; 3], phi: f64, u: [f64; 3], p: f64) -> BoundaryFaceState {
        BoundaryFaceState {
            kind,
            area_vector: a,
            mass_flow: phi,
            velocity: u,
            pressure: p,
            temperature: None,
            viscous_force: [0.0; 3],
        }
    }

    /// NUM-03: a uniform channel of unit cross-section A = 2 m2, 1 m long, with a pressure drop
    /// of 10 Pa balanced by a wall friction force of 20 N (the case's closed form): the open
    /// patches carry the same momentum flux in and out, so the pressure force on the open patches
    /// (inlet 110 Pa, outlet 100 Pa) is carried by the walls, and the balance closes.
    #[test]
    fn test_num_03_duct_with_pressure_drop_balanced_by_wall_friction() {
        let rho = 1000.0;
        let u = [1.0, 0.0, 0.0];
        let flow = rho * 2.0 * 1.0; // kg/s
        let faces = [
            face(FaceKind::Open, [-2.0, 0.0, 0.0], -flow, u, 110.0),
            face(FaceKind::Open, [2.0, 0.0, 0.0], flow, u, 100.0),
            BoundaryFaceState {
                viscous_force: [20.0, 0.0, 0.0], // friction the fluid puts on the wall, +x
                ..face(FaceKind::Wall, [0.0, 3.0, 0.0], 0.0, [0.0; 3], 105.0)
            },
            face(FaceKind::Wall, [0.0, -3.0, 0.0], 0.0, [0.0; 3], 105.0),
        ];
        let m = momentum_balance(&faces, true);
        // Momentum in equals out, so the flux term is zero; the open-patch pressure force is
        // (2*100 - 2*110) = -20 N, the wall pressure forces cancel, the friction is +20 N.
        assert!(m.flux_out[0].abs() < 1e-9);
        assert!((m.plane_and_open_pressure[0] + 20.0).abs() < 1e-9);
        assert!((m.wall_force[0] - 20.0).abs() < 1e-9);
        assert!(m.residual.iter().all(|r| r.abs() < 1e-9));
        assert!(m.imbalance_percent < 1e-9);
    }

    /// NUM-03: with the wall friction left out, the same duct is out of balance by the whole
    /// pressure force, and the report says the viscous part is missing.
    #[test]
    fn test_num_03_missing_friction_shows_as_imbalance_and_is_named() {
        let u = [1.0, 0.0, 0.0];
        let faces = [
            face(FaceKind::Open, [-2.0, 0.0, 0.0], -2000.0, u, 110.0),
            face(FaceKind::Open, [2.0, 0.0, 0.0], 2000.0, u, 100.0),
        ];
        let m = momentum_balance(&faces, false);
        assert!((m.imbalance_percent - 100.0).abs() < 1e-9, "{m:?}");
        let report = DomainBalance {
            momentum: m,
            energy: EnergyBalance::NotComputed("x".into()),
        }
        .report();
        assert!(report.contains("no wallShearStress field"), "{report}");
        assert!(report.contains("imbalance 100.000 percent"), "{report}");
    }

    /// NUM-03: a frictionless constant-area adiabatic duct: the total enthalpy that enters
    /// leaves, to rounding; a heated one is out of balance by the heat.
    #[test]
    fn test_num_03_energy_balance_of_an_adiabatic_duct_closes() {
        let cp = 1005.0;
        let mk = |phi: f64, t: f64, u: f64| BoundaryFaceState {
            temperature: Some(t),
            ..face(
                FaceKind::Open,
                [phi.signum(), 0.0, 0.0],
                phi,
                [u, 0.0, 0.0],
                1e5,
            )
        };
        // Inflow 2 kg/s at 300 K, 100 m/s; out at 300 K, 100 m/s.
        let closed = energy_balance(&[mk(-2.0, 300.0, 100.0), mk(2.0, 300.0, 100.0)], cp);
        let EnergyBalance::Computed {
            inflow,
            outflow,
            imbalance_percent,
        } = closed
        else {
            panic!("computed")
        };
        assert!((inflow - 2.0 * (cp * 300.0 + 5000.0)).abs() < 1e-6);
        assert_eq!(inflow, outflow);
        assert_eq!(imbalance_percent, 0.0);
        // Heating by 1 K adds 2*cp W: 2010 W of 603 kW is 0.33 percent.
        let heated = energy_balance(&[mk(-2.0, 300.0, 100.0), mk(2.0, 301.0, 100.0)], cp);
        let EnergyBalance::Computed {
            imbalance_percent, ..
        } = heated
        else {
            panic!("computed")
        };
        assert!(
            (imbalance_percent - 2.0 * cp / (2.0 * (cp * 301.0 + 5000.0)) * 100.0).abs() < 1e-9
        );
        // No temperature on an open patch: not computed, with the next action.
        let no_t = energy_balance(
            &[face(FaceKind::Open, [1.0, 0.0, 0.0], 1.0, [0.0; 3], 1.0)],
            cp,
        );
        match no_t {
            EnergyBalance::NotComputed(why) => assert!(why.contains("Run a compressible"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn test_num_03_patch_vector_values_read_uniform_and_lists() {
        let text = "boundaryField\n{\n    inlet\n    {\n        type fixedValue;\n        value uniform (1 2 3);\n    }\n    outlet\n    {\n        type zeroGradient;\n        value nonuniform List<vector> 2((1 0 0) (2 0 0));\n    }\n}\n";
        assert_eq!(
            patch_vectors(text, "inlet", 2),
            Some(vec![[1.0, 2.0, 3.0]; 2])
        );
        assert_eq!(
            patch_vectors(text, "outlet", 2),
            Some(vec![[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]])
        );
        assert_eq!(patch_vectors(text, "wall", 2), None);
    }
}
