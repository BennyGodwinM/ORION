//! ADV-25: rigid body motion with six degrees of freedom, checked on a sphere falling in still
//! air. The sphere is a small light bead (default 0.1 mm, 120 kg/m3, terminal Reynolds number
//! about 0.24), the case an axisymmetric wedge solved laminar by `pimpleFoam` with OpenFOAM's
//! `sixDoFRigidBodyMotion`: the sphere's motion comes from the pressure and viscous forces on it
//! and its weight, with the mesh moving with it. A line constraint keeps it on the axis and an
//! orientation constraint stops it turning.
//!
//! The terminal velocity read from the run is compared with the drag balance: the speed at which
//! `(rho_s - rho) V g = 1/2 rho Cd(Re) A v^2`, with the Schiller-Naumann drag coefficient
//! `Cd = 24/Re (1 + 0.15 Re^0.687)`; the Oseen coefficient `24/Re (1 + 3 Re/16)` is printed too.
//!
//! The pressure is the dynamic one, so buoyancy is not in the forces: the weight given to the
//! motion solver is the net weight, `g (1 - rho/rho_s)`. In a wedge the sphere's mass is the
//! sector's share of it.

use crate::case_io::{expansion_ratio, latest_time, write};
use std::path::Path;

/// The falling sphere case (SI units). The fall is along +x.
#[derive(Clone, Debug, PartialEq)]
pub struct SphereSpec {
    pub diameter_m: f64,
    pub sphere_density_kg_m3: f64,
    pub air_density_kg_m3: f64,
    pub air_viscosity_pa_s: f64,
    pub gravity_m_s2: f64,
    /// Sector angle of the wedge, degrees.
    pub wedge_deg: f64,
    /// Domain radius in sphere radii.
    pub domain_radii: f64,
    /// Cells across each of the 4 angular sectors, and radially.
    pub angular_cells: u32,
    pub radial_cells: u32,
    /// First cell height as a fraction of the radius.
    pub first_cell_fraction: f64,
    /// Run length in relaxation times of the sphere (with its added mass).
    pub relaxation_times: f64,
    /// Time step in relaxation times.
    pub steps_per_relaxation: f64,
}

impl Default for SphereSpec {
    fn default() -> Self {
        SphereSpec {
            diameter_m: 1e-4,
            sphere_density_kg_m3: 120.0,
            air_density_kg_m3: 1.2,
            air_viscosity_pa_s: 1.8e-5,
            gravity_m_s2: 9.81,
            wedge_deg: 5.0,
            domain_radii: 500.0,
            angular_cells: 20,
            radial_cells: 80,
            first_cell_fraction: 0.04,
            relaxation_times: 12.0,
            steps_per_relaxation: 75.0,
        }
    }
}

impl SphereSpec {
    pub fn radius_m(&self) -> f64 {
        0.5 * self.diameter_m
    }

    pub fn volume_m3(&self) -> f64 {
        std::f64::consts::PI / 6.0 * self.diameter_m.powi(3)
    }

    pub fn nu_m2_s(&self) -> f64 {
        self.air_viscosity_pa_s / self.air_density_kg_m3
    }

    /// Net weight per unit mass of the sphere, `g (1 - rho/rho_s)`, m/s2.
    pub fn effective_gravity(&self) -> f64 {
        self.gravity_m_s2 * (1.0 - self.air_density_kg_m3 / self.sphere_density_kg_m3)
    }

    /// Relaxation time with the added mass: `(rho_s + rho/2) d^2 / (18 mu)`, s.
    pub fn relaxation_time_s(&self) -> f64 {
        (self.sphere_density_kg_m3 + 0.5 * self.air_density_kg_m3) * self.diameter_m.powi(2)
            / (18.0 * self.air_viscosity_pa_s)
    }

    pub fn end_time_s(&self) -> f64 {
        self.relaxation_times * self.relaxation_time_s()
    }

    pub fn time_step_s(&self) -> f64 {
        self.relaxation_time_s() / self.steps_per_relaxation
    }

    /// Reynolds number of speed `v`.
    pub fn reynolds(&self, v: f64) -> f64 {
        self.air_density_kg_m3 * v * self.diameter_m / self.air_viscosity_pa_s
    }

