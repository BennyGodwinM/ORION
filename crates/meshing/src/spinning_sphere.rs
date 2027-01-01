//! ADV-25, rotation: a sphere spinning down in still air, in 3D. The sphere starts with an angular
//! velocity and nothing drives it; the viscous torque on it slows it, and OpenFOAM's
//! `sixDoFRigidBodyMotion` integrates the rotation of the rigid body (its inertia, the torque from
//! the flow) and turns the mesh with it. The axisymmetric wedge of `falling_sphere` cannot do this:
//! a spin about its axis would turn the wedge itself.
//!
//! At low Reynolds number the torque on a sphere turning at `omega` in fluid at rest is Stokes's
//! `T = 8 pi mu a^3 omega`, so with the moment of inertia `I = 2/5 m a^2` the spin decays as
//! `omega = omega0 exp(-t / tau)`, `tau = I / (8 pi mu a^3) = (rho_s / rho) a^2 / (15 nu)`. That is
//! quasi-steady: the viscous diffusion time `a^2 / nu` must be much shorter than `tau`, which a
//! dense sphere (`rho_s / rho` in the thousands) gives. The fit of the run's `ln(omega)` against
//! time is compared with the Stokes `tau`.
//!
//! The mesh is an O-grid of six blocks (a cubed sphere) between the sphere and a spherical outer
//! boundary, both projected onto spheres by `blockMesh`.

use crate::case_io::{expansion_ratio, write};
use std::path::Path;

/// The spinning sphere case (SI units). The spin is about +z.
#[derive(Clone, Debug, PartialEq)]
pub struct SpinSpec {
    pub diameter_m: f64,
    pub sphere_density_kg_m3: f64,
    pub air_density_kg_m3: f64,
    pub air_viscosity_pa_s: f64,
    /// Outer boundary radius in sphere radii.
    pub domain_radii: f64,
    /// Cells across each of the six faces of the O-grid, each way.
    pub angular_cells: u32,
    pub radial_cells: u32,
    /// First cell height as a fraction of the sphere radius.
    pub first_cell_fraction: f64,
    /// The angle the sphere turns through while it spins down (the start of the decay, `omega0 tau`),
    /// radians. The initial spin is this divided by `tau`. Over 0.6 the mesh's shear made the run
    /// unstable (0.8 radians turned, after 1.6 decay times).
    pub turn_rad: f64,
    /// Run length in decay times.
    pub decay_times: f64,
    pub steps_per_decay: f64,
}

impl Default for SpinSpec {
    fn default() -> Self {
        SpinSpec {
            diameter_m: 1e-4,
            sphere_density_kg_m3: 2500.0,
            air_density_kg_m3: 1.2,
            air_viscosity_pa_s: 1.8e-5,
            domain_radii: 20.0,
            angular_cells: 20,
            radial_cells: 40,
            first_cell_fraction: 0.05,
            turn_rad: 0.5,
            decay_times: 2.5,
            steps_per_decay: 150.0,
        }
    }
}

impl SpinSpec {
    pub fn radius_m(&self) -> f64 {
        0.5 * self.diameter_m
    }

    pub fn nu_m2_s(&self) -> f64 {
        self.air_viscosity_pa_s / self.air_density_kg_m3
    }

    pub fn mass_kg(&self) -> f64 {
        self.sphere_density_kg_m3 * 4.0 / 3.0 * std::f64::consts::PI * self.radius_m().powi(3)
    }

    /// Moment of inertia of the solid sphere, `2/5 m a^2`.
    pub fn inertia_kg_m2(&self) -> f64 {
        0.4 * self.mass_kg() * self.radius_m().powi(2)
    }

    /// Stokes's torque coefficient `8 pi mu a^3`, N m s.
    pub fn stokes_torque_coefficient(&self) -> f64 {
        8.0 * std::f64::consts::PI * self.air_viscosity_pa_s * self.radius_m().powi(3)
    }

    /// The decay time `I / (8 pi mu a^3)` of the spin in an unbounded fluid, s.
    pub fn decay_time_s(&self) -> f64 {
        self.inertia_kg_m2() / self.stokes_torque_coefficient()
    }

