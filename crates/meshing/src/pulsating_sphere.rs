//! ADV-31: the pulsating sphere, the reference case for far-field noise from surface data.
//!
//! A sphere of radius `a` in still air moves its surface in and out with the normal velocity
//! `u_a sin(omega t)`. It radiates a spherical wave whose exact linear solution is (P. M. Morse
//! and K. U. Ingard, "Theoretical Acoustics", McGraw-Hill 1968, section 7.1; A. D. Pierce,
//! "Acoustics", ASA 1989, section 4-3)
//!
//! `p'(r, t) = rho0 c u_a (a / r) ka / sqrt(1 + (ka)^2) sin(omega (t - (r - a) / c) + atan(1 / ka))`
//!
//! The case is 3D (the cubed-sphere O-grid of `spinning_sphere`), inviscid and compressible
//! (`rhoPimpleFoam`, second-order `backward` time and `linear` space). The surface motion is a
//! transpiration velocity on the fixed sphere (`surfaceNormalFixedValue` with a `sine` ramp),
//! which is acoustically the same at this amplitude (Mach 3e-4). The mesh is fine (about 50 cells
//! a wavelength) out to `near_radii`; beyond, the cells grow so the outgoing wave is damped before
//! it reaches the outer boundary (non-reflecting `waveTransmissive`), which keeps reflections off
//! the sphere. Every time step, OpenFOAM's `surfaces` function object writes `p`, `U` and `rho`
//! on the sphere; ORION's Ffowcs Williams-Hawkings integral
//! (`post_processing::fwh`) carries them to a far observer, and `--report` compares that with the
//! formula above.

use crate::case_io::{expansion_ratio, write};
use crate::spinning_sphere::cubed_sphere_block_mesh;
use case_writer::compressible_bc::OutletKind;
use case_writer::gas_properties::{Energy, GasModel, TransportLaw};
use std::f64::consts::PI;
use std::path::Path;

/// ADV-31.1: the far-field pressure must be within this percentage of the analytic result.
pub const TOLERANCE_PERCENT: f64 = 5.0;
/// The name of the sampled surface (`postProcessing/surfaces/<time>/<field>_sphere.raw`).
pub const SURFACE: &str = "sphere";

/// The pulsating sphere case (SI units).
#[derive(Clone, Debug, PartialEq)]
pub struct PulsatingSpec {
    pub radius_m: f64,
    /// Helmholtz number `k a` (sets the frequency).
    pub ka: f64,
    /// Surface velocity amplitude, m/s.
    pub velocity_amplitude_m_s: f64,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    /// Outer edge of the fine zone, in sphere radii.
    pub near_radii: f64,
    /// Outer boundary, in sphere radii.
    pub domain_radii: f64,
    /// Cells across each of the six O-grid faces, each way. The solution is spherically
    /// symmetric, so a few are enough.
    pub angular_cells: u32,
    /// Radial cells in the fine zone.
    pub near_cells: u32,
    /// Radial cells from the fine zone to the outer boundary.
    pub far_cells: u32,
    pub steps_per_period: u32,
    pub periods: f64,
    /// Far-field observer distance from the centre, in sphere radii.
    pub observer_radii: f64,
}

impl Default for PulsatingSpec {
    fn default() -> Self {
        PulsatingSpec {
            radius_m: 0.1,
            ka: 1.0,
            velocity_amplitude_m_s: 0.1,
            pressure_pa: 1e5,
            temperature_k: 300.0,
            near_radii: 8.0,
            domain_radii: 40.0,
            angular_cells: 8,
            near_cells: 60,
            far_cells: 40,
            steps_per_period: 100,
            periods: 8.0,
            observer_radii: 100.0,
        }
    }
}

const MOL_WEIGHT: f64 = 28.96;
const GAMMA: f64 = 1.4;

impl PulsatingSpec {
    pub fn gas(&self) -> GasModel {
        let r = 8314.462618 / MOL_WEIGHT;
        GasModel::perfect_gas(
            "inviscid perfect gas (pulsating sphere)",
            MOL_WEIGHT,
            GAMMA * r / (GAMMA - 1.0),
            TransportLaw::Constant {
                mu_pa_s: 0.0,
                prandtl: 0.7,
            },
        )
    }

    pub fn density(&self) -> f64 {
        self.pressure_pa / (self.gas().gas_constant() * self.temperature_k)
    }

    pub fn speed_of_sound(&self) -> f64 {
        (GAMMA * self.gas().gas_constant() * self.temperature_k).sqrt()
    }

    pub fn frequency_hz(&self) -> f64 {
        self.ka * self.speed_of_sound() / (2.0 * PI * self.radius_m)
    }

