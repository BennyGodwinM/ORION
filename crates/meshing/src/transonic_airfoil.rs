//! ADV-12: a transonic airfoil case with a choice of a density-based or a pressure-based
//! solver, and the shock position read back from the result.
//!
//! The reference case is the inviscid NACA 0012 at Mach 0.8 and 1.25 degrees incidence of
//! Vassberg and Jameson, "In Pursuit of Grid Convergence for Two-Dimensional Euler Solutions",
//! J. Aircraft 47(4), 2010: a strong shock on the upper surface and a weak one on the lower,
//! continuum lift coefficient 0.35621 and drag coefficient 0.022685 (FLO82, Table 3).
//!
//! The solver choice:
//! - density-based (`rhoCentralFoam`, Kurganov-Tadmor central fluxes, van Leer limiter): made
//!   for shocks; explicit, so its time step is set by the acoustic speed in the smallest cell;
//! - pressure-based (`rhoPimpleFoam` with `transonic yes`: the pressure equation carries the
//!   convective term, so it captures shocks): implicit, the same solver family as the low-speed
//!   compressible cases, cheaper per unit of simulated time at larger Courant numbers.
//!
//! Both write the same O-grid (`block_mesh::o_grid_airfoil`), the same inviscid perfect gas
//! (ADV-03's `GasModel`, gamma 1.4) and the same freestream far field (`freestreamPressure`,
//! `freestreamVelocity`), so their shock positions can be compared directly.

use crate::block_mesh::{o_grid_airfoil, AirfoilOGrid, AIRFOIL_PATCH, OUTER_PATCH};
use case_writer::gas_properties::{Energy, GasModel, TransportLaw, RR};
use std::path::Path;

/// The reference lift coefficient (Vassberg and Jameson 2010, FLO82 continuum estimate).
pub const REFERENCE_CL: f64 = 0.356_209;
/// The reference drag coefficient (same source).
pub const REFERENCE_CD: f64 = 0.022_685;
/// The reference upper-surface shock position, x/c. Not from a located citation: Euler
/// solutions of this case are commonly reported with the upper shock near 62 percent chord.
/// ASSUMED, for Benny's review; replace it with a cited value when one is at hand.
pub const REFERENCE_UPPER_SHOCK_X_C: f64 = 0.62;
/// ADV-12.1 and ADV-12.2: the shock position must agree within this many chords (2 percent).
pub const SHOCK_TOLERANCE_X_C: f64 = 0.02;

/// The two solver choices of ADV-12.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransonicSolver {
    /// `rhoCentralFoam`.
    DensityBased,
    /// `rhoPimpleFoam` with `transonic yes`.
    PressureBased,
}

impl TransonicSolver {
    pub fn application(self) -> &'static str {
        match self {
            TransonicSolver::DensityBased => "rhoCentralFoam",
            TransonicSolver::PressureBased => "rhoPimpleFoam",
        }
    }

    /// The help text that explains the choice.
    pub fn help(self) -> &'static str {
        match self {
            TransonicSolver::DensityBased => {
                "Density-based (rhoCentralFoam): central fluxes made for shocks. It is \
                 explicit, so the smallest cell and the speed of sound set its time step. \
                 Choose it for strong shocks and supersonic flow, and when the shock position \
                 must be right on a modest mesh."
            }
            TransonicSolver::PressureBased => {
                "Pressure-based (rhoPimpleFoam, transonic): the pressure equation carries the \
                 flow's convection, so it captures shocks. It is implicit and takes larger time \
                 steps. Choose it for mostly subsonic flow with local shocks. It smears the shock \
                 and loses lift on a coarse mesh. On this case it needed three times the cells of \
                 the density-based solver to place the shock within 2 percent of the chord."
            }
        }
    }
}

