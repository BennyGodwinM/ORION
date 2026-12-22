//! ADV-19: an actuator LINE as the lower-cost option for a lifting blade (the actuator disk is in
//! `actuator_disk`). The case is a straight line of body force across a uniform stream, solved
//! laminar with `simpleFoam`. The line lies along `y` at the origin and carries an elliptic lift
//! distribution `L'(y) = L'0 sqrt(1 - (y/b)^2)` over the span `2 b`, which Prandtl's lifting-line
//! theory says gives a downwash that does not change across the span:
//!
//! `w0 = 2 L / (pi rho U s^2)` at the line, and twice that far behind it (`s = 2 b`, the span).
//!
//! The load is applied as one `vectorSemiImplicitSource` per column of cells (the cells whose
//! centres lie within one cell width of the line), so the force is spread over four cells across
//! the chord and thickness: a smeared line, as an actuator line is. The total of the column
//! forces equals the set lift (they are normalised to it).
//!
//! What is read from the solution is the downwash AT the line, which the smeared source itself
//! disturbs, so it is not sampled in the source cells. A vortex sheet that trails from the line
//! and has not rolled up induces `w(x) + w(-x) = 2 w0` on the centre plane, and the bound
//! vortex's own flow is antisymmetric in `x` there (up in front, down behind), so the mean of
//! the downwash at `+d` and `-d` (the cells either side of the source, over the middle 80
//! percent of the span) is the line's `w0`. `d` is 0.55 m: well outside the smear (0.1 m) and
//! well inside the distance in which the free wake rolls up (several half spans). The wake does
//! roll up in the solution, so the far downstream centre-plane downwash is NOT the flat-sheet
//! `2 w0`: it falls to about 0.8 of it after a roll-up (a rolled-up elliptic wake's vortices
//! lie `pi/4` of the span apart).
//!
//! Only a stationary line (a wing) is made; a rotating line (a rotor blade) is not.

use crate::case_io::{expansion_ratio, latest_time, read_field, write};
use crate::transonic_airfoil::internal_vectors;
use std::path::Path;

/// The line case (SI units; the solver is incompressible, so forces are per unit density).
#[derive(Clone, Debug, PartialEq)]
pub struct LineSpec {
    /// Half the span `b`, m. A whole number of tenths.
    pub half_span_m: f64,
    pub u_inf_m_s: f64,
    pub nu_m2_s: f64,
    /// Lift per unit density `L / rho`, m^4/s^2.
    pub lift_over_rho: f64,
    pub iterations: u32,
}

impl Default for LineSpec {
    fn default() -> Self {
        LineSpec {
            half_span_m: 1.0,
            u_inf_m_s: 10.0,
            nu_m2_s: 0.01,
            lift_over_rho: 31.4,
            iterations: 1500,
        }
    }
}

/// The cell width of the refined block around the line, m.
pub const CELL: f64 = 0.1;
/// The distance either side of the line the downwash is sampled at (a cell centre), m.
pub const SAMPLE_DISTANCE: f64 = 0.55;

impl LineSpec {
    pub fn span_m(&self) -> f64 {
        2.0 * self.half_span_m
    }

    /// Number of source columns (cells across the span).
    pub fn columns(&self) -> usize {
        (self.span_m() / CELL).round() as usize
    }

    /// Centre of column `i` along the span, m.
    pub fn column_y(&self, i: usize) -> f64 {
        -self.half_span_m + (i as f64 + 0.5) * CELL
    }

    /// Lift of column `i` per unit density, normalised so the columns add up to the set lift.
    pub fn column_lift(&self, i: usize) -> f64 {
        let weight = |k: usize| (1.0 - (self.column_y(k) / self.half_span_m).powi(2)).sqrt();
        let total: f64 = (0..self.columns()).map(weight).sum();
        self.lift_over_rho * weight(i) / total
    }

    /// Prandtl's downwash at the line, m/s: `2 L / (pi rho U s^2)`.
    pub fn downwash_at_line(&self) -> f64 {
        2.0 * self.lift_over_rho / (std::f64::consts::PI * self.u_inf_m_s * self.span_m().powi(2))
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if ![
            self.half_span_m,
            self.u_inf_m_s,
            self.nu_m2_s,
            self.lift_over_rho,
        ]
        .into_iter()
        .all(pos)
        {
            out.push("Span, speed, viscosity and lift must be positive. Enter SI values.".into());
            return out;
        }
        let tenths = self.half_span_m / CELL;
        if (tenths - tenths.round()).abs() > 1e-9 || !(4.0..=15.0).contains(&tenths) {
            out.push(
                "The half span must be a whole number of tenths of a metre between 0.4 and 1.5. Enter 1."
                    .into(),
            );
        }
        let ratio = self.downwash_at_line() / self.u_inf_m_s;
        if ratio > 0.15 {
            out.push(format!(
                "The downwash would be {:.0} percent of the speed: lifting-line theory holds for small values. Lower the lift.",
                100.0 * ratio
            ));
        }
        if self.iterations < 100 {
            out.push("Run at least 100 iterations.".into());
        }
        out
    }
}