    /// The terminal speed for a drag coefficient law `cd(Re)`, by bisection on the balance
    /// `(rho_s - rho) V g = 1/2 rho Cd A v^2`, m/s.
    pub fn terminal_speed(&self, cd: fn(f64) -> f64) -> f64 {
        let weight = (self.sphere_density_kg_m3 - self.air_density_kg_m3)
            * self.volume_m3()
            * self.gravity_m_s2;
        let area = std::f64::consts::PI * self.radius_m().powi(2);
        let balance = |v: f64| 0.5 * self.air_density_kg_m3 * cd(self.reynolds(v)) * area * v * v;
        let (mut lo, mut hi) = (1e-9, 1e3);
        for _ in 0..200 {
            let mid = 0.5 * (lo + hi);
            if balance(mid) < weight {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if ![
            self.diameter_m,
            self.sphere_density_kg_m3,
            self.air_density_kg_m3,
            self.air_viscosity_pa_s,
            self.gravity_m_s2,
            self.domain_radii,
            self.first_cell_fraction,
            self.relaxation_times,
            self.steps_per_relaxation,
        ]
        .into_iter()
        .all(pos)
        {
            out.push(
                ui_text::tr!("meshing.falling_sphere.sizes_densities_viscosity_gravity_and_run")
                    .into(),
            );
            return out;
        }
        if self.sphere_density_kg_m3 <= self.air_density_kg_m3 {
            out.push(ui_text::tr!("meshing.falling_sphere.the_sphere_must_be_denser_than").into());
        }
        if !(self.wedge_deg > 0.5 && self.wedge_deg <= 10.0) {
            out.push(ui_text::tr!("meshing.falling_sphere.the_wedge_angle_must_be_between").into());
        }
        if self.angular_cells < 8 || self.radial_cells < 20 {
            out.push(ui_text::tr!("meshing.falling_sphere.use_at_least_8_cells_across").into());
        }
        if self.domain_radii < 100.0 {
            out.push(ui_text::tr!("meshing.falling_sphere.make_the_domain_at_least_100").into());
        }
        if self.first_cell_fraction >= 0.2 {
            out.push(ui_text::tr!("meshing.falling_sphere.use_a_first_cell_below_a").into());
        }
        let v = self.terminal_speed(cd_schiller_naumann);
        let re = self.reynolds(v);
        if re > 5.0 {
            out.push(ui_text::tr!(
                "meshing.falling_sphere.the_terminal_reynolds_number_is_the",
                re = format!("{:.1}", re)
            ));
        }
        out
    }
}

/// Schiller-Naumann drag coefficient (Re below about 800).
pub fn cd_schiller_naumann(re: f64) -> f64 {
    24.0 / re * (1.0 + 0.15 * re.powf(0.687))
}

/// Oseen's drag coefficient, `24/Re (1 + 3 Re/16)`.
pub fn cd_oseen(re: f64) -> f64 {
    24.0 / re * (1.0 + 3.0 * re / 16.0)
}

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh` and
/// `pimpleFoam` afterwards; the motion is in `postProcessing/sixDoFRigidBodyState`.
pub fn write_sphere(dir: &Path, spec: &SphereSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let a = spec.radius_m();
    let rout = spec.domain_radii * a;
    let half = (0.5 * spec.wedge_deg).to_radians();
    let (c, s) = (half.cos(), half.sin());
    let sectors = 4usize;
    // Vertices per polar angle: (inner, outer) x (lower, upper), the poles collapsed on the axis.
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut ids = vec![[[0usize; 2]; 2]; sectors + 1];
    for (i, row) in ids.iter_mut().enumerate() {
        let phi = std::f64::consts::PI * i as f64 / sectors as f64;
        let pole = i == 0 || i == sectors;
        for (ring, rad) in [a, rout].into_iter().enumerate() {
            let (x, r) = (rad * phi.cos(), (rad * phi.sin()).max(0.0));
            let r = if pole { 0.0 } else { r };
            for upper in 0..2 {
                if pole && upper == 1 {
                    row[ring][1] = row[ring][0];
                    continue;
                }
                let z = if upper == 1 { r * s } else { -r * s };
                verts.push([x, r * c, z]);
                row[ring][upper] = verts.len() - 1;
            }
        }
    }
    let ey = expansion_ratio(spec.first_cell_fraction * a, rout - a, spec.radial_cells);
    let (nr, na) = (spec.radial_cells, spec.angular_cells);
    let mut blocks = String::new();
    let mut edges = String::new();
    let mut sphere = String::new();
    let mut far = String::new();
    let mut axis = String::new();
    let mut back = String::new();
    let mut front = String::new();
    for sct in 0..sectors {
        let (i0, i1) = (sct, sct + 1);
        let v = [
            ids[i0][0][0],
            ids[i0][1][0],
            ids[i1][1][0],
            ids[i1][0][0],
            ids[i0][0][1],
            ids[i0][1][1],
            ids[i1][1][1],
            ids[i1][0][1],
        ];
        blocks.push_str(&format!(
            // not-ui-text: OpenFOAM dictionary text
            "    hex ({} {} {} {} {} {} {} {}) ({nr} {na} 1) simpleGrading ({ey} 1 1)\n",
            v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]
        ));
        sphere.push_str(&format!("({} {} {} {})", v[0], v[3], v[7], v[4]));
        far.push_str(&format!("({} {} {} {})", v[1], v[2], v[6], v[5]));
        back.push_str(&format!("({} {} {} {})", v[0], v[1], v[2], v[3]));
        front.push_str(&format!("({} {} {} {})", v[4], v[5], v[6], v[7]));
        if sct == 0 {
            axis.push_str(&format!("({} {} {} {})", v[0], v[1], v[5], v[4]));
        }
        if sct == sectors - 1 {
            axis.push_str(&format!("({} {} {} {})", v[3], v[2], v[6], v[7]));
        }
        // Arcs on the sphere and the outer ring, lower and upper.
        let mid = std::f64::consts::PI * (sct as f64 + 0.5) / sectors as f64;
        for (ring, rad) in [a, rout].into_iter().enumerate() {
            let (x, r) = (rad * mid.cos(), rad * mid.sin());
            for (upper, (from, to)) in ids[i0][ring].iter().zip(&ids[i1][ring]).enumerate() {
                let z = if upper == 1 { r * s } else { -r * s };
                // not-ui-text: OpenFOAM dictionary text
                edges.push_str(&format!("    arc {from} {to} ({x} {} {z})\n", r * c));
            }
        }
    }
    let vlist: String = verts
        .iter()
        .map(|p| format!("    ({} {} {})\n", p[0], p[1], p[2]))
        .collect();
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "mergeType points;\nscale 1;\nvertices\n(\n{vlist});\nblocks\n(\n{blocks});\nedges\n(\n{edges});\nboundary\n(\n    sphere {{ type wall; faces ({sphere}); }}\n    farField {{ type patch; faces ({far}); }}\n    axis {{ type empty; faces ({axis}); }}\n    back {{ type wedge; faces ({back}); }}\n    front {{ type wedge; faces ({front}); }}\n);\n"
        ),
    ))?;
    let dt = spec.time_step_s();
    let end = spec.end_time_s();
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     pimpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end:e};\ndeltaT          {dt:e};\nwriteControl    runTime;\nwriteInterval   {end:e};\npurgeWrite      1;\nwriteFormat     ascii;\nwritePrecision  10;\ntimeFormat      general;\ntimePrecision   8;\nrunTimeModifiable false;\n\
             functions\n{{\n    sixDoFRigidBodyState\n    {{\n        type           sixDoFRigidBodyState;\n        libs           (sixDoFRigidBodyState);\n        angleFormat    degrees;\n    }}\n}}\n"
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default Euler; }\ngradSchemes { default Gauss linear; }\ndivSchemes\n{\n    default none;\n    div(phi,U) Gauss linearUpwind grad(U);\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\nwallDist { method meshWave; }\n",
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    \"pcorr.*\" { solver GAMG; tolerance 1e-6; relTol 0; smoother GaussSeidel; }\n    p { solver GAMG; tolerance 1e-8; relTol 0.01; smoother GaussSeidel; }\n    pFinal { $p; tolerance 1e-8; relTol 0; }\n    \"U.*\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-9; relTol 0; }\n    cellDisplacement { solver GAMG; tolerance 1e-8; relTol 0; smoother GaussSeidel; }\n}\nPIMPLE\n{\n    correctPhi yes;\n    nOuterCorrectors 1;\n    nCorrectors 3;\n    nNonOrthogonalCorrectors 0;\n    pRefCell 0;\n    pRefValue 0;\n}\n",
    ))?;
    one(write(
        dir,
        "constant/transportProperties",
        "dictionary",
        &format!("transportModel Newtonian;\nnu {:e};\n", spec.nu_m2_s()),
    ))?;
    one(write(
        dir,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType laminar;\n",
    ))?;
    let share = spec.wedge_deg / 360.0;
    let mass = spec.sphere_density_kg_m3 * spec.volume_m3() * share;
    let inertia = 0.4 * mass * a * a;
    one(write(
        dir,
        "constant/dynamicMeshDict",
        "dictionary",
        &format!(
            "dynamicFvMesh   dynamicMotionSolverFvMesh;\nmotionSolverLibs (sixDoFRigidBodyMotion);\nmotionSolver    sixDoFRigidBodyMotion;\npatches         (sphere);\ninnerDistance   {inner:e};\nouterDistance   {outer:e};\nmass            {mass:e};\ncentreOfMass    (0 0 0);\nmomentOfInertia ({inertia:e} {inertia:e} {inertia:e});\norientation     (1 0 0 0 1 0 0 0 1);\nvelocity        (0 0 0);\nangularMomentum (0 0 0);\ng               ({g} 0 0);\nrho             rhoInf;\nrhoInf          {rho};\nreport          on;\nsolver {{ type symplectic; }}\nconstraints\n{{\n    onAxis\n    {{\n        sixDoFRigidBodyMotionConstraint line;\n        centreOfRotation (0 0 0);\n        direction (1 0 0);\n    }}\n    noTurn\n    {{\n        sixDoFRigidBodyMotionConstraint orientation;\n    }}\n}}\nrestraints {{}}\n",
            inner = 30.0 * a,
            outer = 0.4 * rout,
            g = spec.effective_gravity(),
            rho = spec.air_density_kg_m3
        ),
    ))?;
    let field = |name: &str,
                 class: &str,
                 dims: &str,
                 internal: &str,
                 sphere_bc: &str,
                 far_bc: &str| {
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    sphere {sphere_bc}\n    farField {far_bc}\n    axis {{ type empty; }}\n    back {{ type wedge; }}\n    front {{ type wedge; }}\n}}\n"
            ),
        ))
    };
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        "(0 0 0)",
        "{ type movingWallVelocity; value uniform (0 0 0); }",
        "{ type fixedValue; value uniform (0 0 0); }",
    )?;
    field(
        "p",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        "0",
        "{ type zeroGradient; }",
        "{ type zeroGradient; }",
    )?;
    field(
        "pointDisplacement",
        "pointVectorField",
        "[0 1 0 0 0 0 0]",
        "(0 0 0)",
        "{ type calculated; value uniform (0 0 0); }",
        "{ type fixedValue; value uniform (0 0 0); }",
    )?;
    Ok(())
}

/// Run length of the prescribed-motion case in relaxation times of the sphere. The impulsive
/// start's drag settles to the steady value long before this.
const PRESCRIBED_RELAXATION_TIMES: f64 = 8.0;

/// Writes the same sphere as `write_sphere` but with a PRESCRIBED motion (ADV-25: "prescribed
/// motion and free motion from the forces"): the whole mesh, sphere and domain, translates along
/// the fall at `speed_m_s` by OpenFOAM's `solidBody` motion solver (`linearMotion`) while the air
/// is at rest far away (`farField` holds the lab-frame velocity 0). The sphere starts at that
/// speed at once. A `forces` function object measures the drag; steady drag on a body moving
/// through still fluid equals the drag in a uniform stream (Galilean invariance), so it is
/// compared with `1/2 rho Cd A v^2` with Schiller-Naumann's `Cd`.
pub fn write_prescribed(dir: &Path, spec: &SphereSpec, speed_m_s: f64) -> Result<(), Vec<String>> {
    if !(speed_m_s.is_finite() && speed_m_s > 0.0) {
        return Err(vec![ui_text::tr!(
            "meshing.falling_sphere.the_prescribed_speed_must_be_a"
        )
        .into()]);
    }
    let re = spec.reynolds(speed_m_s);
    if re > 5.0 {
        return Err(vec![ui_text::tr!(
            "meshing.falling_sphere.the_prescribed_speed_gives_a_reynolds",
            re = format!("{:.1}", re)
        )]);
    }
    write_sphere(dir, spec)?;
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let tau = spec.relaxation_time_s();
    let end = PRESCRIBED_RELAXATION_TIMES * tau;
    let dt = spec.time_step_s();
    one(write(
        dir,
        "constant/dynamicMeshDict",
        "dictionary",
        &format!(
            "dynamicFvMesh   dynamicMotionSolverFvMesh;\nmotionSolverLibs (fvMotionSolvers);\nmotionSolver    solidBody;\nsolidBodyMotionFunction linearMotion;\nlinearMotionCoeffs\n{{\n    velocity ({speed_m_s:e} 0 0);\n}}\n"
        ),
    ))?;
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     pimpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end:e};\ndeltaT          {dt:e};\nwriteControl    runTime;\nwriteInterval   {end:e};\npurgeWrite      1;\nwriteFormat     ascii;\nwritePrecision  10;\ntimeFormat      general;\ntimePrecision   8;\nrunTimeModifiable false;\n\
             functions\n{{\n    forces\n    {{\n        type            forces;\n        libs            (forces);\n        patches         (sphere);\n        rho             rhoInf;\n        rhoInf          {rho};\n        CofR            (0 0 0);\n        writeControl    timeStep;\n        writeInterval   1;\n    }}\n}}\n",
            rho = spec.air_density_kg_m3
        ),
    ))?;
    Ok(())
}

/// The prescribed-motion run against the drag law.
#[derive(Clone, Debug, PartialEq)]
pub struct PrescribedResult {
    /// Drag of the whole sphere (the wedge's force times 360 / wedge angle), mean over the last
    /// tenth of the run, N.
    pub drag_n: f64,
    pub cd: f64,
    pub cd_schiller_naumann: f64,
    pub cd_oseen: f64,
    pub reynolds: f64,
    /// Drag change over the averaging window as a fraction of the mean (steadiness).
    pub drift: f64,
    /// Distance the mesh moved against the prescribed `speed * time`, m (None when the final
    /// time's mesh points were not written).
    pub path_error_m: Option<f64>,
    pub samples: usize,
}

impl PrescribedResult {
    /// Error of the drag against Schiller-Naumann, percent.
    pub fn error_percent(&self) -> f64 {
        100.0 * (self.cd / self.cd_schiller_naumann - 1.0)
    }

    pub fn oseen_error_percent(&self) -> f64 {
        100.0 * (self.cd / self.cd_oseen - 1.0)
    }
}

/// Reads `force.dat` rows: `time, total (x y z), pressure (x y z), viscous (x y z)`; returns
/// `(time, total x)`.
pub fn parse_force_x(text: &str) -> Vec<(f64, f64)> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let v: Vec<f64> = l
                .replace(['(', ')'], " ")
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            (v.len() >= 4).then(|| (v[0], v[1]))
        })
        .collect()
}

/// The smallest x of an ascii `points` file.
fn min_x_of_points(text: &str) -> Option<f64> {
    let mut min = f64::INFINITY;
    for l in text.lines() {
        let l = l.trim();
        if let Some(inner) = l.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
            if let Some(x) = inner
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
            {
                min = min.min(x);
            }
        }
    }
    min.is_finite().then_some(min)
}

/// Analyses the drag samples of a prescribed-motion run.
pub fn analyse_prescribed(
    forces: &[(f64, f64)],
    spec: &SphereSpec,
    speed_m_s: f64,
) -> Result<PrescribedResult, String> {
    if forces.len() < 20 {
        return Err(ui_text::tr!("meshing.falling_sphere.the_run_wrote_too_few_force").into());
    }
    let t_end = forces[forces.len() - 1].0;
    let window: Vec<&(f64, f64)> = forces.iter().filter(|s| s.0 >= 0.9 * t_end).collect();
    if window.len() < 3 {
        return Err(ui_text::tr!("meshing.falling_sphere.the_run_wrote_too_few_force_2").into());
    }
    let share = spec.wedge_deg / 360.0;
    // The sphere moves along +x, so the drag acts along -x.
    let mean = -window.iter().map(|s| s.1).sum::<f64>() / window.len() as f64 / share;
    let (first, last) = (window[0].1, window[window.len() - 1].1);
    let area = std::f64::consts::PI * spec.radius_m().powi(2);
    let cd = 2.0 * mean / (spec.air_density_kg_m3 * speed_m_s * speed_m_s * area);
    let re = spec.reynolds(speed_m_s);
    Ok(PrescribedResult {
        drag_n: mean,
        cd,
        cd_schiller_naumann: cd_schiller_naumann(re),
        cd_oseen: cd_oseen(re),
        reynolds: re,
        drift: (last - first).abs() / (mean.abs() * share),
        path_error_m: None,
        samples: forces.len(),
    })
}

/// Reads a solved prescribed-motion case: the drag and, from the mesh points of the last time
/// and of the start, the distance the mesh travelled against `speed * time`.
pub fn prescribed_report(
    dir: &Path,
    spec: &SphereSpec,
    speed_m_s: f64,
) -> Result<PrescribedResult, String> {
    let base = dir.join("postProcessing/forces");
    let file = std::fs::read_dir(&base)
        .ok()
        .and_then(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path().join("force.dat"))
                .find(|p| p.exists())
        })
        .ok_or(ui_text::tr!(
            "meshing.falling_sphere.the_case_has_no_force_file"
        ))?;
    let text = std::fs::read_to_string(&file).map_err(|e| {
        ui_text::tr!(
            "meshing.falling_sphere.could_not_read_the_force_file",
            kind = e.kind()
        )
    })?;
    let forces = parse_force_x(&text);
    let mut result = analyse_prescribed(&forces, spec, speed_m_s)?;
    let t_end = forces[forces.len() - 1].0;
    let moved = latest_time(dir).ok().and_then(|time| {
        let now = std::fs::read_to_string(dir.join(&time).join("polyMesh/points")).ok()?;
        let start = std::fs::read_to_string(dir.join("constant/polyMesh/points")).ok()?;
        Some(min_x_of_points(&now)? - min_x_of_points(&start)?)
    });
    result.path_error_m = moved.map(|m| m - speed_m_s * t_end);
    Ok(result)
}

/// One sample of the sphere's motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub time_s: f64,
    /// Position along the fall, m.
    pub x_m: f64,
    /// Speed along the fall, m/s.
    pub v_m_s: f64,
}

/// Reads `sixDoFRigidBodyState.dat`: `time, centre of rotation (x y z), centre of mass (3),
/// rotation (3), velocity (x y z), angular velocity (3)`. The wedge's mass is a share of the sphere's, so the velocity
/// is the sphere's own.
pub fn parse_state(text: &str) -> Vec<Sample> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let v: Vec<f64> = l
                .replace(['(', ')'], " ")
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            (v.len() >= 16).then(|| Sample {
                time_s: v[0],
                x_m: v[1],
                v_m_s: v[10],
            })
        })
        .collect()
}

