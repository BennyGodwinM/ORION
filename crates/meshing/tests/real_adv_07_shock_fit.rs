//! ADV-07 on the real solver: the shock-fitting aid on the Mach 10 blunt body (perfect gas,
//! inviscid `rhoCentralFoam`, OpenFOAM v2406).
//!
//! 1. A coarse 60 x 40 case is solved and the aid reads its bow shock (`detect_shock_curve`).
//! 2. Before the aid: the isotropic refinement of the coarse case, every cell split in two both
//!    ways (120 x 80, the ADV-01 mesh).
//! 3. After the aid: the three-block shock-fitted mesh (`write_fitted_blunt_body` with
//!    `ShockFitSpec::for_coarse`): 60 cells round, half the coarse radial size only across the
//!    band round the shock, the outer boundary three coarse cells outside it.
//!
//! Both are solved and read back over the same shock region (`|r - r_s(phi)| <= w(phi)`, four
//! coarse cells each side of the coarse shock curve). ADV-07.1: the region's cell count falls by at least 30 percent while the
//! stagnation-line maximum-slope shock thickness grows by no more than 10 percent (both limits
//! fixed before the first run).
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_07_shock_fit -- --ignored --nocapture` (about 10
//! minutes).

use meshing::blunt_body::{write_blunt_body, BluntSpec};
use meshing::shock_fit::{
    detect_shock_curve, read_shock_region, write_fitted_blunt_body, AidComparison, ShockFitSpec,
    REQUIRED_REDUCTION_PERCENT, SAME_THICKNESS_PERCENT,
};
use std::path::{Path, PathBuf};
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

fn latest(dir: &Path) -> String {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.parse::<f64>().ok().filter(|t| *t > 0.0).map(|t| (t, n))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, n)| n)
        .expect("a solved time folder")
}

fn solve(dir: &Path) -> String {
    run(dir, "blockMesh", &[]);
    run(dir, "checkMesh", &[]);
    run(dir, "rhoCentralFoam", &[]);
    run(
        dir,
        "postProcess",
        &["-func", "writeCellCentres", "-latestTime"],
    );
    latest(dir)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-adv07-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    dir
}

#[test]
#[ignore = "needs OpenFOAM v2406; about 10 minutes"]
fn real_adv_07_shock_fitting_cuts_shock_region_cells_at_the_same_thickness() {
    let coarse = BluntSpec {
        tangential_cells: 60,
        radial_cells: 40,
        ..BluntSpec::default()
    };
    let coarse_dir = scratch("coarse");
    write_blunt_body(&coarse_dir, &coarse).expect("coarse case");
    let time = solve(&coarse_dir);
    let text = |f: &str| std::fs::read_to_string(coarse_dir.join(&time).join(f)).unwrap();
    let centres = meshing::transonic_airfoil::internal_vectors(&text("C")).unwrap();
    let p = meshing::transonic_airfoil::internal_scalars(&text("p")).unwrap();
    let curve = detect_shock_curve(60, &centres, &p, coarse.pressure_pa).expect("shock curve");
    let fit = ShockFitSpec::for_coarse(&coarse);
    let w = fit.band_half_width_cells;

    let before = BluntSpec {
        tangential_cells: 120,
        radial_cells: 80,
        ..coarse.clone()
    };
    let before_dir = scratch("before");
    write_blunt_body(&before_dir, &before).expect("refined case");
    let before_time = solve(&before_dir);

    let after_dir = scratch("after");
    let mesh = write_fitted_blunt_body(&after_dir, &coarse, &curve, &fit).expect("fitted case");
    let after_time = solve(&after_dir);
    let after = mesh.report_spec(&coarse);

    let cmp = AidComparison {
        before: read_shock_region(&before_dir, &before_time, &before, &curve, w).unwrap(),
        after: read_shock_region(&after_dir, &after_time, &after, &curve, w).unwrap(),
    };
    let r = coarse.radius_m;
    println!(
        "ADV-07: shock region (|r - r_s| <= {} coarse cells) cells {} -> {} ({:.1} percent fewer; all cells {} -> {}); \
         stagnation-line thickness {:.5} -> {:.5} radii ({:+.1} percent); stand-off {:.4} -> {:.4} radii; mean thickness along lines to 60 deg {:.5} -> {:.5} radii; fitted radial cells {:?}",
        w,
        cmp.before.cells_in_region,
        cmp.after.cells_in_region,
        cmp.reduction_percent(),
        cmp.before.cells_total,
        cmp.after.cells_total,
        cmp.before.thickness_m / r,
        cmp.after.thickness_m / r,
        cmp.thickness_change_percent(),
        cmp.before.standoff_m / r,
        cmp.after.standoff_m / r,
        cmp.before.mean_line_thickness_m / r,
        cmp.after.mean_line_thickness_m / r,
        mesh.radial_cells,
    );
    assert!(
        cmp.reduction_percent() >= REQUIRED_REDUCTION_PERCENT,
        "cell reduction {:.1} percent",
        cmp.reduction_percent()
    );
    assert!(
        cmp.thickness_change_percent() <= SAME_THICKNESS_PERCENT,
        "thickness change {:+.1} percent",
        cmp.thickness_change_percent()
    );
    for d in [coarse_dir, before_dir, after_dir] {
        std::fs::remove_dir_all(d).ok();
    }
}