/// Writes the case into `dir`. Run `blockMesh`, `topoSet`, then `simpleFoam`.
pub fn write_line(dir: &Path, spec: &LineSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    // Three blocks along each axis, the middle one the refined, uniform one.
    let xs = [-8.0, -1.0, 6.0, 15.0];
    let ys = [-9.0, -1.5, 1.5, 9.0];
    let zs = [-8.0, -0.8, 0.8, 8.0];
    let n_mid = |e: &[f64; 4]| ((e[2] - e[1]) / CELL).round() as u32;
    let outer = |e: &[f64; 4], low: bool, n: u32| {
        let len = if low { e[1] - e[0] } else { e[3] - e[2] };
        let r = expansion_ratio(CELL, len, n);
        if low {
            1.0 / r
        } else {
            r
        }
    };
    let nx = [14u32, n_mid(&xs), 24];
    let ny = [18u32, n_mid(&ys), 18];
    let nz = [16u32, n_mid(&zs), 16];
    let gx = [outer(&xs, true, nx[0]), 1.0, outer(&xs, false, nx[2])];
    let gy = [outer(&ys, true, ny[0]), 1.0, outer(&ys, false, ny[2])];
    let gz = [outer(&zs, true, nz[0]), 1.0, outer(&zs, false, nz[2])];
    let vid = |i: usize, j: usize, k: usize| i + 4 * (j + 4 * k);
    let mut verts = String::new();
    for z in &zs {
        for y in &ys {
            for x in &xs {
                verts.push_str(&format!("    ({x} {y} {z})\n"));
            }
        }
    }
    let mut blocks = String::new();
    for k in 0..3 {
        for j in 0..3 {
            for i in 0..3 {
                blocks.push_str(&format!(
                    "    hex ({} {} {} {} {} {} {} {}) ({} {} {}) simpleGrading ({} {} {})\n",
                    vid(i, j, k),
                    vid(i + 1, j, k),
                    vid(i + 1, j + 1, k),
                    vid(i, j + 1, k),
                    vid(i, j, k + 1),
                    vid(i + 1, j, k + 1),
                    vid(i + 1, j + 1, k + 1),
                    vid(i, j + 1, k + 1),
                    nx[i],
                    ny[j],
                    nz[k],
                    gx[i],
                    gy[j],
                    gz[k]
                ));
            }
        }
    }
    // Boundary faces of the whole box, one quad per block face.
    let mut inlet = String::new();
    let mut outlet = String::new();
    let mut side = String::new();
    for k in 0..3 {
        for j in 0..3 {
            inlet.push_str(&format!(
                "({} {} {} {})",
                vid(0, j, k),
                vid(0, j, k + 1),
                vid(0, j + 1, k + 1),
                vid(0, j + 1, k)
            ));
            outlet.push_str(&format!(
                "({} {} {} {})",
                vid(3, j, k),
                vid(3, j + 1, k),
                vid(3, j + 1, k + 1),
                vid(3, j, k + 1)
            ));
        }
    }
    for k in 0..3 {
        for i in 0..3 {
            side.push_str(&format!(
                "({} {} {} {})",
                vid(i, 0, k),
                vid(i + 1, 0, k),
                vid(i + 1, 0, k + 1),
                vid(i, 0, k + 1)
            ));
            side.push_str(&format!(
                "({} {} {} {})",
                vid(i, 3, k),
                vid(i, 3, k + 1),
                vid(i + 1, 3, k + 1),
                vid(i + 1, 3, k)
            ));
        }
    }
    for j in 0..3 {
        for i in 0..3 {
            side.push_str(&format!(
                "({} {} {} {})",
                vid(i, j, 0),
                vid(i, j + 1, 0),
                vid(i + 1, j + 1, 0),
                vid(i + 1, j, 0)
            ));
            side.push_str(&format!(
                "({} {} {} {})",
                vid(i, j, 3),
                vid(i + 1, j, 3),
                vid(i + 1, j + 1, 3),
                vid(i, j + 1, 3)
            ));
        }
    }
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n{verts});\nblocks\n(\n{blocks});\nedges ();\nboundary\n(\n    inlet {{ type patch; faces ({inlet}); }}\n    outlet {{ type patch; faces ({outlet}); }}\n    farfield {{ type patch; faces ({side}); }}\n);\n"
        ),
    ))?;
    // One cell zone and one source per column of cells along the span.
    let mut actions = String::new();
    let mut options = String::new();
    for i in 0..spec.columns() {
        let y = spec.column_y(i);
        let half = 0.5 * CELL;
        let name = format!("col{i:02}");
        actions.push_str(&format!(
            "    {{ name {name}Cells; type cellSet; action new; source boxToCell; box (-0.1 {} -0.1) (0.1 {} 0.1); }}\n    {{ name {name}; type cellZoneSet; action new; source setToCellZone; set {name}Cells; }}\n",
            y - half,
            y + half
        ));
        // The lift on the body is up (+z); the fluid is pushed down.
        options.push_str(&format!(
            "{name}\n{{\n    type            vectorSemiImplicitSource;\n    active          yes;\n    selectionMode   cellZone;\n    cellZone        {name};\n    volumeMode      absolute;\n    injectionRateSuSp\n    {{\n        U ((0 0 {:e}) 0);\n    }}\n}}\n",
            -spec.column_lift(i)
        ));
    }
    one(write(
        dir,
        "system/topoSetDict",
        "dictionary",
        &format!("actions\n(\n{actions});\n"),
    ))?;
    one(write(dir, "constant/fvOptions", "dictionary", &options))?;
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {};\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   {};\npurgeWrite      1;\nwriteFormat     ascii;\nwritePrecision  8;\ntimeFormat      general;\nrunTimeModifiable false;\n",
            spec.iterations, spec.iterations
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\ndivSchemes\n{\n    default none;\n    div(phi,U) bounded Gauss linearUpwind grad(U);\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n",
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-8; relTol 0.01; }\n    U { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-9; relTol 0.01; }\n}\nSIMPLE\n{\n    nNonOrthogonalCorrectors 0;\n    consistent yes;\n    residualControl { p 1e-6; U 1e-7; }\n}\nrelaxationFactors\n{\n    equations { U 0.9; }\n}\n",
    ))?;
    one(write(
        dir,
        "constant/transportProperties",
        "dictionary",
        &format!("transportModel Newtonian;\nnu {:e};\n", spec.nu_m2_s),
    ))?;
    one(write(
        dir,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType laminar;\n",
    ))?;
    let u = spec.u_inf_m_s;
    one(write(
        dir,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform ({u} 0 0);\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform ({u} 0 0); }}\n    outlet {{ type zeroGradient; }}\n    farfield {{ type freestreamVelocity; freestreamValue uniform ({u} 0 0); value uniform ({u} 0 0); }}\n}}\n"
        ),
    ))?;
    one(write(
        dir,
        "0/p",
        "volScalarField",
        "dimensions      [0 2 -2 0 0 0 0];\ninternalField   uniform 0;\nboundaryField\n{\n    inlet { type zeroGradient; }\n    outlet { type fixedValue; value uniform 0; }\n    farfield { type freestreamPressure; freestreamValue uniform 0; supersonic false; }\n}\n",
    ))?;
    Ok(())
}