/// The run against the drag balance.
#[derive(Clone, Debug, PartialEq)]
pub struct SphereResult {
    /// Speed in the last tenth of the run (mean), m/s.
    pub terminal_m_s: f64,
    /// Acceleration over the same window as a fraction of the net gravity.
    pub residual_acceleration: f64,
    pub schiller_naumann_m_s: f64,
    pub oseen_m_s: f64,
    pub reynolds: f64,
    /// Distance fallen, in sphere diameters.
    pub fallen_diameters: f64,
    pub samples: usize,
}

impl SphereResult {
    /// Error against the Schiller-Naumann drag balance, percent.
    pub fn error_percent(&self) -> f64 {
        100.0 * (self.terminal_m_s / self.schiller_naumann_m_s - 1.0)
    }

    /// Error against the Oseen drag balance, percent.
    pub fn oseen_error_percent(&self) -> f64 {
        100.0 * (self.terminal_m_s / self.oseen_m_s - 1.0)
    }
}

/// Analyses the motion samples.
pub fn analyse(samples: &[Sample], spec: &SphereSpec) -> Result<SphereResult, String> {
    if samples.len() < 20 {
        return Err(ui_text::tr!("meshing.falling_sphere.the_run_wrote_too_few_motion").into());
    }
    let n = samples.len();
    let t_end = samples[n - 1].time_s;
    let window: Vec<&Sample> = samples.iter().filter(|s| s.time_s >= 0.9 * t_end).collect();
    if window.len() < 3 {
        return Err(ui_text::tr!("meshing.falling_sphere.the_run_wrote_too_few_motion_2").into());
    }
    let mean = window.iter().map(|s| s.v_m_s).sum::<f64>() / window.len() as f64;
    let (first, last) = (window[0], window[window.len() - 1]);
    let accel = (last.v_m_s - first.v_m_s) / (last.time_s - first.time_s);
    let v_sn = spec.terminal_speed(cd_schiller_naumann);
    Ok(SphereResult {
        terminal_m_s: mean,
        residual_acceleration: accel / spec.effective_gravity(),
        schiller_naumann_m_s: v_sn,
        oseen_m_s: spec.terminal_speed(cd_oseen),
        reynolds: spec.reynolds(v_sn),
        fallen_diameters: (samples[n - 1].x_m - samples[0].x_m) / spec.diameter_m,
        samples: n,
    })
}

