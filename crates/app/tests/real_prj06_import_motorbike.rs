//! PRJ-06 against real OpenFOAM v2406, opt-in: the `motorBike` tutorial, meshed with its own
//! `Allrun` steps (4 ranks), is imported with `orion import-case` (3 of 3 parts recognised) and
//! the imported case runs through ORION's headless run for 20 iterations.
//!
//! `ORION_REAL_PRJ06=1 ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc \
//! cargo test -p app --test real_prj06_import_motorbike -- --ignored --nocapture`
//!
//! Linux: `wsl.exe` is a small shim that runs the program here. Debug builds only (the run
//! uses the debug-only `--app-state`).
#![cfg(all(debug_assertions, unix))]

mod real_common;

use real_common::{foam, scratch, tail};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn step(case: &Path, program: &str, args: &[&str]) {
    let (code, text) = foam(case, program, args);
    assert_eq!(code, 0, "{program} {args:?} failed:\n{}", tail(&text));
    eprintln!("{program} {}: done", args.join(" "));
}

/// The tutorial, meshed as its Allrun does (without its solver steps).
fn meshed_tutorial(case: &Path) {
    let openfoam = std::env::var("ORION_OPENFOAM_BASHRC").unwrap();
    let openfoam = Path::new(&openfoam).parent().unwrap().parent().unwrap();
    real_common::copy_dir(
        &openfoam.join("tutorials/incompressible/simpleFoam/motorBike"),
        case,
    );
    std::fs::create_dir_all(case.join("constant/triSurface")).unwrap();
    std::fs::copy(
        openfoam.join("tutorials/resources/geometry/motorBike.obj.gz"),
        case.join("constant/triSurface/motorBike.obj.gz"),
    )
    .unwrap();
    step(case, "surfaceFeatureExtract", &[]);
    step(case, "blockMesh", &[]);
    let dict = "system/decomposeParDict.6";
    std::fs::write(
        case.join("system/decomposeParDict.6"),
        "FoamFile { version 2.0; format ascii; class dictionary; object decomposeParDict; }\n\
         numberOfSubdomains 4;\nmethod scotch;\n",
    )
    .unwrap();
    step(case, "decomposePar", &["-decomposeParDict", dict]);
    for program in [&["snappyHexMesh", "-overwrite"][..], &["topoSet"][..]] {
        let mut args = vec!["--oversubscribe", "-np", "4"];
        args.extend(program);
        args.extend(["-parallel", "-decomposeParDict", dict]);
        step(case, "mpirun", &args);
    }
    step(case, "reconstructParMesh", &["-constant"]);
}

fn wsl_shim(dir: &Path) -> std::ffi::OsString {
    std::fs::create_dir_all(dir).unwrap();
    let shim = dir.join("wsl.exe");
    std::fs::write(
        &shim,
        "#!/bin/bash\nif [ \"$1\" = --list ]; then printf '  NAME STATE VERSION\\n* Ubuntu Running 2\\n'; exit 0; fi\nwhile [ $# -gt 0 ]; do case \"$1\" in -d) shift 2;; --exec|-e) shift; break;; *) break;; esac; done\nexec \"$@\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut paths = vec![dir.to_path_buf()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    std::env::join_paths(paths).unwrap()
}

#[test]
#[ignore = "needs OpenFOAM v2406 (set ORION_REAL_PRJ06=1 and ORION_OPENFOAM_BASHRC)"]
fn real_prj_06_import_the_motorbike_tutorial_and_run_it() {
    if std::env::var("ORION_REAL_PRJ06").as_deref() != Ok("1") {
        eprintln!("skipped: set ORION_REAL_PRJ06=1");
        return;
    }
    let root = scratch("prj06");
    let source = root.join("motorBike");
    meshed_tutorial(&source);
    let projects = root.join("projects");
    std::fs::create_dir_all(&projects).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_orion"))
        .arg("import-case")
        .arg(&source)
        .arg("--into")
        .arg(&projects)
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&out.stdout);
    eprintln!("{report}");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(report.contains("Recognised 3 of 3 parts."), "{report}");

    // 20 iterations of the imported case, through `run-script --headless`.
    let case = projects.join("motorBike.case");
    let control_path = case.join("system/controlDict");
    let control = std::fs::read_to_string(&control_path).unwrap();
    let control = control.replace("endTime         500;", "endTime         20;");
    let control = control.replace("writeInterval   100;", "writeInterval   20;");
    std::fs::write(&control_path, control).unwrap();
    std::fs::write(
        projects.join("sweep.toml"),
        "project = \"motorBike.orion.json\"\nbase_case = \"motorBike.case\"\n\
         concurrency = 1\ncores_per_case = 4\n\n[[combinations]]\n",
    )
    .unwrap();
    let state = root.join("app-state.json");
    std::fs::write(&state, "{}").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_orion"))
        .current_dir(&projects)
        .args(["run-script", "sweep.toml", "--headless", "--openfoam"])
        .arg("Ubuntu:v2406")
        .arg("--app-state")
        .arg(&state)
        .env("PATH", wsl_shim(&root.join("shim")))
        .env("OMPI_ALLOW_RUN_AS_ROOT", "1")
        .env("OMPI_ALLOW_RUN_AS_ROOT_CONFIRM", "1")
        .env("OMPI_MCA_rmaps_base_oversubscribe", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    eprintln!("{stderr}");
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    let log = std::fs::read_to_string(projects.join("sweep-variants/case-0001/run.log")).unwrap();
    assert!(log.contains("Time = 20"), "{}", tail(&log));
    assert!(log.contains("End"), "{}", tail(&log));
    eprintln!("{}", tail(&log));
    let _ = std::fs::remove_dir_all(&root);
}
