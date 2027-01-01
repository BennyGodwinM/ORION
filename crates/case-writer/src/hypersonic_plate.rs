//! ADV-04: a laminar flat plate at hypersonic speed (Mach 6 by default) with an isothermal wall,
//! solved by `rhoCentralFoam`, and its wall heat flux and Stanton number against Eckert's
//! reference-temperature method.
//!
//! The case is 2D: a short slip lead-in so the leading edge sees the undisturbed stream, then the
//! plate (no-slip wall at a fixed temperature), 4 patches `inlet`, `top`, `outlet`, `slip` and
//! `plate`. The `wallHeatFlux` function object writes the heat flux into the wall (W/m^2) on the
//! plate at the last time.
//!
//! Eckert (1955), laminar: the reference temperature
//! `T* = Te + 0.5 (Tw - Te) + 0.22 (Taw - Te)` with the adiabatic wall temperature
//! `Taw = Te (1 + r (gamma - 1)/2 Me^2)`, `r = Pr*^(1/2)`, gives the flat-plate Stanton number
//! `St = 0.332 Pr*^(-2/3) (rho*/rhoe) / sqrt(Re*_x)` with `Re*_x = rho* Ue x / mu*` and
//! `rho* = pe / (R T*)`, and the heat flux `q = St rhoe Ue cp (Taw - Tw)`.

use crate::gas_properties::{Energy, GasModel};
use std::path::Path;

/// The hypersonic plate case (SI units).
#[derive(Clone, Debug, PartialEq)]
pub struct HypersonicPlateSpec {
    pub mach: f64,
    /// Freestream static temperature, K.
    pub temperature_k: f64,
    /// Freestream static pressure, Pa.
    pub pressure_pa: f64,
    /// Wall temperature, K.
    pub wall_temperature_k: f64,
    /// Plate length, m.
    pub plate_length_m: f64,
    /// Slip lead-in ahead of the plate, m.
    pub lead_in_m: f64,
    /// Domain height, m.
    pub height_m: f64,
    /// Cells along the plate, and across the height.
    pub plate_cells: u32,
    pub height_cells: u32,
    /// Ratio of the largest to the smallest cell height (grading towards the wall).
    pub wall_grading: f64,
    /// Run length in plate transits at the freestream speed.
    pub transits: f64,
    pub max_courant: f64,
    /// Air with constant viscosity and Prandtl number (the same physics as an SU2 run with a
    /// constant-viscosity model, INT-11) instead of Sutherland's law.
    pub constant_properties: bool,
}

impl Default for HypersonicPlateSpec {
    /// Mach 6 at 20 km (216.65 K, 5529 Pa), wall at 300 K, a 0.1 m plate: laminar to the end
    /// (Re_L about 1e6).
    fn default() -> Self {
        HypersonicPlateSpec {
            mach: 6.0,
            temperature_k: 216.65,
            pressure_pa: 5529.0,
            wall_temperature_k: 300.0,
            plate_length_m: 0.1,
            lead_in_m: 0.005,
            height_m: 0.04,
            plate_cells: 150,
            height_cells: 100,
            wall_grading: 50.0,
            transits: 10.0,
            max_courant: 0.2,
            constant_properties: false,
        }
    }
}

/// The default gas: air, Sutherland viscosity, constant Cp (gamma 1.4).
pub fn gas() -> GasModel {
    GasModel::air_sutherland()
}

impl HypersonicPlateSpec {
    /// The case's gas: Sutherland air, or air with constant viscosity and Prandtl number.
    pub fn gas(&self) -> GasModel {
        if self.constant_properties {
            GasModel::air_constant()
        } else {
            gas()
        }
    }

    pub fn speed_m_s(&self) -> f64 {
        self.mach * self.gas().speed_of_sound(self.temperature_k)
    }

    pub fn density_kg_m3(&self) -> f64 {
        self.pressure_pa / (self.gas().gas_constant() * self.temperature_k)
    }

