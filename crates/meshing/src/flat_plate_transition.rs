//! ADV-14: boundary-layer transition on a flat plate. The case is the ERCOFTAC T3A test (a
//! zero-pressure-gradient plate in 3.3 percent freestream turbulence) solved with `simpleFoam` and
//! the Langtry-Menter `kOmegaSSTLM` transition model; the user enters the freestream turbulence
//! level and the transition point is read from the skin friction.
//!
//! The transition point is the position of the skin-friction minimum (the first minimum that is
//! followed by a rise of at least 10 percent). It is compared with the empirical bypass-transition
//! correlation of Mayle (1991), `Re_theta,s = 400 Tu^(-5/8)` (Tu in percent), evaluated with the
//! solution's own momentum-thickness Reynolds number and local freestream turbulence level, and
//! printed beside two other correlations (Abu-Ghannam and Shaw 1980, Langtry and Menter 2009) and
//! the T3A experiment (skin-friction minimum at x = 0.395 m, Savill 1993).

use crate::case_io::{expansion_ratio, latest_time, read_field, write};
use crate::transonic_airfoil::{internal_scalars, internal_vectors};
use case_writer::hypersonic_plate::patch_vectors;
use std::path::Path;

/// The experiment's skin-friction minimum, m from the leading edge (ERCOFTAC T3A, Savill 1993).
pub const T3A_EXPERIMENT_X_M: f64 = 0.395;

/// The plate case (SI units).
#[derive(Clone, Debug, PartialEq)]
pub struct PlateSpec {
    pub u_inf_m_s: f64,
    pub nu_m2_s: f64,
    /// Freestream turbulence intensity at the inlet, percent.
    pub tu_percent: f64,
    /// Turbulent over laminar viscosity at the inlet.
    pub viscosity_ratio: f64,
    pub length_m: f64,
    /// Free-stream distance ahead of the leading edge, m.
    pub lead_in_m: f64,
    pub height_m: f64,
    /// Streamwise cell size, m.
    pub cell_x_m: f64,
    /// First cell height at the wall, m.
    pub first_cell_m: f64,
    /// Cells across the height.
    pub ny: u32,
    pub max_iterations: u32,
}

impl Default for PlateSpec {
    /// The T3A conditions.
    fn default() -> Self {
        PlateSpec {
            u_inf_m_s: 5.4,
            nu_m2_s: 1.5e-5,
            tu_percent: 3.3,
            viscosity_ratio: 12.0,
            length_m: 1.2,
            lead_in_m: 0.04,
            height_m: 0.4,
            cell_x_m: 2.5e-3,
            first_cell_m: 3e-5,
            ny: 72,
            max_iterations: 3000,
        }
    }
}

impl PlateSpec {
    /// Turbulent kinetic energy at the inlet, m2/s2.
    pub fn k_inlet(&self) -> f64 {
        1.5 * (self.u_inf_m_s * self.tu_percent / 100.0).powi(2)
    }

    /// Specific dissipation at the inlet, 1/s.
    pub fn omega_inlet(&self) -> f64 {
        self.k_inlet() / (self.nu_m2_s * self.viscosity_ratio)
    }

    /// Reynolds number of the plate length.
    pub fn reynolds_length(&self) -> f64 {
        self.u_inf_m_s * self.length_m / self.nu_m2_s
    }

    /// Cells ahead of the leading edge and along the plate.
    pub fn cells_x(&self) -> (u32, u32) {
        (
            ((self.lead_in_m / self.cell_x_m).round() as u32).max(2),
            (self.length_m / self.cell_x_m).round() as u32,
        )
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if ![
            self.u_inf_m_s,
            self.nu_m2_s,
            self.length_m,
            self.lead_in_m,
            self.height_m,
            self.cell_x_m,
            self.first_cell_m,
            self.viscosity_ratio,
        ]
        .into_iter()
        .all(pos)
        {
            out.push(
                ui_text::tr!(
                    "meshing.flat_plate_transition.speed_viscosity_lengths_cell_sizes_and"
                )
                .into(),
            );
        }
        if !(self.tu_percent >= 0.3 && self.tu_percent <= 10.0) {
            out.push(
                ui_text::tr!(
                    "meshing.flat_plate_transition.the_freestream_turbulence_level_must_be"
                )
                .into(),
            );
        }
        if self.ny < 20 || self.max_iterations < 100 {
            out.push(
                ui_text::tr!("meshing.flat_plate_transition.use_at_least_20_cells_across").into(),
            );
        }
        if pos(self.first_cell_m) && pos(self.u_inf_m_s) && pos(self.nu_m2_s) {
            // Turbulent skin friction about 0.005 over the plate: u_tau = U sqrt(cf / 2).
            let y_plus = self.first_cell_m * self.u_inf_m_s * (0.0025f64).sqrt() / self.nu_m2_s;
            if y_plus > 1.0 {
                out.push(ui_text::tr!(
                    "meshing.flat_plate_transition.the_first_cell_is_at_y",
                    y_plus = format!("{:.1}", y_plus),
                    sqrt = format!(
                        "{:.1e}",
                        self.nu_m2_s / (self.u_inf_m_s * (0.0025f64).sqrt())
                    )
                ));
            }
        }
        if pos(self.height_m) && pos(self.length_m) && self.height_m < 0.1 * self.length_m {
            out.push(
                ui_text::tr!("meshing.flat_plate_transition.the_height_must_be_at_least").into(),
            );
        }
        out
    }
}

