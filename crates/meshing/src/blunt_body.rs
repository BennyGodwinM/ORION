//! ADV-01 and ADV-08: a Mach 10 blunt body (a circular cylinder in a hypersonic stream) solved
//! inviscid by `rhoCentralFoam`, with the shock stand-off distance read from the stagnation line.
//!
//! The case is 2D and half the body: the stagnation line is a symmetry plane. One structured
//! block runs from the body's upstream stagnation point round to its shoulder (90 degrees), out to
//! a larger ellipse that holds the whole bow shock; the plane through the shoulder is an outflow
//! (supersonic there, so it needs no condition).
//!
//! Stand-off distance of a perfect gas (gamma 1.4): Billig (1967) fitted it to many exact
//! solutions, `Delta/R = 0.386 exp(4.67 / M^2)` for a cylinder of radius `R` (F. S. Billig,
//! "Shock-wave shapes around spherical- and cylindrical-nosed bodies", J. Spacecraft and
//! Rockets 4(6), 822-823, 1967). A gas whose specific heat rises with temperature (the vibration
//! of the molecules switching on) packs more mass behind the shock, so the shock lies closer to
//! the body: see J. D. Anderson, "Hypersonic and High Temperature Gas Dynamics", 2nd ed., AIAA,
//! 2006, ch. 14 (the stand-off distance falls as the density ratio across the shock rises).

use crate::transonic_airfoil::{internal_scalars, internal_vectors};
use crate::wedge_shock::write;
use case_writer::gas_properties::{Energy, GasModel, TransportLaw};
use std::path::Path;

/// Billig's stand-off distance of a cylinder, in body radii, for a perfect gas (gamma 1.4).
pub fn billig_cylinder_standoff(mach: f64) -> f64 {
    0.386 * (4.67 / (mach * mach)).exp()
}

/// The numerical flux of `rhoCentralFoam`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluxScheme {
    Kurganov,
    Tadmor,
}

impl FluxScheme {
    pub fn keyword(self) -> &'static str {
        match self {
            FluxScheme::Kurganov => "Kurganov",
            FluxScheme::Tadmor => "Tadmor",
        }
    }
}

/// The slope limiter of the reconstruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limiter {
    /// Smooth and moderately dissipative (the default).
    VanLeer,
    /// The most dissipative: first-order-like at every extremum.
    Minmod,
    /// Sharpest: least dissipation.
    SuperBee,
}

impl Limiter {
    pub fn keyword(self) -> &'static str {
        match self {
            Limiter::VanLeer => "vanLeer",
            Limiter::Minmod => "Minmod",
            Limiter::SuperBee => "SuperBee",
        }
    }
}

/// Which gas the stream is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BluntGas {
    /// Inviscid air, gamma exactly 1.4.
    Perfect,
    /// Inviscid air with JANAF specific heats (rising with temperature), no dissociation.
    VariableCp,
}

impl BluntGas {
    pub fn model(self) -> GasModel {
        match self {
            BluntGas::Perfect => {
                let m = case_writer::gas_properties::AIR_MOL_WEIGHT;
                GasModel::perfect_gas(
                    "inviscid air, gamma 1.4",
                    m,
                    3.5 * case_writer::gas_properties::RR / m,
                    TransportLaw::Constant {
                        mu_pa_s: 0.0,
                        prandtl: 1.0,
                    },
                )
            }
            // OpenFOAM v2406 builds JANAF thermo only with Sutherland transport: a Sutherland
            // viscosity of 1e-20 Pa s sqrt(K)/K makes the gas inviscid to every digit that matters.
            BluntGas::VariableCp => GasModel::air_janaf(TransportLaw::Sutherland {
                a_s: 1e-20,
                t_s_k: 110.4,
            }),
        }
    }
}

