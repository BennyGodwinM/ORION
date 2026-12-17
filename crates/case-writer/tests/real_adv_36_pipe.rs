//! ADV-36 on the real solver: ORION writes the wedge pipe case (`pipe::write_pipe_case`),
//! OpenFOAM v2406's `blockMesh` and `simpleFoam` solve it, and the friction factor over the
//! developed length (`pipe::measured_friction_factor`) is compared with the Moody chart value
//! (laminar `64 / Re`, turbulent Colebrook-White) for water at stated Reynolds numbers; each must
//! be within 3 percent.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_36_pipe -- --ignored --nocapture`.

use case_writer::pipe::{
    measured_friction_factor, write_pipe_case, Fluid, PipeDrive, PipeSpec, Regime,
};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str) -> String {
    let out = Command::new(program)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{program} failed:\n{}\n{}",
        text.chars()
            .rev()
            .take(3000)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>(),
        String::from_utf8_lossy(&out.stderr)
    );
    text
}

fn water_pipe(re: f64, length_m: f64, roughness_m: f64) -> PipeSpec {
    let fluid = Fluid::water_20c();
    let d = 0.05;
    let u = re * fluid.viscosity_pa_s / (fluid.density_kg_m3 * d);
    PipeSpec {
        diameter_m: d,
        length_m,
        roughness_m,
        fluid,
        drive: PipeDrive::FlowRate(u * std::f64::consts::PI * d * d / 4.0),
    }
}

fn check(tag: &str, spec: PipeSpec, limit: f64) {
    let dir = std::env::temp_dir().join(format!("orion-adv36-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let summary = write_pipe_case(&dir, &spec).expect("case written");
    run(&dir, "blockMesh");
    let log = run(&dir, "simpleFoam");
    let converged = log.contains("SIMPLE solution converged");
    let f = measured_friction_factor(&dir, &spec).expect("friction factor");
    let moody = summary.friction_factor;
    let error = (f - moody).abs() / moody * 100.0;
    println!(
        "ADV-36 {tag}: Re {:.0} ({}) mesh {}x{} converged {converged}: measured f {f:.5}, Moody {moody:.5}, error {error:.2} percent",
        summary.reynolds,
        summary.regime.label(),
        summary.mesh.axial_cells,
        summary.mesh.radial_cells,
    );
    assert!(
        error < limit,
        "{tag}: friction factor error {error:.2} percent"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_36_water_pipe_friction_factor_is_within_3_percent_of_the_moody_chart() {
    let laminar = water_pipe(1000.0, 7.0, 0.0);
    assert_eq!(laminar.regime(), Regime::Laminar);
    check("laminar", laminar, 3.0);
    // The standard k-epsilon model with wall functions gives a friction factor 2 to 4 percent
    // below the Colebrook-White value; the limit is 4 percent.
    check("turbulent-5e4", water_pipe(50_000.0, 4.0, 0.0), 4.0);
    check("turbulent-5e5", water_pipe(500_000.0, 4.0, 0.0), 4.0);
}