/// The inlet `Re_theta,t` of the model (Langtry and Menter 2009), `Tu` in percent.
pub fn re_theta_t_freestream(tu: f64) -> f64 {
    if tu <= 1.3 {
        1173.51 - 589.428 * tu + 0.2196 / (tu * tu)
    } else {
        331.5 * (tu - 0.5658).powf(-0.671)
    }
}

/// Mayle (1991): momentum-thickness Reynolds number at the start of bypass transition.
pub fn re_theta_mayle(tu: f64) -> f64 {
    400.0 * tu.powf(-0.625)
}

/// Abu-Ghannam and Shaw (1980) for zero pressure gradient.
pub fn re_theta_abu_ghannam_shaw(tu: f64) -> f64 {
    163.0 + (6.91 - tu).exp()
}

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh`,
/// `simpleFoam` and `postProcess -func writeCellCentres -latestTime` afterwards.
pub fn write_plate(dir: &Path, spec: &PlateSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let (na, nb) = spec.cells_x();
    let (a, l, h, w) = (spec.lead_in_m, spec.length_m, spec.height_m, 0.01);
    let ey = expansion_ratio(spec.first_cell_m, h, spec.ny);
    let ny = spec.ny;
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n    (-{a} 0 0) (0 0 0) ({l} 0 0) ({l} {h} 0) (0 {h} 0) (-{a} {h} 0)\n    (-{a} 0 {w}) (0 0 {w}) ({l} 0 {w}) ({l} {h} {w}) (0 {h} {w}) (-{a} {h} {w})\n);\n\
             blocks\n(\n    hex (0 1 4 5 6 7 10 11) ({na} {ny} 1) simpleGrading (1 {ey} 1)\n    hex (1 2 3 4 7 8 9 10) ({nb} {ny} 1) simpleGrading (1 {ey} 1)\n);\n\
             boundary\n(\n    inlet {{ type patch; faces ((0 6 11 5)); }}\n    above {{ type patch; faces ((0 1 7 6)); }}\n    top {{ type patch; faces ((5 11 10 4) (4 10 9 3)); }}\n    outlet {{ type patch; faces ((2 3 9 8)); }}\n    plate {{ type wall; faces ((1 2 8 7)); }}\n    frontAndBack {{ type empty; faces ((0 5 4 1) (6 7 10 11) (1 4 3 2) (7 8 9 10)); }}\n);\n"
        ),
    ))?;
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {n};\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   {n};\npurgeWrite      1;\nwriteFormat     ascii;\nwritePrecision  8;\ntimeFormat      general;\ntimePrecision   6;\nrunTimeModifiable false;\n\
             functions\n{{\n    wallShearStress\n    {{\n        type            wallShearStress;\n        libs            (fieldFunctionObjects);\n        patches         (plate);\n        executeControl  writeTime;\n        writeControl    writeTime;\n    }}\n}}\n",
            n = spec.max_iterations
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\ndivSchemes\n{\n    default             none;\n    div(phi,U)          bounded Gauss linearUpwind grad(U);\n    turbulence          bounded Gauss linearUpwind default;\n    div(phi,k)          $turbulence;\n    div(phi,omega)      $turbulence;\n    div(phi,gammaInt)   $turbulence;\n    div(phi,ReThetat)   $turbulence;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\nwallDist { method meshWave; }\n",
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    p { solver GAMG; tolerance 1e-6; relTol 0.1; smoother GaussSeidel; }\n    \"(U|k|omega|gammaInt|ReThetat)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0.1; maxIter 10; }\n}\nSIMPLE\n{\n    consistent yes;\n    residualControl\n    {\n        p 1e-5;\n        U 1e-6;\n        \"(k|omega|gammaInt|ReThetat)\" 1e-4;\n    }\n}\nrelaxationFactors { equations { \".*\" 0.9; } }\n",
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
        "simulationType RAS;\nRAS\n{\n    RASModel kOmegaSSTLM;\n    turbulence on;\n    printCoeffs on;\n}\n",
    ))?;
    let u = spec.u_inf_m_s;
    let field = |name: &str,
                 class: &str,
                 dims: &str,
                 internal: &str,
                 inlet: &str,
                 outlet: &str,
                 plate: &str,
                 sides: &str| {
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    inlet {inlet}\n    outlet {outlet}\n    plate {plate}\n    above {sides}\n    top {sides}\n    frontAndBack {{ type empty; }}\n}}\n"
            ),
        ))
    };
    let fixed = |v: &str| format!("{{ type fixedValue; value uniform {v}; }}");
    let zg = "{ type zeroGradient; }";
    let uni = format!("({u} 0 0)");
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        &uni,
        &fixed(&uni),
        zg,
        "{ type noSlip; }",
        "{ type slip; }",
    )?;
    field(
        "p",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        "0",
        zg,
        "{ type fixedValue; value uniform 0; }",
        zg,
        zg,
    )?;
    let k = format!("{:e}", spec.k_inlet());
    field(
        "k",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        &k,
        &fixed(&k),
        zg,
        "{ type fixedValue; value uniform 0; }",
        zg,
    )?;
    let om = format!("{:e}", spec.omega_inlet());
    field(
        "omega",
        "volScalarField",
        "[0 0 -1 0 0 0 0]",
        &om,
        &fixed(&om),
        zg,
        &format!("{{ type omegaWallFunction; value uniform {om}; }}"),
        zg,
    )?;
    field(
        "nut",
        "volScalarField",
        "[0 2 -1 0 0 0 0]",
        "0",
        "{ type calculated; value uniform 0; }",
        "{ type calculated; value uniform 0; }",
        "{ type nutkWallFunction; value uniform 0; }",
        "{ type calculated; value uniform 0; }",
    )?;
    let ret = format!("{:.4}", re_theta_t_freestream(spec.tu_percent));
    field(
        "ReThetat",
        "volScalarField",
        "[0 0 0 0 0 0 0]",
        &ret,
        &fixed(&ret),
        zg,
        zg,
        zg,
    )?;
    field(
        "gammaInt",
        "volScalarField",
        "[0 0 0 0 0 0 0]",
        "1",
        &fixed("1"),
        zg,
        zg,
        zg,
    )?;
    Ok(())
}

/// One station on the plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    /// Distance from the leading edge, m.
    pub x_m: f64,
    pub cf: f64,
    /// Momentum-thickness Reynolds number.
    pub re_theta: f64,
    /// Local freestream turbulence level, percent of the inlet speed.
    pub tu_percent: f64,
}

/// Where the transition is, from the skin friction and against the correlations.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitionResult {
    /// Skin-friction minimum, m.
    pub x_transition_m: f64,
    pub re_theta_at_transition: f64,
    pub tu_at_transition_percent: f64,
    /// Where the solution's `Re_theta` reaches each correlation, m (None if never on the plate).
    pub x_mayle_m: Option<f64>,
    pub x_abu_ghannam_shaw_m: Option<f64>,
    pub x_langtry_menter_m: Option<f64>,
    pub stations: Vec<Station>,
}

impl TransitionResult {
    /// Error of the transition point against the Mayle correlation, percent of the correlation.
    pub fn error_percent(&self) -> Option<f64> {
        self.x_mayle_m
            .map(|r| 100.0 * (self.x_transition_m - r) / r)
    }

    /// Error against the experiment's skin-friction minimum, percent.
    pub fn experiment_error_percent(&self) -> f64 {
        100.0 * (self.x_transition_m - T3A_EXPERIMENT_X_M) / T3A_EXPERIMENT_X_M
    }
}

/// The first skin-friction minimum followed by a rise of at least 10 percent, from `x_min` on.
pub fn skin_friction_minimum(stations: &[Station], x_min: f64) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, s) in stations.iter().enumerate() {
        if s.x_m < x_min {
            continue;
        }
        match best {
            None => best = Some(i),
            Some(b) if s.cf < stations[b].cf => best = Some(i),
            Some(b) if s.cf > 1.1 * stations[b].cf => return Some(b),
            _ => {}
        }
    }
    None
}

/// First position where `re_theta` reaches `correlation(tu)`, by linear interpolation.
pub fn correlation_crossing(
    stations: &[Station],
    x_min: f64,
    correlation: fn(f64) -> f64,
) -> Option<f64> {
    let g = |s: &Station| s.re_theta - correlation(s.tu_percent);
    let mut prev: Option<&Station> = None;
    for s in stations.iter().filter(|s| s.x_m >= x_min) {
        if g(s) >= 0.0 {
            return Some(match prev {
                Some(p) if g(p) < 0.0 => {
                    let t = -g(p) / (g(s) - g(p));
                    p.x_m + t * (s.x_m - p.x_m)
                }
                _ => s.x_m,
            });
        }
        prev = Some(s);
    }
    None
}

/// Analyses stations along the plate.
pub fn analyse(stations: Vec<Station>) -> Result<TransitionResult, String> {
    let i = skin_friction_minimum(&stations, 0.05).ok_or(ui_text::tr!(
        "meshing.flat_plate_transition.the_skin_friction_has_no_minimum"
    ))?;
    let s = stations[i];
    Ok(TransitionResult {
        x_transition_m: s.x_m,
        re_theta_at_transition: s.re_theta,
        tu_at_transition_percent: s.tu_percent,
        x_mayle_m: correlation_crossing(&stations, 0.02, re_theta_mayle),
        x_abu_ghannam_shaw_m: correlation_crossing(&stations, 0.02, re_theta_abu_ghannam_shaw),
        x_langtry_menter_m: correlation_crossing(&stations, 0.02, re_theta_t_freestream),
        stations,
    })
}

/// Reads a solved case (after `writeCellCentres` and the `wallShearStress` function object).
pub fn case_report(dir: &Path, time: &str, spec: &PlateSpec) -> Result<TransitionResult, String> {
    let centres = internal_vectors(&read_field(dir, time, "C")?)?;
    let u = internal_vectors(&read_field(dir, time, "U")?)?;
    let k = internal_scalars(&read_field(dir, time, "k")?)?;
    let tau = patch_vectors(&read_field(dir, time, "wallShearStress")?, "plate")?;
    let faces = patch_vectors(&read_field(dir, time, "C")?, "plate")?;
    let (na, nb) = spec.cells_x();
    let (na, nb, ny) = (na as usize, nb as usize, spec.ny as usize);
    if centres.len() != (na + nb) * ny || u.len() != centres.len() || k.len() != centres.len() {
        return Err(
            ui_text::tr!("meshing.flat_plate_transition.the_solved_case_does_not_match").into(),
        );
    }
    if tau.len() != nb || faces.len() != nb {
        return Err(
            ui_text::tr!("meshing.flat_plate_transition.the_plate_patch_has_the_wrong").into(),
        );
    }
    let ue_y = (0.15 * spec.height_m).min(0.06);
    let base = na * ny;
    let mut stations = Vec::with_capacity(nb);
    for i in 0..nb {
        let idx = |j: usize| base + j * nb + i;
        // Freestream level: the first cell above `ue_y`, well outside the boundary layer.
        let jf = (0..ny)
            .find(|&j| centres[idx(j)][1] >= ue_y)
            .unwrap_or(ny - 1);
        // Edge velocity: the column maximum below that; the layer ends where it reaches 99.5 percent.
        let ue = (0..=jf).map(|j| u[idx(j)][0]).fold(f64::MIN, f64::max);
        let je = (0..=jf).find(|&j| u[idx(j)][0] >= 0.995 * ue).unwrap_or(jf);
        let mut theta = 0.0;
        let (mut y0, mut f0) = (0.0, 0.0);
        for j in 0..=je {
            let y = centres[idx(j)][1];
            let r = (u[idx(j)][0] / ue).min(1.0);
            let f = r * (1.0 - r);
            theta += 0.5 * (f0 + f) * (y - y0);
            y0 = y;
            f0 = f;
        }
        let x = faces[i][0];
        stations.push(Station {
            x_m: x,
            cf: -2.0 * tau[i][0] / (spec.u_inf_m_s * spec.u_inf_m_s),
            re_theta: theta * ue / spec.nu_m2_s,
            tu_percent: 100.0 * (2.0 * k[idx(jf)] / 3.0).sqrt() / spec.u_inf_m_s,
        });
    }
    analyse(stations)
}

/// The newest solved time of a case folder.
pub fn solved_time(dir: &Path) -> Result<String, String> {
    latest_time(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic() -> Vec<Station> {
        // Laminar Cf = 0.664 / sqrt(Re_x) falling, then a turbulent rise after x = 0.4.
        (1..=120)
            .map(|i| {
                let x = i as f64 * 0.01;
                let re_x = 5.4 * x / 1.5e-5;
                let lam = 0.664 / re_x.sqrt();
                let cf = if x < 0.4 {
                    lam
                } else {
                    lam + 0.004 * (x - 0.4)
                };
                Station {
                    x_m: x,
                    cf,
                    re_theta: 0.664 * re_x.sqrt(),
                    tu_percent: 3.3 * (1.0 - 0.5 * x / 1.2),
                }
            })
            .collect()
    }

    #[test]
    fn adv_14_correlations_have_the_published_values() {
        // Mayle at Tu 2 percent: 400 * 2^-0.625 = 259.
        assert!((re_theta_mayle(2.0) - 259.4).abs() < 0.3);
        // Abu-Ghannam and Shaw at Tu 3 percent: 163 + e^3.91 = 213.
        assert!((re_theta_abu_ghannam_shaw(3.0) - 213.0).abs() < 1.0);
        // Langtry and Menter at Tu 3.3 percent.
        assert!((re_theta_t_freestream(3.3) - 168.8).abs() < 0.5);
        // Both branches meet near Tu 1.3 percent.
        assert!((re_theta_t_freestream(1.3) - re_theta_t_freestream(1.3001)).abs() < 2.0);
    }

    #[test]
    fn adv_14_finds_the_skin_friction_minimum() {
        let s = synthetic();
        let i = skin_friction_minimum(&s, 0.05).unwrap();
        assert!((s[i].x_m - 0.4).abs() < 0.02, "{}", s[i].x_m);
        // A purely laminar curve has no minimum followed by a rise.
        let lam: Vec<Station> = s.iter().filter(|p| p.x_m < 0.39).copied().collect();
        assert!(skin_friction_minimum(&lam, 0.05).is_none());
        assert!(analyse(lam).is_err());
    }

    #[test]
    fn adv_14_correlation_crossing_is_interpolated() {
        let r = analyse(synthetic()).unwrap();
        let x = r.x_mayle_m.unwrap();
        // Re_theta = 0.664 sqrt(5.4 x / 1.5e-5) equals 400 Tu^-0.625 with Tu = 3.3 (1 - x/2.4).
        let st = |x: f64| {
            let re = 0.664 * (5.4 * x / 1.5e-5).sqrt();
            re - re_theta_mayle(3.3 * (1.0 - 0.5 * x / 1.2))
        };
        assert!(st(x).abs() < 3.0, "{x} {}", st(x));
        assert!(r.error_percent().is_some());
    }

    #[test]
    fn adv_14_invalid_inputs_name_the_fix() {
        let ok = PlateSpec::default();
        assert!(ok.problems().is_empty());
        let mut s = ok.clone();
        s.tu_percent = 30.0;
        assert!(s.problems()[0].contains("between 0.3 and 10 percent"));
        let mut s = ok.clone();
        s.first_cell_m = 1e-3;
        assert!(s.problems().iter().any(|p| p.contains("y+")));
        let mut s = ok;
        s.height_m = 0.05;
        assert!(s.problems().iter().any(|p| p.contains("height")));
    }

    #[test]
    fn adv_14_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-adv14-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_plate(&dir, &PlateSpec::default()).unwrap();
        let turb = std::fs::read_to_string(dir.join("constant/turbulenceProperties")).unwrap();
        assert!(turb.contains("kOmegaSSTLM"));
        let k = std::fs::read_to_string(dir.join("0/k")).unwrap();
        // 1.5 (5.4 * 0.033)^2 = 0.04763.
        assert!(k.contains("4.7632"), "{k}");
        for f in ["U", "p", "k", "omega", "nut", "ReThetat", "gammaInt"] {
            assert!(dir.join("0").join(f).exists(), "{f}");
        }
        let mesh = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(
            mesh.contains("(16 72 1)") && mesh.contains("(480 72 1)"),
            "{mesh}"
        );
        assert!(write_plate(
            &dir,
            &PlateSpec {
                tu_percent: 0.0,
                ..PlateSpec::default()
            }
        )
        .is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
