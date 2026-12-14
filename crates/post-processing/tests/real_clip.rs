//! PST-03 (clip), opt-in: clips a real OpenFOAM case's latest time with a plane, keeping its
//! negative side, and prints the kept and cut cell counts, the kept volume and the
//! volume-weighted mean of p. `ORION_REAL_CLIP_PLANE="ox,oy,oz,nx,ny,nz"` sets the plane
//! (default x = 0.1: `0.1,0,0,1,0,0`). With `ORION_REAL_CLIP_EXPECT="volume,meanp"` (the numbers
//! from an independent ParaView/VTK clip, e.g. `vtkTableBasedClipDataSet` with `InsideOut` on
//! and `vtkIntegrateAttributes`) each must agree within 0.1 percent.
//! Run with `ORION_REAL_CLIP_CASE=<case> cargo test -p post-processing --test real_clip -- --ignored --nocapture`.

use post_processing::clip::clip;
use post_processing::cut_plane::CutPlane;
use post_processing::vtk_export::ExportMesh;
use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a real OpenFOAM case with results (ORION_REAL_CLIP_CASE)"]
fn real_clip_volume_and_mean_p_match_the_independent_values() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_CLIP_CASE").expect("set ORION_REAL_CLIP_CASE"),
    );
    let plane: Vec<f64> = std::env::var("ORION_REAL_CLIP_PLANE")
        .unwrap_or_else(|_| "0.1,0,0,1,0,0".into())
        .split(',')
        .map(|t| {
            t.trim()
                .parse()
                .expect("ORION_REAL_CLIP_PLANE holds six numbers")
        })
        .collect();
    let plane = CutPlane::from_normal(
        [plane[0], plane[1], plane[2]],
        [plane[3], plane[4], plane[5]],
    )
    .expect("a non-zero normal");
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let cells = loaded.poly_mesh.cell_centers.len();
    let p = loaded
        .fields
        .scalar_values("p", cells)
        .expect("the case has a p field");
    let mesh = ExportMesh::load(&case).expect("the mesh loads");
    let c = clip(&mesh, plane).expect("the clip is made");
    let volume = c.volume();
    let mean = c.volume_weighted_mean(&p).expect("the clip is not empty");
    println!(
        "clip: {} cells kept ({} cut), volume = {volume:.12e}, volume-weighted mean p = {mean:.12e}",
        c.cell_count(),
        c.cut_cells.len()
    );
    // Every kept part lies on the plane's negative side.
    for q in c.cut_cells.iter().flat_map(|p| p.faces.iter().flatten()) {
        assert!(plane.signed_distance(*q) <= 1e-9, "{q:?}");
    }
    if let Ok(expect) = std::env::var("ORION_REAL_CLIP_EXPECT") {
        let v: Vec<f64> = expect
            .split(',')
            .map(|t| t.trim().parse().expect("a number"))
            .collect();
        for (name, got, want) in [("volume", volume, v[0]), ("mean p", mean, v[1])] {
            let rel = ((got - want) / want).abs();
            assert!(
                rel <= 1e-3,
                "{name}: {got} vs {want} ({:.4} %)",
                rel * 100.0
            );
        }
    }
}