/// The case inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct TransonicAirfoilSpec {
    pub mach: f64,
    pub alpha_deg: f64,
    /// Freestream static pressure, Pa.
    pub pressure_pa: f64,
    /// Freestream static temperature, K.
    pub temperature_k: f64,
    pub solver: TransonicSolver,
    pub mesh: AirfoilOGrid,
    /// Simulated time in chord transit times (chord / freestream speed).
    pub transits: f64,
    /// Courant limit of the adjustable time step.
    pub max_courant: f64,
}

impl TransonicAirfoilSpec {
    /// The reference case: NACA 0012, Mach 0.8, 1.25 degrees, 1 m chord, a 20-chord O-grid,
    /// 40 chord transits (the lift is still creeping up after 20: the start-up vortex leaves
    /// slowly). The density-based choice uses 24 576 cells; the pressure-based choice 73 728,
    /// because on 24 576 its upper shock sits 0.035 chord upstream (measured, real v2406).
    pub fn reference(solver: TransonicSolver) -> Self {
        TransonicAirfoilSpec {
            mach: 0.8,
            alpha_deg: 1.25,
            pressure_pa: 101_325.0,
            temperature_k: 300.0,
            solver,
            mesh: AirfoilOGrid {
                chord: 1.0,
                thickness: 0.12,
                outer_radius: 20.0,
                span: 0.1,
                radial_cells: match solver {
                    TransonicSolver::DensityBased => 64,
                    TransonicSolver::PressureBased => 96,
                },
                cells_per_sector: match solver {
                    TransonicSolver::DensityBased => 96,
                    TransonicSolver::PressureBased => 192,
                },
                radial_grading: 300.0,
            },
            transits: 40.0,
            max_courant: match solver {
                TransonicSolver::DensityBased => 0.5,
                TransonicSolver::PressureBased => 1.0,
            },
        }
    }

    /// The inviscid gas: air's molar mass with Cp = 3.5 R, so gamma is exactly 1.4.
    pub fn gas(&self) -> GasModel {
        let m = case_writer::gas_properties::AIR_MOL_WEIGHT;
        GasModel::perfect_gas(
            "inviscid air, gamma 1.4",
            m,
            3.5 * RR / m,
            TransportLaw::Constant {
                mu_pa_s: 0.0,
                prandtl: 1.0,
            },
        )
    }

    pub fn speed_m_s(&self) -> f64 {
        self.mach * self.gas().speed_of_sound(self.temperature_k)
    }

    pub fn density_kg_m3(&self) -> f64 {
        self.pressure_pa / (self.gas().gas_constant() * self.temperature_k)
    }

    pub fn end_time_s(&self) -> f64 {
        self.transits * self.mesh.chord / self.speed_m_s()
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !(self.mach > 0.5 && self.mach < 1.0) {
            out.push(format!(
                "Mach {} is not transonic. Enter a freestream Mach number from 0.5 to 1.",
                self.mach
            ));
        }
        if self.alpha_deg.is_nan() || self.alpha_deg.abs() > 10.0 {
            out.push(
                "The angle of attack must be within 10 degrees. Enter a smaller angle.".into(),
            );
        }
        for (v, what) in [
            (self.pressure_pa, "The freestream pressure"),
            (self.temperature_k, "The freestream temperature"),
            (self.transits, "The run length in chord transits"),
        ] {
            if !(v > 0.0 && v.is_finite()) {
                out.push(format!("{what} must be above 0. Enter a positive value."));
            }
        }
        if !(self.max_courant > 0.0 && self.max_courant <= 5.0) {
            out.push("The Courant limit must be above 0 and at most 5. Enter 0.5.".into());
        }
        if self.solver == TransonicSolver::DensityBased && self.max_courant > 0.5 {
            out.push(
                "rhoCentralFoam is explicit and unstable above a Courant number of about 0.5. \
                 Enter 0.5 or less."
                    .into(),
            );
        }
        if let Err(e) = o_grid_airfoil(&self.mesh) {
            out.push(e);
        }
        out
    }
}

