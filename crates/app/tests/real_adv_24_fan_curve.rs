//! ADV-24 on the real solver: the pressure rise of a rotor in a duct against the volume flow.
//!
//! ORION writes a duct with one pitched 2-blade rotor (`multi_rotor` with `duct_iterations`), five
//! flow rates (inlet speed 0 to 6 m/s) are meshed (`blockMesh`, `snappyHexMesh`, `topoSet`) and
//! solved steady with `simpleFoam` and a rotating zone, and `fan_curve` reads each operating
//! point and plots the curve.
//!
//! - ADV-24.1: the volume flow read from the solved case is the flow set at the inlet (1 percent).
//! - ADV-24.2: the pressure rise falls as the flow rises, as a fan's curve does, and the curve
//!   files hold every point.
//! - The comparison against the published curve of the benchmark fan FAN-01 runs on these points.
//!   This duct rotor is not that fan, so the deviation is large and is only printed: the check
//!   against the published curve (within 5 percent) needs the real fan's geometry.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p app --test real_adv_24_fan_curve -- --ignored --nocapture` (6 to 10 minutes).

use meshing::multi_rotor::{write_multi_rotor, MultiRotorSpec};
use run_control::fan_curve::{compare, curve_csv, curve_svg, parse_reference, point, FAN_01_CSV};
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
#[ignore = "needs OpenFOAM v2406; 6 to 10 minutes"]
fn real_adv_24_pressure_rise_falls_with_flow_and_the_curve_is_written() {
    let root = std::env::temp_dir().join(format!("orion-adv24-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let mut points = Vec::new();
    for speed in [0.0, 1.5, 3.0, 4.5, 6.0] {
        let mut spec = MultiRotorSpec::default();
        spec.rotors.truncate(1);
        spec.rotors[0].rpm = 1500.0;
        spec.rotors[0].centre_m = [0.0; 3];
        spec.inflow_m_s = speed;
        spec.duct_iterations = Some(400);
        let dir = root.join(format!("flow-{speed}"));
        write_multi_rotor(&dir, &spec).expect("case");
        run(&dir, "blockMesh", &[]);
        run(&dir, "snappyHexMesh", &["-overwrite"]);
        run(&dir, "topoSet", &[]);
        run(&dir, "simpleFoam", &[]);
        let p = point(&dir, &format!("flow-{speed}"), "inlet", "outlet", 1.2, true).expect("point");
        let set_flow = speed * spec.duct_area_m2();
        println!(
            "inlet {speed} m/s: flow {:.4} m3/s (set {set_flow:.4}), total rise {:.3} Pa, total-to-static {:.3} Pa",
            p.flow_m3_s, p.total_rise_pa, p.total_to_static_rise_pa
        );
        // ADV-24.1: the flow read back is the flow set.
        assert!(
            (p.flow_m3_s - set_flow).abs() <= 0.01 * set_flow.max(1e-3),
            "flow {} against {set_flow}",
            p.flow_m3_s
        );
        points.push(p);
    }
    // ADV-24.2: the rise falls with flow, from a positive shut-off value.
    assert!(points[0].total_rise_pa > 0.0);
    for w in points.windows(2) {
        assert!(
            w[1].total_rise_pa < w[0].total_rise_pa,
            "rise {} at {} m3/s is not below {} at {}",
            w[1].total_rise_pa,
            w[1].flow_m3_s,
            w[0].total_rise_pa,
            w[0].flow_m3_s
        );
    }
    let reference = parse_reference(FAN_01_CSV).unwrap();
    let csv = curve_csv(&points);
    let svg = curve_svg(&points, Some(&reference));
    assert_eq!(csv.lines().count(), 6);
    assert_eq!(svg.matches("<circle").count(), 5);
    std::fs::write(root.join("fan-curve.svg"), &svg).unwrap();
    if let Ok(c) = compare(&points, &reference) {
        println!(
            "against FAN-01 (a different fan): largest deviation {:.0} percent over {} points",
            c.max_abs_percent,
            c.rows.len()
        );
    }
    println!("curve plot: {}", root.join("fan-curve.svg").display());
}
