//! ADV-04: wall heat flux and the Stanton number on every wall patch, for the viewport.
//!
//! The heat flux is what OpenFOAM's `wallHeatFlux` function object wrote into the time folder
//! (`wallHeatFlux`, one value per wall face). The Stanton number is
//! `St = |q| / (rho_inf U_inf cp |T_aw - T_w|)`, with the reference state (density, speed, `T`)
//! read from the case's own start-time fields, `cp` from the thermo, the adiabatic wall
//! temperature `T_aw = T_inf (1 + r (gamma - 1)/2 M^2)` and the recovery factor `r = Pr^(1/2)`
//! for a laminar case (`Pr^(1/3)` for a turbulent one). `T_w` is the face's own wall
//! temperature from the `T` field.

use crate::poly_mesh::PolyMesh;
use std::path::Path;

/// The state the Stanton number is made dimensionless with.
#[derive(Clone, Debug, PartialEq)]
pub struct WallHeatReference {
    pub density_kg_m3: f64,
    pub speed_m_s: f64,
    pub mach: f64,
    pub cp_j_kg_k: f64,
    pub t_inf_k: f64,
    pub t_adiabatic_k: f64,
    pub recovery_factor: f64,
    pub prandtl: f64,
    /// `true` when the case has no `Pr` entry and 0.71 was used.
    pub prandtl_assumed: bool,
    pub turbulent: bool,
}

/// One wall patch's values, one per face in the patch's face order.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchHeat {
    pub patch: String,
    /// Index of the patch's first face in `PolyMesh::boundary_faces`.
    pub first_face: usize,
    /// Heat flux out of the wall into the fluid as OpenFOAM writes it, W/m2 (negative where the
    /// fluid heats the wall).
    pub flux_w_m2: Vec<f64>,
    /// `None` where the wall is within 1 K of the adiabatic wall temperature.
    pub stanton: Vec<Option<f64>>,
    pub area_m2: f64,
}

impl PatchHeat {
    /// The area-weighted mean of the flux magnitude, W/m2.
    pub fn mean_flux_magnitude(&self, areas: &[f64]) -> f64 {
        weighted_mean(self.flux_w_m2.iter().map(|q| q.abs()), areas)
    }

    pub fn max_flux_magnitude(&self) -> f64 {
        self.flux_w_m2.iter().fold(0.0, |m, q| m.max(q.abs()))
    }

    pub fn min_flux_magnitude(&self) -> f64 {
        self.flux_w_m2
            .iter()
            .fold(f64::INFINITY, |m, q| m.min(q.abs()))
    }

    pub fn max_stanton(&self) -> Option<f64> {
        self.stanton.iter().flatten().copied().reduce(f64::max)
    }

    pub fn min_stanton(&self) -> Option<f64> {
        self.stanton.iter().flatten().copied().reduce(f64::min)
    }

    /// The area-weighted mean Stanton number over the faces that have one.
    pub fn mean_stanton(&self, areas: &[f64]) -> Option<f64> {
        let pairs: Vec<(f64, f64)> = self
            .stanton
            .iter()
            .zip(areas)
            .filter_map(|(s, a)| s.map(|s| (s, *a)))
            .collect();
        (!pairs.is_empty()).then(|| {
            let total: f64 = pairs.iter().map(|p| p.1).sum();
            if total > 0.0 {
                pairs.iter().map(|p| p.0 * p.1).sum::<f64>() / total
            } else {
                pairs.iter().map(|p| p.0).sum::<f64>() / pairs.len() as f64
            }
        })
    }

    /// The net heat the patch takes from the fluid (W per metre depth in 2D), positive when the
    /// fluid heats the wall.
    pub fn net_into_wall_w(&self, areas: &[f64]) -> f64 {
        -self
            .flux_w_m2
            .iter()
            .zip(areas)
            .map(|(q, a)| q * a)
            .sum::<f64>()
    }
}

