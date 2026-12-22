//! ADV-11 on the real solver: ORION writes a converging-diverging nozzle for three nozzle
//! pressure ratios (perfectly expanded at 10.65, overexpanded at 6, underexpanded at 20), OpenFOAM
//! v2406 runs `blockMesh` and the inviscid `rhoCentralFoam`, and the exit-plane thrust must be
//! within 3 percent of the isentropic calculation (ADV-11.1).
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_11_nozzle -- --ignored --nocapture` (about 3 minutes).

use meshing::nozzle_thrust::{exit_result, write_nozzle, NozzleSpec};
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
fn real_adv_11_nozzle_thrust_matches_the_isentropic_calculation_within_3_percent() {
    let design = NozzleSpec::default();
    for npr in [design.pressure_ratio, 6.0, 20.0] {
        let spec = NozzleSpec {
            pressure_ratio: npr,
            ..design.clone()
        };
        let dir = std::env::temp_dir().join(format!("orion-adv11-{npr}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_nozzle(&dir, &spec).expect("case");
        run(&dir, "blockMesh");
        run(&dir, "rhoCentralFoam");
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
        let r = exit_result(&dir, &time, &spec).expect("exit plane");
        let iso = spec.isentropic();
        let err = (r.thrust_n_m / iso.thrust_n_m - 1.0) * 100.0;
        println!(
            "ADV-11 NPR {npr:.2}: thrust {:.1} N/m vs isentropic {:.1} ({err:+.2} percent), mass flow {:.3} vs {:.3} kg/s/m, exit pressure {:.0} vs {:.0} Pa",
            r.thrust_n_m, iso.thrust_n_m, r.mass_flow_kg_s_m, iso.mass_flow_kg_s_m, r.exit_pressure_pa, iso.exit_pressure_pa
        );
        assert!(
            err.abs() < 3.0,
            "NPR {npr}: thrust {err:+.2} percent from isentropic"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
