//! MSH-26, opt-in: the rotor cell zone `RotorZone::topo_set_dict` makes, run through the real
//! `topoSet` on a `blockMesh` box, holds the same number of cells as an independent count of the
//! cell centres inside the cylinder (within 1 percent; for this uniform hex mesh exactly).
//!
//! Needs OpenFOAM on PATH (source its `etc/bashrc` first). Run with
//! `cargo test -p meshing --test real_rotor_zone -- --ignored --nocapture`.

use meshing::rotor_zone::{cell_zone_size, Rotation, RotorZone};
use std::path::Path;
use std::process::Command;

fn run(app: &str, case: &Path) -> String {
    let out = Command::new(app)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{app} failed:\n{log}");
    log
}

#[test]
#[ignore = "needs OpenFOAM on PATH"]
fn real_msh_26_rotor_zone_cell_count_matches_an_independent_count() {
    let case = std::env::temp_dir().join(format!("orion-real-rotor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        "FoamFile { version 2.0; format ascii; class dictionary; object controlDict; }\n\
         application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime 1;\n\
         deltaT 1;\nwriteControl timeStep;\nwriteInterval 1;\n",
    )
    .unwrap();
    std::fs::write(
        case.join("system/blockMeshDict"),
        "FoamFile { version 2.0; format ascii; class dictionary; object blockMeshDict; }\n\
         convertToMeters 1;\nvertices ((-1 -1 0) (1 -1 0) (1 1 0) (-1 1 0) (-1 -1 1) (1 -1 1) \
         (1 1 1) (-1 1 1));\nblocks (hex (0 1 2 3 4 5 6 7) (40 40 20) simpleGrading (1 1 1));\n\
         edges ();\nboundary ( walls { type wall; faces ((0 3 2 1) (4 5 6 7) (0 4 7 3) (1 2 6 5) \
         (0 1 5 4) (3 7 6 2)); } );\nmergePatchPairs ();\n",
    )
    .unwrap();
    std::fs::write(
        case.join("system/fvSchemes"),
        "FoamFile { version 2.0; format ascii; class dictionary; object fvSchemes; }\n",
    )
    .unwrap();
    std::fs::write(
        case.join("system/fvSolution"),
        "FoamFile { version 2.0; format ascii; class dictionary; object fvSolution; }\n",
    )
    .unwrap();
    run("blockMesh", &case);

    let zone = RotorZone {
        name: "rotor".into(),
        origin: [0.13, -0.07, 0.5],
        axis: [0.0, 0.0, 1.0],
        radius: 0.45,
        extent: 0.5,
        rotation: Rotation::Rpm(600.0),
        non_rotating_patches: vec!["walls".into()],
    };
    zone.write_files(&case).unwrap();
    run("topoSet", &case);

    let made = cell_zone_size(&case, "rotor").unwrap();
    let independent = zone.count_cells_inside(&case).unwrap();
    println!("cellZone rotor: {made} cells; independent count: {independent}");
    assert!(made > 0);
    let diff = (made as f64 - independent as f64).abs() / independent as f64;
    assert!(diff <= 0.01, "{made} cells against {independent} counted");
    assert!(std::fs::read_to_string(case.join("constant/MRFProperties"))
        .unwrap()
        .contains("cellZone    rotor;"));
    let _ = std::fs::remove_dir_all(&case);
}