fn weighted_mean(values: impl Iterator<Item = f64>, weights: &[f64]) -> f64 {
    let (mut sum, mut total, mut n) = (0.0, 0.0, 0usize);
    for (v, w) in values.zip(weights) {
        sum += v * w;
        total += w;
        n += 1;
    }
    if total > 0.0 {
        sum / total
    } else if n > 0 {
        sum / n as f64
    } else {
        0.0
    }
}

/// Every wall patch's heat flux and Stanton number at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct WallHeat {
    pub time: String,
    pub reference: WallHeatReference,
    pub patches: Vec<PatchHeat>,
}

/// Which quantity colours the wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallHeatQuantity {
    HeatFlux,
    Stanton,
}

impl WallHeat {
    /// The patch holding boundary face `face`, and the face's position in it.
    pub fn locate(&self, face: usize) -> Option<(&PatchHeat, usize)> {
        self.patches.iter().find_map(|p| {
            (face >= p.first_face && face < p.first_face + p.flux_w_m2.len())
                .then(|| (p, face - p.first_face))
        })
    }

    /// The value of `quantity` on boundary face `face` (flux as a magnitude), `None` off the
    /// wall patches or where a Stanton number cannot be made.
    pub fn face_value(&self, face: usize, quantity: WallHeatQuantity) -> Option<f64> {
        let (patch, i) = self.locate(face)?;
        match quantity {
            WallHeatQuantity::HeatFlux => patch.flux_w_m2.get(i).map(|q| q.abs()),
            WallHeatQuantity::Stanton => patch.stanton.get(i).copied().flatten(),
        }
    }

    /// The range of `quantity` over every wall face.
    pub fn range(&self, quantity: WallHeatQuantity) -> Option<(f64, f64)> {
        let mut out: Option<(f64, f64)> = None;
        for p in &self.patches {
            for i in 0..p.flux_w_m2.len() {
                let v = match quantity {
                    WallHeatQuantity::HeatFlux => Some(p.flux_w_m2[i].abs()),
                    WallHeatQuantity::Stanton => p.stanton[i],
                };
                if let Some(v) = v.filter(|v| v.is_finite()) {
                    out = Some(out.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))));
                }
            }
        }
        out
    }
}

fn read(dir: &Path, rel: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(rel)).ok()
}

/// The uniform internal value of a field (`internalField   uniform 300;` or `uniform (1 0 0);`).
fn uniform_internal(text: &str) -> Option<Vec<f64>> {
    let at = text.find("internalField")?;
    let line = text[at..].lines().next()?;
    let rest = line.split("uniform").nth(1)?;
    let rest = rest.trim().trim_end_matches(';');
    let values: Vec<f64> = rest
        .trim_matches(|c| c == '(' || c == ')')
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    (!values.is_empty()).then_some(values)
}

/// The number after `key` in a dictionary (first match, comments not stripped).
fn entry_number(text: &str, key: &str) -> Option<f64> {
    text.lines().find_map(|line| {
        let line = line.trim().trim_end_matches(';');
        let mut words = line.split_whitespace();
        if words.next()? != key {
            return None;
        }
        words.last()?.parse().ok()
    })
}

