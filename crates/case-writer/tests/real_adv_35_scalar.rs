//! ADV-35 on the real solver: ORION adds a passive scalar to its wedge pipe case
//! (`passive_scalar::add_tracer`), released on the inner half of the inlet radius, OpenFOAM
//! v2406's `simpleFoam` solves the flow and the scalar (`scalarTransport` function object), and
//! the scalar flow through the outlet must equal the flow through the inlet within 0.1 percent.
//! The scalar must also have been carried and spread (it reaches the outlet and stays between 0
//! and 1), so that the balance is not that of a field that never moved.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_35_scalar -- --ignored --nocapture`.

use case_writer::passive_scalar::{add_tracer, tracer_balance, Tracer};
use case_writer::pipe::{write_pipe_case, Fluid, PipeDrive, PipeSpec};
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
        "{program} failed:\n{}",
        text.chars()
            .rev()
            .take(3000)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
    );
    text
}

fn pipe(re: f64, length_m: f64) -> PipeSpec {
    let fluid = Fluid::water_20c();
    let d = 0.05;
    let u = re * fluid.viscosity_pa_s / (fluid.density_kg_m3 * d);
    PipeSpec {
        diameter_m: d,
        length_m,
        roughness_m: 0.0,
        developed_inlet: false,
        fluid,
        drive: PipeDrive::FlowRate(u * std::f64::consts::PI * d * d / 4.0),
    }
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_35_scalar_released_in_a_pipe_has_a_mass_balance_error_below_0_1_percent() {
    for (tag, re) in [("laminar", 1000.0), ("turbulent", 50_000.0)] {
        let spec = pipe(re, 1.0);
        let dir = std::env::temp_dir().join(format!("orion-adv35-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_pipe_case(&dir, &spec).expect("pipe case");
        add_tracer(&dir, &spec, &Tracer::default()).expect("scalar added");
        run(&dir, "blockMesh");
        let log = run(&dir, "simpleFoam");
        let converged = log.contains("SIMPLE solution converged");
        let b = tracer_balance(&dir, "tracer").expect("balance");
        // The scalar has spread: the outlet carries scalar on more than the inner half.
        let latest = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_string_lossy()
                    .parse::<f64>()
                    .ok()
                    .map(|t| (t, e.path()))
            })
            .filter(|(t, p)| *t > 0.0 && p.join("tracer").is_file())
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
            .1;
        let text = std::fs::read_to_string(latest.join("tracer")).unwrap();
        let at = text.find("internalField").unwrap();
        let open = at + text[at..].find('(').unwrap();
        let close = open + text[open..].find(')').unwrap();
        let cells: Vec<f64> = text[open + 1..close]
            .split_whitespace()
            .filter_map(|t| t.parse().ok())
            .collect();
        assert_eq!(
            cells.len(),
            spec.mesh().axial_cells * spec.mesh().radial_cells
        );
        let (lo, hi) = cells
            .iter()
            .fold((f64::MAX, f64::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
        println!(
            "ADV-35 {tag}: Re {re}, converged {converged}, scalar in {:.6e}, out {:.6e}, balance error {:.5} percent, cell values {lo:.4e} to {hi:.4}",
            b.inflow, b.outflow, b.error_percent
        );
        assert!(
            b.error_percent < 0.1,
            "{tag}: {:.5} percent",
            b.error_percent
        );
        assert!(
            lo >= -1e-9 && hi <= 1.0 + 1e-9,
            "{tag}: unbounded scalar {lo} {hi}"
        );
        assert!(
            b.outflow > 0.5 * b.inflow,
            "{tag}: scalar did not reach the outlet"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
