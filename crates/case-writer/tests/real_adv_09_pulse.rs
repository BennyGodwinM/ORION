//! ADV-09 on the real solver: ORION writes a 1D acoustic pulse case
//! (`acoustic_pulse::write_pulse_case`), OpenFOAM v2406 runs `blockMesh` and `rhoCentralFoam`,
//! and a probe near the outlet must see
//! (a) with the non-reflecting outlet (`waveTransmissive`), a reflected amplitude below 5 percent
//!     of the outgoing pulse (the ADV-09 pass criterion), and
//! (b) with a fixed-pressure outlet, a large reflection (so the check can tell the two apart).
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_09_pulse -- --ignored --nocapture`.

use case_writer::acoustic_pulse::{
    reflection_report, write_pulse_case, PulseSpec, ReflectionReport,
};
use case_writer::compressible_bc::OutletKind;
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

fn solve(tag: &str, spec: &PulseSpec) -> ReflectionReport {
    let dir = std::env::temp_dir().join(format!("orion-adv09-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_pulse_case(&dir, spec).expect("pulse case");
    let started = std::time::Instant::now();
    run(&dir, "blockMesh");
    run(&dir, "rhoCentralFoam");
    let r = reflection_report(&dir, spec).expect("report");
    println!(
        "ADV-09 {tag} ({}): incident {:.2} Pa at {:.3e} s, reflected {:.3} Pa = {:.2} percent ({:.0} s)",
        spec.outlet.label(),
        r.incident_pa,
        r.incident_time_s,
        r.reflected_pa,
        r.reflection_percent,
        started.elapsed().as_secs_f64()
    );
    if std::env::var("ORION_KEEP").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    }
    r
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_09_pulse_leaves_through_the_non_reflecting_outlet() {
    let spec = PulseSpec::default();
    let nr = solve("nonreflecting", &spec);
    // The pulse arrives intact at the probe (little numerical loss on the way).
    assert!(nr.incident_pa > 90.0, "{nr:?}");
    assert!(
        nr.reflection_percent < 5.0,
        "ADV-09: reflected {:.2} percent",
        nr.reflection_percent
    );

    let fixed = solve(
        "fixedpressure",
        &PulseSpec {
            outlet: OutletKind::FixedPressure {
                pressure_pa: spec.pressure_pa,
            },
            ..spec
        },
    );
    assert!(
        fixed.reflection_percent > 50.0,
        "fixed-pressure outlet {fixed:?}"
    );
}