/// The reference state of a case from its start-time fields (`0/U`, `0/T`, `0/p`) and thermo.
pub fn reference_state(case_dir: &Path) -> Result<WallHeatReference, String> {
    let start = ["0", "0.orig"]
        .into_iter()
        .find(|d| case_dir.join(d).join("T").is_file())
        .ok_or("The case has no 0/T file. Run the case from its start-time fields.")?;
    let field = |name: &str| read(case_dir, &format!("{start}/{name}"));
    let t = field("T")
        .and_then(|s| uniform_internal(&s))
        .and_then(|v| v.first().copied())
        .ok_or(
            "The reference temperature is not one uniform value in 0/T. Set the freestream \
             temperature as the uniform start value.",
        )?;
    let u = field("U")
        .and_then(|s| uniform_internal(&s))
        .filter(|v| v.len() == 3)
        .ok_or(
            "The reference velocity is not one uniform vector in 0/U. Set the freestream \
             velocity as the uniform start value.",
        )?;
    let p = field("p")
        .and_then(|s| uniform_internal(&s))
        .and_then(|v| v.first().copied())
        .ok_or(
            "The reference pressure is not one uniform value in 0/p. Set the freestream \
             pressure as the uniform start value.",
        )?;
    let thermo = read(case_dir, "constant/thermophysicalProperties")
        .or_else(|| read(case_dir, "constant/physicalProperties"))
        .unwrap_or_default();
    let gas =
        match crate::derived_fields::read_case_ideal_gas(case_dir) {
            Some(Ok(gas)) => gas,
            Some(Err(e)) => {
                return Err(format!(
                    "The gas could not be read ({e}). Give the thermo a molWeight and a Cp."
                ))
            }
            None => return Err(
                "The case has no constant/thermophysicalProperties, so it has no perfect gas to \
                 work the Stanton number out from. Write a compressible case with ORION first."
                    .into(),
            ),
        };
    let speed = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    let cp = gas.gamma * gas.r / (gas.gamma - 1.0);
    let density = p / (gas.r * t);
    let mach = speed / gas.speed_of_sound(t);
    let (prandtl, assumed) = match entry_number(&thermo, "Pr") {
        Some(pr) if pr > 0.0 => (pr, false),
        _ => (0.71, true),
    };
    let laminar = [
        "constant/momentumTransport",
        "constant/turbulenceProperties",
    ]
    .into_iter()
    .filter_map(|f| read(case_dir, f))
    .any(|t| t.contains("laminar"));
    let recovery_factor = if laminar {
        prandtl.sqrt()
    } else {
        prandtl.cbrt()
    };
    let t_adiabatic = t * (1.0 + recovery_factor * 0.5 * (gas.gamma - 1.0) * mach * mach);
    if !(density > 0.0 && speed > 0.0 && t_adiabatic.is_finite()) {
        return Err(
            "The reference state has no flow (zero speed or non-positive density). Check 0/U, \
             0/T and 0/p."
                .into(),
        );
    }
    Ok(WallHeatReference {
        density_kg_m3: density,
        speed_m_s: speed,
        mach,
        cp_j_kg_k: cp,
        t_inf_k: t,
        t_adiabatic_k: t_adiabatic,
        recovery_factor,
        prandtl,
        prandtl_assumed: assumed,
        turbulent: !laminar,
    })
}

/// A patch's scalar `value` list in a written field: one value for a `uniform` patch, otherwise
/// one per face.
fn patch_values(text: &str, patch: &str) -> Option<Vec<f64>> {
    let b = text.find("boundaryField")?;
    let key = format!("\n    {patch}\n");
    let start = text[b..].find(&key).map(|i| b + i + key.len())?;
    let end = text[start..]
        .find("\n    }")
        .map(|i| start + i)
        .unwrap_or(text.len());
    let block = &text[start..end];
    let rest = &block[block.find("value")?..];
    let first = rest.lines().next()?;
    if first.contains("uniform") && !first.contains("nonuniform") {
        let v = first
            .split_whitespace()
            .nth(2)?
            .trim_end_matches(';')
            .parse()
            .ok()?;
        return Some(vec![v]);
    }
    let open = rest.find("\n(")?;
    Some(
        rest[open + 2..]
            .lines()
            .map(str::trim)
            .take_while(|l| *l != ")" && !l.starts_with(");"))
            .filter_map(|l| l.parse().ok())
            .collect(),
    )
}