    pub fn period_s(&self) -> f64 {
        1.0 / self.frequency_hz()
    }

    pub fn time_step_s(&self) -> f64 {
        self.period_s() / f64::from(self.steps_per_period)
    }

    pub fn end_time_s(&self) -> f64 {
        self.periods * self.period_s()
    }

    /// The analytic pressure amplitude at distance `r` from the centre, Pa.
    pub fn analytic_amplitude_pa(&self, r: f64) -> f64 {
        let ka = self.ka;
        self.density()
            * self.speed_of_sound()
            * self.velocity_amplitude_m_s
            * (self.radius_m / r)
            * ka
            / (1.0 + ka * ka).sqrt()
    }

    /// The analytic acoustic pressure at distance `r` and time `t` (the steady periodic wave).
    pub fn analytic_pressure_pa(&self, r: f64, t: f64) -> f64 {
        let omega = 2.0 * PI * self.frequency_hz();
        let phase =
            omega * (t - (r - self.radius_m) / self.speed_of_sound()) + (1.0 / self.ka).atan();
        self.analytic_amplitude_pa(r) * phase.sin()
    }

    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let positive = [
            self.radius_m,
            self.ka,
            self.velocity_amplitude_m_s,
            self.pressure_pa,
            self.temperature_k,
            self.periods,
        ];
        if !positive.iter().all(|v| v.is_finite() && *v > 0.0) {
            out.push(
                "Radius, ka, surface velocity, pressure, temperature and periods must be positive. \
                 Enter SI values such as 0.1 m, ka 1, 0.1 m/s."
                    .into(),
            );
        }
        if self.velocity_amplitude_m_s / self.speed_of_sound().max(1e-9) > 0.01 {
            out.push(
                "The surface velocity is above Mach 0.01, so the wave is no longer linear and the \
                 analytic result does not hold. Enter 0.1 m/s."
                    .into(),
            );
        }
        if !(self.near_radii > 1.5
            && self.domain_radii > self.near_radii
            && self.observer_radii >= 2.0)
        {
            out.push(
                "The fine zone must end beyond 1.5 radii, the outer boundary beyond it and the \
                 observer at least 2 radii out. Enter 8, 40 and 100."
                    .into(),
            );
        }
        if self.angular_cells < 4 || self.near_cells < 10 || self.far_cells < 4 {
            out.push("Use at least 4 cells round each face, 10 in the fine zone and 4 beyond. Enter 8, 60 and 40.".into());
        }
        if self.steps_per_period < 20 {
            out.push("Use at least 20 time steps a period. Enter 100.".into());
        }
        out
    }

    /// Cells per acoustic wavelength in the fine zone.
    pub fn cells_per_wavelength(&self) -> f64 {
        let dr = (self.near_radii - 1.0) * self.radius_m / f64::from(self.near_cells);
        2.0 * PI * self.radius_m / self.ka / dr
    }
}

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh` and
/// `rhoPimpleFoam` there afterwards.
pub fn write_pulsating_sphere(dir: &Path, spec: &PulsatingSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let a = spec.radius_m;
    let (near, far) = (spec.near_radii * a, spec.domain_radii * a);
    let total = far - a;
    let dr = (near - a) / f64::from(spec.near_cells);
    let far_ratio = expansion_ratio(dr, far - near, spec.far_cells);
    let nr = spec.near_cells + spec.far_cells;
    let grading = format!(
        "(({:.8} {:.8} 1) ({:.8} {:.8} {far_ratio:.8}))",
        (near - a) / total,
        f64::from(spec.near_cells) / f64::from(nr),
        (far - near) / total,
        f64::from(spec.far_cells) / f64::from(nr)
    );
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &cubed_sphere_block_mesh(a, far, spec.angular_cells, nr, &grading),
    ))?;
    let (dt, end) = (spec.time_step_s(), spec.end_time_s());
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     rhoPimpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end:.10e};\ndeltaT          {dt:.10e};\nwriteControl    timeStep;\nwriteInterval   {steps};\npurgeWrite      1;\nwriteFormat     ascii;\nwritePrecision  10;\ntimeFormat      general;\ntimePrecision   10;\nrunTimeModifiable false;\n\
             functions\n{{\n    surfaces\n    {{\n        type            surfaces;\n        libs            (sampling);\n        writeControl    timeStep;\n        writeInterval   1;\n        surfaceFormat   raw;\n        formatOptions {{ raw {{ precision 12; }} }}\n        fields          (p U rho);\n        interpolationScheme cell;\n        surfaces\n        {{\n            {SURFACE} {{ type patch; patches ({SURFACE}); interpolate false; triangulate false; }}\n        }}\n    }}\n}}\n",
            steps = spec.steps_per_period
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default backward; }\ngradSchemes { default Gauss linear; }\ndivSchemes\n{\n    default none;\n    div(phi,U) Gauss linear;\n    div(phi,e) Gauss linear;\n    div(phi,K) Gauss linear;\n    div(phiv,p) Gauss linear;\n    div(((rho*nuEff)*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n",
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    \"rho.*\" { solver diagonal; }\n    \"p.*\" { solver PBiCGStab; preconditioner DIC; tolerance 1e-12; relTol 0; }\n    \"(U|e).*\" { solver PBiCGStab; preconditioner DILU; tolerance 1e-12; relTol 0; }\n}\nPIMPLE\n{\n    nOuterCorrectors 2;\n    nCorrectors 2;\n    nNonOrthogonalCorrectors 1;\n    transonic no;\n}\n",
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
    let (p0, t0) = (spec.pressure_pa, spec.temperature_k);
    let outer = OutletKind::NonReflecting {
        far_field_pressure_pa: p0,
        far_field_velocity_m_s: [0.0; 3],
        far_field_temperature_k: t0,
        relaxation_length_m: far - near,
        gamma: GAMMA,
    }
    .entries(t0);
    let field = |dims: &str, internal: &str, sphere: &str, far_field: &str| {
        format!(
            "dimensions {dims};\ninternalField uniform {internal};\nboundaryField\n{{\n    {SURFACE} {{ {sphere} }}\n    farField {{ {far_field} }}\n}}\n"
        )
    };
    // The patch normal points into the sphere, so an outward surface velocity is negative.
    let surface_u = format!(
        "type surfaceNormalFixedValue; refValue uniform {:e}; ramp {{ type sine; frequency {:.10e}; amplitude 1; scale 1; level 0; }} value uniform (0 0 0);",
        -spec.velocity_amplitude_m_s,
        spec.frequency_hz()
    );
    one(write(
        dir,
        "0/U",
        "volVectorField",
        &field("[0 1 -1 0 0 0 0]", "(0 0 0)", &surface_u, &outer.u),
    ))?;
    one(write(
        dir,
        "0/p",
        "volScalarField",
        &field(
            "[1 -1 -2 0 0 0 0]",
            &p0.to_string(),
            "type zeroGradient;",
            &outer.p,
        ),
    ))?;
    one(write(
        dir,
        "0/T",
        "volScalarField",
        &field(
            "[0 0 0 1 0 0 0]",
            &t0.to_string(),
            "type zeroGradient;",
            &outer.t,
        ),
    ))?;
    Ok(())
}

/// What `--report` found.
#[derive(Clone, Debug, PartialEq)]
pub struct PulsatingResult {
    /// The observer's distance from the centre, m.
    pub observer_m: f64,
    /// Far-field pressure amplitude from the FW-H integral of the surface data, Pa.
    pub fwh_amplitude_pa: f64,
    /// The analytic amplitude there, Pa.
    pub analytic_amplitude_pa: f64,
    /// Phase of the FW-H pressure less the analytic phase, radians (wrapped to +-pi).
    pub phase_error_rad: f64,
    /// The CFD's own surface pressure amplitude against the analytic one, percent.
    pub surface_error_percent: f64,
    /// Observer samples in the fit (the periods after the start-up transient).
    pub samples: usize,
}

impl PulsatingResult {
    pub fn error_percent(&self) -> f64 {
        100.0 * (self.fwh_amplitude_pa / self.analytic_amplitude_pa - 1.0)
    }

    pub fn passes(&self) -> bool {
        self.error_percent().abs() <= TOLERANCE_PERCENT
    }
}

/// Periods left out at the start (the start-up transient).
pub const SKIP_PERIODS: f64 = 3.0;

/// Reads the solved case's surface history, integrates it to the observer at
/// `observer_radii` (in the direction (1, 2, 3)) and compares it with the analytic wave.
pub fn sphere_report(dir: &Path, spec: &PulsatingSpec) -> Result<PulsatingResult, String> {
    use post_processing::fwh::{observer_pressure, read_raw_series, sine_fit, wall_panels, Medium};
    let (centres, samples) =
        read_raw_series(&dir.join("postProcessing").join("surfaces"), SURFACE)?;
    let panels = wall_panels(dir, SURFACE, &centres)?;
    let c = spec.speed_of_sound();
    let medium = Medium {
        pressure_pa: spec.pressure_pa,
        speed_of_sound_m_s: c,
    };
    let r_obs = spec.observer_radii * spec.radius_m;
    let d = 14f64.sqrt();
    let observer = [r_obs / d, 2.0 * r_obs / d, 3.0 * r_obs / d];
    let series = observer_pressure(&panels, &samples, medium, observer)?;
    let start = SKIP_PERIODS * spec.period_s() + r_obs / c;
    let window: Vec<(f64, f64)> = series.into_iter().filter(|q| q.0 >= start).collect();
    if window.len() < spec.steps_per_period as usize {
        return Err(format!(
            "Less than one period is left after the first {SKIP_PERIODS} start-up periods. Run              at least {} periods.",
            SKIP_PERIODS + 2.0
        ));
    }
    let omega = 2.0 * PI * spec.frequency_hz();
    let (amp, phase, _) = sine_fit(&window, omega)
        .ok_or("The pressure history could not be fitted. Run the solver again.")?;
    let k = omega / c;
    let want_phase = (1.0 / spec.ka).atan() - k * (r_obs - spec.radius_m);
    let phase_error_rad = (phase - want_phase + PI).rem_euclid(2.0 * PI) - PI;
    // The CFD's own surface pressure: the area-weighted mean over the sphere, fitted over the
    // same periods.
    let area: f64 = panels.iter().map(|q| q.area).sum();
    let surface: Vec<(f64, f64)> = samples
        .iter()
        .filter(|s| s.time >= SKIP_PERIODS * spec.period_s())
        .map(|s| {
            let mean =
                s.p.iter()
                    .zip(&panels)
                    .map(|(p, q)| p * q.area)
                    .sum::<f64>()
                    / area;
            (s.time, mean)
        })
        .collect();
    let surface_amp = sine_fit(&surface, omega).map(|f| f.0).unwrap_or(0.0);
    Ok(PulsatingResult {
        observer_m: r_obs,
        fwh_amplitude_pa: amp,
        analytic_amplitude_pa: spec.analytic_amplitude_pa(r_obs),
        phase_error_rad,
        surface_error_percent: 100.0
            * (surface_amp / spec.analytic_amplitude_pa(spec.radius_m) - 1.0),
        samples: window.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_31_analytic_wave_matches_the_textbook_limits() {
        let s = PulsatingSpec::default();
        // Air at 300 K: c = 347.2 m/s, rho = 1.161 kg/m3; ka = 1 at 0.1 m is 552.6 Hz.
        assert!(
            (s.speed_of_sound() - 347.2).abs() < 0.2,
            "{}",
            s.speed_of_sound()
        );
        assert!((s.density() - 1.1611).abs() < 1e-3);
        assert!((s.frequency_hz() - 552.6).abs() < 0.5);
        // At ka = 1 the surface pressure is rho c u_a / sqrt(2); amplitude falls as 1/r.
        let at_surface = s.analytic_amplitude_pa(s.radius_m);
        assert!((at_surface - s.density() * s.speed_of_sound() * 0.1 / 2f64.sqrt()).abs() < 1e-9);
        assert!((s.analytic_amplitude_pa(10.0 * s.radius_m) - at_surface / 10.0).abs() < 1e-12);
        // Compact limit (ka << 1): p = rho omega a^2 u_a / r cos(...), i.e. amplitude rho c u_a ka a / r.
        let small = PulsatingSpec {
            ka: 0.01,
            ..s.clone()
        };
        let r = 50.0 * small.radius_m;
        let compact = small.density() * small.speed_of_sound() * 0.1 * 0.01 * small.radius_m / r;
        assert!((small.analytic_amplitude_pa(r) / compact - 1.0).abs() < 1e-4);
        assert!(s.cells_per_wavelength() > 40.0);
    }

    #[test]
    fn adv_31_case_files_and_refusals() {
        let dir = std::env::temp_dir().join(format!("orion-pulsating-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_pulsating_sphere(&dir, &PulsatingSpec::default()).unwrap();
        let mesh = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert_eq!(mesh.matches("hex (").count(), 6);
        assert!(mesh.contains("(60 100 8)") || mesh.contains("(8 100 8)") || mesh.contains("100"));
        let u = std::fs::read_to_string(dir.join("0/U")).unwrap();
        assert!(u.contains("surfaceNormalFixedValue") && u.contains("type sine"));
        assert!(std::fs::read_to_string(dir.join("0/p"))
            .unwrap()
            .contains("waveTransmissive"));
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("rhoPimpleFoam") && control.contains("surfaceFormat   raw"));
        let bad = PulsatingSpec {
            velocity_amplitude_m_s: 10.0,
            ..PulsatingSpec::default()
        };
        let dir2 = dir.join("bad");
        let e = write_pulsating_sphere(&dir2, &bad).unwrap_err();
        assert!(e.iter().any(|p| p.contains("no longer linear")), "{e:?}");
        assert!(!dir2.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
