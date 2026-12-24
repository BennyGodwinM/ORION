//! ADV-31 on the real solver: the pulsating sphere (radius 0.1 m, ka 1, surface velocity
//! 0.1 m/s, air at 1e5 Pa and 300 K) written by `pulsating_sphere::write_pulsating_sphere`,
//! solved by OpenFOAM v2406 (`blockMesh`, inviscid `rhoPimpleFoam`, 8 periods), and its sphere
//! surface data carried to an observer 100 radii out by ORION's Ffowcs Williams-Hawkings integral
//! (`post_processing::fwh`). ADV-31.1: the far-field pressure amplitude must be within 5 percent
//! of the analytic result (limit fixed before the first run).
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_31_pulsating_sphere -- --ignored --nocapture` (about
//! 3 minutes).

use meshing::pulsating_sphere::{sphere_report, write_pulsating_sphere, PulsatingSpec};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str) {
    let out = Command::new(program)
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
#[ignore = "needs OpenFOAM v2406; about 3 minutes"]
fn real_adv_31_pulsating_sphere_far_field_matches_the_analytic_wave() {
    let spec = PulsatingSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv31-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_pulsating_sphere(&dir, &spec).expect("case");
    run(&dir, "blockMesh");
    run(&dir, "rhoPimpleFoam");
    let r = sphere_report(&dir, &spec).expect("report");
    println!(
        "ADV-31: far-field amplitude {:.5} Pa at {} m (FW-H), analytic {:.5} Pa: {:+.2} percent; phase {:+.4} rad; surface pressure {:+.2} percent; {} samples",
        r.fwh_amplitude_pa,
        r.observer_m,
        r.analytic_amplitude_pa,
        r.error_percent(),
        r.phase_error_rad,
        r.surface_error_percent,
        r.samples
    );
    assert!(
        r.passes(),
        "far-field error {:+.2} percent",
        r.error_percent()
    );
    std::fs::remove_dir_all(&dir).ok();
}
