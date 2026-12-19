//! NUM-06, opt-in (`ORION_REAL_NUM06=1`, Linux with OpenFOAM v2406 at
//! `/usr/lib/openfoam/openfoam2406`, ~10 s): a time-step study on real laplacianFoam runs.
//!
//! The case is 1D heat conduction on a slab of 50 cells, both ends held at 0, starting from
//! `T = sin(pi x)`: one smooth mode that decays as `exp(-pi^2 DT t)`. The mesh is the same in
//! all three runs, so the space error is the same in each and drops out of the differences;
//! what is left is the time error. `prepare_time_step_study` makes the three copies (time steps
//! 0.0025, 0.005, 0.01 s, ratio 2), each runs to t = 0.1 s, and `time_step_result` reads `T` at
//! the probe at x = 0.5.
//!
//! NUM-06.1: the observed order is within 10 percent of the scheme order, for Euler (1) and for
//! backward (2).
//!
//! Run with `ORION_REAL_NUM06=1 cargo test -p numerical-trust --test real_num06_time_step_study
//! -- --nocapture`.

use numerical_trust::time_step_study::{
    prepare_time_step_study, time_step_result, TimeStepQuantity,
};
use std::path::{Path, PathBuf};
use std::process::Command;

const OPENFOAM: &str = "/usr/lib/openfoam/openfoam2406";
const CELLS: usize = 50;

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    object \
         {object};\n}}\n\n"
    )
}

fn write(dir: &Path, rel: &str, text: String) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn write_case(dir: &Path, scheme: &str) {
    write(
        dir,
        "system/blockMeshDict",
        header("dictionary", "blockMeshDict")
            + &format!(
                "vertices ( (0 0 0) (1 0 0) (1 0.1 0) (0 0.1 0) (0 0 0.1) (1 0 0.1) (1 0.1 0.1) \
                 (0 0.1 0.1) );\nblocks ( hex (0 1 2 3 4 5 6 7) ({CELLS} 1 1) simpleGrading \
                 (1 1 1) );\nboundary\n(\n    left {{ type patch; faces ((0 4 7 3)); }}\n    \
                 right {{ type patch; faces ((1 2 6 5)); }}\n    sides {{ type empty; faces \
                 ((0 1 5 4) (3 7 6 2) (0 3 2 1) (4 5 6 7)); }}\n);\n"
            ),
    );
    write(
        dir,
        "system/controlDict",
        header("dictionary", "controlDict")
            + "application     laplacianFoam;\nstartFrom       startTime;\nstartTime       0;\n\
               stopAt          endTime;\nendTime         0.1;\ndeltaT          0.01;\n\
               writeControl    runTime;\nwriteInterval   0.1;\nwriteFormat     ascii;\n\
               writePrecision  12;\ntimePrecision   8;\n\
               functions\n{\n    probes\n    {\n        type probes;\n        libs \
               (sampling);\n        writeControl timeStep;\n        writeInterval 1;\n        \
               fields (T);\n        probeLocations ((0.5 0.05 0.05));\n    }\n}\n",
    );
    write(
        dir,
        "system/fvSchemes",
        header("dictionary", "fvSchemes")
            + &format!(
                "ddtSchemes {{ default {scheme}; }}\ngradSchemes {{ default Gauss linear; }}\n\
                 divSchemes {{ default none; }}\nlaplacianSchemes {{ default Gauss linear \
                 corrected; }}\ninterpolationSchemes {{ default linear; }}\n\
                 snGradSchemes {{ default corrected; }}\n"
            ),
    );
    write(
        dir,
        "system/fvSolution",
        header("dictionary", "fvSolution")
            + "solvers { T { solver PCG; preconditioner DIC; tolerance 1e-14; relTol 0; } }\n\
               SIMPLE { nNonOrthogonalCorrectors 0; }\n",
    );
    write(
        dir,
        "constant/transportProperties",
        header("dictionary", "transportProperties") + "DT DT [0 2 -1 0 0 0 0] 1;\n",
    );
    let values: Vec<String> = (0..CELLS)
        .map(|i| {
            let x = (i as f64 + 0.5) / CELLS as f64;
            format!("{:.15e}", (std::f64::consts::PI * x).sin())
        })
        .collect();
    write(
        dir,
        "0/T",
        header("volScalarField", "T")
            + &format!(
                "dimensions [0 0 0 1 0 0 0];\ninternalField nonuniform List<scalar> {CELLS}\n(\n\
                 {}\n);\nboundaryField\n{{\n    left {{ type fixedValue; value uniform 0; }}\n    \
                 right {{ type fixedValue; value uniform 0; }}\n    sides {{ type empty; }}\n}}\n",
                values.join("\n")
            ),
    );
}

fn openfoam(dir: &Path, program: &str) {
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(". {OPENFOAM}/etc/bashrc && {program} -case \"$1\""))
        .arg("bash")
        .arg(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{program} failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn study_for(scheme: &str, expected_order: f64) {
    let root: PathBuf =
        std::env::temp_dir().join(format!("orion-num06-real-{scheme}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("base");
    write_case(&base, scheme);
    openfoam(&base, "blockMesh");
    let study = prepare_time_step_study(&base, &root.join("time-step-study-1"), 0.0025, 2.0)
        .expect("prepared");
    assert_eq!(study.scheme_order, Some(expected_order));
    for case in &study.cases {
        openfoam(case, "laplacianFoam");
    }
    let quantity = TimeStepQuantity::Probe {
        field: "T".into(),
        index: 0,
        component: None,
    };
    let result = time_step_result(&study, &quantity).expect("result");
    println!("{}", result.lines().join("\n"));
    let diff = result.order_difference_percent().unwrap();
    assert!(
        diff <= 10.0,
        "NUM-06.1 ({scheme}): observed order {} is {diff:.1} % from {expected_order}",
        result.gci.p
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn real_num06_observed_order_matches_the_scheme_order() {
    if std::env::var("ORION_REAL_NUM06").as_deref() != Ok("1") {
        eprintln!("skipped: set ORION_REAL_NUM06=1");
        return;
    }
    study_for("Euler", 1.0);
    study_for("backward", 2.0);
}
