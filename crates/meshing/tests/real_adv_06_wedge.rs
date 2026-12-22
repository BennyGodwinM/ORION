//! ADV-06 on the real solver: ORION writes a Mach 3, 15 degree wedge (`wedge_shock::write_wedge`),
//! OpenFOAM v2406 runs `blockMesh` and the inviscid `rhoCentralFoam`, and the shock detector must
//! find the oblique shock angle within 1 degree of theory (ADV-06.1). The pressure ratio is
//! checked within 3 percent.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_06_wedge -- --ignored --nocapture` (about 5 minutes).

use meshing::wedge_shock::{case_report, write_wedge, WedgeSpec};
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
fn real_adv_06_mach_3_wedge_shock_angle_matches_oblique_shock_theory() {
    let spec = WedgeSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv06-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_wedge(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "rhoCentralFoam", &[]);
    run(
        &dir,
        "postProcess",
        &["-func", "writeCellCentres", "-latestTime"],
    );
    let time = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.parse::<f64>().ok().map(|t| (t, n))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, n)| n)
        .expect("a solved time folder");
    let r = case_report(&dir, &time, &spec).expect("shock");
    let (beta, ratio) = spec.theory().unwrap();
    println!(
        "ADV-06 shock angle {:.3} degrees (theory {beta:.3}), pressure ratio {:.4} (theory {ratio:.4}), {} points",
        r.angle_deg,
        r.pressure_ratio,
        r.points.len()
    );
    assert!((r.angle_deg - beta).abs() < 1.0, "angle {}", r.angle_deg);
    assert!(
        (r.pressure_ratio / ratio - 1.0).abs() < 0.03,
        "ratio {}",
        r.pressure_ratio
    );
    std::fs::remove_dir_all(&dir).ok();
}