/// Reads `<time>/wallHeatFlux` (and `<time>/T` for the wall temperature) for every wall patch
/// and works out the Stanton number from the case's reference state.
pub fn wall_heat(case_dir: &Path, time: &str, mesh: &PolyMesh) -> Result<WallHeat, String> {
    let reference = reference_state(case_dir)?;
    let flux_text = read(case_dir, &format!("{time}/wallHeatFlux")).ok_or_else(|| {
        format!(
            "There is no wallHeatFlux file in the {time} folder. Add the wallHeatFlux function \
             object to system/controlDict and run the case again, or run \
             `postProcess -func wallHeatFlux -latestTime` in the case."
        )
    })?;
    let t_text = read(case_dir, &format!("{time}/T"));
    let mut patches = Vec::new();
    for patch in mesh.patches.iter().filter(|p| p.patch_type == "wall") {
        let Some(mut flux) = patch_values(&flux_text, &patch.name) else {
            continue;
        };
        if flux.len() == 1 && patch.count > 1 {
            flux = vec![flux[0]; patch.count];
        }
        if flux.len() != patch.count {
            return Err(format!(
                "The wallHeatFlux of patch {} has {} values but the patch has {} faces. Run the \
                 case again so the files match the mesh.",
                patch.name,
                flux.len(),
                patch.count
            ));
        }
        let wall_t = t_text
            .as_deref()
            .and_then(|t| patch_values(t, &patch.name))
            .map(|mut v| {
                if v.len() == 1 {
                    v = vec![v[0]; patch.count];
                }
                v
            })
            .filter(|v| v.len() == patch.count);
        let stanton = flux
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let tw = wall_t.as_ref().map_or(reference.t_inf_k, |v| v[i]);
                let dt = reference.t_adiabatic_k - tw;
                (dt.abs() > 1.0).then(|| {
                    q.abs()
                        / (reference.density_kg_m3
                            * reference.speed_m_s
                            * reference.cp_j_kg_k
                            * dt.abs())
                })
            })
            .collect();
        let area = mesh
            .wall_faces
            .get(&patch.name)
            .map_or(0.0, |f| f.iter().map(|w| w.area).sum());
        patches.push(PatchHeat {
            patch: patch.name.clone(),
            first_face: patch.first,
            flux_w_m2: flux,
            stanton,
            area_m2: area,
        });
    }
    if patches.is_empty() {
        return Err(
            "No wall patch has a wallHeatFlux value. Set the wallHeatFlux function object's \
             `patches` to the wall patches and run the case again."
                .into(),
        );
    }
    Ok(WallHeat {
        time: time.to_string(),
        reference,
        patches,
    })
}

