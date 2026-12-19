//! ADV-09 validation case: a right-running acoustic pressure pulse in a 1D tube of still air
//! (`rhoCentralFoam`, inviscid), leaving through the outlet condition under test
//! (`compressible_bc::OutletKind`). A probe near the outlet records the pulse going out and,
//! later, whatever the outlet reflects; the reflected amplitude is reported as a percentage of
//! the outgoing one (ADV-09 passes below 5 percent).
//!
//! The pulse is a Gaussian in pressure, `p' = A exp(-((x - xc) / w)^2)`, with the matching
//! simple-wave velocity `u' = p' / (rho c)` and the isentropic temperature, so it runs to the
//! right only. The inlet is non-reflecting as well, so nothing re-enters from the left.

use crate::compressible_bc::OutletKind;
use crate::gas_properties::{Energy, GasModel, TransportLaw, RR};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The pulse case. Lengths in m, pressures in Pa, temperatures in K.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PulseSpec {
    pub length_m: f64,
    pub cells: usize,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub amplitude_pa: f64,
    /// Gaussian half-width `w`, m.
    pub width_m: f64,
    /// Pulse centre at the start, m from the inlet.
    pub centre_m: f64,
    /// Probe position, m from the inlet (between the pulse and the outlet).
    pub probe_m: f64,
    pub gamma: f64,
    /// Molar mass, kg/kmol.
    pub mol_weight: f64,
    pub outlet: OutletKind,
}

impl Default for PulseSpec {
    fn default() -> Self {
        PulseSpec {
            length_m: 1.0,
            cells: 1000,
            pressure_pa: 101_325.0,
            temperature_k: 300.0,
            amplitude_pa: 100.0,
            width_m: 0.02,
            centre_m: 0.3,
            probe_m: 0.8,
            gamma: 1.4,
            mol_weight: crate::gas_properties::AIR_MOL_WEIGHT,
            outlet: OutletKind::NonReflecting {
                far_field_pressure_pa: 101_325.0,
                far_field_velocity_m_s: [0.0; 3],
                far_field_temperature_k: 300.0,
                relaxation_length_m: 1.0,
                gamma: 1.4,
            },
        }
    }
}

impl PulseSpec {
    pub fn gas_constant(&self) -> f64 {
        RR / self.mol_weight
    }
    pub fn cp(&self) -> f64 {
        self.gamma * self.gas_constant() / (self.gamma - 1.0)
    }
    /// The inviscid perfect gas of this case, as ADV-03's shared gas model.
    pub fn gas(&self) -> GasModel {
        GasModel::perfect_gas(
            "inviscid perfect gas (acoustic pulse)",
            self.mol_weight,
            self.cp(),
            TransportLaw::Constant {
                mu_pa_s: 0.0,
                prandtl: 1.0,
            },
        )
    }
    pub fn density(&self) -> f64 {
        self.pressure_pa / (self.gas_constant() * self.temperature_k)
    }
    pub fn speed_of_sound(&self) -> f64 {
        (self.gamma * self.gas_constant() * self.temperature_k).sqrt()
    }
    /// When the reflected pulse's peak reaches the probe, s.
    pub fn reflection_arrival_s(&self) -> f64 {
        (2.0 * self.length_m - self.centre_m - self.probe_m) / self.speed_of_sound()
    }
    /// When the outgoing pulse's peak passes the probe, s.
    pub fn incident_arrival_s(&self) -> f64 {
        (self.probe_m - self.centre_m) / self.speed_of_sound()
    }
    /// The end time: the reflection has passed the probe by 5 half-widths.
    pub fn end_time_s(&self) -> f64 {
        self.reflection_arrival_s() + 5.0 * self.width_m / self.speed_of_sound()
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = self.outlet.problems();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if !pos(self.length_m) || self.cells < 50 {
            out.push(
                "The tube needs a positive length and at least 50 cells. Enter, for \
                      example, 1 m and 1000 cells."
                    .into(),
            );
        }
        if !pos(self.pressure_pa)
            || !pos(self.temperature_k)
            || self.gamma.is_nan()
            || self.gamma <= 1.0
        {
            out.push(
                "Pressure and temperature must be positive and gamma above 1. Enter, for \
                      air, 101325 Pa, 300 K and 1.4."
                    .into(),
            );
        }
        if !pos(self.amplitude_pa) || self.amplitude_pa > 0.01 * self.pressure_pa {
            out.push(format!(
                "Pulse amplitude {} Pa must be positive and at most 1 percent of the pressure \
                 (acoustic). Enter, for example, 100 Pa.",
                self.amplitude_pa
            ));
        }
        let dx = self.length_m / self.cells.max(1) as f64;
        if !pos(self.width_m) || self.width_m < 8.0 * dx {
            out.push(format!(
                "Pulse half-width {} m must span at least 8 cells ({:.4} m). Widen the pulse or \
                 add cells.",
                self.width_m,
                8.0 * dx
            ));
        }
        if !(self.centre_m - 3.0 * self.width_m > 0.0
            && self.centre_m + 3.0 * self.width_m < self.probe_m
            && self.probe_m + 3.0 * self.width_m < self.length_m)
        {
            out.push(
                "Place the pulse at least 3 half-widths from the inlet, the probe 3 \
                      half-widths past the pulse and 3 before the outlet."
                    .into(),
            );
        }
        out
    }

