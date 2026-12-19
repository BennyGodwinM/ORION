//! ADV-17: atmospheric boundary layer (ABL) inflow for external flow: the neutral log-law
//! profile of Richards and Hoxey (1993), written as OpenFOAM's `atmBoundaryLayerInlet*`
//! conditions, and a 2D flat-terrain case for checking it.
//!
//! With friction velocity `u* = kappa Uref / ln((Zref + z0) / z0)`, the inlet profiles are
//! `U(z) = (u* / kappa) ln((z - d + z0) / z0)`, `k = u*^2 / sqrt(Cmu)` and
//! `epsilon(z) = u*^3 / (kappa (z - d + z0))`, with `z` measured from the lowest point of the
//! inlet patch (OpenFOAM's `groundMin`), `z0` the aerodynamic roughness length and `d` the
//! displacement height. `kappa` 0.41 and `Cmu` 0.09 are OpenFOAM's defaults.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// A neutral ABL inflow.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AblSpec {
    /// Reference speed `Uref` at height `Zref`, m/s and m.
    pub u_ref_m_s: f64,
    pub z_ref_m: f64,
    /// Aerodynamic roughness length, m (open grass 0.03, farmland 0.1, suburbs 0.5).
    pub z0_m: f64,
    /// Displacement height, m.
    pub d_m: f64,
    pub flow_dir: [f64; 3],
    pub z_dir: [f64; 3],
    pub kappa: f64,
    pub cmu: f64,
}

impl Default for AblSpec {
    fn default() -> Self {
        AblSpec {
            u_ref_m_s: 10.0,
            z_ref_m: 20.0,
            z0_m: 0.1,
            d_m: 0.0,
            flow_dir: [1.0, 0.0, 0.0],
            z_dir: [0.0, 0.0, 1.0],
            kappa: 0.41,
            cmu: 0.09,
        }
    }
}

impl AblSpec {
    /// Friction velocity, m/s.
    pub fn u_star(&self) -> f64 {
        self.kappa * self.u_ref_m_s / ((self.z_ref_m + self.z0_m) / self.z0_m).ln()
    }
    /// Log-law speed at height `z` above the ground, m/s.
    pub fn velocity(&self, z: f64) -> f64 {
        self.u_star() / self.kappa * ((z - self.d_m + self.z0_m) / self.z0_m).ln()
    }
    /// Turbulent kinetic energy, m^2/s^2 (uniform with height).
    pub fn k(&self) -> f64 {
        self.u_star().powi(2) / self.cmu.sqrt()
    }
    /// Dissipation rate at height `z`, m^2/s^3.
    pub fn epsilon(&self, z: f64) -> f64 {
        self.u_star().powi(3) / (self.kappa * (z - self.d_m + self.z0_m))
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if !pos(self.u_ref_m_s) || !pos(self.z_ref_m) {
            out.push(
                "Reference speed and height must be positive. Enter, for example, 10 m/s at \
                 20 m."
                    .into(),
            );
        }
        if !pos(self.z0_m) || self.z0_m >= self.z_ref_m {
            out.push(format!(
                "Roughness length {} m must be positive and below the reference height. Enter, \
                 for example, 0.03 for open grass or 0.1 for farmland.",
                self.z0_m
            ));
        }
        if !(self.d_m >= 0.0 && self.d_m < self.z_ref_m) {
            out.push(format!(
                "Displacement height {} m must be 0 or more and below the reference height.",
                self.d_m
            ));
        }
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (nf, nz) = (
            dot(self.flow_dir, self.flow_dir).sqrt(),
            dot(self.z_dir, self.z_dir).sqrt(),
        );
        if nf < 1e-12 || nz < 1e-12 || (dot(self.flow_dir, self.z_dir) / (nf * nz)).abs() > 1e-6 {
            out.push(
                "The flow direction and the vertical direction must be non-zero and at right \
                 angles. Enter, for example, (1 0 0) and (0 0 1)."
                    .into(),
            );
        }
        out
    }

    fn conditions(&self) -> String {
        let v = |a: [f64; 3]| format!("({} {} {})", a[0], a[1], a[2]);
        format!(
            "flowDir {}; zDir {}; Uref {}; Zref {}; z0 uniform {}; d uniform {}; kappa {}; Cmu {};",
            v(self.flow_dir),
            v(self.z_dir),
            self.u_ref_m_s,
            self.z_ref_m,
            self.z0_m,
            self.d_m,
            self.kappa,
            self.cmu
        )
    }

    /// The inlet entries for `U`, `k` and `epsilon`.
    pub fn inlet_entries(&self) -> (String, String, String) {
        let c = self.conditions();
        (
            format!("type atmBoundaryLayerInletVelocity; {c} value uniform (0 0 0);"),
            format!("type atmBoundaryLayerInletK; {c} value uniform 0;"),
            format!("type atmBoundaryLayerInletEpsilon; {c} value uniform 0;"),
        )
    }
}

