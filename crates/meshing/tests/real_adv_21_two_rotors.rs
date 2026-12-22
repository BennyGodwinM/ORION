//! ADV-21 on the real solver: ORION writes a case with two rotors (`multi_rotor::write_multi_rotor`,
//! 1200 rpm and 1800 rpm the other way round, two pitched blades each) and OpenFOAM v2406 meshes
//! it (`blockMesh`, `snappyHexMesh`, `topoSet`) and marches it with `pimpleFoam` and a multiple
//! reference frame zone per rotor for one revolution of the slower rotor.
//!
//! - ADV-21.1: both rotors turn in their own zone, at their own rate: the slow one makes one
//!   revolution and the fast one one and a half.
//! - ADV-21.2: each rotor reports its own thrust, from its own blades only. At the same pitch the
//!   thrust of a rotor in still air goes as the square of its speed, so the thrust of the fast
//!   rotor is 2.25 times the slow one's within 10 percent.
//! - the rotor turning the other way has the opposite shaft moment (the fluid resists each
//!   rotor's turning: both rotors report a positive torque) and both push the air the same way.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_21_two_rotors -- --ignored --nocapture` (3 to 6 minutes).

use meshing::multi_rotor::{case_report, write_multi_rotor, MultiRotorSpec};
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
    assert!(out.status.success(), "{program} failed:\n{tail}");
}

#[test]
#[ignore = "needs OpenFOAM v2406; 3 to 6 minutes"]
fn real_adv_21_two_rotors_at_two_speeds_each_report_their_own_thrust() {
    let spec = MultiRotorSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv21-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_multi_rotor(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "snappyHexMesh", &["-overwrite"]);
    run(&dir, "topoSet", &[]);
    for rotor in &spec.rotors {
        let cells = meshing::rotor_zone::cell_zone_size(&dir, &rotor.zone_name()).expect("zone");
        assert!(cells > 1000, "rotor {} zone has {cells} cells", rotor.name);
    }
    run(&dir, "pimpleFoam", &[]);

    let rows = case_report(&dir, &spec).expect("report");
    assert_eq!(rows.len(), 2);
    for r in &rows {
        let p = &r.performance;
        println!(
            "rotor {} {:.0} rpm {:.2} rev: thrust {:.4} N torque {:.5} N m power {:.3} W CT {:.4e} CP {:.4e}",
            r.name, r.rpm, r.revolutions, p.thrust_n, p.torque_nm, p.power_w,
            p.thrust_coefficient, p.power_coefficient
        );
    }
    let (a, b) = (&rows[0], &rows[1]);
    // ADV-21.1: one revolution of the slower rotor, one and a half of the faster.
    assert!(
        (a.revolutions - 1.0).abs() < 0.02,
        "A made {}",
        a.revolutions
    );
    assert!(
        (b.revolutions - 1.5).abs() < 0.03,
        "B made {}",
        b.revolutions
    );
    // ADV-21.2: each thrust is its own, both push the air the same way, and thrust goes as
    // speed squared in still air.
    assert!(a.performance.thrust_n > 0.0 && b.performance.thrust_n > 0.0);
    let ratio = b.performance.thrust_n / a.performance.thrust_n;
    assert!(
        (ratio / 2.25 - 1.0).abs() < 0.10,
        "thrust ratio {ratio} against 2.25"
    );
    // The fluid resists both turns, although they turn opposite ways.
    assert!(a.performance.torque_nm > 0.0 && b.performance.torque_nm > 0.0);
    // The rotor's own thrust is the sum over its own blades: the two blades of A alone.
    let own: f64 = ["rotorA_blade1", "rotorA_blade2"]
        .iter()
        .map(|p| {
            -post_processing::forces_reader::read_patch_forces(&dir, p)
                .unwrap()
                .force
                .total()[0]
        })
        .sum();
    assert!((own - a.performance.thrust_n).abs() < 1e-9 * own.abs().max(1.0));
    std::fs::remove_dir_all(&dir).ok();
}