    /// The same with the outer sphere's wall: a sphere turning inside a spherical container of
    /// radius `b` feels `8 pi mu a^3 / (1 - (a/b)^3)`, so the decay is that much faster.
    pub fn decay_time_in_container_s(&self) -> f64 {
        self.decay_time_s() * (1.0 - self.domain_radii.recip().powi(3))
    }

    /// Initial angular velocity, rad/s.
    pub fn omega0_rad_s(&self) -> f64 {
        self.turn_rad / self.decay_time_s()
    }

    /// Reynolds number of the spin, `omega a^2 / nu`.
    pub fn reynolds(&self) -> f64 {
        self.omega0_rad_s() * self.radius_m().powi(2) / self.nu_m2_s()
    }

    /// Viscous diffusion time over the sphere, `a^2 / nu`, s.
    pub fn diffusion_time_s(&self) -> f64 {
        self.radius_m().powi(2) / self.nu_m2_s()
    }

    pub fn end_time_s(&self) -> f64 {
        self.decay_times * self.decay_time_s()
    }

    pub fn time_step_s(&self) -> f64 {
        self.decay_time_s() / self.steps_per_decay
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
            self.domain_radii,
            self.first_cell_fraction,
            self.turn_rad,
            self.decay_times,
            self.steps_per_decay,
        ]
        .into_iter()
        .all(pos)
        {
            out.push(
                ui_text::tr!("meshing.spinning_sphere.sizes_densities_viscosity_and_run").into(),
            );
            return out;
        }
        if self.angular_cells < 8 || self.radial_cells < 20 {
            out.push(ui_text::tr!("meshing.spinning_sphere.use_at_least_8_cells_across").into());
        }
        if self.domain_radii < 10.0 {
            out.push(ui_text::tr!("meshing.spinning_sphere.make_the_domain_at_least_10").into());
        }
        if self.first_cell_fraction >= 0.2 {
            out.push(ui_text::tr!("meshing.spinning_sphere.use_a_first_cell_below_a").into());
        }
        if self.turn_rad > 0.6 {
            out.push(ui_text::tr!("meshing.spinning_sphere.let_the_sphere_turn_through_at").into());
        }
        if self.reynolds() > 0.1 {
            out.push(ui_text::tr!(
                "meshing.spinning_sphere.the_spin_reynolds_number_is_stokes",
                reynolds = format!("{:.2}", self.reynolds())
            ));
        }
        if self.decay_time_s() < 20.0 * self.diffusion_time_s() {
            out.push(ui_text::tr!(
                "meshing.spinning_sphere.the_spin_decays_in_s_less",
                decay_time_s = format!("{:.2e}", self.decay_time_s()),
                diffusion_time_s = format!("{:.2e}", self.diffusion_time_s())
            ));
        }
        out
    }
}

