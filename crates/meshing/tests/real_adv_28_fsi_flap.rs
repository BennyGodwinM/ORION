//! ADV-28 on real solvers: the flexible flap written by `fsi_flap::write_flap_case`, run as a
//! two-way coupled fluid-structure interaction through preCICE: OpenFOAM v2406 `pimpleFoam` on a
//! moving mesh (the OpenFOAM-preCICE adapter) and CalculiX (`ccx_preCICE`, the CalculiX-preCICE
//! adapter), 5 s. ADV-28.1: the flap tip's first swing must agree with the published reference
//! (preCICE tutorials v202404.0, OpenFOAM with deal.II: 0.19912 m at 0.75 s) within 5 percent
//! (limit fixed before the first run).
//!
//! Opt-in: OpenFOAM v2406 sourced, preCICE 3, the OpenFOAM adapter
//! (`libpreciceAdapterFunctionObject.so` on OpenFOAM's library path) and `ccx_preCICE` on PATH,
//! then `cargo test -p meshing --test real_adv_28_fsi_flap -- --ignored --nocapture` (about
//! 2 minutes).

use meshing::fsi_flap::{flap_report, write_flap_case, FlapSpec};
use std::process::{Command, Stdio};

#[test]
#[ignore = "needs OpenFOAM v2406, preCICE and its OpenFOAM and CalculiX adapters; about 2 minutes"]
fn real_adv_28_flexible_flap_tip_swing_matches_the_reference() {
    let dir = std::env::temp_dir().join(format!("orion-adv28-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_flap_case(&dir, &FlapSpec::default()).expect("case");
    let fluid = dir.join("fluid");
    let solid = dir.join("solid");
    let mesh = Command::new("blockMesh")
        .current_dir(&fluid)
        .output()
        .expect("blockMesh (source OpenFOAM v2406 first)");
    assert!(mesh.status.success(), "blockMesh failed");
    let log = |name: &str, d: &std::path::Path| std::fs::File::create(d.join(name)).unwrap();
    let mut f = Command::new("pimpleFoam")
        .current_dir(&fluid)
        .stdout(Stdio::from(log("log.pimpleFoam", &fluid)))
        .stderr(Stdio::from(log("err.pimpleFoam", &fluid)))
        .spawn()
        .expect("pimpleFoam");
    let mut s = Command::new("ccx_preCICE")
        .args(["-i", "flap", "-precice-participant", "Solid"])
        .current_dir(&solid)
        .stdout(Stdio::from(log("log.ccx", &solid)))
        .stderr(Stdio::from(log("err.ccx", &solid)))
        .spawn()
        .expect("ccx_preCICE (build the CalculiX-preCICE adapter and put it on PATH)");
    let (fs, ss) = (f.wait().unwrap(), s.wait().unwrap());
    assert!(
        fs.success() && ss.success(),
        "a participant failed: fluid {fs}, solid {ss} (logs in {})",
        dir.display()
    );
    let r = flap_report(&dir).expect("report");
    println!(
        "ADV-28: flap tip first swing {:.5} m at {:.2} s against 0.19912 m at 0.75 s: {:+.2} percent ({} windows to {} s)",
        r.peak_m,
        r.peak_time_s,
        r.error_percent(),
        r.windows,
        r.end_time_s
    );
    assert!(
        r.passes(),
        "tip swing error {:+.2} percent",
        r.error_percent()
    );
    std::fs::remove_dir_all(&dir).ok();
}