    pub fn end_time_s(&self) -> f64 {
        self.transits * self.plate_length_m / self.speed_m_s()
    }

    /// Height of the cell at the wall, m.
    pub fn wall_cell_m(&self) -> f64 {
        let n = f64::from(self.height_cells);
        let r = self.wall_grading.powf(1.0 / (n - 1.0));
        if (r - 1.0).abs() < 1e-12 {
            self.height_m / n
        } else {
            self.height_m * (r - 1.0) / (r.powf(n) - 1.0)
        }
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        let lowest = if self.constant_properties { 1.5 } else { 3.0 };
        if !(self.mach.is_finite() && self.mach >= lowest) {
            out.push(if self.constant_properties {
                ui_text::tr!("case_writer.hypersonic_plate.the_mach_number_must_be_at").into()
            } else {
                ui_text::tr!("case_writer.hypersonic_plate.the_mach_number_must_be_at_2").into()
            });
        }
        if ![
            self.temperature_k,
            self.pressure_pa,
            self.wall_temperature_k,
            self.plate_length_m,
            self.lead_in_m,
            self.height_m,
            self.transits,
        ]
        .into_iter()
        .all(pos)
        {
            out.push(
                ui_text::tr!(
                    "case_writer.hypersonic_plate.temperatures_pressure_lengths_and_the_run"
                )
                .into(),
            );
        }
        if self.plate_cells < 10 || self.height_cells < 10 || self.wall_grading < 1.0 {
            out.push(
                ui_text::tr!("case_writer.hypersonic_plate.use_at_least_10_cells_along").into(),
            );
        }
        if !(self.max_courant > 0.0 && self.max_courant <= 0.5) {
            out.push(
                ui_text::tr!("case_writer.hypersonic_plate.the_courant_limit_must_be_above").into(),
            );
        }
        out
    }
}

/// The Eckert reference-temperature result at one station.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EckertPoint {
    pub x_m: f64,
    /// Reference temperature, K.
    pub t_ref_k: f64,
    pub stanton: f64,
    /// Heat flux into the wall, W/m^2.
    pub heat_flux_w_m2: f64,
}

/// Eckert's laminar flat-plate heat flux and Stanton number at `x` metres from the leading edge.
pub fn eckert(spec: &HypersonicPlateSpec, x_m: f64) -> EckertPoint {
    let g = spec.gas();
    let (te, tw) = (spec.temperature_k, spec.wall_temperature_k);
    let gamma = g.gamma(te);
    let cp = g.cp(te);
    let ue = spec.speed_m_s();
    let rho_e = spec.density_kg_m3();
    let pr_at = |t: f64| g.cp(t) * g.viscosity(t) / g.conductivity(t);
    // The reference temperature depends on the recovery factor, which depends on Pr* at it:
    // iterate (it settles in a few passes).
    let mut t_ref = te;
    for _ in 0..30 {
        let r = pr_at(t_ref).sqrt();
        let t_aw = te * (1.0 + r * 0.5 * (gamma - 1.0) * spec.mach * spec.mach);
        t_ref = te + 0.5 * (tw - te) + 0.22 * (t_aw - te);
    }
    let pr = pr_at(t_ref);
    let t_aw = te * (1.0 + pr.sqrt() * 0.5 * (gamma - 1.0) * spec.mach * spec.mach);
    let rho_ref = spec.pressure_pa / (g.gas_constant() * t_ref);
    let re_ref = rho_ref * ue * x_m / g.viscosity(t_ref);
    let stanton = 0.332 * pr.powf(-2.0 / 3.0) * (rho_ref / rho_e) / re_ref.sqrt();
    EckertPoint {
        x_m,
        t_ref_k: t_ref,
        stanton,
        heat_flux_w_m2: stanton * rho_e * ue * cp * (t_aw - tw),
    }
}

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

