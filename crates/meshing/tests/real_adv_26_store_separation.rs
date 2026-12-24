//! ADV-26 on real OpenFOAM v2406: the Eglin wing, pylon and finned store written by
//! `store_separation::write_store_case`, meshed (`blockMesh`, `snappyHexMesh`, `createPatch`),
//! settled with the store held (`rhoPimpleFoam`, local time stepping, first-order then
//! second-order schemes), then released on a moving
//! mesh (`rhoPimpleFoam`, `sixDoFRigidBodyDisplacement`) from the end of the ejector stroke to
//! 0.33 s. ADV-26.1: the store path (its centre of gravity) must agree with the published captive
//! trajectory within 10 percent of the published travel at every published time (limit fixed
//! before the first run).
//!
//! Opt-in: OpenFOAM v2406 sourced and `mpirun` on PATH, then `cargo test -p meshing --test
//! real_adv_26_store_separation -- --ignored --nocapture`. Set `ORION_ADV26_COARSEN=1` for the
//! 80 000-cell trial mesh (about 30 minutes on 4 cores); the default mesh (350 000 cells) takes a
//! few hours on 4 cores.

use meshing::store_separation::{
    start_release, store_report, write_store_case, ReleaseStep, StoreSpec,
};
use std::path::Path;
use std::process::{Command, Stdio};

fn run(dir: &Path, log: &str, program: &str, args: &[&str]) {
    let out = std::fs::File::create(dir.join(log)).unwrap();
    let status = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdout(Stdio::from(out.try_clone().unwrap()))
        .stderr(Stdio::from(out))
        .status()
        .unwrap_or_else(|e| panic!("{program} did not start ({e}); source OpenFOAM v2406 first"));
    assert!(
        status.success(),
        "{program} failed: see {log} in {}",
        dir.display()
    );
}

fn parallel(dir: &Path, log: &str) {
    run(dir, "log.decomposePar", "decomposePar", &["-force"]);
    run(
        dir,
        log,
        "mpirun",
        &[
            "--allow-run-as-root",
            "--oversubscribe",
            "-np",
            "4",
            "rhoPimpleFoam",
            "-parallel",
        ],
    );
}

#[test]
#[ignore = "needs OpenFOAM v2406 and MPI; 30 minutes (trial mesh) to a few hours"]
fn real_adv_26_store_path_matches_the_published_trajectory() {
    let dir = std::env::temp_dir().join(format!("orion-adv26-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut spec = StoreSpec::default();
    let coarsen: u32 = std::env::var("ORION_ADV26_COARSEN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    spec.wing_level -= coarsen;
    spec.store_level -= coarsen;
    spec.fin_level -= coarsen;
    spec.path_level -= coarsen;
    write_store_case(&dir, &spec).expect("case");
    run(&dir, "log.blockMesh", "blockMesh", &[]);
    run(&dir, "log.snappyHexMesh", "snappyHexMesh", &["-overwrite"]);
    run(&dir, "log.createPatch", "createPatch", &["-overwrite"]);
    parallel(&dir, "log.settle");
    run(
        &dir,
        "log.reconstructPar",
        "reconstructPar",
        &["-latestTime"],
    );
    assert_eq!(
        start_release(&dir).expect("second-order settling"),
        ReleaseStep::SecondOrderSettle
    );
    parallel(&dir, "log.settle2");
    run(
        &dir,
        "log.reconstructPar2",
        "reconstructPar",
        &["-latestTime"],
    );
    assert!(matches!(
        start_release(&dir).expect("release"),
        ReleaseStep::Released(_)
    ));
    parallel(&dir, "log.release");
    let r = store_report(&dir).expect("report");
    for p in &r.points {
        println!(
            "{:.2} s: computed X {:+.2} Y {:+.2} Z {:+.2} ft, yaw {:+.2} pitch {:+.2} roll {:+.2}; published {:+.2} {:+.2} {:+.2}, {:+.2} {:+.2} {:+.2}; miss {:.3} ft",
            p.time_s,
            p.computed[0],
            p.computed[1],
            p.computed[2],
            p.computed[3],
            p.computed[4],
            p.computed[5],
            p.published[0],
            p.published[1],
            p.published[2],
            p.published[3],
            p.published[4],
            p.published[5],
            p.miss_ft
        );
    }
    println!(
        "ADV-26: largest path miss {:.2} percent of {:.2} ft travel (gravity alone {:.1} percent)",
        r.path_error_percent, r.travel_ft, r.gravity_only_error_percent
    );
    assert!(r.points.len() >= 27, "the run stopped early");
    assert!(r.passes(), "path error {:.2} percent", r.path_error_percent);
    std::fs::remove_dir_all(&dir).ok();
}