/// Reads a solved case's motion file.
pub fn case_report(dir: &Path, spec: &SphereSpec) -> Result<SphereResult, String> {
    let base = dir.join("postProcessing/sixDoFRigidBodyState");
    let file = std::fs::read_dir(&base)
        .ok()
        .and_then(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path().join("sixDoFRigidBodyState.dat"))
                .find(|p| p.exists())
        })
        .ok_or(ui_text::tr!(
            "meshing.falling_sphere.the_case_has_no_motion_file"
        ))?;
    let text = std::fs::read_to_string(&file).map_err(|e| {
        ui_text::tr!(
            "meshing.falling_sphere.could_not_read_the_motion_file",
            kind = e.kind()
        )
    })?;
    analyse(&parse_state(&text), spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_25_drag_balance_numbers() {
        let s = SphereSpec::default();
        // Stokes: (rho_s - rho) g d^2 / (18 mu) = 118.8 * 9.81 * 1e-8 / 3.24e-4 = 0.03597 m/s.
        let stokes =
            (s.sphere_density_kg_m3 - s.air_density_kg_m3) * s.gravity_m_s2 * s.diameter_m.powi(2)
                / (18.0 * s.air_viscosity_pa_s);
        assert!((stokes - 0.03597).abs() < 1e-4, "{stokes}");
        let sn = s.terminal_speed(cd_schiller_naumann);
        let oseen = s.terminal_speed(cd_oseen);
        // Drag above Stokes slows the sphere, by about 5 percent at this Reynolds number.
        assert!(sn < stokes && sn > 0.9 * stokes, "{sn}");
        assert!(
            oseen < stokes && (sn / oseen - 1.0).abs() < 0.02,
            "{sn} {oseen}"
        );
        let re = s.reynolds(sn);
        assert!((0.15..0.35).contains(&re), "{re}");
    }

    #[test]
    fn adv_25_relaxation_time_and_effective_gravity() {
        let s = SphereSpec::default();
        assert!(
            (s.relaxation_time_s() - 3.72e-3).abs() < 1e-5,
            "{}",
            s.relaxation_time_s()
        );
        assert!((s.effective_gravity() - 9.81 * 0.99).abs() < 1e-9);
        assert!((s.end_time_s() / s.time_step_s() - 12.0 * 75.0).abs() < 1e-6);
    }

    #[test]
    fn adv_25_invalid_inputs_name_the_fix() {
        assert!(SphereSpec::default().problems().is_empty());
        let s = SphereSpec {
            sphere_density_kg_m3: 1.0,
            ..SphereSpec::default()
        };
        assert!(s.problems()[0].contains("denser than the air"));
        let s = SphereSpec {
            diameter_m: 1e-2,
            ..SphereSpec::default()
        };
        assert!(s.problems().iter().any(|p| p.contains("Reynolds number")));
    }

    #[test]
    fn adv_25_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-adv25-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_sphere(&dir, &SphereSpec::default()).unwrap();
        let dm = std::fs::read_to_string(dir.join("constant/dynamicMeshDict")).unwrap();
        assert!(dm.contains("sixDoFRigidBodyMotionConstraint line"));
        assert!(dm.contains("orientation"));
        let mesh = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert_eq!(mesh.matches("hex (").count(), 4);
        assert!(mesh.contains("arc"));
        for f in ["U", "p", "pointDisplacement"] {
            assert!(dir.join("0").join(f).exists(), "{f}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_25_prescribed_case_moves_the_mesh_at_the_set_speed() {
        let dir = std::env::temp_dir().join(format!("orion-adv25p-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_prescribed(&dir, &SphereSpec::default(), 0.034).unwrap();
        let dm = std::fs::read_to_string(dir.join("constant/dynamicMeshDict")).unwrap();
        assert!(dm.contains("solidBodyMotionFunction linearMotion"));
        assert!(dm.contains("velocity (3.4e-2 0 0)"), "{dm}");
        assert!(!dm.contains("sixDoFRigidBodyMotion"));
        let cd = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(cd.contains("type            forces") && cd.contains("patches         (sphere)"));
        assert!(write_prescribed(&dir, &SphereSpec::default(), 0.0).is_err());
        let fast = write_prescribed(&dir, &SphereSpec::default(), 2.0).unwrap_err();
        assert!(fast[0].contains("Reynolds number") && fast[0].contains("lower speed"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_25_prescribed_drag_reads_back_from_forces() {
        let s = SphereSpec::default();
        let v = 0.034;
        let re = s.reynolds(v);
        let area = std::f64::consts::PI * s.radius_m().powi(2);
        let drag = 0.5 * s.air_density_kg_m3 * cd_schiller_naumann(re) * area * v * v;
        let wedge_force = -drag * s.wedge_deg / 360.0;
        let text: String = (1..=200)
            .map(|i| {
                format!(
                    "{} ({wedge_force} 0 0) ({} 0 0) (0 0 0)\n",
                    i as f64 * 1e-5,
                    wedge_force * 0.7
                )
            })
            .collect();
        let r = analyse_prescribed(&parse_force_x(&format!("# Time\n{text}")), &s, v).unwrap();
        assert!(r.error_percent().abs() < 1e-6, "{}", r.error_percent());
        assert!((r.drag_n - drag).abs() < 1e-12 * drag.max(1.0));
        assert!(r.drift < 1e-9);
        assert!(analyse_prescribed(&[], &s, v).is_err());
        assert_eq!(
            min_x_of_points("2\n(\n(1.5 0 0)\n(-0.25 2 3)\n)\n"),
            Some(-0.25)
        );
    }

    #[test]
    fn adv_25_a_synthetic_fall_reads_back_its_terminal_speed() {
        let s = SphereSpec::default();
        let vt = 0.0343;
        let tau = s.relaxation_time_s();
        let text: String = (0..=600)
            .map(|i| {
                let t = i as f64 * s.end_time_s() / 600.0;
                let v = vt * (1.0 - (-t / tau).exp());
                format!("{t} ({t} 0 0) (0 0 0) (0 0 0) ({v} 0 0) (0 0 0)\n")
            })
            .collect();
        let r = analyse(&parse_state(&format!("# Time\n{text}")), &s).unwrap();
        assert!(
            (r.terminal_m_s / vt - 1.0).abs() < 1e-3,
            "{}",
            r.terminal_m_s
        );
        assert!(r.residual_acceleration.abs() < 1e-3);
        assert!(analyse(&[], &s).is_err());
    }
}
