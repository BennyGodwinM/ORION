//! ADV-30: porous media and screens as OpenFOAM `explicitPorositySource` fvOptions with the
//! Darcy-Forchheimer model, and a 1D channel check against the analytic pressure drop.
//!
//! The momentum sink in a porous zone is `S = -(mu d + rho |U| f / 2) U` (OpenFOAM's
//! `DarcyForchheimer`; `d` in 1/m^2, `f` in 1/m, per direction of the zone's coordinate
//! system). For a uniform flow through a zone of length `L` the pressure drop is therefore
//! `dp = (mu d + rho |U| f / 2) U L`. A screen (a wire mesh, a perforated plate) is modelled as a
//! thin porous zone with only the Forchheimer term, `f = K / t` for a loss coefficient `K`
//! (`dp = K rho U^2 / 2`) over the thickness `t`.
//!
//! The zone must span at least 3 cells along the flow: on real OpenFOAM v2406 a one-cell zone
//! gave 36 percent less pressure drop than the analytic value, 3 cells 2.3 percent less, and a
//! 40-cell zone 0.4 percent less (`tests/real_adv_30_porous.rs`).

use serde::{Deserialize, Serialize};
use std::path::Path;

/// A Darcy-Forchheimer porous zone. Coefficients in the zone's axes `e1` (x), `e2` (y), `e3`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PorousZone {
    /// The `cellZone` the source acts on.
    pub cell_zone: String,
    /// Darcy (viscous) coefficients, 1/m^2.
    pub d: [f64; 3],
    /// Forchheimer (inertial) coefficients, 1/m.
    pub f: [f64; 3],
    /// The zone's first and second axes (unit vectors).
    pub e1: [f64; 3],
    pub e2: [f64; 3],
}

impl PorousZone {
    /// An isotropic porous medium.
    pub fn isotropic(cell_zone: &str, d: f64, f: f64) -> Self {
        PorousZone {
            cell_zone: cell_zone.into(),
            d: [d; 3],
            f: [f; 3],
            e1: [1.0, 0.0, 0.0],
            e2: [0.0, 1.0, 0.0],
        }
    }

    /// A screen of loss coefficient `k` (`dp = k rho U^2 / 2` for flow along `e1`) modelled
    /// as a zone `thickness_m` thick. Flow across the screen's plane is blocked 1000 times
    /// more strongly, so the flow passes through it, not along it.
    pub fn screen(cell_zone: &str, k: f64, thickness_m: f64) -> Self {
        let f = k / thickness_m;
        PorousZone {
            cell_zone: cell_zone.into(),
            d: [0.0; 3],
            f: [f, 1000.0 * f, 1000.0 * f],
            e1: [1.0, 0.0, 0.0],
            e2: [0.0, 1.0, 0.0],
        }
    }

    /// Problems with the coefficients, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.cell_zone.trim().is_empty()
            || !self
                .cell_zone
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            out.push(format!(
                "Porous zone name '{}' is not a valid OpenFOAM word. Use letters, digits and \
                 underscores, for example porousZone.",
                self.cell_zone
            ));
        }
        if self
            .d
            .iter()
            .chain(&self.f)
            .any(|v| !v.is_finite() || *v < 0.0)
        {
            out.push(
                "Darcy and Forchheimer coefficients must be 0 or more. Enter d in 1/m^2 and f \
                 in 1/m (see docs/porous-media.md)."
                    .into(),
            );
        }
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (n1, n2) = (dot(self.e1, self.e1).sqrt(), dot(self.e2, self.e2).sqrt());
        if n1 < 1e-12 || n2 < 1e-12 || (dot(self.e1, self.e2) / (n1 * n2)).abs() > 1e-6 {
            out.push(
                "The zone's axes e1 and e2 must be non-zero and at right angles. Enter, for \
                 example, (1 0 0) and (0 1 0)."
                    .into(),
            );
        }
        out
    }

    /// The fvOptions entry named `name`.
    pub fn fv_option(&self, name: &str) -> String {
        let v = |a: [f64; 3]| format!("({:e} {:e} {:e})", a[0], a[1], a[2]);
        format!(
            "{name}\n{{\n    type            explicitPorositySource;\n    active          true;\n\n    explicitPorositySourceCoeffs\n    {{\n        type            DarcyForchheimer;\n        selectionMode   cellZone;\n        cellZone        {zone};\n\n        DarcyForchheimerCoeffs\n        {{\n            d   d [0 -2 0 0 0 0 0] {d};\n            f   f [0 -1 0 0 0 0 0] {f};\n\n            coordinateSystem\n            {{\n                origin  (0 0 0);\n                e1      {e1};\n                e2      {e2};\n            }}\n        }}\n    }}\n}}\n",
            zone = self.cell_zone,
            d = v(self.d),
            f = v(self.f),
            e1 = v(self.e1),
            e2 = v(self.e2),
        )
    }
}

