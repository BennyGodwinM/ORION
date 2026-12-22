//! ADV-01 on the real solver: ORION writes a Mach 10 half cylinder (`blunt_body::write_blunt_body`)
//! twice, in a perfect gas and in air with a specific heat that rises with temperature (JANAF,
//! no dissociation). OpenFOAM v2406 runs `blockMesh` and the inviscid `rhoCentralFoam` on both.
//!
//! - the perfect-gas stand-off must match Billig's correlation (0.4045 radii) within 5 percent;
//! - the variable-Cp stand-off must be smaller than the perfect-gas one (ADV-01.1: the published
//!   direction), because the gas packs more mass behind the shock.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_01_blunt_body -- --ignored --nocapture` (about 10 minutes).

use meshing::blunt_body::{
    billig_cylinder_standoff, case_report, write_blunt_body, BluntGas, BluntSpec,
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

fn solve(gas: BluntGas) -> meshing::blunt_body::StandoffResult {
    let spec = BluntSpec {
        gas,
        ..BluntSpec::default()
    };
    let dir = std::env::temp_dir().join(format!("orion-adv01-{gas:?}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_blunt_body(&dir, &spec).expect("case");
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
    let r = case_report(&dir, &time, &spec).expect("stand-off");
    std::fs::remove_dir_all(&dir).ok();
    r
}

#[test]
#[ignore = "needs OpenFOAM v2406; about 10 minutes"]
fn real_adv_01_real_gas_shock_stands_closer_than_perfect_gas() {
    let billig = billig_cylinder_standoff(10.0);
    let perfect = solve(BluntGas::Perfect);
    let real = solve(BluntGas::VariableCp);
    println!(
        "ADV-01 stand-off: perfect gas {:.4} radii (Billig {billig:.4}), variable Cp {:.4} radii ({:+.1} percent); density ratio {:.2} vs {:.2}",
        perfect.standoff_radii,
        real.standoff_radii,
        (real.standoff_radii / perfect.standoff_radii - 1.0) * 100.0,
        perfect.density_ratio,
        real.density_ratio
    );
    assert!(
        (perfect.standoff_radii / billig - 1.0).abs() < 0.05,
        "perfect gas {}",
        perfect.standoff_radii
    );
    assert!(
        real.standoff_radii < 0.9 * perfect.standoff_radii,
        "variable Cp {} vs perfect {}",
        real.standoff_radii,
        perfect.standoff_radii
    );
    assert!(real.density_ratio > perfect.density_ratio);
    // ADV-08: both runs have a smooth front (no carbuncle) with the default flux.
    assert_eq!(perfect.carbuncles, 0);
    assert_eq!(real.carbuncles, 0);
}
