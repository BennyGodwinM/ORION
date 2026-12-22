//! ADV-04 on the real solver: ORION writes a laminar Mach 6 flat plate with an isothermal wall
//! (`hypersonic_plate::write_hypersonic_plate`), OpenFOAM v2406 runs `blockMesh` and
//! `rhoCentralFoam` (the `wallHeatFlux` function object writes the wall heat flux), and the heat
//! flux along the plate must be within 15 percent of Eckert's reference-temperature method
//! (mean absolute error over the last 70 percent of the plate; the leading edge is dominated by
//! the viscous interaction, which Eckert's flat-plate result leaves out).
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_04_hypersonic_plate -- --ignored --nocapture`
//! (about 10 minutes on one core).

use case_writer::hypersonic_plate::{
    heat_flux_stations, mean_error_percent, write_hypersonic_plate, HypersonicPlateSpec,
};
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
#[ignore = "needs OpenFOAM v2406; about 10 minutes"]
fn real_adv_04_mach_6_plate_heat_flux_matches_eckert_within_15_percent() {
    let spec = HypersonicPlateSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv04-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_hypersonic_plate(&dir, &spec).expect("case");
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
    let stations = heat_flux_stations(&dir, &time, &spec).expect("heat flux");
    for k in [0.25, 0.5, 0.75, 1.0] {
        let x = k * spec.plate_length_m;
        let s = stations
            .iter()
            .min_by(|a, b| (a.x_m - x).abs().total_cmp(&(b.x_m - x).abs()))
            .unwrap();
        println!(
            "ADV-04 x {:.4} m: heat flux {:.0} W/m2 vs Eckert {:.0} ({:+.1} percent), Stanton {:.3e} vs {:.3e}",
            s.x_m,
            s.q_w_m2,
            s.eckert_q_w_m2,
            s.error_percent(),
            s.stanton,
            s.eckert_stanton
        );
    }
    let mean = mean_error_percent(&stations, &spec, 0.3).expect("stations on the plate");
    println!("ADV-04 mean absolute error over the last 70 percent of the plate: {mean:.2} percent");
    assert!(mean < 15.0, "heat flux is {mean:.1} percent from Eckert");
    // The Stanton number is the heat flux over rho U cp (Taw - Tw): same error by definition.
    let end = stations.last().unwrap();
    assert!(end.stanton > 0.0 && end.eckert_stanton > 0.0);
    std::fs::remove_dir_all(&dir).ok();
}