    /// The initial pressure, velocity and temperature at `x`.
    pub fn initial(&self, x: f64) -> (f64, f64, f64) {
        let dp = self.amplitude_pa * (-((x - self.centre_m) / self.width_m).powi(2)).exp();
        let p = self.pressure_pa + dp;
        let u = dp / (self.density() * self.speed_of_sound());
        let t = self.temperature_k * (p / self.pressure_pa).powf((self.gamma - 1.0) / self.gamma);
        (p, u, t)
    }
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
                "Could not create the folder for {rel} ({e}). Choose a folder you can write to."
            )
        })?;
    }
    std::fs::write(&path, format!("{}{body}", header(class, &object)))
        .map_err(|e| format!("Could not write {rel} ({e}). Choose a folder you can write to."))
}

/// Writes the case into `dir` (created if missing). Refuses invalid input, writing nothing.
pub fn write_pulse_case(dir: &Path, spec: &PulseSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let (l, n) = (spec.length_m, spec.cells);
    let dx = l / n as f64;
    let h = dx / 2.0;
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n    (0 {m} {m}) ({l} {m} {m}) ({l} {h} {m}) (0 {h} {m})\n    (0 {m} {h}) ({l} {m} {h}) ({l} {h} {h}) (0 {h} {h})\n);\n\
             blocks\n(\n    hex (0 1 2 3 4 5 6 7) ({n} 1 1) simpleGrading (1 1 1)\n);\n\
             boundary\n(\n    inlet {{ type patch; faces ((0 4 7 3)); }}\n    outlet {{ type patch; faces ((1 2 6 5)); }}\n\
             \x20   sides {{ type empty; faces ((0 1 5 4) (5 6 7 4) (3 7 6 2) (0 3 2 1)); }}\n);\n",
            m = -h
        ),
    ))?;
    let (p0, t0) = (spec.pressure_pa, spec.temperature_k);
    let end = spec.end_time_s();
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application rhoCentralFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
             endTime {end:e};\ndeltaT {:e};\nwriteControl adjustable;\nwriteInterval {end:e};\n\
             writeFormat ascii;\nwritePrecision 10;\ntimeFormat general;\ntimePrecision 8;\n\
             adjustTimeStep yes;\nmaxCo 0.1;\nmaxDeltaT 1;\n\
             functions\n{{\n    probes\n    {{\n        type probes;\n        libs (sampling);\n\
             \x20       writeControl timeStep;\n        writeInterval 1;\n        fields (p);\n\
             \x20       probeLocations (({} 0 0));\n    }}\n}}\n",
            0.1 * dx / spec.speed_of_sound(),
            spec.probe_m
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        "fluxScheme Kurganov;\nddtSchemes { default Euler; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(tauMC) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear corrected; }\n\
         interpolationSchemes\n{\n    default linear;\n    reconstruct(rho) vanLeer;\n    reconstruct(U) vanLeerV;\n    reconstruct(T) vanLeer;\n}\n\
         snGradSchemes { default corrected; }\n",
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    \"(rho|rhoU|rhoE)\" { solver diagonal; }\n    U { solver smoothSolver; smoother GaussSeidel; nSweeps 2; tolerance 1e-9; relTol 0.01; }\n    \"(e|h)\" { $U; tolerance 1e-10; relTol 0; }\n}\n",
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
    one(write(
        dir,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType laminar;\n",
    ))?;
    let inlet = OutletKind::NonReflecting {
        far_field_pressure_pa: p0,
        far_field_velocity_m_s: [0.0; 3],
        far_field_temperature_k: t0,
        relaxation_length_m: l,
        gamma: spec.gamma,
    }
    .entries(t0);
    let outlet = spec.outlet.entries(t0);
    let centres: Vec<f64> = (0..n).map(|i| (i as f64 + 0.5) * dx).collect();
    let init: Vec<(f64, f64, f64)> = centres.iter().map(|&x| spec.initial(x)).collect();
    let list = |f: &dyn Fn(&(f64, f64, f64)) -> String, kind: &str| {
        let mut s = format!("nonuniform List<{kind}>\n{n}\n(\n");
        for v in &init {
            s.push_str(&f(v));
            s.push('\n');
        }
        s.push_str(")\n");
        s
    };
    let field = |dims: &str, internal: String, i: &str, o: &str| {
        format!(
            "dimensions {dims};\ninternalField {internal};\nboundaryField\n{{\n    inlet {{ {i} }}\n    outlet {{ {o} }}\n    sides {{ type empty; }}\n}}\n"
        )
    };
    one(write(
        dir,
        "0/p",
        "volScalarField",
        &field(
            "[1 -1 -2 0 0 0 0]",
            list(&|v| format!("{:.10e}", v.0), "scalar"),
            &inlet.p,
            &outlet.p,
        ),
    ))?;
    one(write(
        dir,
        "0/U",
        "volVectorField",
        &field(
            "[0 1 -1 0 0 0 0]",
            list(&|v| format!("({:.10e} 0 0)", v.1), "vector"),
            &inlet.u,
            &outlet.u,
        ),
    ))?;
    one(write(
        dir,
        "0/T",
        "volScalarField",
        &field(
            "[0 0 0 1 0 0 0]",
            list(&|v| format!("{:.10e}", v.2), "scalar"),
            &inlet.t,
            &outlet.t,
        ),
    ))?;
    Ok(())
}