/// The cubed-sphere O-grid `blockMeshDict` between a sphere of radius `a` (patch `sphere`, a
/// wall) and a spherical outer boundary of radius `rout` (patch `farField`): six blocks of
/// `n` x `n` cells each way and `nr` radial cells graded by `ey` (a blockMesh grading: one
/// expansion ratio, or multi-grading `((0.5 0.6 1) (0.5 0.4 10))`).
pub(crate) fn cubed_sphere_block_mesh(a: f64, rout: f64, n: u32, nr: u32, ey: &str) -> String {
    // Eight corners of the cube, in the order x fastest; inner vertices 0..8, outer 8..16.
    let corner = |k: usize| -> [f64; 3] {
        let s = |bit: usize| if k >> bit & 1 == 1 { 1.0 } else { -1.0 };
        let inv = 1.0 / 3.0_f64.sqrt();
        [s(0) * inv, s(1) * inv, s(2) * inv]
    };
    let mut verts = String::new();
    for (radius, geom) in [(a, "innerSphere"), (rout, "outerSphere")] {
        for k in 0..8 {
            let c = corner(k);
            verts.push_str(&format!(
                // not-ui-text: OpenFOAM dictionary text
                "    project ({:e} {:e} {:e}) ({geom})\n",
                c[0] * radius,
                c[1] * radius,
                c[2] * radius
            ));
        }
    }
    // One block per face of the cube: the inner face loop and the same loop on the outer sphere.
    let mut blocks = String::new();
    let mut inner_faces = String::new();
    let mut outer_faces = String::new();
    let mut face_proj = String::new();
    let mut block = 0usize;
    for axis in 0..3usize {
        for sign in [0usize, 1] {
            // Corners with bit `axis` equal to `sign`, in a loop around the face.
            let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
            let idx = |ib: usize, ic: usize| (sign << axis) | (ib << b) | (ic << c);
            let mut loop4 = [idx(0, 0), idx(1, 0), idx(1, 1), idx(0, 1)];
            // Right-handed hex: (v1-v0) x (v3-v0) . (v4-v0) > 0 with v4 outward.
            let p = |k: usize| corner(k);
            let sub = |u: [f64; 3], v: [f64; 3]| [u[0] - v[0], u[1] - v[1], u[2] - v[2]];
            let (e1, e3) = (sub(p(loop4[1]), p(loop4[0])), sub(p(loop4[3]), p(loop4[0])));
            let cross = [
                e1[1] * e3[2] - e1[2] * e3[1],
                e1[2] * e3[0] - e1[0] * e3[2],
                e1[0] * e3[1] - e1[1] * e3[0],
            ];
            let up = p(loop4[0]);
            if cross[0] * up[0] + cross[1] * up[1] + cross[2] * up[2] < 0.0 {
                loop4.swap(1, 3);
            }
            // blockMesh refuses curved faces (b, f) and (f, b) together, so blocks 0-1 run their
            // radial direction along the hex's local y, 2-3 along z and 4-5 along x: the inner
            // and outer faces are then (0|1, 2/3), (2|3, 4/5), (4|5, 0/1).
            let radial = [1usize, 1, 2, 2, 0, 0][block];
            let loop_pos = [(0usize, 0usize), (1, 0), (1, 1), (0, 1)];
            let at = |ox: usize, oy: usize, oz: usize| -> usize {
                let l = loop_pos.iter().position(|&q| q == (ox, oy)).unwrap_or(0);
                if oz == 0 {
                    loop4[l]
                } else {
                    loop4[l] + 8
                }
            };
            let order = [
                (0usize, 0usize, 0usize),
                (1, 0, 0),
                (1, 1, 0),
                (0, 1, 0),
                (0, 0, 1),
                (1, 0, 1),
                (1, 1, 1),
                (0, 1, 1),
            ];
            let v: Vec<usize> = order
                .iter()
                .map(|&(nx, ny, nz)| match radial {
                    2 => at(nx, ny, nz),
                    1 => at(nz, nx, ny),
                    _ => at(ny, nz, nx),
                })
                .collect();
            let (divs, grading) = match radial {
                2 => (format!("{n} {n} {nr}"), format!("1 1 {ey}")),
                1 => (format!("{n} {nr} {n}"), format!("1 {ey} 1")),
                _ => (format!("{nr} {n} {n}"), format!("{ey} 1 1")),
            };
            blocks.push_str(&format!(
                // not-ui-text: OpenFOAM dictionary text
                "    hex ({} {} {} {} {} {} {} {}) ({divs}) simpleGrading ({grading})\n",
                v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]
            ));
            let (fi, fo, inner_loop, outer_loop) = match radial {
                2 => (4, 5, [0, 3, 2, 1], [4, 5, 6, 7]),
                1 => (2, 3, [0, 1, 5, 4], [3, 7, 6, 2]),
                _ => (0, 1, [0, 4, 7, 3], [1, 2, 6, 5]),
            };
            let quad =
                |l: [usize; 4]| format!("({} {} {} {}) ", v[l[0]], v[l[1]], v[l[2]], v[l[3]]);
            inner_faces.push_str(&quad(inner_loop));
            outer_faces.push_str(&quad(outer_loop));
            face_proj.push_str(&format!(
                // not-ui-text: OpenFOAM dictionary text
                "    project ({block} {fi}) innerSphere\n    project ({block} {fo}) outerSphere\n"
            ));
            block += 1;
        }
    }
    // The twelve edges of the cube, on each sphere.
    let mut edges = String::new();
    for k in 0..8usize {
        for bit in 0..3 {
            if k >> bit & 1 == 0 {
                let l = k | 1 << bit;
                // not-ui-text: OpenFOAM dictionary text
                edges.push_str(&format!("    project {k} {l} (innerSphere)\n"));
                // not-ui-text: OpenFOAM dictionary text
                edges.push_str(&format!("    project {} {} (outerSphere)\n", k + 8, l + 8));
            }
        }
    }
    format!(
            "scale 1;\ngeometry\n{{\n    innerSphere {{ type sphere; origin (0 0 0); radius {a:e}; }}\n    outerSphere {{ type sphere; origin (0 0 0); radius {rout:e}; }}\n}}\nvertices\n(\n{verts});\nblocks\n(\n{blocks});\nedges\n(\n{edges});\nfaces\n(\n{face_proj});\nboundary\n(\n    sphere {{ type wall; faces ({inner_faces}); }}\n    farField {{ type patch; faces ({outer_faces}); }}\n);\n")
}

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh` and
/// `pimpleFoam` afterwards; the motion is in `postProcessing/sixDoFRigidBodyState`.
pub fn write_spin(dir: &Path, spec: &SpinSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let a = spec.radius_m();
    let rout = spec.domain_radii * a;
    let ey = expansion_ratio(spec.first_cell_fraction * a, rout - a, spec.radial_cells);
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &cubed_sphere_block_mesh(
            a,
            rout,
            spec.angular_cells,
            spec.radial_cells,
            &ey.to_string(),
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
             functions\n{{\n    sixDoFRigidBodyState\n    {{\n        type           sixDoFRigidBodyState;\n        libs           (sixDoFRigidBodyState);\n        angleFormat    radians;\n    }}\n}}\n"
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
        "solvers\n{\n    \"pcorr.*\" { solver GAMG; tolerance 1e-6; relTol 0; smoother GaussSeidel; }\n    p { solver GAMG; tolerance 1e-8; relTol 0.01; smoother GaussSeidel; }\n    pFinal { $p; tolerance 1e-8; relTol 0; }\n    \"U.*\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-10; relTol 0; }\n    cellDisplacement { solver GAMG; tolerance 1e-8; relTol 0; smoother GaussSeidel; }\n}\nPIMPLE\n{\n    correctPhi yes;\n    nOuterCorrectors 1;\n    nCorrectors 3;\n    nNonOrthogonalCorrectors 1;\n    pRefCell 0;\n    pRefValue 0;\n}\n",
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
    let inertia = spec.inertia_kg_m2();
    let l0 = inertia * spec.omega0_rad_s();
    one(write(
        dir,
        "constant/dynamicMeshDict",
        "dictionary",
        &format!(
            "dynamicFvMesh   dynamicMotionSolverFvMesh;\nmotionSolverLibs (sixDoFRigidBodyMotion);\nmotionSolver    sixDoFRigidBodyMotion;\npatches         (sphere);\ninnerDistance   {inner:e};\nouterDistance   {outer:e};\nmass            {mass:e};\ncentreOfMass    (0 0 0);\nmomentOfInertia ({inertia:e} {inertia:e} {inertia:e});\norientation     (1 0 0 0 1 0 0 0 1);\nvelocity        (0 0 0);\nangularMomentum (0 0 {l0:e});\ng               (0 0 0);\nrho             rhoInf;\nrhoInf          {rho};\nreport          on;\nsolver {{ type symplectic; }}\nconstraints\n{{\n    fixed\n    {{\n        sixDoFRigidBodyMotionConstraint point;\n        centreOfRotation (0 0 0);\n    }}\n}}\nrestraints {{}}\n",
            inner = 3.0 * a,
            outer = 0.5 * rout,
            mass = spec.mass_kg(),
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
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    sphere {sphere_bc}\n    farField {far_bc}\n}}\n"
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

/// One sample of the spin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpinSample {
    pub time_s: f64,
    /// Angular velocity about +z, rad/s.
    pub omega_z: f64,
    /// Linear speed of the centre, m/s (should stay near zero).
    pub speed_m_s: f64,
}

/// Reads `sixDoFRigidBodyState.dat`: `time, centre of rotation (3), centre of mass (3), rotation
/// (3), velocity (3), angular velocity (3)`.
pub fn parse_spin(text: &str) -> Vec<SpinSample> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let v: Vec<f64> = l
                .replace(['(', ')'], " ")
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            (v.len() >= 16).then(|| SpinSample {
                time_s: v[0],
                omega_z: v[15],
                speed_m_s: (v[10] * v[10] + v[11] * v[11] + v[12] * v[12]).sqrt(),
            })
        })
        .collect()
}