/// The analytic Darcy-Forchheimer pressure drop, Pa, for flow at `u` (m/s) along one axis of
/// a zone `length_m` long with coefficients `d` (1/m^2) and `f` (1/m).
pub fn darcy_forchheimer_drop(mu: f64, rho: f64, u: f64, d: f64, f: f64, length_m: f64) -> f64 {
    (mu * d + 0.5 * rho * u.abs() * f) * u * length_m
}

/// The 1D channel check: uniform flow through a porous zone between two plain sections.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PorousChannelSpec {
    pub length_m: f64,
    pub zone_start_m: f64,
    pub zone_length_m: f64,
    pub cells: usize,
    pub velocity_m_s: f64,
    /// Kinematic viscosity, m^2/s, and density, kg/m^3 (air by default).
    pub nu: f64,
    pub rho: f64,
    pub zone: PorousZone,
}

impl Default for PorousChannelSpec {
    fn default() -> Self {
        PorousChannelSpec {
            length_m: 1.0,
            zone_start_m: 0.4,
            zone_length_m: 0.2,
            cells: 200,
            velocity_m_s: 1.0,
            nu: 1.5e-5,
            rho: 1.2,
            zone: PorousZone::isotropic("porousZone", 1.0e6, 100.0),
        }
    }
}

impl PorousChannelSpec {
    /// The analytic pressure drop across the zone, Pa.
    pub fn expected_drop_pa(&self) -> f64 {
        darcy_forchheimer_drop(
            self.nu * self.rho,
            self.rho,
            self.velocity_m_s,
            self.zone.d[0],
            self.zone.f[0],
            self.zone_length_m,
        )
    }

    /// The probe positions, a tenth of the channel before and after the zone.
    pub fn probes_m(&self) -> (f64, f64) {
        let gap = 0.5 * self.zone_start_m.min(self.length_m - self.zone_end_m());
        (self.zone_start_m - gap, self.zone_end_m() + gap)
    }

    fn zone_end_m(&self) -> f64 {
        self.zone_start_m + self.zone_length_m
    }

    pub fn problems(&self) -> Vec<String> {
        let mut out = self.zone.problems();
        let dx = self.length_m / self.cells.max(1) as f64;
        if !(self.length_m > 0.0 && self.cells >= 20) {
            out.push("The channel needs a positive length and at least 20 cells.".into());
        }
        if !(self.zone_start_m >= 2.0 * dx
            && self.zone_length_m >= 3.0 * dx * 0.999
            && self.zone_end_m() <= self.length_m - 2.0 * dx)
        {
            out.push(format!(
                "The porous zone must be at least 3 cells ({:.4} m) long and at least 2 \
                 cells from each end. Move or resize the zone, or add cells.",
                3.0 * dx
            ));
        }
        if !(self.velocity_m_s > 0.0 && self.nu > 0.0 && self.rho > 0.0) {
            out.push("Velocity, viscosity and density must be positive.".into());
        }
        out
    }
}

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

