//! ADV-19 on the real solver: ORION writes an actuator-disk case (`actuationDiskSource`, Ct 0.75)
//! in an axisymmetric wedge, OpenFOAM v2406 runs `blockMesh` and `simpleFoam`, and the thrust the
//! solution delivers (a momentum balance over the slab around the disk) must equal the set value
//! within 2 percent. The mean velocity through the disk is checked against momentum theory.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_19_actuator_disk -- --ignored --nocapture`.

use meshing::actuator_disk::{case_report, write_disk, DiskSpec};
use meshing::case_io::latest_time;
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str, args: &[&str]) {
    let out = Command::new(program)
        .args(args)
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
    assert!(
        out.status.success(),
        "{program} failed:\n{tail}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[ignore = "needs OpenFOAM v2406; a few minutes"]
fn real_adv_19_actuator_disk_thrust_equals_the_set_value() {
    let spec = DiskSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv19-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_disk(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "simpleFoam", &[]);
    for f in ["writeCellCentres", "writeCellVolumes"] {
        run(&dir, "postProcess", &["-func", f, "-latestTime"]);
    }
    let time = latest_time(&dir).expect("a solved time folder");
    let r = case_report(&dir, &time, &spec).expect("report");
    println!(
        "ADV-19 set thrust {:.2}; momentum balance by plane distance (radii): {:?}; thrust error {:+.2} %; disk velocity / theory {:.4}",
        r.set_thrust,
        r.thrust_by_plane,
        r.thrust_error_percent(),
        r.disk_velocity_ratio
    );
    assert!(
        r.thrust_error_percent().abs() < 2.0,
        "thrust error {} percent",
        r.thrust_error_percent()
    );
    assert!(
        (r.disk_velocity_ratio - 1.0).abs() < 0.05,
        "disk velocity ratio {}",
        r.disk_velocity_ratio
    );
    std::fs::remove_dir_all(&dir).ok();
}
