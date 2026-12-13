//! PST-04, opt-in: on a real solved OpenFOAM case with a `forces` function object per wall
//! patch, the pressure force ORION integrates from the latest time's p field over each patch
//! equals the pressure force OpenFOAM's function object wrote for that time, within 0.5 percent.
//!
//! Make the case first, e.g. OpenFOAM v2406 simpleFoam pitzDaily with two `forces` functions in
//! system/controlDict (`patches (lowerWall)` and `patches (upperWall)`, `rho rhoInf; rhoInf
//! 1.2;`, written every time step) run to endTime 60. Then run with
//! `ORION_REAL_PRESSURE_CASE=<case> ORION_REAL_PRESSURE_FORCES="lowerWall=<case>/postProcessing/
//! forcesLower/0/force.dat upperWall=<...>" ORION_REAL_PRESSURE_RHO=1.2 cargo test -p
//! post-processing --test real_surface_pressure -- --ignored`.

use std::sync::atomic::AtomicBool;

/// The pressure force (x, y, z) that `force.dat` lists for `time` (v2406 layout: time, total,
/// pressure, viscous).
fn pressure_at(force_dat: &str, time: &str) -> [f64; 3] {
    let text = std::fs::read_to_string(force_dat).expect("force.dat reads");
    let line = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .find(|l| l.split_whitespace().next() == Some(time))
        .unwrap_or_else(|| panic!("force.dat has a row for time {time}"));
    let v: Vec<f64> = line
        .replace(['(', ')'], " ")
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    [v[4], v[5], v[6]]
}

#[test]
#[ignore = "needs a solved OpenFOAM case with forces output (ORION_REAL_PRESSURE_CASE)"]
fn real_pst_04_integrated_surface_pressure_matches_the_forces_output() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_PRESSURE_CASE").expect("set ORION_REAL_PRESSURE_CASE"),
    );
    let rho: f64 = std::env::var("ORION_REAL_PRESSURE_RHO")
        .map(|r| r.parse().unwrap())
        .unwrap_or(1.0);
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let n = loaded.poly_mesh.cell_centers.len();
    let p = loaded.fields.scalar_values("p", n).unwrap();
    let ours = post_processing::surface_pressure::pressure_forces(&loaded.poly_mesh, &p, 0.0)
        .expect("p matches the mesh");
    let mut checked = 0;
    for pair in std::env::var("ORION_REAL_PRESSURE_FORCES")
        .expect("set ORION_REAL_PRESSURE_FORCES")
        .split_whitespace()
    {
        let (patch, file) = pair.split_once('=').unwrap();
        let theirs = pressure_at(file, &loaded.time_name);
        let mine = ours
            .iter()
            .find(|f| f.patch == patch)
            .unwrap_or_else(|| panic!("{patch} is a wall patch"))
            .force
            .map(|f| f * rho);
        let diff = ((mine[0] - theirs[0]).powi(2)
            + (mine[1] - theirs[1]).powi(2)
            + (mine[2] - theirs[2]).powi(2))
        .sqrt();
        let reference = (theirs[0].powi(2) + theirs[1].powi(2) + theirs[2].powi(2)).sqrt();
        let percent = 100.0 * diff / reference;
        eprintln!("{patch}: ORION {mine:?} vs OpenFOAM {theirs:?}: {percent:.2e} %");
        assert!(percent < 0.5, "{patch}: {percent} %");
        checked += 1;
    }
    assert!(checked > 0);
}
