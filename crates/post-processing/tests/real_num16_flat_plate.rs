//! NUM-16 on the real solver: a laminar flat plate (Blasius) solved by OpenFOAM v2406
//! `simpleFoam`. The drag by the momentum balance of the domain (minus the momentum flux out and
//! the pressure force of the open and symmetry patches) is compared with the drag integrated
//! over the plate's surface (pressure plus wall shear stress): within 3 percent. The surface
//! drag is also compared with the Blasius value `0.664 rho U^2 L / sqrt(Re_L)`, for information.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p post-processing --test real_num16_flat_plate -- --ignored --nocapture`.

use post_processing::domain_balance::{domain_balance, ForceMethod};
use std::path::Path;
use std::process::Command;

const U: f64 = 1.0;
const NU: f64 = 1.0e-4;
const L: f64 = 1.0;
const THICKNESS: f64 = 0.1;

fn run(dir: &Path, program: &str, args: &[&str]) -> String {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{program} failed:\n{}",
        text.chars()
            .rev()
            .take(3000)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
    );
    text
}

const HEAD: &str =
    "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object x;\n}\n\n";

fn write(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("{HEAD}{body}")).unwrap();
}

/// The plate case: a symmetry segment upstream (x from -0.25 to 0), the plate from 0 to L, a
/// symmetry top at height 0.5 (10 boundary-layer thicknesses at Re_L = 1e4).
fn write_case(dir: &Path) {
    let h = 0.5;
    write(
        dir,
        "system/blockMeshDict",
        &format!(
            "convertToMeters 1;\nvertices\n(\n(-0.25 0 0) (0 0 0) ({L} 0 0)\n(-0.25 {h} 0) (0 {h} 0) ({L} {h} 0)\n\
             (-0.25 0 {t}) (0 0 {t}) ({L} 0 {t})\n(-0.25 {h} {t}) (0 {h} {t}) ({L} {h} {t})\n);\n\
             blocks\n(\nhex (0 1 4 3 6 7 10 9) (30 100 1) simpleGrading (1 40 1)\n\
             hex (1 2 5 4 7 8 11 10) (120 100 1) simpleGrading (1 40 1)\n);\nedges ();\n\
             boundary\n(\n\
             inlet {{ type patch; faces ((0 6 9 3)); }}\n\
             outlet {{ type patch; faces ((2 5 11 8)); }}\n\
             top {{ type symmetryPlane; faces ((3 9 10 4) (4 10 11 5)); }}\n\
             upstream {{ type symmetryPlane; faces ((0 1 7 6)); }}\n\
             plate {{ type wall; faces ((1 2 8 7)); }}\n\
             frontAndBack {{ type empty; faces ((0 3 4 1) (1 4 5 2) (6 7 10 9) (7 8 11 10)); }}\n\
             );\nmergePatchPairs ();\n",
            t = THICKNESS
        ),
    );
    write(
        dir,
        "constant/transportProperties",
        &format!("transportModel Newtonian;\nnu [0 2 -1 0 0 0 0] {NU};\n"),
    );
    write(
        dir,
        "constant/momentumTransport",
        "simulationType laminar;\n",
    );
    write(
        dir,
        "constant/turbulenceProperties",
        "simulationType laminar;\n",
    );
    write(
        dir,
        "system/controlDict",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime 4000;\n\
         deltaT 1;\nwriteControl timeStep;\nwriteInterval 4000;\npurgeWrite 0;\nwriteFormat ascii;\n\
         writePrecision 9;\ntimeFormat general;\ntimePrecision 6;\nrunTimeModifiable true;\n",
    );
    write(
        dir,
        "system/fvSchemes",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U); \
         div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\n\
         snGradSchemes { default corrected; }\nwallDist { method meshWave; }\n",
    );
    write(
        dir,
        "system/fvSolution",
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-10; relTol 0.01; }\n\
         \"(U)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-10; relTol 0.1; }\n}\n\
         SIMPLE { nNonOrthogonalCorrectors 0; consistent yes; residualControl { p 1e-8; U 1e-9; } }\n\
         relaxationFactors { equations { U 0.9; \".*\" 0.9; } }\n",
    );
    write(
        dir,
        "0/U",
        "dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (1 0 0);\nboundaryField\n{\n\
         inlet { type fixedValue; value uniform (1 0 0); }\n\
         outlet { type zeroGradient; }\n\
         top { type symmetryPlane; }\nupstream { type symmetryPlane; }\n\
         plate { type noSlip; }\nfrontAndBack { type empty; }\n}\n",
    );
    write(
        dir,
        "0/p",
        "dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\nboundaryField\n{\n\
         inlet { type zeroGradient; }\noutlet { type fixedValue; value uniform 0; }\n\
         top { type symmetryPlane; }\nupstream { type symmetryPlane; }\n\
         plate { type zeroGradient; }\nfrontAndBack { type empty; }\n}\n",
    );
}

/// NUM-16 — Given a laminar flat plate at Re_L = 1e4 solved to convergence, When the drag is
/// calculated by the surface integral and by the momentum balance, Then the two agree within
/// 3 percent, and the surface drag is close to Blasius.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_num_16_flat_plate_momentum_balance_drag_equals_the_surface_drag() {
    let dir = std::env::temp_dir().join(format!("orion-num16-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_case(&dir);
    run(&dir, "blockMesh", &[]);
    let log = run(&dir, "simpleFoam", &[]);
    assert!(
        log.contains("SIMPLE solution converged"),
        "did not converge"
    );
    run(
        &dir,
        "simpleFoam",
        &["-postProcess", "-func", "wallShearStress", "-latestTime"],
    );
    let balance = domain_balance(&dir, 1.0, false).expect("domain balance");
    let m = &balance.momentum;
    assert!(m.viscous_included);
    let c = m.force_comparison([1.0, 0.0, 0.0]).expect("comparison");
    println!("{}", balance.report());
    println!("{}", c.report(ForceMethod::MomentumBalance));
    // Per unit width: the case is THICKNESS deep.
    let blasius = 0.664 * U * U * L / (U * L / NU).sqrt() * THICKNESS;
    let versus_blasius = (c.surface_total - blasius).abs() / blasius * 100.0;
    println!(
        "plate drag: surface {:.6e} N, momentum {:.6e} N, difference {:.3} percent; Blasius {blasius:.6e} N ({versus_blasius:.2} percent from the surface drag)",
        c.surface_total, c.momentum_balance, c.difference_percent
    );
    assert!(
        c.difference_percent < 3.0,
        "difference {} percent",
        c.difference_percent
    );
    assert!(
        c.viscous > c.pressure.abs() * 5.0,
        "a flat plate's drag is friction"
    );
    assert!(
        versus_blasius < 10.0,
        "Blasius check {versus_blasius} percent"
    );
    if std::env::var_os("ORION_KEEP_CASE").is_none() {
        std::fs::remove_dir_all(&dir).ok();
    } else {
        println!("case kept in {}", dir.display());
    }
}
