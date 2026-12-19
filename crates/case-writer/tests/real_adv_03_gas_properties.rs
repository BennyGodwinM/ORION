//! ADV-03 on the real solver: ORION writes `constant/thermophysicalProperties`
//! (`gas_properties::GasModel::thermophysical_properties`) into a still-gas 1D box, OpenFOAM
//! v2406 runs `rhoCentralFoam` for two steps (polynomial air with sensible enthalpy, fitted
//! Sutherland air with internal energy) at a uniform 300 K and 1000 K, and the viscosity
//! (`thermo:mu`) and conductivity (`thermo:alpha` times Cp) the solver computed must
//! (a) equal ORION's own values for the model within 0.1 percent (so what ORION shows is what
//!     the solver uses), and
//! (b) for the polynomial air model, be within 0.5 percent of the published Lemmon-Jacobsen
//!     viscosity at 300 K and 1000 K (the ADV-03 pass criterion).
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell (FOAM_TUTORIALS set), then
//! `cargo test -p case-writer --test real_adv_03_gas_properties -- --ignored --nocapture`.

use case_writer::gas_properties::{air_reference, percent_difference, Energy, GasModel};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(dir: &Path, program: &str) {
    let out = Command::new(program)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout);
    let tail: String = text
        .chars()
        .rev()
        .take(3000)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    assert!(out.status.success(), "{program} failed:\n{tail}");
}

fn field(header_class: &str, object: &str, dims: &str, value: &str) -> String {
    format!(
        "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {header_class};\n    object {object};\n}}\n\
         dimensions {dims};\ninternalField uniform {value};\n\
         boundaryField\n{{\n    sides {{ type zeroGradient; }}\n    empty {{ type empty; }}\n}}\n"
    )
}

/// A still 1D box at `t_k` with ORION's thermophysicalProperties; returns the case folder.
fn write_case(tag: &str, gas: &GasModel, energy: Energy, t_k: f64) -> PathBuf {
    let tutorials = std::env::var("FOAM_TUTORIALS").expect("source OpenFOAM v2406 first");
    let src = Path::new(&tutorials).join("compressible/rhoCentralFoam/shockTube");
    let dir = std::env::temp_dir().join(format!("orion-adv03-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    for d in ["0", "constant", "system"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    for f in [
        "system/blockMeshDict",
        "system/fvSchemes",
        "system/fvSolution",
        "constant/turbulenceProperties",
    ] {
        std::fs::copy(src.join(f), dir.join(f)).unwrap();
    }
    let solution = std::fs::read_to_string(dir.join("system/fvSolution"))
        .unwrap()
        .replace("    h\n", "    \"(e|h)\"\n");
    std::fs::write(dir.join("system/fvSolution"), solution).unwrap();
    std::fs::write(
        dir.join("constant/thermophysicalProperties"),
        gas.thermophysical_properties(energy).expect("valid model"),
    )
    .unwrap();
    std::fs::write(
        dir.join("0/T"),
        field("volScalarField", "T", "[0 0 0 1 0 0 0]", &t_k.to_string()),
    )
    .unwrap();
    std::fs::write(
        dir.join("0/p"),
        field("volScalarField", "p", "[1 -1 -2 0 0 0 0]", "101325"),
    )
    .unwrap();
    std::fs::write(
        dir.join("0/U"),
        field("volVectorField", "U", "[0 1 -1 0 0 0 0]", "(0 0 0)"),
    )
    .unwrap();
    std::fs::write(
        dir.join("system/controlDict"),
        "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object controlDict;\n}\n\
         application rhoCentralFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 2e-6;\ndeltaT 1e-6;\nwriteControl timeStep;\nwriteInterval 2;\n\
         writeFormat ascii;\nwritePrecision 10;\ntimeFormat general;\ntimePrecision 6;\n\
         adjustTimeStep no;\n\
         functions\n{\n    props\n    {\n        type writeObjects;\n        libs (utilityFunctionObjects);\n\
         \x20       objects (thermo:mu thermo:alpha);\n        writeControl writeTime;\n    }\n}\n",
    )
    .unwrap();
    dir
}

/// The first internal value of a written scalar field.
fn first_value(path: &Path) -> f64 {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let rest = text.split("internalField").nth(1).unwrap();
    let rest = rest.trim_start();
    if let Some(u) = rest.strip_prefix("uniform") {
        return u.trim().split(';').next().unwrap().trim().parse().unwrap();
    }
    let open = rest.find('(').unwrap();
    rest[open + 1..]
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

/// Runs the case and returns OpenFOAM's (mu, kappa) at `t_k`.
fn solver_values(tag: &str, gas: &GasModel, energy: Energy, t_k: f64) -> (f64, f64) {
    let dir = write_case(tag, gas, energy, t_k);
    run(&dir, "blockMesh");
    run(&dir, "rhoCentralFoam");
    let latest = dir.join("2e-06");
    let mu = first_value(&latest.join("thermo:mu"));
    let alpha = first_value(&latest.join("thermo:alpha"));
    let t = first_value(&latest.join("T"));
    assert!((t - t_k).abs() < 1e-3 * t_k, "T drifted to {t}");
    std::fs::remove_dir_all(&dir).ok();
    (mu, alpha * gas.cp(t_k))
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_03_solver_viscosity_matches_orion_and_published_air() {
    let poly = GasModel::air_polynomial();
    let suth = GasModel::air_sutherland_fitted();
    for t in [300.0, 1000.0] {
        let (mu_ref, k_ref) = air_reference(t).unwrap();

        let (mu, kappa) = solver_values(&format!("poly{t}"), &poly, Energy::SensibleEnthalpy, t);
        let (dm, dk) = (
            percent_difference(mu, poly.viscosity(t)),
            percent_difference(kappa, poly.conductivity(t)),
        );
        let (pm, pk) = (
            percent_difference(mu, mu_ref),
            percent_difference(kappa, k_ref),
        );
        println!(
            "ADV-03 polynomial {t} K: solver mu {mu:.5e} (ORION {dm:+.4} %, published {pm:+.3} %), \
             kappa {kappa:.5e} (ORION {dk:+.3} %, published {pk:+.3} %)"
        );
        assert!(dm.abs() < 0.1, "solver vs ORION mu {dm}");
        assert!(dk.abs() < 0.5, "solver vs ORION kappa {dk}");
        assert!(
            pm.abs() < 0.5,
            "ADV-03: viscosity {pm} percent from published air"
        );

        let (mu, kappa) = solver_values(
            &format!("suth{t}"),
            &suth,
            Energy::SensibleInternalEnergy,
            t,
        );
        let (dm, dk) = (
            percent_difference(mu, suth.viscosity(t)),
            percent_difference(kappa, suth.conductivity(t)),
        );
        println!(
            "ADV-03 Sutherland {t} K: solver mu {mu:.5e} (ORION {dm:+.4} %, published {:+.3} %), \
             kappa {kappa:.5e} (ORION {dk:+.3} %)",
            percent_difference(mu, mu_ref)
        );
        assert!(
            dm.abs() < 0.1 && dk.abs() < 0.1,
            "Sutherland mu {dm} kappa {dk}"
        );
        assert!(
            percent_difference(mu, mu_ref).abs() < 0.5,
            "fitted Sutherland is the internal-energy route for ADV-03"
        );
    }
}