/// What the written case predicts.
#[derive(Clone, Debug, PartialEq)]
pub struct TransonicSummary {
    pub speed_m_s: f64,
    pub cells: usize,
    pub end_time_s: f64,
}

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

fn write(dir: &Path, rel: &str, class: &str, body: &str) -> Result<(), String> {
    let path = dir.join(rel);
    let object = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Could not create the folder for {rel} ({}). Choose a folder you can write to.",
                e.kind()
            )
        })?;
    }
    std::fs::write(&path, format!("{}{body}", header(class, &object))).map_err(|e| {
        format!(
            "Could not write {rel} ({}). Choose a folder you can write to.",
            e.kind()
        )
    })
}

/// The `fvSchemes` of each solver.
pub fn fv_schemes(solver: TransonicSolver) -> &'static str {
    match solver {
        TransonicSolver::DensityBased => {
            "fluxScheme      Kurganov;\nddtSchemes { default Euler; }\ngradSchemes { default Gauss linear; }\ndivSchemes { default none; div(tauMC) Gauss linear; }\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes\n{\n    default         linear;\n    reconstruct(rho) vanLeer;\n    reconstruct(U)  vanLeerV;\n    reconstruct(T)  vanLeer;\n}\nsnGradSchemes { default corrected; }\n"
        }
        TransonicSolver::PressureBased => {
            "ddtSchemes { default Euler; }\ngradSchemes\n{\n    default         Gauss linear;\n    grad(U)         cellLimited Gauss linear 1;\n}\ndivSchemes\n{\n    default         none;\n    div(phi,U)      Gauss linearUpwind limited;\n    div(phi,e)      Gauss linearUpwind limited;\n    div(phi,K)      Gauss linearUpwind limited;\n    div(phi,Ekp)    Gauss linearUpwind limited;\n    div(phid,p)     Gauss limitedLinear 1;\n    div(phiv,p)     Gauss upwind;\n    div(((rho*nuEff)*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n"
        }
    }
}

/// The `fvSolution` of each solver.
pub fn fv_solution(solver: TransonicSolver) -> &'static str {
    match solver {
        TransonicSolver::DensityBased => {
            "solvers\n{\n    \"(rho|rhoU|rhoE)\" { solver diagonal; }\n    \"(U|e)\" { solver smoothSolver; smoother GaussSeidel; nSweeps 2; tolerance 1e-9; relTol 0.01; }\n}\n"
        }
        TransonicSolver::PressureBased => {
            "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-7; relTol 0.01; }\n    pFinal { $p; relTol 0; }\n    \"(rho|U|e)\" { solver PBiCGStab; preconditioner DILU; tolerance 1e-8; relTol 0.1; }\n    \"(rho|U|e)Final\" { $U; relTol 0; }\n}\nPIMPLE\n{\n    transonic       yes;\n    nOuterCorrectors 1;\n    nCorrectors     2;\n    nNonOrthogonalCorrectors 0;\n    pMinFactor      0.1;\n    pMaxFactor      3;\n}\n"
        }
    }
}