/// The blunt-body case (SI units).
#[derive(Clone, Debug, PartialEq)]
pub struct BluntSpec {
    pub mach: f64,
    /// Body radius, m.
    pub radius_m: f64,
    /// Freestream static pressure, Pa (30 km standard atmosphere).
    pub pressure_pa: f64,
    /// Freestream static temperature, K.
    pub temperature_k: f64,
    pub gas: BluntGas,
    pub flux: FluxScheme,
    pub limiter: Limiter,
    /// Cells from the stagnation line round to the shoulder.
    pub tangential_cells: u32,
    /// Cells from the body outward.
    pub radial_cells: u32,
    /// Outer boundary distance ahead of the body's nose, in radii.
    pub outer_ahead_radii: f64,
    /// Outer boundary height at the shoulder plane, in radii.
    pub outer_height_radii: f64,
    /// Run length in flow-through times of one radius... of the domain length (radius / U).
    pub flow_throughs: f64,
    pub max_courant: f64,
}

impl Default for BluntSpec {
    fn default() -> Self {
        BluntSpec {
            mach: 10.0,
            radius_m: 0.01,
            pressure_pa: 1197.0,
            temperature_k: 226.5,
            gas: BluntGas::Perfect,
            flux: FluxScheme::Kurganov,
            limiter: Limiter::VanLeer,
            tangential_cells: 120,
            radial_cells: 80,
            outer_ahead_radii: 0.9,
            outer_height_radii: 3.0,
            flow_throughs: 30.0,
            max_courant: 0.2,
        }
    }
}

impl BluntSpec {
    pub fn speed_m_s(&self) -> f64 {
        self.mach * self.gas.model().speed_of_sound(self.temperature_k)
    }

    /// Billig's perfect-gas stand-off, m.
    pub fn billig_standoff_m(&self) -> f64 {
        billig_cylinder_standoff(self.mach) * self.radius_m
    }

    /// Radial cell size on the stagnation line, m.
    pub fn axis_cell_m(&self) -> f64 {
        self.outer_ahead_radii * self.radius_m / f64::from(self.radial_cells)
    }

