//! ADV-19 (the actuator LINE half) on the real solver: ORION writes a lifting line of body force
//! with an elliptic lift distribution in a uniform stream, OpenFOAM v2406 runs `blockMesh`,
//! `topoSet` and `simpleFoam`, and the downwash at the line (the mean of the downwash 0.55 m
//! ahead of and behind it, over the middle of the span) must be within 5 percent of Prandtl's
//! `2 L / (pi rho U s^2)`. The downwash is uniform across the span within 5 percent.
//!
//! The check at 0.55 m is not the only one that could be made: the value falls with distance
//! (about -8 percent at 0.75 m, -12 percent at 0.95 m as the wake begins to roll up), so the
//! sampling distance is part of the definition. See `docs/actuator-line.md`.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_19_actuator_line -- --ignored --nocapture`
//! (about 5 minutes).

use meshing::actuator_line::{case_report, solved_time, write_line, LineSpec};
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
#[ignore = "needs OpenFOAM v2406; about 5 minutes"]
fn real_adv_19_actuator_line_downwash_matches_prandtl() {
    let spec = LineSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv19l-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_line(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "topoSet", &[]);
    run(&dir, "simpleFoam", &[]);
    run(
        &dir,
        "postProcess",
        &["-func", "writeCellCentres", "-latestTime"],
    );
    let time = solved_time(&dir).expect("a solved time folder");
    let r = case_report(&dir, &time, &spec).expect("report");
    println!(
        "ADV-19 line: downwash at the line {:.4} m/s against Prandtl {:.4} ({:+.2} %), spread {:.1} %, {} stations; other distances {:?}",
        r.line_downwash,
        r.theory_downwash,
        r.error_percent(),
        100.0 * r.spread,
        r.stations,
        r.by_distance
    );
    assert!(
        r.error_percent().abs() < 5.0,
        "{} percent",
        r.error_percent()
    );
    assert!(r.spread < 0.05, "spread {}", r.spread);
    if std::env::var("ORION_KEEP_CASE").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    } else {
        println!("case kept in {}", dir.display());
    }
}