/// Writes the case into `dir`. Run `blockMesh` and the solver's application there afterwards.
pub fn write_transonic_airfoil(
    dir: &Path,
    spec: &TransonicAirfoilSpec,
) -> Result<TransonicSummary, Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let mesh = o_grid_airfoil(&spec.mesh).map_err(|e| vec![e])?;
    let bm = mesh.dict_text();
    let path = dir.join("system/blockMeshDict");
    std::fs::create_dir_all(dir.join("system")).map_err(|e| {
        vec![format!(
            "Could not create the system folder ({}). Choose a folder you can write to.",
            e.kind()
        )]
    })?;
    std::fs::write(&path, bm).map_err(|e| {
        vec![format!(
            "Could not write system/blockMeshDict ({}). Choose a folder you can write to.",
            e.kind()
        )]
    })?;
    let u = spec.speed_m_s();
    let a = spec.alpha_deg.to_radians();
    let (ux, uy) = (u * a.cos(), u * a.sin());
    let (p, t) = (spec.pressure_pa, spec.temperature_k);
    let gas = spec.gas();
    let end = spec.end_time_s();
    let first_dt = 0.1 * spec.max_courant * smallest_cell(&spec.mesh) / (u + gas.speed_of_sound(t));
    let c = spec.mesh.chord;
    let rho_inf = spec.density_kg_m3();
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     {app};\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end:e};\ndeltaT          {first_dt:e};\nwriteControl    adjustableRunTime;\nwriteInterval   {wi:e};\nadjustTimeStep  yes;\nmaxCo           {co};\nmaxDeltaT       1;\npurgeWrite      2;\nwriteFormat     ascii;\nwritePrecision  10;\ntimeFormat      general;\ntimePrecision   10;\nrunTimeModifiable false;\n\nfunctions\n{{\n    forceCoeffs1\n    {{\n        type            forceCoeffs;\n        libs            (forces);\n        writeControl    timeStep;\n        writeInterval   10;\n        patches         ({AIRFOIL_PATCH});\n        rho             rho;\n        CofR            ({cofr} 0 0);\n        liftDir         ({lx} {ly} 0);\n        dragDir         ({dx} {dy} 0);\n        pitchAxis       (0 0 1);\n        magUInf         {u};\n        lRef            {c};\n        Aref            {aref};\n        rhoInf          {rho_inf};\n    }}\n}}\n",
            app = spec.solver.application(),
            wi = end / 4.0,
            co = spec.max_courant,
            cofr = 0.25 * c,
            lx = -a.sin(),
            ly = a.cos(),
            dx = a.cos(),
            dy = a.sin(),
            aref = c * spec.mesh.span,
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        fv_schemes(spec.solver),
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        fv_solution(spec.solver),
    ))?;
    one(write(
        dir,
        "constant/thermophysicalProperties",
        "dictionary",
        &gas.thermophysical_body(Energy::SensibleInternalEnergy)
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
    let sides = "    front { type empty; }\n    back { type empty; }\n";
    one(write(
        dir,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform ({ux} {uy} 0);\nboundaryField\n{{\n    {OUTER_PATCH} {{ type freestreamVelocity; freestreamValue uniform ({ux} {uy} 0); value uniform ({ux} {uy} 0); }}\n    {AIRFOIL_PATCH} {{ type slip; }}\n{sides}}}\n"
        ),
    ))?;
    one(write(
        dir,
        "0/p",
        "volScalarField",
        &format!(
            "dimensions      [1 -1 -2 0 0 0 0];\ninternalField   uniform {p};\nboundaryField\n{{\n    {OUTER_PATCH} {{ type freestreamPressure; freestreamValue uniform {p}; value uniform {p}; }}\n    {AIRFOIL_PATCH} {{ type zeroGradient; }}\n{sides}}}\n"
        ),
    ))?;
    one(write(
        dir,
        "0/T",
        "volScalarField",
        &format!(
            "dimensions      [0 0 0 1 0 0 0];\ninternalField   uniform {t};\nboundaryField\n{{\n    {OUTER_PATCH} {{ type inletOutlet; inletValue uniform {t}; value uniform {t}; }}\n    {AIRFOIL_PATCH} {{ type zeroGradient; }}\n{sides}}}\n"
        ),
    ))?;
    Ok(TransonicSummary {
        speed_m_s: u,
        cells: 4 * (spec.mesh.radial_cells * spec.mesh.cells_per_sector) as usize,
        end_time_s: end,
    })
}

/// The radial size of the cell at the airfoil, m (geometric grading).
fn smallest_cell(m: &AirfoilOGrid) -> f64 {
    let n = f64::from(m.radial_cells);
    let length = m.outer_radius - 0.5 * m.chord;
    if (m.radial_grading - 1.0).abs() < 1e-12 {
        return length / n;
    }
    let r = m.radial_grading.powf(1.0 / (n - 1.0));
    length * (r - 1.0) / (r.powf(n) - 1.0)
}