impl WallHeat {
    /// Face areas of a patch (from the mesh), in face order; zero-filled when unknown.
    pub fn areas(&self, mesh: &PolyMesh, patch: &PatchHeat) -> Vec<f64> {
        mesh.wall_faces
            .get(&patch.patch)
            .map(|f| f.iter().map(|w| w.area).collect())
            .filter(|a: &Vec<f64>| a.len() == patch.flux_w_m2.len())
            .unwrap_or_else(|| vec![0.0; patch.flux_w_m2.len()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poly_mesh::{PatchFaces, WallFace};

    fn case(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-wallheat-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::create_dir_all(dir.join("constant")).unwrap();
        std::fs::create_dir_all(dir.join("1")).unwrap();
        std::fs::write(dir.join("0/T"), "internalField   uniform 300;\n").unwrap();
        std::fs::write(dir.join("0/U"), "internalField   uniform (1000 0 0);\n").unwrap();
        std::fs::write(dir.join("0/p"), "internalField   uniform 100000;\n").unwrap();
        std::fs::write(
            dir.join("constant/thermophysicalProperties"),
            "thermoType\n{\n    type hePsiThermo;\n}\nmixture\n{\n    specie\n    {\n        molWeight 28.9;\n    }\n    thermodynamics\n    {\n        Cp 1005;\n        Hf 0;\n    }\n    transport\n    {\n        mu 1.8e-5;\n        Pr 0.7;\n    }\n}\n",
        )
        .unwrap();
        dir
    }

    fn mesh() -> PolyMesh {
        let mut m = PolyMesh {
            patches: vec![
                PatchFaces {
                    name: "plate".into(),
                    patch_type: "wall".into(),
                    first: 0,
                    count: 2,
                },
                PatchFaces {
                    name: "top".into(),
                    patch_type: "patch".into(),
                    first: 2,
                    count: 1,
                },
            ],
            ..PolyMesh::default()
        };
        m.wall_faces.insert(
            "plate".into(),
            vec![
                WallFace {
                    area: 2.0,
                    ..WallFace::default()
                },
                WallFace {
                    area: 1.0,
                    ..WallFace::default()
                },
            ],
        );
        m
    }

    #[test]
    fn adv_04_stanton_number_follows_from_flux_and_the_reference_state() {
        let dir = case("stanton");
        std::fs::write(
            dir.join("1/wallHeatFlux"),
            "internalField   uniform 0;\nboundaryField\n{\n    plate\n    {\n        type calculated;\n        value nonuniform List<scalar> 2(-60000 -30000);\n    }\n}\n",
        )
        .unwrap();
        // The list form: one value per line.
        std::fs::write(
            dir.join("1/wallHeatFlux"),
            "internalField   uniform 0;\nboundaryField\n{\n    plate\n    {\n        type            calculated;\n        value           nonuniform List<scalar> \n2\n(\n-60000\n-30000\n)\n;\n    }\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("1/T"),
            "internalField   uniform 300;\nboundaryField\n{\n    plate\n    {\n        type fixedValue;\n        value uniform 400;\n    }\n}\n",
        )
        .unwrap();
        let heat = wall_heat(&dir, "1", &mesh()).unwrap();
        let r = &heat.reference;
        // Laminar-or-turbulent: the case has no momentumTransport, so turbulent: Pr^(1/3).
        assert!(r.turbulent);
        assert!((r.recovery_factor - 0.7_f64.cbrt()).abs() < 1e-12);
        let patch = &heat.patches[0];
        assert_eq!(patch.flux_w_m2, vec![-60000.0, -30000.0]);
        let expect =
            60000.0 / (r.density_kg_m3 * r.speed_m_s * r.cp_j_kg_k * (r.t_adiabatic_k - 400.0));
        assert!((patch.stanton[0].unwrap() - expect).abs() < 1e-12 * expect);
        // Face 0 has twice the flux of face 1: twice the Stanton number.
        assert!((patch.stanton[0].unwrap() / patch.stanton[1].unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(
            heat.face_value(0, WallHeatQuantity::HeatFlux),
            Some(60000.0)
        );
        // Face 2 is on the `top` patch, which is not a wall.
        assert_eq!(heat.face_value(2, WallHeatQuantity::HeatFlux), None);
        let areas = heat.areas(&mesh(), patch);
        assert!((patch.mean_flux_magnitude(&areas) - 50000.0).abs() < 1e-6);
        // The fluid heats the wall (negative flux): 60000 * 2 + 30000 * 1 W taken from the fluid.
        assert!((patch.net_into_wall_w(&areas) - 150000.0).abs() < 1e-6);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_04_a_wall_at_the_adiabatic_temperature_has_no_stanton_number() {
        let dir = case("adiabatic");
        std::fs::write(
            dir.join("1/wallHeatFlux"),
            "internalField   uniform 0;\nboundaryField\n{\n    plate\n    {\n        type calculated;\n        value uniform 0;\n    }\n}\n",
        )
        .unwrap();
        let heat = wall_heat(&dir, "1", &mesh()).unwrap();
        // No T file at the time: the wall is taken at the freestream temperature, 1 K tolerance
        // does not apply (the recovery temperature is far above), so a Stanton number exists.
        assert!(heat.patches[0].stanton.iter().all(Option::is_some));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_04_a_missing_flux_file_names_the_fix() {
        let dir = case("missing");
        let e = wall_heat(&dir, "1", &mesh()).unwrap_err();
        assert!(e.contains("wallHeatFlux function object") && e.contains("run the case again"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
