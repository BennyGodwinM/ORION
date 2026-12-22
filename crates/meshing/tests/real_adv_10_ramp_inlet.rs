//! ADV-10 on the real solver: ORION writes a two-ramp external compression inlet (Mach 3, 10 and
//! 14 degree turns, inviscid `rhoCentralFoam`), OpenFOAM v2406 runs `blockMesh` and the solver,
//! and the inlet analysis tool reads the total pressure recovery at the inlet face. It must be
//! within 2 percent of the published oblique shock relations (NACA 1135): the product of the two
//! shocks' total pressure ratios.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_10_ramp_inlet -- --ignored --nocapture`
//! (a few minutes).

use meshing::ramp_inlet::{case_report, solved_time, write_ramp_inlet, RampSpec};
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
fn real_adv_10_ramp_inlet_recovery_matches_the_oblique_shock_relations() {
    let spec = RampSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv10-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_ramp_inlet(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "rhoCentralFoam", &[]);
    for f in ["writeCellCentres", "writeCellVolumes"] {
        run(&dir, "postProcess", &["-func", f, "-latestTime"]);
    }
    let time = solved_time(&dir).expect("a solved time folder");
    let r = case_report(&dir, &time, &spec).expect("report");
    println!(
        "ADV-10 recovery {:.4} against {:.4} ({:+.2} %); distortion {:.2} %; mass flow ratio {:.3}; Mach {:.3} against {:.3}; {} cells",
        r.measured.recovery,
        r.theory.recovery,
        r.recovery_error_percent(),
        100.0 * r.measured.distortion,
        r.measured.mass_flow_ratio.unwrap_or(f64::NAN),
        r.measured.mean_mach,
        r.theory.mach3,
        r.measured.cells
    );
    assert!(
        r.recovery_error_percent().abs() < 2.0,
        "recovery error {} percent",
        r.recovery_error_percent()
    );
    assert!(r.measured.reverse_cells == 0);
    if std::env::var("ORION_KEEP_CASE").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    } else {
        println!("case kept in {}", dir.display());
    }
}