/// The sonic pressure coefficient `Cp*` at freestream Mach `m` (gamma `g`): where the local
/// flow is at Mach 1.
pub fn critical_cp(m: f64, g: f64) -> f64 {
    let ratio = (2.0 + (g - 1.0) * m * m) / (g + 1.0);
    2.0 / (g * m * m) * (ratio.powf(g / (g - 1.0)) - 1.0)
}

/// The shock positions read from a result.
#[derive(Clone, Debug, PartialEq)]
pub struct ShockReport {
    /// Upper-surface shock, x/c: the aft end of the supersonic region (`Cp` crossing `Cp*`).
    pub upper_x_c: Option<f64>,
    /// Lower-surface shock, x/c.
    pub lower_x_c: Option<f64>,
    /// Surface pressure coefficient of the cells at the airfoil, (x/c, Cp), upper surface
    /// trailing edge to leading edge.
    pub upper_cp: Vec<(f64, f64)>,
    pub lower_cp: Vec<(f64, f64)>,
}

/// The `internalField` list of a written scalar field.
pub fn internal_scalars(text: &str) -> Result<Vec<f64>, String> {
    case_writer::venturi::parse_internal_scalars(text)
}

/// The `internalField` list of a written vector field (`(x y z)` entries).
pub fn internal_vectors(text: &str) -> Result<Vec<[f64; 3]>, String> {
    let at = text
        .find("internalField")
        .ok_or("The field file has no internalField. Run the solver again.")?;
    let rest = &text[at..];
    let open = rest
        .find("\n(")
        .ok_or("The field's internalField is not a list. Run the solver again.")?;
    let mut out = Vec::new();
    for line in rest[open + 2..].lines() {
        let line = line.trim();
        if line == ")" || line.starts_with(");") {
            break;
        }
        let inner = line.trim_start_matches('(').trim_end_matches(')');
        let v: Vec<f64> = inner
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if v.len() == 3 {
            out.push([v[0], v[1], v[2]]);
        }
    }
    Ok(out)
}

/// Reads the shock positions from the cell-centre positions `centres` and pressures `p` of a
/// result on the O-grid of `spec`: the cells next to the airfoil are the first radial cell of
/// each sector row.
pub fn shock_report(
    spec: &TransonicAirfoilSpec,
    centres: &[[f64; 3]],
    p: &[f64],
) -> Result<ShockReport, String> {
    let (nr, ns) = (
        spec.mesh.radial_cells as usize,
        spec.mesh.cells_per_sector as usize,
    );
    if centres.len() != 4 * nr * ns || p.len() != centres.len() {
        return Err(format!(
            "The result has {} cell centres and {} pressures, not the {} cells of this O-grid. \
             Run blockMesh and the solver on the written case again.",
            centres.len(),
            p.len(),
            4 * nr * ns
        ));
    }
    let q = 0.5 * spec.density_kg_m3() * spec.speed_m_s().powi(2);
    let c = spec.mesh.chord;
    let wall = |block: usize| -> Vec<(f64, f64)> {
        (0..ns)
            .map(|j| {
                let i = block * nr * ns + j * nr;
                (centres[i][0] / c, (p[i] - spec.pressure_pa) / q)
            })
            .collect()
    };
    let mut upper = wall(0);
    upper.extend(wall(1));
    let mut lower = wall(2);
    lower.extend(wall(3));
    upper.sort_by(|a, b| a.0.total_cmp(&b.0));
    lower.sort_by(|a, b| a.0.total_cmp(&b.0));
    let star = critical_cp(spec.mach, 1.4);
    let shock = |s: &[(f64, f64)]| -> Option<f64> {
        // The last downstream crossing from supersonic (Cp < Cp*) to subsonic.
        s.windows(2)
            .filter(|w| w[0].1 < star && w[1].1 >= star)
            .map(|w| w[0].0 + (star - w[0].1) / (w[1].1 - w[0].1) * (w[1].0 - w[0].0))
            .next_back()
    };
    Ok(ShockReport {
        upper_x_c: shock(&upper),
        lower_x_c: shock(&lower),
        upper_cp: upper,
        lower_cp: lower,
    })
}

