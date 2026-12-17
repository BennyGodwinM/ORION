//! ADV-40 on the real solver: ORION writes a venturi case (`venturi::write_venturi_case`),
//! OpenFOAM v2406 runs `blockMesh` and `interPhaseChangeFoam` (Schnerr-Sauer), and the latest
//! written time must show
//! (a) a vapour region (water fraction below 0.99) around the throat when the single-phase
//!     throat pressure is below the vapour pressure,
//! (b) ADV-40.1: no cell with a pressure below the vapour pressure that carries no vapour
//!     (water fraction above 0.999),
//! (c) no vapour at a low velocity, where the throat pressure stays well above the vapour
//!     pressure.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_40_venturi -- --ignored --nocapture`.

use case_writer::venturi::{cavitation_report, write_venturi_case, VenturiSpec};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str) -> String {
    let out = Command::new(program)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let tail = |t: &str| {
        t.chars()
            .rev()
            .take(3000)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
    };
    assert!(out.status.success(), "{program} failed:\n{}", tail(&text));
    text
}

fn solve(tag: &str, spec: &VenturiSpec) -> (String, case_writer::venturi::CavitationReport) {
    let dir = std::env::temp_dir().join(format!("orion-adv40-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let summary = write_venturi_case(&dir, spec).expect("venturi case");
    println!(
        "ADV-40 {tag}: {} cells, throat {:.2} m/s, Bernoulli throat pressure {:.0} Pa, cavitation number {:.3}, end time {:.4} s",
        summary.cells,
        summary.throat_velocity_m_s,
        summary.ideal_throat_pressure_pa,
        summary.cavitation_number,
        summary.end_time_s
    );
    let started = std::time::Instant::now();
    run(&dir, "blockMesh");
    let log = run(&dir, "interPhaseChangeFoam");
    println!(
        "ADV-40 {tag}: solver ran {:.0} s",
        started.elapsed().as_secs_f64()
    );
    let report = cavitation_report(&dir, spec).expect("report");
    println!("ADV-40 {tag}: {report:#?}");
    std::fs::remove_dir_all(&dir).ok();
    (log, report)
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_40_venturi_shows_vapour_where_the_pressure_is_below_the_vapour_pressure() {
    let spec = VenturiSpec::default();
    assert!(spec.expects_vapour());
    let (log, r) = solve("cavitating", &spec);
    assert!(log.contains("End"), "the solver did not finish");
    let ((x0, x1), throat) = (
        r.vapour_x_range_m.expect("no vapour cell"),
        spec.throat_x_m(),
    );
    // (a) a vapour region at the throat: it contains vapour cells that are not a stray few, and
    // it reaches the throat section (between the middle of the converging section and the end of
    // the diverging section).
    assert!(r.vapour_cells >= 10, "vapour cells {}", r.vapour_cells);
    assert!(
        x1 >= throat && x0 <= throat + spec.diverging_length_m,
        "vapour between {x0} and {x1} m, throat at {throat} m"
    );
    assert!(
        r.min_alpha_x_m > throat - spec.converging_length_m / 2.0
            && r.min_alpha_x_m < throat + spec.diverging_length_m,
        "least water at {} m",
        r.min_alpha_x_m
    );
    // (b) ADV-40.1: no cell below the vapour pressure without vapour.
    println!(
        "ADV-40.1 measured: {} cells below pSat, {} of them with water fraction above 0.999, {} of them with exactly 1",
        r.cells_below_psat, r.below_psat_without_vapour, r.below_psat_alpha_exactly_one
    );
    assert_eq!(
        r.below_psat_without_vapour, 0,
        "cells below pSat that carry no vapour: {}",
        r.below_psat_without_vapour
    );
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_40_venturi_at_low_velocity_has_no_vapour() {
    let spec = VenturiSpec {
        inlet_velocity_m_s: 1.5,
        ..VenturiSpec::default()
    };
    assert!(!spec.expects_vapour());
    assert!(spec.ideal_throat_pressure_pa() > 10.0 * case_writer::venturi::VAPOUR_PRESSURE_PA);
    let (_log, r) = solve("slow", &spec);
    assert_eq!(r.vapour_cells, 0, "vapour cells at low velocity");
    assert_eq!(r.cells_below_psat, 0);
    assert!(r.min_alpha_water > 0.999, "min alpha {}", r.min_alpha_water);
}