/// The solved line against Prandtl's theory.
#[derive(Clone, Debug, PartialEq)]
pub struct LineResult {
    /// Mean of the downwash at `+d` and `-d` over the middle 80 percent of the span, m/s
    /// (positive downward), at the main sampling distance `d = SAMPLE_DISTANCE`.
    pub line_downwash: f64,
    /// Prandtl's `w0`.
    pub theory_downwash: f64,
    /// Standard deviation of the per-station value across the span, as a fraction of the mean.
    pub spread: f64,
    /// Spanwise stations used.
    pub stations: usize,
    /// The same mean at other distances: `(d, downwash)`. It is not constant: nearer the line
    /// the smeared source's own flow adds to it, further out the wake has begun to roll up.
    pub by_distance: Vec<(f64, f64)>,
}

impl LineResult {
    /// Downwash error at the main distance, percent.
    pub fn error_percent(&self) -> f64 {
        100.0 * (self.line_downwash / self.theory_downwash - 1.0)
    }
}

/// The distances `case_report` also samples at (cell centres), m.
pub const OTHER_DISTANCES: [f64; 3] = [0.75, 0.95, 1.45];

/// Mean over the span of the mean of the downwash at `+d` and `-d` of the line, and its spread
/// across the stations, with the station count.
fn sampled(c: &[[f64; 3]], u: &[[f64; 3]], spec: &LineSpec, d: f64) -> Option<(f64, f64, usize)> {
    // Per spanwise station: (sum, count) of the downwash behind and ahead of the line.
    let mut stations: std::collections::BTreeMap<i64, [(f64, usize); 2]> =
        std::collections::BTreeMap::new();
    let tol = 1e-6;
    for i in 0..c.len() {
        let side = if (c[i][0] - d).abs() < tol {
            0
        } else if (c[i][0] + d).abs() < tol {
            1
        } else {
            continue;
        };
        if c[i][1].abs() > 0.8 * spec.half_span_m || c[i][2].abs() > 0.5 * CELL * 1.01 {
            continue;
        }
        let e = stations.entry((c[i][1] / tol).round() as i64).or_default();
        e[side].0 -= u[i][2];
        e[side].1 += 1;
    }
    let values: Vec<f64> = stations
        .values()
        .filter(|e| e[0].1 > 0 && e[1].1 > 0)
        .map(|e| 0.5 * (e[0].0 / e[0].1 as f64 + e[1].0 / e[1].1 as f64))
        .collect();
    if values.len() < 4 {
        return None;
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64;
    Some((mean, var.sqrt() / mean.abs(), values.len()))
}

/// Reads a solved case (after `writeCellCentres`).
pub fn case_report(dir: &Path, time: &str, spec: &LineSpec) -> Result<LineResult, String> {
    let c = internal_vectors(&read_field(dir, time, "C")?)?;
    let u = internal_vectors(&read_field(dir, time, "U")?)?;
    if u.len() != c.len() {
        return Err(
            "The solved fields differ in size. Run the solver and the post-processing again."
                .into(),
        );
    }
    let (mean, spread, stations) = sampled(&c, &u, spec, SAMPLE_DISTANCE)
        .ok_or("The sampling planes have no cells. Run blockMesh again.")?;
    Ok(LineResult {
        line_downwash: mean,
        theory_downwash: spec.downwash_at_line(),
        spread,
        stations,
        by_distance: OTHER_DISTANCES
            .iter()
            .filter_map(|&d| sampled(&c, &u, spec, d).map(|s| (d, s.0)))
            .collect(),
    })
}

/// The newest solved time of a case folder.
pub fn solved_time(dir: &Path) -> Result<String, String> {
    latest_time(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_19_line_column_lifts_add_up_and_follow_the_ellipse() {
        let s = LineSpec::default();
        assert_eq!(s.columns(), 20);
        let total: f64 = (0..20).map(|i| s.column_lift(i)).sum();
        assert!((total - s.lift_over_rho).abs() < 1e-12);
        // Symmetric, largest at the middle, small at the tips.
        assert!((s.column_lift(0) - s.column_lift(19)).abs() < 1e-12);
        assert!(s.column_lift(9) > 3.0 * s.column_lift(0));
        // The discrete sum is within 1 percent of the ellipse's integral L'0 * pi b / 2.
        let l0 = 4.0 * s.lift_over_rho / (std::f64::consts::PI * s.span_m());
        let weight_sum: f64 = (0..20)
            .map(|i| (1.0 - (s.column_y(i) / s.half_span_m).powi(2)).sqrt() * CELL)
            .sum();
        let exact = std::f64::consts::PI * s.half_span_m / 2.0;
        assert!(
            (weight_sum / exact - 1.0).abs() < 0.01,
            "{weight_sum} {exact}"
        );
        assert!(l0 > 0.0);
    }

    #[test]
    fn adv_19_line_theory_numbers() {
        let s = LineSpec::default();
        // w = 2 L / (pi U s^2) = 2 * 31.4 / (pi * 10 * 4) = 0.4997 m/s.
        assert!(
            (s.downwash_at_line() - 0.4997).abs() < 1e-3,
            "{}",
            s.downwash_at_line()
        );
        // Sampling cells exist either side of the line, outside the source cells.
        const { assert!(SAMPLE_DISTANCE > 2.0 * CELL) };
    }

    #[test]
    fn adv_19_line_invalid_inputs_name_the_fix() {
        assert!(LineSpec::default().problems().is_empty());
        let s = LineSpec {
            half_span_m: 1.03,
            ..LineSpec::default()
        };
        assert!(s.problems()[0].contains("whole number of tenths"));
        let s = LineSpec {
            lift_over_rho: 1e4,
            ..LineSpec::default()
        };
        assert!(s.problems()[0].contains("Lower the lift"));
    }

    #[test]
    fn adv_19_line_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-adv19l-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let s = LineSpec::default();
        write_line(&dir, &s).unwrap();
        let mesh = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert_eq!(mesh.matches("hex (").count(), 27);
        let opts = std::fs::read_to_string(dir.join("constant/fvOptions")).unwrap();
        assert_eq!(opts.matches("vectorSemiImplicitSource").count(), 20);
        // The forces written add up to the set lift, downward.
        let total: f64 = opts
            .lines()
            .filter_map(|l| l.trim().strip_prefix("U ((0 0 "))
            .map(|l| l.split(')').next().unwrap().parse::<f64>().unwrap())
            .sum();
        assert!((total + s.lift_over_rho).abs() < 1e-3, "{total}");
        let topo = std::fs::read_to_string(dir.join("system/topoSetDict")).unwrap();
        assert_eq!(topo.matches("boxToCell").count(), 20);
        for f in [
            "0/U",
            "0/p",
            "system/fvSolution",
            "constant/transportProperties",
        ] {
            assert!(dir.join(f).exists(), "{f}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
