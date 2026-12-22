//! ADV-25 rotation on the real solver: ORION writes a 3D sphere spinning down in still air
//! (`falling-sphere --spin`), OpenFOAM v2406 runs `blockMesh` and `pimpleFoam` with
//! `sixDoFRigidBodyMotion` turning the mesh, and the decay time of the spin fitted from the motion
//! file must match Stokes's `I / (8 pi mu a^3)` within 3 percent.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell (about 25 minutes on one core), then
//! `cargo test -p meshing --test real_adv_25_spin -- --ignored --nocapture`.

use meshing::spinning_sphere::{spin_report, write_spin, SpinSpec};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str) {
    let out = Command::new(program)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    assert!(
        out.status.success(),
        "{program} failed:\n{}",
        String::from_utf8_lossy(&out.stdout)
            .chars()
            .rev()
            .take(3000)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<String>()
    );
}

#[test]
#[ignore = "needs OpenFOAM v2406; about 25 minutes"]
fn real_adv_25_spin_decay_time_matches_stokes() {
    let spec = SpinSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv25spin-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_spin(&dir, &spec).expect("case");
    run(&dir, "blockMesh");
    run(&dir, "pimpleFoam");
    let r = spin_report(&dir, &spec).expect("report");
    println!(
        "ADV-25 spin decay time {:.4e} s against Stokes {:.4e} s: {:+.2} %; spin fell to {:.4} (Stokes {:.4}); centre drift {:.2e} m/s; {} samples",
        r.fitted_tau_s,
        r.stokes_tau_s,
        r.error_percent(),
        r.decay_ratio,
        r.stokes_decay_ratio,
        r.max_drift_m_s,
        r.samples
    );
    assert!(
        r.error_percent().abs() < 3.0,
        "decay time {:+.2} percent from Stokes's",
        r.error_percent()
    );
    assert!(r.max_drift_m_s < 1e-6, "the centre moved");
    std::fs::remove_dir_all(&dir).ok();
}