fn write(dir: &Path, rel: &str, class: &str, body: &str) -> Result<(), String> {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ui_text::tr!(
                "case_writer.hypersonic_plate.could_not_create_the_folder_for",
                rel = rel,
                kind = e.kind()
            )
        })?;
    }
    let object = path.file_name().unwrap().to_string_lossy().to_string();
    std::fs::write(&path, format!("{}{body}", header(class, &object))).map_err(|e| {
        ui_text::tr!(
            "case_writer.hypersonic_plate.could_not_write_choose_a_folder",
            rel = rel,
            kind = e.kind()
        )
    })
}

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh`,
/// `rhoCentralFoam` and `postProcess -func writeCellCentres -latestTime` afterwards.
pub fn write_hypersonic_plate(dir: &Path, spec: &HypersonicPlateSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let (a, l, h) = (spec.lead_in_m, spec.plate_length_m, spec.height_m);
    let w = 1e-3; // thickness of the 2D slab
    let nl = ((f64::from(spec.plate_cells) * a / l).round() as u32).max(4);
    let (np, ny) = (spec.plate_cells, spec.height_cells);
    let gr = spec.wall_grading;
    let u = spec.speed_m_s();
    let (p, t, tw) = (
        spec.pressure_pa,
        spec.temperature_k,
        spec.wall_temperature_k,
    );
    let end = spec.end_time_s();
    let sound = spec.gas().speed_of_sound(tw.max(t));
    let dt0 = 0.1 * spec.max_courant * spec.wall_cell_m() / (u + sound);
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n    (-{a} 0 0) (0 0 0) ({l} 0 0) ({l} {h} 0) (0 {h} 0) (-{a} {h} 0)\n    (-{a} 0 {w}) (0 0 {w}) ({l} 0 {w}) ({l} {h} {w}) (0 {h} {w}) (-{a} {h} {w})\n);\n\
             blocks\n(\n    hex (0 1 4 5 6 7 10 11) ({nl} {ny} 1) simpleGrading (1 {gr} 1)\n    hex (1 2 3 4 7 8 9 10) ({np} {ny} 1) simpleGrading (1 {gr} 1)\n);\n\
             boundary\n(\n    inlet {{ type patch; faces ((0 6 11 5)); }}\n    top {{ type patch; faces ((5 11 10 4) (4 10 9 3)); }}\n    outlet {{ type patch; faces ((2 3 9 8)); }}\n    slip {{ type symmetryPlane; faces ((0 1 7 6)); }}\n    plate {{ type wall; faces ((1 2 8 7)); }}\n    frontAndBack {{ type empty; faces ((0 5 4 1) (6 7 10 11) (1 4 3 2) (7 8 9 10)); }}\n);\n"
        ),
    ))?;
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     rhoCentralFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end:e};\ndeltaT          {dt0:e};\nwriteControl    adjustableRunTime;\nwriteInterval   {end:e};\nadjustTimeStep  yes;\nmaxCo           {co};\nmaxDeltaT       1;\npurgeWrite      2;\nwriteFormat     ascii;\nwritePrecision  10;\ntimeFormat      general;\ntimePrecision   10;\nrunTimeModifiable false;\n\nfunctions\n{{\n    wallHeatFlux1\n    {{\n        type            wallHeatFlux;\n        libs            (fieldFunctionObjects);\n        patches         (plate);\n        writeControl    onEnd;\n    }}\n    plate_forces\n    {{\n        type            forces;\n        libs            (forces);\n        patches         (plate);\n        rho             rho;\n        CofR            (0 0 0);\n        writeControl    timeStep;\n        writeInterval   10;\n    }}\n}}\n",
            co = spec.max_courant,
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        "fluxScheme      Kurganov;\nddtSchemes { default Euler; }\ngradSchemes { default Gauss linear; }\ndivSchemes { default none; div(tauMC) Gauss linear; }\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes\n{\n    default         linear;\n    reconstruct(rho) vanLeer;\n    reconstruct(U)  vanLeerV;\n    reconstruct(T)  vanLeer;\n}\nsnGradSchemes { default corrected; }\n",
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    \"(rho|rhoU|rhoE)\" { solver diagonal; }\n    U { solver smoothSolver; smoother GaussSeidel; nSweeps 2; tolerance 1e-9; relTol 0.01; }\n    \"(e|h)\" { solver smoothSolver; smoother GaussSeidel; nSweeps 2; tolerance 1e-10; relTol 0.01; }\n}\n",
    ))?;
    one(write(
        dir,
        "constant/thermophysicalProperties",
        "dictionary",
        &spec
            .gas()
            .thermophysical_body(Energy::SensibleInternalEnergy)
            .map_err(|e| vec![e])?,
    ))?;
    for name in ["momentumTransport", "turbulenceProperties"] {
        one(write(
            dir,
            &format!("constant/{name}"),
            "dictionary",
            "simulationType laminar;\n",
        ))?;
    }
    let sides = "    frontAndBack { type empty; }\n";
    one(write(
        dir,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform ({u} 0 0);\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform ({u} 0 0); }}\n    top {{ type zeroGradient; }}\n    outlet {{ type zeroGradient; }}\n    slip {{ type symmetryPlane; }}\n    plate {{ type noSlip; }}\n{sides}}}\n"
        ),
    ))?;
    one(write(
        dir,
        "0/p",
        "volScalarField",
        &format!(
            "dimensions      [1 -1 -2 0 0 0 0];\ninternalField   uniform {p};\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform {p}; }}\n    top {{ type zeroGradient; }}\n    outlet {{ type zeroGradient; }}\n    slip {{ type symmetryPlane; }}\n    plate {{ type zeroGradient; }}\n{sides}}}\n"
        ),
    ))?;
    one(write(
        dir,
        "0/T",
        "volScalarField",
        &format!(
            "dimensions      [0 0 0 1 0 0 0];\ninternalField   uniform {t};\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform {t}; }}\n    top {{ type zeroGradient; }}\n    outlet {{ type zeroGradient; }}\n    slip {{ type symmetryPlane; }}\n    plate {{ type fixedValue; value uniform {tw}; }}\n{sides}}}\n"
        ),
    ))?;
    Ok(())
}

/// The values of a written field on one patch: scalars (`List<scalar>`) or vectors
/// (`List<vector>`, `(x y z)` per line), or one value for a `uniform` patch.
fn patch_block<'a>(text: &'a str, patch: &str) -> Result<&'a str, String> {
    let b = text.find("boundaryField").ok_or(ui_text::tr!(
        "case_writer.hypersonic_plate.the_field_has_no_boundaryfield_run"
    ))?;
    let key = format!("\n    {patch}\n");
    let start = text[b..]
        .find(&key)
        .map(|i| b + i + key.len())
        .ok_or_else(|| {
            ui_text::tr!(
                "case_writer.hypersonic_plate.the_field_has_no_patch_check",
                patch = patch
            )
        })?;
    let end = text[start..]
        .find("\n    }")
        .map(|i| start + i)
        .unwrap_or(text.len());
    Ok(&text[start..end])
}

/// The `value` list of a scalar field on `patch`.
pub fn patch_scalars(text: &str, patch: &str) -> Result<Vec<f64>, String> {
    let block = patch_block(text, patch)?;
    let at = block.find("value").ok_or_else(|| {
        ui_text::tr!(
            "case_writer.hypersonic_plate.the_patch_has_no_value_run",
            patch = patch
        )
    })?;
    let rest = &block[at..];
    let first = rest.lines().next().unwrap_or("");
    if first.contains("uniform") && !first.contains("nonuniform") {
        let v = first
            .split_whitespace()
            .nth(2)
            .map(|s| s.trim_end_matches(';'))
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| {
                ui_text::tr!(
                    "case_writer.hypersonic_plate.the_value_is_not_a_number",
                    patch = patch
                )
            })?;
        return Ok(vec![v]);
    }
    let open = rest.find("\n(").ok_or_else(|| {
        ui_text::tr!(
            "case_writer.hypersonic_plate.the_value_is_not_a_list",
            patch = patch
        )
    })?;
    Ok(rest[open + 2..]
        .lines()
        .map(str::trim)
        .take_while(|l| *l != ")" && !l.starts_with(");"))
        .filter_map(|l| l.parse().ok())
        .collect())
}

/// The `value` list of a vector field on `patch`.
pub fn patch_vectors(text: &str, patch: &str) -> Result<Vec<[f64; 3]>, String> {
    let block = patch_block(text, patch)?;
    let at = block.find("value").ok_or_else(|| {
        ui_text::tr!(
            "case_writer.hypersonic_plate.the_patch_has_no_value_run",
            patch = patch
        )
    })?;
    let rest = &block[at..];
    let open = rest.find("\n(").ok_or_else(|| {
        ui_text::tr!(
            "case_writer.hypersonic_plate.the_value_is_not_a_list",
            patch = patch
        )
    })?;
    Ok(rest[open + 2..]
        .lines()
        .map(str::trim)
        .take_while(|l| *l != ")" && !l.starts_with(");"))
        .filter_map(|l| {
            let v: Vec<f64> = l
                .trim_start_matches('(')
                .trim_end_matches(')')
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            (v.len() == 3).then(|| [v[0], v[1], v[2]])
        })
        .collect())
}

/// One station of the result against Eckert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatFluxStation {
    pub x_m: f64,
    pub q_w_m2: f64,
    pub stanton: f64,
    pub eckert_q_w_m2: f64,
    pub eckert_stanton: f64,
}

impl HeatFluxStation {
    pub fn error_percent(&self) -> f64 {
        100.0 * (self.q_w_m2 / self.eckert_q_w_m2 - 1.0)
    }
}

/// The heat flux of the solved case against Eckert's, from the plate's `wallHeatFlux` and face
/// centres `C` (written by `postProcess -func writeCellCentres`) in time folder `time`.
pub fn heat_flux_stations(
    dir: &Path,
    time: &str,
    spec: &HypersonicPlateSpec,
) -> Result<Vec<HeatFluxStation>, String> {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(time).join(f)).map_err(|e| {
            ui_text::tr!(
                "case_writer.hypersonic_plate.could_not_read_run_rhocentralfoam_and",
                time = time,
                f = f,
                kind = e.kind()
            )
        })
    };
    let q = patch_scalars(&read("wallHeatFlux")?, "plate")?;
    let c = patch_vectors(&read("C")?, "plate")?;
    if q.len() != c.len() || q.is_empty() {
        return Err(ui_text::tr!(
            "case_writer.hypersonic_plate.the_plate_has_heat_flux_values",
            q = q.len(),
            c = c.len()
        ));
    }
    let cp = spec.gas().cp(spec.temperature_k);
    let rho_u = spec.density_kg_m3() * spec.speed_m_s();
    Ok(q.iter()
        .zip(&c)
        .map(|(&q, c)| {
            let e = eckert(spec, c[0].max(1e-9));
            // OpenFOAM's wallHeatFlux is the flux out of the wall into the fluid: heating the
            // wall gives a negative value there, so the magnitude is compared.
            let q = q.abs();
            let t_aw_minus_tw = e.heat_flux_w_m2 / (e.stanton * rho_u * cp);
            HeatFluxStation {
                x_m: c[0],
                q_w_m2: q,
                stanton: q / (rho_u * cp * t_aw_minus_tw),
                eckert_q_w_m2: e.heat_flux_w_m2,
                eckert_stanton: e.stanton,
            }
        })
        .collect())
}

/// The mean absolute error, percent, over the stations from `from_fraction` of the plate on
/// (the leading-edge region is dominated by the viscous interaction and is left out).
pub fn mean_error_percent(
    stations: &[HeatFluxStation],
    spec: &HypersonicPlateSpec,
    from_fraction: f64,
) -> Option<f64> {
    let kept: Vec<f64> = stations
        .iter()
        .filter(|s| s.x_m >= from_fraction * spec.plate_length_m)
        .map(|s| s.error_percent().abs())
        .collect();
    (!kept.is_empty()).then(|| kept.iter().sum::<f64>() / kept.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_04_default_case_is_valid_and_laminar() {
        let s = HypersonicPlateSpec::default();
        assert!(s.problems().is_empty());
        let re =
            s.density_kg_m3() * s.speed_m_s() * s.plate_length_m / gas().viscosity(s.temperature_k);
        assert!(re > 5e5 && re < 2e6, "Re_L {re}");
        // The wall cell resolves the boundary layer at 1 cm: well under a tenth of it.
        assert!(s.wall_cell_m() < 5e-5);
    }

    #[test]
    fn adv_04_eckert_falls_with_the_square_root_of_x_and_is_hot_at_mach_6() {
        let s = HypersonicPlateSpec::default();
        let (a, b) = (eckert(&s, 0.025), eckert(&s, 0.1));
        assert!((a.heat_flux_w_m2 / b.heat_flux_w_m2 - 2.0).abs() < 1e-9);
        assert!((a.stanton / b.stanton - 2.0).abs() < 1e-9);
        // The reference temperature lies between the wall and the recovery temperature.
        assert!(b.t_ref_k > 300.0 && b.t_ref_k < 1300.0);
        assert!(
            b.heat_flux_w_m2 > 1e4 && b.heat_flux_w_m2 < 1e6,
            "{}",
            b.heat_flux_w_m2
        );
    }

    #[test]
    fn adv_04_invalid_inputs_name_the_fix() {
        let s = HypersonicPlateSpec {
            mach: 1.5,
            ..HypersonicPlateSpec::default()
        };
        assert!(s.problems()[0].contains("at least 3"));
        let s = HypersonicPlateSpec {
            max_courant: 0.9,
            ..HypersonicPlateSpec::default()
        };
        assert!(s.problems()[0].contains("Courant"));
    }

    #[test]
    fn adv_04_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-adv04-unit-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_hypersonic_plate(&dir, &HypersonicPlateSpec::default()).unwrap();
        let cd = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(cd.contains("application     rhoCentralFoam;") && cd.contains("wallHeatFlux"));
        let t = std::fs::read_to_string(dir.join("0/T")).unwrap();
        assert!(t.contains("plate { type fixedValue; value uniform 300; }"));
        let bm = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(bm.contains("(150 100 1) simpleGrading (1 50 1)"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_04_patch_lists_are_read() {
        let text = "boundaryField\n{\n    inlet\n    {\n        type fixedValue;\n        value uniform 5;\n    }\n    plate\n    {\n        type calculated;\n        value nonuniform List<scalar> \n3\n(\n-1.5\n-2.5e3\n-3\n)\n;\n    }\n}\n";
        assert_eq!(
            patch_scalars(text, "plate").unwrap(),
            vec![-1.5, -2500.0, -3.0]
        );
        assert_eq!(patch_scalars(text, "inlet").unwrap(), vec![5.0]);
        assert!(patch_scalars(text, "outlet")
            .unwrap_err()
            .contains("no outlet patch"));
        let v = "boundaryField\n{\n    plate\n    {\n        type calculated;\n        value nonuniform List<vector> \n2\n(\n(0.1 0 0)\n(0.2 0 0.001)\n)\n;\n    }\n}\n";
        assert_eq!(
            patch_vectors(v, "plate").unwrap(),
            vec![[0.1, 0.0, 0.0], [0.2, 0.0, 0.001]]
        );
    }
}