/// What the probe saw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReflectionReport {
    /// Largest pressure change at the probe while the pulse went out, Pa.
    pub incident_pa: f64,
    /// Largest pressure change at the probe afterwards (the reflection), Pa.
    pub reflected_pa: f64,
    /// `reflected / incident` in percent.
    pub reflection_percent: f64,
    /// Time of the incident peak, s.
    pub incident_time_s: f64,
}

/// Reads the probe history of a solved pulse case and splits it at the midpoint between the
/// outgoing pulse's and the reflection's arrival.
pub fn reflection_report(dir: &Path, spec: &PulseSpec) -> Result<ReflectionReport, String> {
    let path = dir.join("postProcessing/probes/0/p");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "Could not read {} ({e}). Run rhoCentralFoam in the case first.",
            path.display()
        )
    })?;
    let history = post_processing::probes::parse_probes("p", &text)?;
    let signal = history
        .signal(0, None)
        .ok_or("The probes file has no pressure probe. Write the case again with ORION.")?;
    let split = 0.5 * (spec.incident_arrival_s() + spec.reflection_arrival_s());
    let (mut inc, mut inc_t, mut refl) = (0.0_f64, 0.0, 0.0_f64);
    for (t, p) in history.times.iter().zip(&signal) {
        let d = (p - spec.pressure_pa).abs();
        if *t < split {
            if d > inc {
                inc = d;
                inc_t = *t;
            }
        } else {
            refl = refl.max(d);
        }
    }
    if history.times.last().copied().unwrap_or(0.0) < spec.reflection_arrival_s() {
        return Err(
            "The run stopped before the reflection reached the probe. Let rhoCentralFoam \
                    run to the end time."
                .into(),
        );
    }
    if inc <= 0.0 {
        return Err("The probe saw no pulse. Check the case's initial fields.".into());
    }
    Ok(ReflectionReport {
        incident_pa: inc,
        reflected_pa: refl,
        reflection_percent: refl / inc * 100.0,
        incident_time_s: inc_t,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_09_pulse_runs_right_with_the_simple_wave_relations() {
        let s = PulseSpec::default();
        let c = s.speed_of_sound();
        assert!((c - 347.2).abs() < 0.5, "{c}");
        let (p, u, t) = s.initial(s.centre_m);
        assert!((p - s.pressure_pa - 100.0).abs() < 1e-9);
        assert!((u - 100.0 / (s.density() * c)).abs() < 1e-12);
        assert!(t > s.temperature_k && t - s.temperature_k < 0.1);
        let (p_far, u_far, _) = s.initial(0.0);
        assert!((p_far - s.pressure_pa).abs() < 1e-6 && u_far.abs() < 1e-9);
        assert!(s.end_time_s() > s.reflection_arrival_s());
        assert!(s.problems().is_empty(), "{:?}", s.problems());
    }

    #[test]
    fn adv_09_pulse_case_files_and_refusals() {
        let dir = std::env::temp_dir().join(format!("orion-adv09-unit-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_pulse_case(&dir, &PulseSpec::default()).unwrap();
        let p = std::fs::read_to_string(dir.join("0/p")).unwrap();
        assert!(p.contains("nonuniform List<scalar>\n1000\n("));
        assert_eq!(p.matches("waveTransmissive").count(), 2);
        let u = std::fs::read_to_string(dir.join("0/U")).unwrap();
        assert_eq!(u.matches("waveTransmissive").count(), 2);
        let cd = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(cd.contains("probeLocations ((0.8 0 0))"));
        std::fs::remove_dir_all(&dir).ok();

        let bad = PulseSpec {
            amplitude_pa: 5000.0,
            width_m: 0.001,
            probe_m: 0.999,
            ..PulseSpec::default()
        };
        let e = write_pulse_case(&dir, &bad).unwrap_err();
        assert_eq!(e.len(), 3, "{e:?}");
        assert!(!dir.exists());
    }

    #[test]
    fn adv_09_reflection_report_splits_the_probe_history() {
        let s = PulseSpec::default();
        let dir = std::env::temp_dir().join(format!("orion-adv09-rep-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("postProcessing/probes/0")).unwrap();
        let mut text = String::from("# Probe 0 (0.8 0 0)\n#  Time p\n");
        let (ti, tr) = (s.incident_arrival_s(), s.reflection_arrival_s());
        for k in 0..=400 {
            let t = s.end_time_s() * k as f64 / 400.0;
            let g = |t0: f64| (-((t - t0) * s.speed_of_sound() / s.width_m).powi(2)).exp();
            text.push_str(&format!(
                "{t:e} {}\n",
                s.pressure_pa + 100.0 * g(ti) - 2.0 * g(tr)
            ));
        }
        std::fs::write(dir.join("postProcessing/probes/0/p"), text).unwrap();
        let r = reflection_report(&dir, &s).unwrap();
        assert!((r.incident_pa - 100.0).abs() < 1.0, "{r:?}");
        assert!((r.reflection_percent - 2.0).abs() < 0.1, "{r:?}");
        std::fs::remove_dir_all(&dir).ok();
    }
}
