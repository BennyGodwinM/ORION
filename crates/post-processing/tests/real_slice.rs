//! MON-15 / PST-03 (slice), opt-in: slices a real OpenFOAM case's latest time with the plane
//! x = 0.1 (`ORION_REAL_SLICE_X` overrides) and prints the cell count, the section area and the
//! area-weighted mean of p. With `ORION_REAL_SLICE_EXPECT="area,meanp"` (the numbers from an
//! independent ParaView/VTK calculation) each must agree within 0.1 percent.
//! Run with `ORION_REAL_SLICE_CASE=<case> cargo test -p post-processing --test real_slice -- --ignored --nocapture`.

use post_processing::cut_plane::{Axis, CutPlane};
use post_processing::slice::slice;
use post_processing::vtk_export::ExportMesh;
use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a real OpenFOAM case with results (ORION_REAL_SLICE_CASE)"]
fn real_slice_area_and_mean_p_match_the_independent_values() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_SLICE_CASE").expect("set ORION_REAL_SLICE_CASE"),
    );
    let x: f64 = std::env::var("ORION_REAL_SLICE_X")
        .map(|v| v.parse().expect("ORION_REAL_SLICE_X is a number"))
        .unwrap_or(0.1);
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let cells = loaded.poly_mesh.cell_centers.len();
    let p = loaded
        .fields
        .scalar_values("p", cells)
        .expect("the case has a p field");
    let mesh = ExportMesh::load(&case).expect("the mesh loads");
    let s = slice(&mesh, CutPlane::axis(Axis::X, x)).expect("the slice is made");
    let area = s.area();
    let mean = s.area_weighted_mean(&p).expect("the slice is not empty");
    println!(
        "slice x = {x}: {} cells, area = {area:.12e}, area-weighted mean p = {mean:.12e}",
        s.cell_count()
    );
    for q in s.polygons.iter().flat_map(|p| &p.points) {
        assert!((q[0] - x).abs() <= 1e-4 * x.abs().max(1e-12), "{q:?}");
    }
    if let Ok(expect) = std::env::var("ORION_REAL_SLICE_EXPECT") {
        let v: Vec<f64> = expect
            .split(',')
            .map(|t| t.trim().parse().expect("a number"))
            .collect();
        for (name, got, want) in [("area", area, v[0]), ("mean p", mean, v[1])] {
            let rel = ((got - want) / want).abs();
            assert!(
                rel <= 1e-3,
                "{name}: {got} vs {want} ({:.4} %)",
                rel * 100.0
            );
        }
    }
}