/// The run against Stokes's decay.
#[derive(Clone, Debug, PartialEq)]
pub struct SpinResult {
    /// Decay time from the fit of `ln(omega)` against time, s.
    pub fitted_tau_s: f64,
    pub stokes_tau_s: f64,
    /// The first and last spin, rad/s.
    pub omega_first: f64,
    pub omega_last: f64,
    /// `omega_last / omega_first` against the Stokes decay over the same time.
    pub decay_ratio: f64,
    pub stokes_decay_ratio: f64,
    /// Largest linear speed of the centre in the run, m/s.
    pub max_drift_m_s: f64,
    pub reynolds: f64,
    pub samples: usize,
}

impl SpinResult {
    /// Error of the fitted decay time against Stokes's, percent.
    pub fn error_percent(&self) -> f64 {
        100.0 * (self.fitted_tau_s / self.stokes_tau_s - 1.0)
    }
}

/// Analyses the spin samples: a least-squares line through `ln(omega)` from the first sample.
pub fn analyse_spin(samples: &[SpinSample], spec: &SpinSpec) -> Result<SpinResult, String> {
    let pts: Vec<(f64, f64)> = samples
        .iter()
        .filter(|s| s.omega_z > 0.0)
        .map(|s| (s.time_s, s.omega_z.ln()))
        .collect();
    if pts.len() < 20 {
        return Err(ui_text::tr!("meshing.spinning_sphere.the_run_wrote_too_few_motion").into());
    }
    let n = pts.len() as f64;
    let (st, sy) = (
        pts.iter().map(|p| p.0).sum::<f64>(),
        pts.iter().map(|p| p.1).sum::<f64>(),
    );
    let (stt, sty) = (
        pts.iter().map(|p| p.0 * p.0).sum::<f64>(),
        pts.iter().map(|p| p.0 * p.1).sum::<f64>(),
    );
    let slope = (n * sty - st * sy) / (n * stt - st * st);
    let span = pts[pts.len() - 1].0 - pts[0].0;
    if slope * span > -1e-6 {
        return Err(ui_text::tr!("meshing.spinning_sphere.the_spin_did_not_decay_check").into());
    }
    let first = samples
        .iter()
        .find(|s| s.omega_z > 0.0)
        .copied()
        .ok_or(ui_text::tr!(
            "meshing.spinning_sphere.the_run_wrote_no_spin"
        ))?;
    let last = samples[samples.len() - 1];
    let stokes = spec.decay_time_in_container_s();
    Ok(SpinResult {
        fitted_tau_s: -1.0 / slope,
        stokes_tau_s: stokes,
        omega_first: first.omega_z,
        omega_last: last.omega_z,
        decay_ratio: last.omega_z / first.omega_z,
        stokes_decay_ratio: (-(last.time_s - first.time_s) / stokes).exp(),
        max_drift_m_s: samples.iter().map(|s| s.speed_m_s).fold(0.0, f64::max),
        reynolds: spec.reynolds(),
        samples: samples.len(),
    })
}

