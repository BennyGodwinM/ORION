//! ADV-06: a Mach 3 wedge (a ramp with a 15 degree turn) solved inviscid by `rhoCentralFoam`,
//! and a shock detector that finds the oblique shock's angle and strength in the pressure field,
//! checked against oblique shock theory (theta-beta-Mach, weak solution).
//!
//! The case is 2D: a flat lead-in, then a ramp of half-angle `theta`. The oblique shock starts at
//! the ramp corner and leaves through the outlet. Detection works on cell centres and pressure
//! alone: in each vertical strip of cells, the shock is where the pressure crosses the midpoint
//! between the freestream and the post-shock level, found from the top down; a straight line
//! through those points gives the angle, and the pressure plateau under it the strength.

use crate::transonic_airfoil::{internal_scalars, internal_vectors};
use case_writer::gas_properties::{Energy, GasModel, TransportLaw, RR};
use std::path::Path;

/// The wedge case (SI units).
#[derive(Clone, Debug, PartialEq)]
pub struct WedgeSpec {
    pub mach: f64,
    /// Ramp (flow turning) angle, degrees.
    pub theta_deg: f64,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    /// Flat lead-in length, m.
    pub lead_in_m: f64,
    /// Ramp length along x, m.
    pub ramp_m: f64,
    pub height_m: f64,
    /// Cell size, m (uniform).
    pub cell_m: f64,
    /// Run length in flow-through times of the domain.
    pub flow_throughs: f64,
    pub max_courant: f64,
}

impl Default for WedgeSpec {
    fn default() -> Self {
        WedgeSpec {
            mach: 3.0,
            theta_deg: 15.0,
            pressure_pa: 101_325.0,
            temperature_k: 300.0,
            lead_in_m: 0.02,
            ramp_m: 0.1,
            height_m: 0.08,
            cell_m: 5e-4,
            flow_throughs: 6.0,
            max_courant: 0.2,
        }
    }
}

