//! ADV-25 on the real solver: ORION writes a sphere falling in still air (an axisymmetric wedge,
//! `pimpleFoam` with `sixDoFRigidBodyMotion`), OpenFOAM v2406 runs `blockMesh` and `pimpleFoam`,
//! and the terminal velocity the sphere reaches must be within 3 percent of the drag balance.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_25_falling_sphere -- --ignored --nocapture`.

use meshing::falling_sphere::{case_report, write_sphere, SphereSpec};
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
fn real_adv_25_falling_sphere_reaches_the_drag_balance_speed() {
    let spec = SphereSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv25-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_sphere(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "pimpleFoam", &[]);
    let r = case_report(&dir, &spec).expect("report");
    println!(
        "ADV-25 terminal {:.5} m/s; Schiller-Naumann {:.5} ({:+.2} %), Oseen {:.5} ({:+.2} %); Re {:.3}; residual acceleration {:.4} of g; fell {:.1} diameters; {} samples",
        r.terminal_m_s,
        r.schiller_naumann_m_s,
        r.error_percent(),
        r.oseen_m_s,
        r.oseen_error_percent(),
        r.reynolds,
        r.residual_acceleration,
        r.fallen_diameters,
        r.samples
    );
    assert!(
        r.error_percent().abs() < 3.0,
        "error {} percent",
        r.error_percent()
    );
    if std::env::var("ORION_KEEP_CASE").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    } else {
        println!("case kept in {}", dir.display());
    }
}