    pub fn end_time_s(&self) -> f64 {
        self.flow_throughs * self.radius_m / self.speed_m_s() * 2.0
    }

    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !(self.mach.is_finite() && self.mach >= 4.0) {
            out.push(
                "The Mach number must be 4 or more. Enter a hypersonic value such as 10.".into(),
            );
        }
        if ![self.radius_m, self.pressure_pa, self.temperature_k]
            .into_iter()
            .all(|v| v > 0.0 && v.is_finite())
        {
            out.push("Radius, pressure and temperature must be positive. Enter SI values.".into());
        }
        if self.tangential_cells < 20 || self.radial_cells < 20 {
            out.push("Use at least 20 cells each way. Enter 120 round and 80 outward.".into());
        }
        if !(self.outer_ahead_radii >= 0.6 && self.outer_height_radii >= 2.0) {
            out.push(
                "The outer boundary must lie at least 0.6 radii ahead of the nose and 2 radii \
                 above the shoulder, or it cuts the shock. Enter 0.9 and 3."
                    .into(),
            );
        }
        if !(self.flow_throughs > 0.0 && self.max_courant > 0.0 && self.max_courant <= 0.5) {
            out.push(
                "The run length must be positive and the Courant limit at most 0.5. Enter 30 and 0.2."
                    .into(),
            );
        }
        if let Err(e) = self.gas.model().validate() {
            out.push(e);
        }
        out
    }
}

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh`,
/// `rhoCentralFoam` and `postProcess -func writeCellCentres -latestTime` afterwards.
pub fn write_blunt_body(dir: &Path, spec: &BluntSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let r = spec.radius_m;
    let a = r * (1.0 + spec.outer_ahead_radii);
    let b = r * spec.outer_height_radii;
    let w = r * 0.05;
    let h = std::f64::consts::FRAC_1_SQRT_2;
    // Points on the outer ellipse from the axis (angle 0) to the top (90 degrees).
    let ellipse = |z: f64| -> String {
        (1..8)
            .map(|k| {
                let t = std::f64::consts::FRAC_PI_2 * f64::from(k) / 8.0;
                format!("({:.8} {:.8} {z})", -a * t.cos(), b * t.sin())
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n    ({nr} 0 0) (0 {r} 0) (0 {b} 0) ({na} 0 0)\n    ({nr} 0 {w}) (0 {r} {w}) (0 {b} {w}) ({na} 0 {w})\n);\n\
             blocks\n(\n    hex (0 1 2 3 4 5 6 7) ({nt} {nrad} 1) simpleGrading (1 1 1)\n);\n\
             edges\n(\n    arc 0 1 ({hx:.8} {hy:.8} 0)\n    arc 4 5 ({hx:.8} {hy:.8} {w})\n    spline 3 2 ({e0})\n    spline 7 6 ({e1})\n);\n\
             boundary\n(\n    body {{ type wall; faces ((0 1 5 4)); }}\n    farfield {{ type patch; faces ((3 2 6 7)); }}\n    outflow {{ type patch; faces ((1 2 6 5)); }}\n    axis {{ type symmetryPlane; faces ((0 3 7 4)); }}\n    frontAndBack {{ type empty; faces ((0 1 2 3) (4 5 6 7)); }}\n);\n",
            nr = -r,
            na = -a,
            hx = -r * h,
            hy = r * h,
            nt = spec.tangential_cells,
            nrad = spec.radial_cells,
            e0 = ellipse(0.0),
            e1 = ellipse(w),
        ),
    ))?;
    write_flow_files(dir, spec, spec.axis_cell_m())
}

/// Writes everything but the mesh: controls, schemes, gas and the 0/ fields. `axis_cell_m` is
/// the smallest radial cell size (it sets the first time step).
pub(crate) fn write_flow_files(
    dir: &Path,
    spec: &BluntSpec,
    axis_cell_m: f64,
) -> Result<(), Vec<String>> {
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let u = spec.speed_m_s();
    let (p, t) = (spec.pressure_pa, spec.temperature_k);
    let end = spec.end_time_s();
    let gas = spec.gas.model();
    let dt0 = 0.01 * spec.max_courant * axis_cell_m / (u + gas.speed_of_sound(t));
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     rhoCentralFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end:e};\ndeltaT          {dt0:e};\nwriteControl    adjustableRunTime;\nwriteInterval   {end:e};\nadjustTimeStep  yes;\nmaxCo           {co};\nmaxDeltaT       1;\npurgeWrite      2;\nwriteFormat     ascii;\nwritePrecision  10;\ntimeFormat      general;\ntimePrecision   10;\nrunTimeModifiable false;\n",
            co = spec.max_courant
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        &format!(
            "fluxScheme      {};\nddtSchemes {{ default Euler; }}\ngradSchemes {{ default Gauss linear; }}\ndivSchemes {{ default none; div(tauMC) Gauss linear; }}\nlaplacianSchemes {{ default Gauss linear corrected; }}\ninterpolationSchemes\n{{\n    default         linear;\n    reconstruct(rho) {l};\n    reconstruct(U)  {l}V;\n    reconstruct(T)  {l};\n}}\nsnGradSchemes {{ default corrected; }}\n",
            spec.flux.keyword(),
            l = spec.limiter.keyword()
        ),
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
    let field = |name: &str, class: &str, dims: &str, internal: &str, wall: &str| {
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    farfield {{ type fixedValue; value uniform {internal}; }}\n    outflow {{ type zeroGradient; }}\n    body {wall}\n    axis {{ type symmetryPlane; }}\n    frontAndBack {{ type empty; }}\n}}\n"
            ),
        ))
    };
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        &format!("({u} 0 0)"),
        "{ type slip; }",
    )?;
    field(
        "p",
        "volScalarField",
        "[1 -1 -2 0 0 0 0]",
        &format!("{p}"),
        "{ type zeroGradient; }",
    )?;
    field(
        "T",
        "volScalarField",
        "[0 0 0 1 0 0 0]",
        &format!("{t}"),
        "{ type zeroGradient; }",
    )?;
    Ok(())
}

/// What the stagnation-line read-back found.
#[derive(Clone, Debug, PartialEq)]
pub struct StandoffResult {
    /// Shock stand-off distance from the body's nose along the stagnation line, m.
    pub standoff_m: f64,
    /// The same in body radii.
    pub standoff_radii: f64,
    /// Density ratio across the shock (post-shock plateau over the freestream).
    pub density_ratio: f64,
    /// The stagnation-line profile (distance upstream of the nose, m; density, kg/m^3).
    pub profile: Vec<(f64, f64)>,
    /// The shock's distance from the body along every grid line round the body (from the
    /// stagnation line outward), m; empty when no pressure was given.
    pub front_m: Vec<f64>,
    /// ADV-08: carbuncles found in the front (see [`count_carbuncles`]).
    pub carbuncles: usize,
}

/// ADV-08: the carbuncle count of a bow shock front. A smooth bow shock moves away from the body
/// as the angle from the stagnation line grows, so the front's distance never falls back. A
/// carbuncle is a forward bulge on the stagnation line: the front dips back by more than
/// `tolerance_m` (1.5 cells) after a larger value nearer the axis. Each run of such grid lines
/// is one carbuncle.
pub fn count_carbuncles(front_m: &[f64], tolerance_m: f64) -> usize {
    let mut peak = f64::NEG_INFINITY;
    let (mut count, mut inside) = (0, false);
    for &r in front_m {
        if r < peak - tolerance_m {
            if !inside {
                count += 1;
                inside = true;
            }
        } else {
            inside = false;
        }
        peak = peak.max(r);
    }
    count
}

/// The advice that goes with a carbuncle: names the flux to switch to.
pub fn carbuncle_advice(flux: FluxScheme) -> &'static str {
    match flux {
        FluxScheme::Kurganov => {
            "The bow shock shows a carbuncle (a spurious bulge on the stagnation line). Switch the \
             flux scheme to Tadmor, which adds dissipation across the shock, and run again."
        }
        FluxScheme::Tadmor => {
            "The bow shock shows a carbuncle (a spurious bulge on the stagnation line). Tadmor is \
             already the most dissipative flux: switch the limiter to Minmod or use a coarser cell \
             across the shock, and run again."
        }
    }
}

/// Reads the stand-off from the stagnation-line cells: `centres` and `rho` in cell order. The
/// shock is the steepest density rise, refined to the vertex of a parabola through it and its two
/// neighbours.
pub fn detect_standoff(
    spec: &BluntSpec,
    centres: &[[f64; 3]],
    rho: &[f64],
) -> Result<StandoffResult, String> {
    let nt = spec.tangential_cells as usize;
    let nr = spec.radial_cells as usize;
    if centres.len() != nt * nr || rho.len() != nt * nr {
        return Err(format!(
            "The result has {} cells but the case has {}. Run postProcess -func writeCellCentres \
             -latestTime and rhoCentralFoam on this case.",
            rho.len().min(centres.len()),
            nt * nr
        ));
    }
    // Cell numbering of the single block: tangential index fastest, so the stagnation-line row is
    // every nt-th cell, from the body outward.
    let nose_x = -spec.radius_m;
    let profile: Vec<(f64, f64)> = (0..nr)
        .map(|k| (nose_x - centres[k * nt][0], rho[k * nt]))
        .collect();
    let mut best = (0usize, 0.0f64);
    for k in 1..nr - 1 {
        let g = (profile[k + 1].1 - profile[k - 1].1) / (profile[k + 1].0 - profile[k - 1].0);
        // Density falls with distance upstream: the shock is the most negative gradient.
        if -g > best.1 {
            best = (k, -g);
        }
    }
    let k = best.0;
    if k == 0 || best.1 <= 0.0 {
        return Err("No shock was found on the stagnation line. Run the solver longer.".into());
    }
    // Parabola through the gradient at k-1, k, k+1 (cell-centre gradients).
    let grad =
        |i: usize| -(profile[i + 1].1 - profile[i - 1].1) / (profile[i + 1].0 - profile[i - 1].0);
    let (g0, g1, g2) = if k >= 2 && k + 2 < nr {
        (grad(k - 1), grad(k), grad(k + 1))
    } else {
        (best.1, best.1, best.1)
    };
    let denom = g0 - 2.0 * g1 + g2;
    let offset = if denom.abs() > 1e-12 {
        (0.5 * (g0 - g2) / denom).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let (d0, d1) = (profile[k].0, profile[(k + 1).min(nr - 1)].0);
    let x_s = profile[k].0 + offset * (d1 - d0).abs().max((profile[k].0 - profile[k - 1].0).abs());
    let standoff_m = x_s;
    let rho_inf = rho[(nr - 1) * nt];
    let behind = profile[k.saturating_sub(3)].1;
    Ok(StandoffResult {
        standoff_m,
        standoff_radii: standoff_m / spec.radius_m,
        density_ratio: behind / rho_inf,
        profile,
        front_m: Vec::new(),
        carbuncles: 0,
    })
}

/// The shock's distance from the body for every tangential grid line, from the stagnation line
/// outward: on each line the outermost cell where the pressure exceeds 20 freestream pressures,
/// interpolated to that level.
pub fn shock_front(spec: &BluntSpec, centres: &[[f64; 3]], p: &[f64]) -> Vec<f64> {
    let nt = spec.tangential_cells as usize;
    let nr = spec.radial_cells as usize;
    if centres.len() != nt * nr || p.len() != nt * nr {
        return Vec::new();
    }
    let level = 20.0 * spec.pressure_pa;
    let dist = |k: usize, i: usize| {
        let c = centres[k * nt + i];
        (c[0] * c[0] + c[1] * c[1]).sqrt()
    };
    let mut front = Vec::new();
    for i in 0..nt {
        // From the outside in: the first cell above the level.
        let Some(k) = (0..nr).rev().find(|&k| p[k * nt + i] > level) else {
            break;
        };
        let r = if k + 1 < nr {
            let (p0, p1) = (p[(k + 1) * nt + i], p[k * nt + i]);
            let f = (level - p0) / (p1 - p0);
            dist(k + 1, i) + f * (dist(k, i) - dist(k + 1, i))
        } else {
            dist(k, i)
        };
        front.push(r - spec.radius_m);
    }
    front
}

/// The stand-off read from a solved case folder's time folder `time`.
pub fn case_report(dir: &Path, time: &str, spec: &BluntSpec) -> Result<StandoffResult, String> {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(time).join(f)).map_err(|e| {
            format!(
                "Could not read {time}/{f} ({}). Run rhoCentralFoam and `postProcess -func writeCellCentres -latestTime` in the case first.",
                e.kind()
            )
        })
    };
    let centres = internal_vectors(&read("C")?)?;
    // `rho` is not written by default: compute it from p and T with the ideal-gas law.
    let p = internal_scalars(&read("p")?)?;
    let t = internal_scalars(&read("T")?)?;
    let r = spec.gas.model().gas_constant();
    let rho: Vec<f64> = p.iter().zip(&t).map(|(p, t)| p / (r * t)).collect();
    let mut result = detect_standoff(spec, &centres, &rho)?;
    result.front_m = shock_front(spec, &centres, &p);
    result.carbuncles = count_carbuncles(&result.front_m, 1.5 * spec.axis_cell_m());
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_01_billig_matches_its_tabulated_values() {
        // Billig (1967): a cylinder at Mach 10 stands off 0.4045 radii; at Mach 3, 0.386*exp(0.519).
        assert!((billig_cylinder_standoff(10.0) - 0.4045).abs() < 5e-4);
        assert!((billig_cylinder_standoff(3.0) - 0.6488).abs() < 1e-3);
    }

    #[test]
    fn adv_01_variable_cp_air_has_a_rising_specific_heat() {
        let g = BluntGas::VariableCp.model();
        let (c300, c3000) = (g.cp(300.0), g.cp(3000.0));
        // Air at 300 K: 1005 J/(kg K); at 3000 K the N2 and O2 vibration roughly +25 percent
        // (JANAF, without dissociation).
        assert!((c300 / 1005.0 - 1.0).abs() < 0.01, "{c300}");
        assert!(c3000 / c300 > 1.2 && c3000 / c300 < 1.4, "{c3000}");
        // gamma falls from 1.4 to about 1.28.
        assert!((g.gamma(300.0) - 1.4).abs() < 0.005);
        assert!(g.gamma(3000.0) < 1.32);
        let perfect = BluntGas::Perfect.model();
        assert!((perfect.gamma(3000.0) - 1.4).abs() < 1e-12);
    }

    #[test]
    fn adv_01_case_files_are_written_for_both_gases() {
        let dir = std::env::temp_dir().join(format!("orion-adv01-unit-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_blunt_body(&dir, &BluntSpec::default()).unwrap();
        let bm = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(bm.contains("(120 80 1)") && bm.contains("arc 0 1") && bm.contains("spline 3 2"));
        let t = std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(t.contains("hConst"));
        let spec = BluntSpec {
            gas: BluntGas::VariableCp,
            flux: FluxScheme::Tadmor,
            ..BluntSpec::default()
        };
        write_blunt_body(&dir, &spec).unwrap();
        let t = std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(t.contains("janaf") && t.contains("highCpCoeffs") && t.contains("sutherland"));
        let f = std::fs::read_to_string(dir.join("system/fvSchemes")).unwrap();
        assert!(f.contains("fluxScheme      Tadmor"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_08_carbuncle_count_flags_a_forward_bulge_only() {
        let cell = 1e-4;
        // A smooth bow shock: the front moves out with the angle.
        let smooth: Vec<f64> = (0..40).map(|i| 4e-3 + 1e-6 * (i * i) as f64).collect();
        assert_eq!(count_carbuncles(&smooth, 1.5 * cell), 0);
        // Noise below 1.5 cells is not a carbuncle (the Mach 20 SuperBee run dipped 0.4 cell).
        let mut noisy = smooth.clone();
        noisy[10] -= 0.4 * cell;
        assert_eq!(count_carbuncles(&noisy, 1.5 * cell), 0);
        // A bulge on the axis that falls back by 4 cells: one carbuncle, however many lines.
        let mut bulge = smooth.clone();
        for r in bulge.iter_mut().take(8) {
            *r += 4.0 * cell;
        }
        assert_eq!(count_carbuncles(&bulge, 1.5 * cell), 1);
        assert!(carbuncle_advice(FluxScheme::Kurganov).contains("Tadmor"));
        assert!(carbuncle_advice(FluxScheme::Tadmor).contains("Minmod"));
    }

    #[test]
    fn adv_01_invalid_inputs_name_the_fix() {
        let s = BluntSpec {
            mach: 2.0,
            ..BluntSpec::default()
        };
        assert!(s.problems()[0].contains("hypersonic value such as 10"));
        let s = BluntSpec {
            outer_ahead_radii: 0.2,
            ..BluntSpec::default()
        };
        assert!(s.problems()[0].contains("cuts the shock"));
        assert!(write_blunt_body(&std::env::temp_dir().join("orion-adv01-bad"), &s).is_err());
    }

    #[test]
    fn adv_01_detector_finds_a_synthetic_shock() {
        let spec = BluntSpec::default();
        let (nt, nr) = (spec.tangential_cells as usize, spec.radial_cells as usize);
        let dr = spec.outer_ahead_radii * spec.radius_m / nr as f64;
        let shock = spec.billig_standoff_m();
        let (rho_inf, ratio) = (0.02, 5.7);
        let mut centres = vec![[0.0; 3]; nt * nr];
        let mut rho = vec![0.0; nt * nr];
        for k in 0..nr {
            let dist = (k as f64 + 0.5) * dr;
            for i in 0..nt {
                centres[k * nt + i] = [-spec.radius_m - dist, 0.0, 0.0];
                // A shock smeared over three cells.
                let f = ((shock - dist) / (3.0 * dr) + 0.5).clamp(0.0, 1.0);
                rho[k * nt + i] = rho_inf * (1.0 + (ratio - 1.0) * f);
            }
        }
        let r = detect_standoff(&spec, &centres, &rho).unwrap();
        assert!(
            (r.standoff_m / shock - 1.0).abs() < 0.03,
            "{}",
            r.standoff_m
        );
        assert!((r.density_ratio - ratio).abs() < 0.2, "{}", r.density_ratio);
        assert!(detect_standoff(&spec, &centres[..10], &rho[..10]).is_err());
    }
}