/// Writes the channel case (`simpleFoam`, laminar) into `dir`; nothing is written on invalid
/// input. Cell counts per block follow the zone edges, so the zone is exactly its length.
pub fn write_porous_channel(dir: &Path, spec: &PorousChannelSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let dx = spec.length_m / spec.cells as f64;
    let (x1, x2, l) = (spec.zone_start_m, spec.zone_end_m(), spec.length_m);
    let n = |a: f64| ((a / dx).round() as usize).max(1);
    let (n1, n2, n3) = (n(x1), n(x2 - x1), n(l - x2));
    let h = dx / 2.0;
    let m = -h;
    let files: Vec<(&str, &str, String)> = vec![
        (
            "system/blockMeshDict",
            "dictionary",
            format!(
                "scale 1;\nvertices\n(\n    (0 {m} {m}) ({x1} {m} {m}) ({x2} {m} {m}) ({l} {m} {m})\n    (0 {h} {m}) ({x1} {h} {m}) ({x2} {h} {m}) ({l} {h} {m})\n    (0 {m} {h}) ({x1} {m} {h}) ({x2} {m} {h}) ({l} {m} {h})\n    (0 {h} {h}) ({x1} {h} {h}) ({x2} {h} {h}) ({l} {h} {h})\n);\n\
                 blocks\n(\n    hex (0 1 5 4 8 9 13 12) ({n1} 1 1) simpleGrading (1 1 1)\n    hex (1 2 6 5 9 10 14 13) {zone} ({n2} 1 1) simpleGrading (1 1 1)\n    hex (2 3 7 6 10 11 15 14) ({n3} 1 1) simpleGrading (1 1 1)\n);\n\
                 boundary\n(\n    inlet {{ type patch; faces ((0 4 12 8)); }}\n    outlet {{ type patch; faces ((3 11 15 7)); }}\n\
                 \x20   sides\n    {{\n        type empty;\n        faces\n        (\n            (0 1 9 8) (1 2 10 9) (2 3 11 10)\n            (4 12 13 5) (5 13 14 6) (6 14 15 7)\n            (0 4 5 1) (1 5 6 2) (2 6 7 3)\n            (8 9 13 12) (9 10 14 13) (10 11 15 14)\n        );\n    }}\n);\n",
                zone = spec.zone.cell_zone
            ),
        ),
        (
            "system/controlDict",
            "dictionary",
            format!(
                "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime 2000;\ndeltaT 1;\n\
                 writeControl timeStep;\nwriteInterval 2000;\nwriteFormat ascii;\nwritePrecision 10;\ntimeFormat general;\n\
                 functions\n{{\n    probes\n    {{\n        type probes;\n        libs (sampling);\n        writeControl timeStep;\n        writeInterval 1;\n        fields (p);\n        probeLocations (({} 0 0) ({} 0 0));\n    }}\n}}\n",
                spec.probes_m().0,
                spec.probes_m().1
            ),
        ),
        (
            "system/fvSchemes",
            "dictionary",
            "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
             divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U); div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
             laplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n"
                .into(),
        ),
        (
            "system/fvSolution",
            "dictionary",
            "solvers\n{\n    p { solver PCG; preconditioner DIC; tolerance 1e-10; relTol 0.01; }\n    U { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-10; relTol 0.1; }\n}\n\
             SIMPLE\n{\n    nNonOrthogonalCorrectors 0;\n    consistent yes;\n    residualControl { p 1e-8; U 1e-9; }\n}\n\
             relaxationFactors { equations { U 0.9; \".*\" 0.9; } }\n"
                .into(),
        ),
        ("system/fvOptions", "dictionary", spec.zone.fv_option("porosity")),
        (
            "constant/transportProperties",
            "dictionary",
            format!("transportModel Newtonian;\nnu {:e};\n", spec.nu),
        ),
        (
            "constant/turbulenceProperties",
            "dictionary",
            "simulationType laminar;\n".into(),
        ),
        (
            "0/U",
            "volVectorField",
            format!(
                "dimensions [0 1 -1 0 0 0 0];\ninternalField uniform ({u} 0 0);\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform ({u} 0 0); }}\n    outlet {{ type zeroGradient; }}\n    sides {{ type empty; }}\n}}\n",
                u = spec.velocity_m_s
            ),
        ),
        (
            "0/p",
            "volScalarField",
            "dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\nboundaryField\n{\n    inlet { type zeroGradient; }\n    outlet { type fixedValue; value uniform 0; }\n    sides { type empty; }\n}\n"
                .into(),
        ),
    ];
    for (rel, class, body) in files {
        let path = dir.join(rel);
        let object = path.file_name().unwrap().to_string_lossy().into_owned();
        std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| std::fs::write(&path, format!("{}{body}", header(class, &object))))
            .map_err(|e| {
                vec![format!(
                    "Could not write {rel} ({e}). Choose a folder you can write to."
                )]
            })?;
    }
    Ok(())
}