/// The 2D flat-terrain check case: a domain `length` long and `height` high over rough ground.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AblCaseSpec {
    pub abl: AblSpec,
    pub length_m: f64,
    pub height_m: f64,
    pub cells_x: usize,
    pub cells_z: usize,
    /// Ratio of the top cell's height to the bottom cell's.
    pub grading: f64,
    pub iterations: usize,
}

impl Default for AblCaseSpec {
    fn default() -> Self {
        AblCaseSpec {
            abl: AblSpec::default(),
            length_m: 2000.0,
            height_m: 500.0,
            cells_x: 100,
            cells_z: 50,
            grading: 20.0,
            iterations: 300,
        }
    }
}

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

/// Writes the flat-terrain case (`simpleFoam`, k-epsilon, rough-wall ground, slip top) with the
/// ABL inlet. The x axis is the flow direction and z is up; nothing is written on invalid input.
pub fn write_abl_case(dir: &Path, spec: &AblCaseSpec) -> Result<(), Vec<String>> {
    let mut problems = spec.abl.problems();
    if spec.abl.flow_dir != [1.0, 0.0, 0.0] || spec.abl.z_dir != [0.0, 0.0, 1.0] {
        problems.push(
            "The check case runs along x with z up. Set the flow direction to (1 0 0) and the \
             vertical to (0 0 1)."
                .into(),
        );
    }
    if !(spec.length_m > 0.0 && spec.height_m > spec.abl.z_ref_m)
        || spec.cells_x < 2
        || spec.cells_z < 10
        || spec.grading.is_nan()
        || spec.grading < 1.0
        || spec.iterations == 0
    {
        problems.push(
            "The domain must be taller than the reference height. It needs at least 2 by 10 cells, \
             a grading of 1 or more and at least 1 iteration."
                .into(),
        );
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let (l, h, nx, nz, g) = (
        spec.length_m,
        spec.height_m,
        spec.cells_x,
        spec.cells_z,
        spec.grading,
    );
    let w = l / nx as f64;
    let (ui, ki, ei) = spec.abl.inlet_entries();
    let z0 = spec.abl.z0_m;
    let u_top = spec.abl.velocity(h);
    let k = spec.abl.k();
    let eps_mid = spec.abl.epsilon(h / 2.0);
    let field = |dims: &str, internal: &str, inlet: &str, outlet: &str, ground: &str| {
        format!(
            "dimensions {dims};\ninternalField uniform {internal};\nboundaryField\n{{\n    inlet {{ {inlet} }}\n    outlet {{ {outlet} }}\n    ground {{ {ground} }}\n    top {{ type slip; }}\n    sides {{ type empty; }}\n}}\n"
        )
    };
    let files: Vec<(&str, &str, String)> = vec![
        (
            "system/blockMeshDict",
            "dictionary",
            format!(
                "scale 1;\nvertices\n(\n    (0 0 0) ({l} 0 0) ({l} {w} 0) (0 {w} 0)\n    (0 0 {h}) ({l} 0 {h}) ({l} {w} {h}) (0 {w} {h})\n);\n\
                 blocks\n(\n    hex (0 1 2 3 4 5 6 7) ({nx} 1 {nz}) simpleGrading (1 1 {g})\n);\n\
                 boundary\n(\n    inlet {{ type patch; faces ((0 4 7 3)); }}\n    outlet {{ type patch; faces ((1 2 6 5)); }}\n\
                 \x20   ground {{ type wall; faces ((0 3 2 1)); }}\n    top {{ type patch; faces ((4 5 6 7)); }}\n\
                 \x20   sides {{ type empty; faces ((0 1 5 4) (3 7 6 2)); }}\n);\n"
            ),
        ),
        (
            "system/controlDict",
            "dictionary",
            format!(
                "application simpleFoam;\nlibs (atmosphericModels);\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime {it};\ndeltaT 1;\n\
                 writeControl timeStep;\nwriteInterval {it};\nwriteFormat ascii;\nwritePrecision 8;\ntimeFormat general;\n",
                it = spec.iterations
            ),
        ),
        (
            "system/fvSchemes",
            "dictionary",
            "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
             divSchemes\n{\n    default none;\n    div(phi,U) bounded Gauss linearUpwind grad(U);\n    div(phi,k) bounded Gauss upwind;\n    div(phi,epsilon) bounded Gauss upwind;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\n\
             laplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\nwallDist { method meshWave; }\n"
                .into(),
        ),
        (
            "system/fvSolution",
            "dictionary",
            "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-8; relTol 0.05; }\n    \"(U|k|epsilon)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0.1; }\n}\n\
             SIMPLE { nNonOrthogonalCorrectors 0; consistent yes; }\n\
             relaxationFactors { equations { U 0.7; \".*\" 0.7; } fields { p 0.5; } }\n"
                .into(),
        ),
        (
            "constant/transportProperties",
            "dictionary",
            "transportModel Newtonian;\nnu 1.5e-05;\n".into(),
        ),
        (
            "constant/turbulenceProperties",
            "dictionary",
            "simulationType RAS;\nRAS\n{\n    RASModel kEpsilon;\n    turbulence on;\n    printCoeffs on;\n}\n"
                .into(),
        ),
        (
            "0/U",
            "volVectorField",
            field(
                "[0 1 -1 0 0 0 0]",
                &format!("({u_top} 0 0)"),
                &ui,
                "type inletOutlet; inletValue uniform (0 0 0); value uniform (0 0 0);",
                "type noSlip;",
            ),
        ),
        (
            "0/k",
            "volScalarField",
            field(
                "[0 2 -2 0 0 0 0]",
                &k.to_string(),
                &ki,
                &format!("type inletOutlet; inletValue uniform {k}; value uniform {k};"),
                &format!("type kqRWallFunction; value uniform {k};"),
            ),
        ),
        (
            "0/epsilon",
            "volScalarField",
            field(
                "[0 2 -3 0 0 0 0]",
                &eps_mid.to_string(),
                &ei,
                &format!(
                    "type inletOutlet; inletValue uniform {eps_mid}; value uniform {eps_mid};"
                ),
                &format!("type epsilonWallFunction; value uniform {eps_mid};"),
            ),
        ),
        (
            "0/nut",
            "volScalarField",
            field(
                "[0 2 -1 0 0 0 0]",
                "0",
                "type calculated; value uniform 0;",
                "type calculated; value uniform 0;",
                &format!("type atmNutkWallFunction; boundNut false; z0 uniform {z0}; value uniform 0;"),
            ),
        ),
        (
            "0/p",
            "volScalarField",
            field(
                "[0 2 -2 0 0 0 0]",
                "0",
                "type zeroGradient;",
                "type fixedValue; value uniform 0;",
                "type zeroGradient;",
            ),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_17_log_law_values() {
        let a = AblSpec::default();
        // u* = 0.41 * 10 / ln(201) = 0.77347
        assert!((a.u_star() - 0.41 * 10.0 / 201f64.ln()).abs() < 1e-12);
        assert!((a.velocity(20.0) - 10.0).abs() < 1e-12);
        assert!(a.velocity(0.0).abs() < 1e-12);
        assert!((a.k() - a.u_star().powi(2) / 0.3).abs() < 1e-12);
        assert!(a.epsilon(10.0) > a.epsilon(100.0));
        assert!(a.problems().is_empty());
    }

    #[test]
    fn adv_17_inlet_entries_name_the_openfoam_conditions() {
        let (u, k, e) = AblSpec::default().inlet_entries();
        assert!(u.starts_with("type atmBoundaryLayerInletVelocity;"));
        assert!(k.starts_with("type atmBoundaryLayerInletK;"));
        assert!(e.starts_with("type atmBoundaryLayerInletEpsilon;"));
        for s in [&u, &k, &e] {
            for key in [
                "Uref 10;",
                "Zref 20;",
                "z0 uniform 0.1;",
                "zDir (0 0 1);",
                "kappa 0.41;",
            ] {
                assert!(s.contains(key), "{key}: {s}");
            }
        }
    }

    #[test]
    fn adv_17_bad_inputs_are_refused_with_the_fix() {
        let a = AblSpec {
            z0_m: 0.0,
            flow_dir: [0.0, 0.0, 1.0],
            ..AblSpec::default()
        };
        let p = a.problems();
        assert_eq!(p.len(), 2, "{p:?}");
        assert!(p[0].contains("open grass"));
        let dir = std::env::temp_dir().join(format!("orion-adv17-bad-{}", std::process::id()));
        let spec = AblCaseSpec {
            height_m: 10.0,
            ..AblCaseSpec::default()
        };
        assert!(write_abl_case(&dir, &spec).is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn adv_17_case_writes_the_rough_ground_and_inlet() {
        let dir = std::env::temp_dir().join(format!("orion-adv17-unit-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_abl_case(&dir, &AblCaseSpec::default()).unwrap();
        let nut = std::fs::read_to_string(dir.join("0/nut")).unwrap();
        assert!(nut.contains("atmNutkWallFunction; boundNut false; z0 uniform 0.1;"));
        let u = std::fs::read_to_string(dir.join("0/U")).unwrap();
        assert!(u.contains("atmBoundaryLayerInletVelocity"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
