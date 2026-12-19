//! ADV-30 on the real solver: ORION writes a 1D channel with a Darcy-Forchheimer porous zone
//! (`porous::write_porous_channel`), OpenFOAM v2406 runs `blockMesh` and `simpleFoam`, and the
//! pressure drop between probes before and after the zone must be within 5 percent of the
//! analytic `(mu d + rho |U| f / 2) U L`, for
//! (a) a porous medium with both Darcy and Forchheimer terms, and
//! (b) a screen (a thin zone with only the Forchheimer term, loss coefficient K).
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_30_porous -- --ignored --nocapture`.

use case_writer::porous::{measured_drop_pa, write_porous_channel, PorousChannelSpec, PorousZone};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str) -> String {
    let out = Command::new(program)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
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
    text
}

fn check(tag: &str, spec: &PorousChannelSpec) -> f64 {
    let dir = std::env::temp_dir().join(format!("orion-adv30-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_porous_channel(&dir, spec).expect("case");
    run(&dir, "blockMesh");
    let log = run(&dir, "simpleFoam");
    assert!(
        log.contains("porosity"),
        "the porosity source was not selected"
    );
    let measured = measured_drop_pa(&dir, spec).expect("probes");
    let expected = spec.expected_drop_pa();
    let err = (measured - expected) / expected * 100.0;
    println!("ADV-30 {tag}: measured {measured:.4} Pa, Darcy-Forchheimer {expected:.4} Pa, {err:+.3} percent");
    std::fs::remove_dir_all(&dir).ok();
    err
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_30_porous_zone_and_screen_match_darcy_forchheimer() {
    let zone = check("zone", &PorousChannelSpec::default());
    assert!(zone.abs() < 5.0, "ADV-30: porous zone {zone:.3} percent");
    let screen = check(
        "screen",
        &PorousChannelSpec {
            zone_start_m: 0.5,
            zone_length_m: 0.015,
            velocity_m_s: 3.0,
            zone: PorousZone::screen("screen", 2.0, 0.015),
            ..PorousChannelSpec::default()
        },
    );
    assert!(screen.abs() < 5.0, "ADV-30: screen {screen:.3} percent");
}