/// The inviscid gas: air's molar mass with Cp = 3.5 R, so gamma is exactly 1.4.
pub fn gas() -> GasModel {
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

/// The weak oblique shock angle `beta` (degrees) for Mach `m` and turn `theta_deg`, gamma `g`:
/// `tan(theta) = 2 cot(beta) (M^2 sin^2(beta) - 1) / (M^2 (g + cos 2 beta) + 2)`. `None` when the
/// turn is above the detachment angle.
pub fn oblique_shock_angle_deg(m: f64, theta_deg: f64, g: f64) -> Option<f64> {
    let theta = theta_deg.to_radians();
    let f = |beta: f64| {
        2.0 / beta.tan() * (m * m * beta.sin().powi(2) - 1.0)
            / (m * m * (g + (2.0 * beta).cos()) + 2.0)
            - theta.tan()
    };
    // The weak branch lies between the Mach angle and the angle of maximum turn: scan upward from
    // the Mach angle for the first sign change.
    let mu = (1.0 / m).asin();
    let mut lo = mu + 1e-9;
    let mut flo = f(lo);
    let steps = 2000;
    for i in 1..=steps {
        let hi = mu + (std::f64::consts::FRAC_PI_2 - mu) * f64::from(i) / f64::from(steps);
        let fhi = f(hi);
        if flo < 0.0 && fhi >= 0.0 {
            let (mut a, mut b) = (lo, hi);
            for _ in 0..80 {
                let mid = 0.5 * (a + b);
                if f(mid) < 0.0 {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            return Some((0.5 * (a + b)).to_degrees());
        }
        lo = hi;
        flo = fhi;
    }
    None
}

/// Static pressure ratio across an oblique shock of angle `beta_deg` at Mach `m`.
pub fn pressure_ratio(m: f64, beta_deg: f64, g: f64) -> f64 {
    let mn = m * beta_deg.to_radians().sin();
    1.0 + 2.0 * g / (g + 1.0) * (mn * mn - 1.0)
}

impl WedgeSpec {
    pub fn speed_m_s(&self) -> f64 {
        self.mach * gas().speed_of_sound(self.temperature_k)
    }

    /// Theory: (shock angle in degrees, pressure ratio).
    pub fn theory(&self) -> Option<(f64, f64)> {
        let beta = oblique_shock_angle_deg(self.mach, self.theta_deg, 1.4)?;
        Some((beta, pressure_ratio(self.mach, beta, 1.4)))
    }

    /// Height of the ramp's end above the lead-in, m.
    pub fn ramp_rise_m(&self) -> f64 {
        self.ramp_m * self.theta_deg.to_radians().tan()
    }

    pub fn end_time_s(&self) -> f64 {
        self.flow_throughs * (self.lead_in_m + self.ramp_m) / self.speed_m_s()
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if !(self.mach.is_finite() && self.mach > 1.2) {
            out.push(
                "The Mach number must be above 1.2. Enter a supersonic value such as 3.".into(),
            );
        }
        if !(self.theta_deg > 0.0 && self.theta_deg < 40.0) {
            out.push(
                "The ramp angle must be between 0 and 40 degrees. Enter 15 for the reference case."
                    .into(),
            );
        } else if self.mach > 1.2 && self.theory().is_none() {
            out.push(
                "The ramp turns the flow more than an attached shock can. Lower the angle or \
                 raise the Mach number."
                    .into(),
            );
        }
        if ![
            self.pressure_pa,
            self.temperature_k,
            self.lead_in_m,
            self.ramp_m,
            self.height_m,
            self.cell_m,
            self.flow_throughs,
        ]
        .into_iter()
        .all(pos)
        {
            out.push("Pressure, temperature, lengths, cell size and run length must be positive. Enter SI values.".into());
        } else if self.cell_m > self.height_m / 20.0 {
            out.push("Use a cell size below one twentieth of the height.".into());
        }
        if !(self.max_courant > 0.0 && self.max_courant <= 0.5) {
            out.push(
                "The Courant limit must be above 0 and at most 0.5 for rhoCentralFoam.".into(),
            );
        }
        out
    }
}

pub(crate) fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

pub(crate) fn write(dir: &Path, rel: &str, class: &str, body: &str) -> Result<(), String> {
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

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh`,
/// `rhoCentralFoam` and `postProcess -func writeCellCentres -latestTime` afterwards.
pub fn write_wedge(dir: &Path, spec: &WedgeSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let (a, r, h, rise) = (
        spec.lead_in_m,
        spec.ramp_m,
        spec.height_m,
        spec.ramp_rise_m(),
    );
    let xe = a + r;
    let w = 1e-3;
    let (na, nr, ny) = (
        ((a / spec.cell_m).round() as u32).max(2),
        (r / spec.cell_m).round() as u32,
        (h / spec.cell_m).round() as u32,
    );
    let u = spec.speed_m_s();
    let (p, t) = (spec.pressure_pa, spec.temperature_k);
    let end = spec.end_time_s();
    let dt0 = 0.1 * spec.max_courant * spec.cell_m / (u + gas().speed_of_sound(t));
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n    (0 0 0) ({a} 0 0) ({xe} {rise} 0) ({xe} {h} 0) ({a} {h} 0) (0 {h} 0)\n    (0 0 {w}) ({a} 0 {w}) ({xe} {rise} {w}) ({xe} {h} {w}) ({a} {h} {w}) (0 {h} {w})\n);\n\
             blocks\n(\n    hex (0 1 4 5 6 7 10 11) ({na} {ny} 1) simpleGrading (1 1 1)\n    hex (1 2 3 4 7 8 9 10) ({nr} {ny} 1) simpleGrading (1 1 1)\n);\n\
             boundary\n(\n    inlet {{ type patch; faces ((0 6 11 5)); }}\n    top {{ type patch; faces ((5 11 10 4) (4 10 9 3)); }}\n    outlet {{ type patch; faces ((2 3 9 8)); }}\n    wall {{ type wall; faces ((0 1 7 6) (1 2 8 7)); }}\n    frontAndBack {{ type empty; faces ((0 5 4 1) (6 7 10 11) (1 4 3 2) (7 8 9 10)); }}\n);\n"
        ),
    ))?;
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
        &gas()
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
    let fixed = |v: &str| format!("{{ type fixedValue; value uniform {v}; }}");
    let field = |name: &str, class: &str, dims: &str, internal: &str, wall: &str| {
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    inlet {inlet}\n    top {inlet}\n    outlet {{ type zeroGradient; }}\n    wall {wall}\n{sides}}}\n",
                inlet = fixed(internal)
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

/// What the detector found.
#[derive(Clone, Debug, PartialEq)]
pub struct ShockResult {
    /// Shock angle to the freestream, degrees.
    pub angle_deg: f64,
    /// Static pressure ratio across the shock (plateau behind it over the freestream).
    pub pressure_ratio: f64,
    /// The detected shock points (x, y), m.
    pub points: Vec<(f64, f64)>,
}

/// Finds the oblique shock in a solved case: `centres` and `p` are the cell centres (from
/// `postProcess -func writeCellCentres`) and pressures.
pub fn detect_shock(
    spec: &WedgeSpec,
    centres: &[[f64; 3]],
    p: &[f64],
) -> Result<ShockResult, String> {
    if centres.len() != p.len() || p.is_empty() {
        return Err(format!(
            "The result has {} cell centres and {} pressures. Run postProcess -func writeCellCentres -latestTime and the solver again.",
            centres.len(),
            p.len()
        ));
    }
    let (beta_t, ratio_t) = spec
        .theory()
        .ok_or("The ramp angle has no attached shock. Lower it.")?;
    // The shock sits where the pressure is halfway between the freestream and the theoretical
    // plateau: the smearing of the shock over a few cells is symmetric about it.
    let (p_inf, p_hi) = (spec.pressure_pa, spec.pressure_pa * ratio_t);
    let threshold = 0.5 * (p_inf + p_hi);
    let xe = spec.lead_in_m + spec.ramp_m;
    // Strips one cell wide, from the corner plus 20 percent of the ramp to 85 percent.
    let (x0, x1) = (
        spec.lead_in_m + 0.2 * spec.ramp_m,
        spec.lead_in_m + 0.85 * spec.ramp_m,
    );
    let n_strips = ((x1 - x0) / (2.0 * spec.cell_m)).floor() as usize;
    let mut points = Vec::new();
    for s in 0..n_strips {
        let (xa, xb) = (
            x0 + 2.0 * spec.cell_m * s as f64,
            x0 + 2.0 * spec.cell_m * (s + 1) as f64,
        );
        let mut col: Vec<(f64, f64)> = centres
            .iter()
            .zip(p)
            .filter(|(c, _)| c[0] >= xa && c[0] < xb)
            .map(|(c, &pp)| (c[1], pp))
            .collect();
        col.sort_by(|a, b| b.0.total_cmp(&a.0)); // top down
        let xm = 0.5 * (xa + xb);
        // First crossing from the top; cells above are freestream.
        for w in col.windows(2) {
            let ((y0, p0), (y1, p1)) = (w[0], w[1]);
            if p0 < threshold && p1 >= threshold {
                let f = (threshold - p0) / (p1 - p0);
                points.push((xm, y0 + f * (y1 - y0)));
                break;
            }
        }
    }
    if points.len() < 5 {
        return Err(format!(
            "Only {} shock points were found. Run the solver for more flow-through times.",
            points.len()
        ));
    }
    // Least-squares line y = a + s x.
    let n = points.len() as f64;
    let (sx, sy) = points
        .iter()
        .fold((0.0, 0.0), |(a, b), q| (a + q.0, b + q.1));
    let (mx, my) = (sx / n, sy / n);
    let (mut sxx, mut sxy) = (0.0, 0.0);
    for q in &points {
        sxx += (q.0 - mx) * (q.0 - mx);
        sxy += (q.0 - mx) * (q.1 - my);
    }
    let slope = sxy / sxx;
    let angle_deg = slope.atan().to_degrees();
    // The plateau: the median pressure of the cells between the ramp and the shock, in the middle
    // of the strip range and well clear of the shock and the wall.
    let xm = 0.5 * (x0 + x1);
    let y_shock = my + slope * (xm - mx);
    let y_wall = (xm - spec.lead_in_m).max(0.0) * spec.theta_deg.to_radians().tan();
    let mut plateau: Vec<f64> = centres
        .iter()
        .zip(p)
        .filter(|(c, _)| {
            (c[0] - xm).abs() < 0.1 * spec.ramp_m
                && c[1] > y_wall + 0.2 * (y_shock - y_wall)
                && c[1] < y_wall + 0.7 * (y_shock - y_wall)
        })
        .map(|(_, &pp)| pp)
        .collect();
    if plateau.is_empty() {
        return Err("No cells between the ramp and the shock. Check the mesh and the run.".into());
    }
    plateau.sort_by(f64::total_cmp);
    let _ = (beta_t, xe);
    Ok(ShockResult {
        angle_deg,
        pressure_ratio: plateau[plateau.len() / 2] / p_inf,
        points,
    })
}

/// The detector applied to a solved case folder's time folder `time`.
pub fn case_report(dir: &Path, time: &str, spec: &WedgeSpec) -> Result<ShockResult, String> {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(time).join(f)).map_err(|e| {
            format!(
                "Could not read {time}/{f} ({}). Run rhoCentralFoam and `postProcess -func writeCellCentres -latestTime` in the case first.",
                e.kind()
            )
        })
    };
    let centres = internal_vectors(&read("C")?)?;
    let p = internal_scalars(&read("p")?)?;
    detect_shock(spec, &centres, &p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_06_oblique_shock_theory_matches_the_table_value() {
        // Mach 3, 15 degrees, gamma 1.4: beta 32.24 degrees, p2/p1 2.822 (NACA 1135 charts).
        let (beta, ratio) = WedgeSpec::default().theory().unwrap();
        assert!((beta - 32.24).abs() < 0.02, "{beta}");
        assert!((ratio - 2.822).abs() < 0.01, "{ratio}");
        // Detached: a 40 degree turn at Mach 2 has no attached solution.
        assert!(oblique_shock_angle_deg(2.0, 40.0, 1.4).is_none());
    }

    #[test]
    fn adv_06_detector_finds_a_synthetic_shock() {
        let spec = WedgeSpec::default();
        let (beta, ratio) = spec.theory().unwrap();
        let slope = beta.to_radians().tan();
        let mut centres = Vec::new();
        let mut p = Vec::new();
        let h = spec.cell_m;
        let (mut x, xe) = (0.5 * h, spec.lead_in_m + spec.ramp_m);
        while x < xe {
            let mut y = 0.5 * h;
            while y < spec.height_m {
                let wall = (x - spec.lead_in_m).max(0.0) * spec.theta_deg.to_radians().tan();
                if y >= wall {
                    let shock_y = (x - spec.lead_in_m) * slope;
                    // A smeared shock three cells wide.
                    let f = ((shock_y - y) / (3.0 * h) + 0.5).clamp(0.0, 1.0);
                    centres.push([x, y, 0.0]);
                    p.push(spec.pressure_pa * (1.0 + (ratio - 1.0) * f));
                }
                y += h;
            }
            x += h;
        }
        let r = detect_shock(&spec, &centres, &p).unwrap();
        assert!((r.angle_deg - beta).abs() < 0.3, "{}", r.angle_deg);
        assert!(
            (r.pressure_ratio / ratio - 1.0).abs() < 0.03,
            "{}",
            r.pressure_ratio
        );
    }

    #[test]
    fn adv_06_invalid_inputs_name_the_fix() {
        let s = WedgeSpec {
            theta_deg: 50.0,
            ..WedgeSpec::default()
        };
        assert!(s.problems()[0].contains("between 0 and 40"));
        let s = WedgeSpec {
            mach: 1.5,
            theta_deg: 30.0,
            ..WedgeSpec::default()
        };
        assert!(s.problems()[0].contains("more than an attached shock"));
    }

    #[test]
    fn adv_06_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-adv06-unit-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_wedge(&dir, &WedgeSpec::default()).unwrap();
        let bm = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(bm.contains("(40 160 1)") && bm.contains("(200 160 1)"));
        let u = std::fs::read_to_string(dir.join("0/U")).unwrap();
        assert!(u.contains("wall { type slip; }"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
