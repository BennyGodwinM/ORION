//! MSH-28 / MSH-29, opt-in: the AMI rotating zones ORION writes (`meshing::ami`), run through the
//! real `blockMesh`, `snappyHexMesh`, `createBaffles`, `checkMesh` and `pimpleFoam` for one full
//! revolution.
//!
//! - MSH-28: one rotating zone. The AMI weight sums printed by the solver stay between 0.99 and
//!   1.01 for the whole revolution.
//! - MSH-29: two zones turning in opposite directions at their own rates. Both zones' weights
//!   stay within the limits, and the mesh quality checks (`checkMesh`) pass at the start and at
//!   the end of the revolution.
//!
//! Needs OpenFOAM v2406 on PATH (source its `etc/bashrc` first). Run with
//! `cargo test -p meshing --test real_ami -- --ignored --nocapture`.

use meshing::ami::{parse_ami_weights, weight_check, AmiZone};
use meshing::quality_parser::parse_checkmesh_output;
use meshing::rotor_zone::{Rotation, RotorZone};
use std::path::Path;
use std::process::Command;

fn run(app: &str, args: &[&str], case: &Path) -> String {
    let out = Command::new(app)
        .args(args)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    std::fs::write(case.join(format!("log.{app}")), &log).unwrap();
    assert!(
        out.status.success(),
        "{app} failed:\n{log}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    log
}

const HDR: &str = "FoamFile { version 2.0; format ascii; class dictionary; object x; }\n";

fn zone(name: &str, x: f64, omega: f64) -> AmiZone {
    AmiZone::new(RotorZone {
        name: name.into(),
        origin: [x, 0.0, 0.25],
        axis: [0.0, 0.0, 1.0],
        radius: 0.4,
        // Longer than the domain (0.5 high): the interface is the cylinder's side only.
        extent: 2.0,
        rotation: Rotation::RadPerSecond(omega),
        non_rotating_patches: vec![],
    })
}

fn write(case: &Path, rel: &str, text: &str) {
    let path = case.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Builds, meshes and runs one revolution of a case with `zones`; returns the solver log and the
/// checkMesh output at the start, a quarter of the way through, and at the end of the run.
fn run_case(
    label: &str,
    zones: &[AmiZone],
    end_time: f64,
) -> (String, Vec<(&'static str, String)>) {
    let case = std::env::temp_dir().join(format!("orion-real-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    std::fs::create_dir_all(&case).unwrap();
    write(
        &case,
        "system/controlDict",
        &format!(
            "{HDR}application pimpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
             endTime {end_time};\ndeltaT 0.01;\nwriteControl timeStep;\nwriteInterval 10;\n\
             writeFormat ascii;\nwritePrecision 6;\ntimeFormat general;\ntimePrecision 6;\n"
        ),
    );
    write(
        &case,
        "system/blockMeshDict",
        &format!(
            "{HDR}convertToMeters 1;\nvertices ((-1 -1 0) (1 -1 0) (1 1 0) (-1 1 0) (-1 -1 0.5) \
             (1 -1 0.5) (1 1 0.5) (-1 1 0.5));\nblocks (hex (0 1 2 3 4 5 6 7) (20 20 5) \
             simpleGrading (1 1 1));\nedges ();\nboundary ( walls {{ type wall; faces ((0 3 2 1) \
             (4 5 6 7) (0 4 7 3) (1 2 6 5) (0 1 5 4) (3 7 6 2)); }} );\nmergePatchPairs ();\n"
        ),
    );
    let mut geometry = String::new();
    let mut surfaces = String::new();
    for (i, z) in zones.iter().enumerate() {
        geometry.push_str(&z.snappy_geometry(&format!("amiZone{i}")));
        surfaces.push_str(&z.snappy_refinement(&format!("amiZone{i}")));
    }
    write(
        &case,
        "system/snappyHexMeshDict",
        &format!(
            "{HDR}castellatedMesh true;\nsnap true;\naddLayers false;\ngeometry\n{{\n{geometry}}}\n\
             castellatedMeshControls\n{{\n maxLocalCells 1000000;\n maxGlobalCells 2000000;\n \
             minRefinementCells 0;\n maxLoadUnbalance 0.1;\n nCellsBetweenLevels 1;\n features ();\n \
             refinementSurfaces\n {{\n{surfaces} }}\n resolveFeatureAngle 30;\n refinementRegions {{}}\n \
             locationInMesh (0.95 0.95 0.25);\n allowFreeStandingZoneFaces true;\n}}\n\
             snapControls\n{{\n nSmoothPatch 3;\n tolerance 2.0;\n nSolveIter 30;\n nRelaxIter 5;\n \
             nFeatureSnapIter 10;\n implicitFeatureSnap false;\n explicitFeatureSnap false;\n \
             multiRegionFeatureSnap false;\n}}\n\
             addLayersControls\n{{\n relativeSizes true;\n layers {{}}\n expansionRatio 1.2;\n \
             finalLayerThickness 0.3;\n minThickness 0.1;\n nGrow 0;\n featureAngle 60;\n \
             nRelaxIter 3;\n nSmoothSurfaceNormals 1;\n nSmoothNormals 3;\n nSmoothThickness 10;\n \
             maxFaceThicknessRatio 0.5;\n maxThicknessToMedialRatio 0.3;\n minMedialAxisAngle 90;\n \
             nBufferCellsNoExtrude 0;\n nLayerIter 50;\n}}\n\
             meshQualityControls\n{{\n maxNonOrtho 70;\n maxBoundarySkewness 20;\n \
             maxInternalSkewness 4;\n maxConcave 80;\n minVol 1e-13;\n minTetQuality 1e-15;\n \
             minArea -1;\n minTwist 0.02;\n minDeterminant 0.001;\n minFaceWeight 0.05;\n \
             minVolRatio 0.01;\n minTriangleTwist -1;\n nSmoothScale 4;\n errorReduction 0.75;\n}}\n\
             mergeTolerance 1e-6;\n"
        ),
    );
    meshing::ami::write_files(zones, &case).unwrap();
    let patch_fields = meshing::ami::patch_field_entries(zones);
    write(
        &case,
        "0/U",
        &format!(
            "FoamFile {{ version 2.0; format ascii; class volVectorField; object U; }}\n\
             dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (0 0 0);\nboundaryField\n{{\n    \
             walls {{ type noSlip; }}\n{patch_fields}}}\n"
        ),
    );
    write(
        &case,
        "0/p",
        &format!(
            "FoamFile {{ version 2.0; format ascii; class volScalarField; object p; }}\n\
             dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\nboundaryField\n{{\n    \
             walls {{ type zeroGradient; }}\n{patch_fields}}}\n"
        ),
    );
    write(
        &case,
        "constant/transportProperties",
        &format!("{HDR}transportModel Newtonian;\nnu 1e-3;\n"),
    );
    write(
        &case,
        "constant/momentumTransport",
        &format!("{HDR}simulationType laminar;\n"),
    );
    write(
        &case,
        "constant/turbulenceProperties",
        &format!("{HDR}simulationType laminar;\n"),
    );
    write(
        &case,
        "system/fvSchemes",
        &format!(
            "{HDR}ddtSchemes {{ default Euler; }}\ngradSchemes {{ default Gauss linear; }}\n\
             divSchemes {{ default none; div(phi,U) Gauss linear; \
             div((nuEff*dev2(T(grad(U))))) Gauss linear; }}\n\
             laplacianSchemes {{ default Gauss linear corrected; }}\n\
             interpolationSchemes {{ default linear; }}\nsnGradSchemes {{ default corrected; }}\n"
        ),
    );
    write(
        &case,
        "system/fvSolution",
        &format!(
            "{HDR}solvers\n{{\n p {{ solver PCG; preconditioner DIC; tolerance 1e-6; relTol 0.05; }}\n \
             pFinal {{ $p; relTol 0; }}\n pcorr {{ $p; }}\n pcorrFinal {{ $p; relTol 0; }}\n \
             U {{ solver smoothSolver; smoother symGaussSeidel; tolerance 1e-6; relTol 0; }}\n \
             UFinal {{ $U; }}\n}}\nPIMPLE {{ nOuterCorrectors 1; nCorrectors 2; \
             nNonOrthogonalCorrectors 0; pRefCell 0; pRefValue 0; }}\n"
        ),
    );

    run("blockMesh", &[], &case);
    run("snappyHexMesh", &["-overwrite"], &case);
    run("createBaffles", &["-overwrite"], &case);
    // Split the points the two sides of each interface share, so the rotating cells do not drag
    // the stationary cells next to them.
    run("mergeOrSplitBaffles", &["-split", "-overwrite"], &case);
    let before = run("checkMesh", &[], &case);
    let solver = run("pimpleFoam", &[], &case);
    // The mesh at a quarter turn (time 0.1 of 0.4) and at the end of the revolution.
    let quarter = run("checkMesh", &["-time", "0.1"], &case);
    let after = run("checkMesh", &["-latestTime"], &case);
    let _ = std::fs::remove_dir_all(&case);
    (
        solver,
        vec![
            ("start", before),
            ("quarter turn", quarter),
            ("end of revolution", after),
        ],
    )
}

fn assert_quality_passes(label: &str, text: &str) {
    let checks = parse_checkmesh_output(text).unwrap();
    let failed: Vec<_> = checks
        .iter()
        .filter(|c| !c.passed)
        .map(|c| &c.name)
        .collect();
    println!(
        "{label}: {}",
        checks
            .iter()
            .map(|c| format!("{} {}", c.name, c.value_text))
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert!(
        failed.is_empty(),
        "{label}: quality checks failed: {failed:?}"
    );
}

#[test]
#[ignore = "needs OpenFOAM v2406 on PATH"]
fn real_msh_28_ami_weights_stay_within_1_percent_over_a_revolution() {
    // One revolution at 15.708 rad/s takes 0.4 s.
    let omega = 2.0 * std::f64::consts::PI / 0.4;
    let (solver, checks) = run_case("ami1", &[zone("rotor", 0.0, omega)], 0.4);
    assert_quality_passes(checks[0].0, &checks[0].1);
    let samples = parse_ami_weights(&solver);
    let check = weight_check(&samples);
    println!("{}", check.summary());
    // Both sides of the interface are reported at each of the 40 steps.
    assert!(check.samples >= 80, "{} weight lines", check.samples);
    assert!(check.passes(), "{}", check.summary());
    assert!(check.lowest >= 0.99 && check.highest <= 1.01);
}

#[test]
#[ignore = "needs OpenFOAM v2406 on PATH"]
fn real_msh_29_two_counter_rotating_zones_keep_weights_and_quality() {
    let omega = 2.0 * std::f64::consts::PI / 0.4;
    let zones = [zone("left", -0.5, omega), zone("right", 0.5, -omega)];
    let (solver, checks) = run_case("ami2", &zones, 0.4);
    for (label, text) in &checks {
        assert_quality_passes(label, text);
    }
    let samples = parse_ami_weights(&solver);
    let check = weight_check(&samples);
    println!("{}", check.summary());
    // Two interfaces, two sides each, at each of the 40 steps.
    assert!(check.samples >= 160, "{} weight lines", check.samples);
    assert!(check.passes(), "{}", check.summary());
}