/// Reads a solved case's motion file and compares it with Stokes's decay.
pub fn spin_report(dir: &Path, spec: &SpinSpec) -> Result<SpinResult, String> {
    let base = dir.join("postProcessing/sixDoFRigidBodyState");
    let file = std::fs::read_dir(&base)
        .ok()
        .and_then(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path().join("sixDoFRigidBodyState.dat"))
                .find(|p| p.exists())
        })
        .ok_or(ui_text::tr!(
            "meshing.spinning_sphere.the_case_has_no_motion_file"
        ))?;
    let text = std::fs::read_to_string(&file).map_err(|e| {
        ui_text::tr!(
            "meshing.spinning_sphere.could_not_read_the_motion_file",
            kind = e.kind()
        )
    })?;
    analyse_spin(&parse_spin(&text), spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_25_spin_decay_time_is_stokes() {
        let s = SpinSpec::default();
        // tau = (rho_s / rho) a^2 / (15 nu) for a solid sphere.
        let expect = (s.sphere_density_kg_m3 / s.air_density_kg_m3) * s.radius_m().powi(2)
            / (15.0 * s.nu_m2_s());
        assert!((s.decay_time_s() / expect - 1.0).abs() < 1e-12);
        assert!(s.reynolds() < 0.1);
        assert!(s.decay_time_s() > 20.0 * s.diffusion_time_s());
        assert!(s.problems().is_empty());
    }

    #[test]
    fn adv_25_spin_invalid_inputs_name_the_fix() {
        let s = SpinSpec {
            sphere_density_kg_m3: 2.0,
            ..SpinSpec::default()
        };
        assert!(s.problems().iter().any(|p| p.contains("denser")));
        let s = SpinSpec {
            turn_rad: 10.0,
            ..SpinSpec::default()
        };
        assert!(s
            .problems()
            .iter()
            .any(|p| p.contains("at most 0.6 radians")));
        let dir = std::env::temp_dir().join("orion-adv25-spin-bad");
        assert!(write_spin(&dir, &s).is_err());
    }

    #[test]
    fn adv_25_spin_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-adv25-spin-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_spin(&dir, &SpinSpec::default()).expect("case");
        for f in [
            "system/blockMeshDict",
            "system/controlDict",
            "constant/dynamicMeshDict",
            "0/U",
            "0/pointDisplacement",
        ] {
            assert!(dir.join(f).exists(), "{f}");
        }
        let b = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert_eq!(b.matches("hex (").count(), 6, "six blocks");
        assert_eq!(
            b.matches("project (").count(),
            16 + 12,
            "vertices and faces"
        );
        let d = std::fs::read_to_string(dir.join("constant/dynamicMeshDict")).unwrap();
        assert!(d.contains("angularMomentum (0 0 "));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_25_a_synthetic_spin_reads_back_its_decay_time() {
        let spec = SpinSpec::default();
        let tau = 0.97 * spec.decay_time_in_container_s();
        let text: String = (0..300)
            .map(|i| {
                let t = i as f64 * spec.end_time_s() / 300.0;
                format!(
                    "{t:e}\t(0 0 0)\t(0 0 0)\t(0 0 0)\t(0 0 0)\t(0 0 {:e})\n",
                    5.0 * (-t / tau).exp()
                )
            })
            .collect();
        let r = analyse_spin(&parse_spin(&text), &spec).expect("result");
        assert!((r.fitted_tau_s / tau - 1.0).abs() < 1e-9);
        assert!((r.error_percent() + 3.0).abs() < 1e-6);
        assert!(r.max_drift_m_s == 0.0);
    }

    #[test]
    fn adv_25_spin_without_a_decay_is_refused() {
        let spec = SpinSpec::default();
        let text: String = (0..40)
            .map(|i| format!("{i}\t(0 0 0)\t(0 0 0)\t(0 0 0)\t(0 0 0)\t(0 0 1)\n"))
            .collect();
        assert!(analyse_spin(&parse_spin(&text), &spec).is_err());
    }
}
