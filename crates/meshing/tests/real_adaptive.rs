//! MSH-16, opt-in: the adaptive refinement settings `meshing::adaptive` writes, run through the
//! real `pimpleFoam` with `dynamicRefineFvMesh` on a lid-driven cavity.
//!
//! - MSH-16.1: over a 1000-step run that refines everywhere as far as it may, the mesh never has
//!   more than the maximum cell count. (With the limit written to OpenFOAM as it is, the same
//!   run overshoots it: that is why ORION writes one eighth.)
//! - MSH-16.2: with the unrefine option on and a field range that refines nothing, the cell count
//!   after the run is below the count before it.
//!
//! Needs OpenFOAM v2406 on PATH (source its `etc/bashrc` first). Run with
//! `cargo test -p meshing --test real_adaptive -- --ignored --nocapture`.

use meshing::adaptive::{parse_count_changes, peak_and_overshoots, AdaptiveRefinement};
use std::path::{Path, PathBuf};
use std::process::Command;

const HDR: &str = "FoamFile { version 2.0; format ascii; class dictionary; object x; }\n";

fn run(app: &str, case: &Path) -> String {
    let out = Command::new(app)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{app} failed:\n{log}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    log
}

fn write(case: &Path, rel: &str, text: &str) {
    let path = case.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn set_end_time(case: &Path, end: u32) {
    write(
        case,
        "system/controlDict",
        &format!(
            "{HDR}application pimpleFoam;\nstartFrom latestTime;\nstartTime 0;\nstopAt endTime;\n\
             endTime {end};\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval {end};\n\
             writeFormat ascii;\nwritePrecision 8;\ntimeFormat general;\ntimePrecision 6;\n"
        ),
    );
}

/// A 10 x 10 x 1 lid-driven cavity (100 cells), meshed with blockMesh.
fn cavity(label: &str) -> PathBuf {
    let case = std::env::temp_dir().join(format!("orion-real-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    std::fs::create_dir_all(&case).unwrap();
    write(
        &case,
        "system/blockMeshDict",
        &format!(
            "{HDR}convertToMeters 0.1;\nvertices ((0 0 0) (1 0 0) (1 1 0) (0 1 0) (0 0 0.1) \
             (1 0 0.1) (1 1 0.1) (0 1 0.1));\nblocks (hex (0 1 2 3 4 5 6 7) (10 10 1) \
             simpleGrading (1 1 1));\nedges ();\nboundary ( movingWall {{ type wall; faces ((3 7 6 2)); }} \
             fixedWalls {{ type wall; faces ((0 4 7 3) (2 6 5 1) (1 5 4 0)); }} \
             frontAndBack {{ type wall; faces ((0 3 2 1) (4 5 6 7)); }} );\nmergePatchPairs ();\n"
        ),
    );
    write(
        &case,
        "constant/transportProperties",
        &format!("{HDR}transportModel Newtonian;\nnu 0.01;\n"),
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
    write(
        &case,
        "0/U",
        "FoamFile { version 2.0; format ascii; class volVectorField; object U; }\n\
         dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (0 0 0);\nboundaryField\n{\n \
         movingWall { type fixedValue; value uniform (1 0 0); }\n fixedWalls { type noSlip; }\n \
         frontAndBack { type noSlip; }\n}\n",
    );
    write(
        &case,
        "0/p",
        "FoamFile { version 2.0; format ascii; class volScalarField; object p; }\n\
         dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\nboundaryField\n{\n \
         movingWall { type zeroGradient; }\n fixedWalls { type zeroGradient; }\n \
         frontAndBack { type zeroGradient; }\n}\n",
    );
    set_end_time(&case, 1);
    run("blockMesh", &case);
    case
}

/// Refines every cell as far as it may (the range covers every pressure).
fn everywhere(max_cells: u64) -> AdaptiveRefinement {
    AdaptiveRefinement {
        field: "p".into(),
        lower: -1e5,
        upper: 1e5,
        max_cells,
        max_levels: 2,
        ..Default::default()
    }
}

#[test]
#[ignore = "needs OpenFOAM v2406 on PATH"]
fn real_msh_16_1_the_cell_count_never_goes_above_the_maximum_in_1000_steps() {
    let limit = 3000;

    // The limit as OpenFOAM would take it, written by hand: the mesh overshoots it.
    let raw = cavity("adaptive-raw");
    let mut dict = everywhere(limit).dynamic_mesh_dict();
    dict = dict.replace(
        &format!("maxCells        {}", everywhere(limit).written_max_cells()),
        &format!("maxCells        {limit}"),
    );
    write(&raw, "constant/dynamicMeshDict", &dict);
    set_end_time(&raw, 30);
    let log = run("pimpleFoam", &raw);
    let (peak, over) = peak_and_overshoots(100, &log, limit);
    println!("limit written as it is: peak {peak} cells, {over} steps over {limit}");
    assert!(over > 0, "OpenFOAM no longer overshoots the limit: {peak}");
    let _ = std::fs::remove_dir_all(&raw);

    // ORION's dictionary: 1000 steps, never above the limit.
    let case = cavity("adaptive-cap");
    everywhere(limit).write_file(&case).unwrap();
    set_end_time(&case, 1000);
    let log = run("pimpleFoam", &case);
    let (peak, over) = peak_and_overshoots(100, &log, limit);
    println!("ORION's dictionary: peak {peak} cells, {over} steps over {limit}");
    assert!(peak > 100, "the mesh was never refined");
    assert_eq!(over, 0);
    assert!(peak <= limit);
    let _ = std::fs::remove_dir_all(&case);
}

#[test]
#[ignore = "needs OpenFOAM v2406 on PATH"]
fn real_msh_16_2_unrefine_reduces_the_cells_when_the_field_is_smooth() {
    let case = cavity("adaptive-unrefine");
    // Phase 1: refine everywhere; the mesh grows.
    everywhere(100_000).write_file(&case).unwrap();
    set_end_time(&case, 5);
    let first = parse_count_changes(&run("pimpleFoam", &case));
    let grown = first.last().expect("the mesh was refined").to;
    assert!(grown > 100);

    // Phase 2: continue with a range that refines nothing and the unrefine option on.
    AdaptiveRefinement {
        lower: 1e5,
        upper: 1e6,
        unrefine_below: Some(1e5),
        ..everywhere(100_000)
    }
    .write_file(&case)
    .unwrap();
    set_end_time(&case, 20);
    let second = parse_count_changes(&run("pimpleFoam", &case));
    let after = second.last().expect("the mesh was unrefined");
    println!("cells {grown} before, {} after unrefining", after.to);
    assert!(!after.refined);
    assert!(after.to < grown, "{} cells after, {grown} before", after.to);
    let _ = std::fs::remove_dir_all(&case);
}