/// The last `(Cl, Cd)` in a `forceCoeffs` `coefficient.dat` (columns found by name).
pub fn last_coefficients(text: &str) -> Option<(f64, f64)> {
    let header = text
        .lines()
        .rfind(|l| l.starts_with('#') && l.contains("Cd"))?;
    let names: Vec<&str> = header.trim_start_matches('#').split_whitespace().collect();
    let cl = names.iter().position(|n| *n == "Cl")?;
    let cd = names.iter().position(|n| *n == "Cd")?;
    let row = text
        .lines()
        .rfind(|l| !l.starts_with('#') && !l.trim().is_empty())?;
    let v: Vec<f64> = row
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    Some((*v.get(cl)?, *v.get(cd)?))
}

/// The shock report and the last force coefficients of a solved case in `dir`: the latest time
/// folder needs `p` and the cell centres `C` (`postProcess -func writeCellCentres -latestTime`).
pub fn case_report(
    dir: &Path,
    spec: &TransonicAirfoilSpec,
) -> Result<(ShockReport, Option<(f64, f64)>), String> {
    let latest = std::fs::read_dir(dir)
        .map_err(|e| {
            format!(
                "Could not read the case folder ({}). Check the case folder.",
                e.kind()
            )
        })?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.parse::<f64>()
                .ok()
                .filter(|t| *t > 0.0 && e.path().join("p").is_file())
                .map(|t| (t, e.path()))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .ok_or("The case has no solved time folder. Run blockMesh and the solver in it first.")?
        .1;
    let read = |name: &str, fix: &str| {
        std::fs::read_to_string(latest.join(name))
            .map_err(|_| format!("The latest time folder has no {name} file. {fix}"))
    };
    let centres = internal_vectors(&read(
        "C",
        "Run postProcess -func writeCellCentres -latestTime in the case.",
    )?)?;
    let p = internal_scalars(&read("p", "Run the solver again.")?)?;
    let report = shock_report(spec, &centres, &p)?;
    let coeffs = std::fs::read_to_string(dir.join("postProcessing/forceCoeffs1/0/coefficient.dat"))
        .ok()
        .and_then(|t| last_coefficients(&t));
    Ok((report, coeffs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adv_12_critical_cp_at_mach_0_8() {
        // Anderson, Modern Compressible Flow: Cp* at M 0.8 is -0.4346 (gamma 1.4).
        assert!((critical_cp(0.8, 1.4) + 0.4346).abs() < 1e-4);
    }

    /// Both choices write their own solver, schemes and controls; the gas is gamma 1.4 and
    /// inviscid; the freestream comes in at the angle of attack.
    #[test]
    fn test_adv_12_both_solver_choices_are_written() {
        for solver in [
            TransonicSolver::DensityBased,
            TransonicSolver::PressureBased,
        ] {
            let dir = std::env::temp_dir().join(format!(
                "orion-transonic-{}-{}",
                solver.application(),
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            let spec = TransonicAirfoilSpec::reference(solver);
            assert!((spec.gas().gamma(300.0) - 1.4).abs() < 1e-12);
            let s = write_transonic_airfoil(&dir, &spec).unwrap();
            let cells = if solver == TransonicSolver::DensityBased {
                24_576
            } else {
                73_728
            };
            assert_eq!(s.cells, cells);
            let read = |r: &str| std::fs::read_to_string(dir.join(r)).unwrap();
            assert!(read("system/controlDict")
                .contains(&format!("application     {};", solver.application())));
            let solution = read("system/fvSolution");
            assert_eq!(
                solution.contains("transonic       yes;"),
                solver == TransonicSolver::PressureBased
            );
            assert_eq!(
                read("system/fvSchemes").contains("fluxScheme      Kurganov;"),
                solver == TransonicSolver::DensityBased
            );
            assert!(read("constant/thermophysicalProperties").contains("mu          0e0;"));
            let u = read("0/U");
            let angle = (spec.alpha_deg.to_radians().tan() * 1e6).round();
            let (ux, uy) = (
                s.speed_m_s * 1.25_f64.to_radians().cos(),
                s.speed_m_s * 1.25_f64.to_radians().sin(),
            );
            assert!(u.contains(&format!("uniform ({ux} {uy} 0)")), "{u}");
            assert!(((uy / ux) * 1e6).round() == angle);
            assert!(read("system/blockMeshDict").contains("airfoil"));
            assert!(!solver.help().is_empty());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn test_adv_12_density_based_courant_limit_is_refused_above_0_5() {
        let mut spec = TransonicAirfoilSpec::reference(TransonicSolver::DensityBased);
        spec.max_courant = 1.0;
        let p = spec.problems();
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("0.5"));
        spec.max_courant = 0.5;
        spec.mach = 1.5;
        assert!(spec.problems()[0].contains("not transonic"));
    }

    /// A synthetic surface pressure with a jump at x/c 0.6 on the upper surface and 0.35 on the
    /// lower reads back those positions.
    #[test]
    fn test_adv_12_shock_report_finds_the_sonic_crossings() {
        let mut spec = TransonicAirfoilSpec::reference(TransonicSolver::DensityBased);
        spec.mesh.radial_cells = 2;
        spec.mesh.cells_per_sector = 50;
        let (nr, ns) = (2, 50);
        let q = 0.5 * spec.density_kg_m3() * spec.speed_m_s().powi(2);
        let mut centres = vec![[0.0; 3]; 4 * nr * ns];
        let mut p = vec![spec.pressure_pa; 4 * nr * ns];
        for block in 0..4 {
            for j in 0..ns {
                let f = (j as f64 + 0.5) / ns as f64;
                let x = match block {
                    0 => 1.0 - 0.5 * f,
                    1 => 0.5 - 0.5 * f,
                    2 => 0.5 * f,
                    _ => 0.5 + 0.5 * f,
                };
                let (jump, low) = if block < 2 { (0.6, -1.0) } else { (0.35, -0.6) };
                let cp = if x < jump { low } else { 0.1 };
                for i in 0..nr {
                    let k = block * nr * ns + j * nr + i;
                    centres[k] = [x, 0.0, 0.0];
                    p[k] = spec.pressure_pa + cp * q;
                }
            }
        }
        let r = shock_report(&spec, &centres, &p).unwrap();
        assert!(
            (r.upper_x_c.unwrap() - 0.6).abs() < 0.011,
            "{:?}",
            r.upper_x_c
        );
        assert!(
            (r.lower_x_c.unwrap() - 0.35).abs() < 0.011,
            "{:?}",
            r.lower_x_c
        );
        assert!(shock_report(&spec, &centres[1..], &p).is_err());
    }

    #[test]
    fn test_adv_12_coefficients_and_vectors_are_read() {
        let dat = "# Time Cd Cd(f) Cd(r) Cl Cl(f) Cl(r)\n0.1 0.03 0 0 0.30 0 0\n0.2 0.0227 0 0 0.356 0 0\n";
        assert_eq!(last_coefficients(dat), Some((0.356, 0.0227)));
        let c = "internalField   nonuniform List<vector> \n2\n(\n(1 2 3)\n(4 5 6)\n)\n;\n";
        assert_eq!(
            internal_vectors(c).unwrap(),
            vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]
        );
    }
}