/// The solved channel's pressure drop between the two probes, Pa (kinematic pressure times
/// the density), from the last probe row.
pub fn measured_drop_pa(dir: &Path, spec: &PorousChannelSpec) -> Result<f64, String> {
    let path = dir.join("postProcessing/probes/0/p");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "Could not read {} ({e}). Run simpleFoam in the case first.",
            path.display()
        )
    })?;
    let h = post_processing::probes::parse_probes("p", &text)?;
    let last = |i: usize| -> Result<f64, String> {
        h.signal(i, None)
            .and_then(|s| s.last().copied())
            .ok_or_else(|| "The probes file has no rows. Run simpleFoam again.".to_string())
    };
    Ok((last(0)? - last(1)?) * spec.rho)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_30_analytic_drop_has_both_terms() {
        // mu d U L + rho U^2 f L / 2 = 1.8e-5*1e6*1*0.2 + 0.6*100*0.2 = 3.6 + 12.
        let s = PorousChannelSpec::default();
        assert!(
            (s.expected_drop_pa() - 15.6).abs() < 1e-9,
            "{}",
            s.expected_drop_pa()
        );
        // A screen with K = 2 over 5 mm drops K rho U^2 / 2.
        let sc = PorousZone::screen("screen", 2.0, 0.005);
        let dp = darcy_forchheimer_drop(1.8e-5, 1.2, 3.0, sc.d[0], sc.f[0], 0.005);
        assert!((dp - 2.0 * 0.5 * 1.2 * 9.0).abs() < 1e-9);
        let (a, b) = s.probes_m();
        assert!((a - 0.2).abs() < 1e-12 && (b - 0.8).abs() < 1e-12);
    }

    #[test]
    fn adv_30_fv_option_matches_the_openfoam_dictionary() {
        let t = PorousZone::isotropic("porousZone", 5e7, 10.0).fv_option("porosity");
        for k in [
            "type            explicitPorositySource;",
            "type            DarcyForchheimer;",
            "cellZone        porousZone;",
            "d   d [0 -2 0 0 0 0 0] (5e7 5e7 5e7);",
            "f   f [0 -1 0 0 0 0 0] (1e1 1e1 1e1);",
            "e1      (1e0 0e0 0e0);",
        ] {
            assert!(t.contains(k), "{k}\n{t}");
        }
    }

    #[test]
    fn adv_30_bad_zones_are_refused_with_the_fix() {
        let mut z = PorousZone::isotropic("my zone", -1.0, 0.0);
        z.e2 = [1.0, 0.0, 0.0];
        let p = z.problems();
        assert_eq!(p.len(), 3, "{p:?}");
        let spec = PorousChannelSpec {
            zone_start_m: 0.0,
            ..PorousChannelSpec::default()
        };
        let dir = std::env::temp_dir().join(format!("orion-adv30-bad-{}", std::process::id()));
        assert!(write_porous_channel(&dir, &spec).unwrap_err()[0].contains("2 cells"));
        assert!(!dir.exists());
    }

    #[test]
    fn adv_30_channel_case_names_the_zone_block() {
        let dir = std::env::temp_dir().join(format!("orion-adv30-unit-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_porous_channel(&dir, &PorousChannelSpec::default()).unwrap();
        let bm = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(bm.contains("porousZone (40 1 1)"), "{bm}");
        assert_eq!(bm.matches("(80 1 1)").count(), 2);
        assert!(std::fs::read_to_string(dir.join("system/fvOptions"))
            .unwrap()
            .contains("cellZone        porousZone;"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
