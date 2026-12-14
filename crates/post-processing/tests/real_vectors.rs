//! PST-03 (vectors), opt-in: on a real OpenFOAM case's latest time, with the plane x = 0.1,
//! prints the number of arrows, the area-weighted mean of U over the section and the largest
//! |U|. With `ORION_REAL_VECTORS_EXPECT="count,ux,uy,uz,maxU"` (from an independent ParaView/VTK
//! calculation) each must agree within 0.1 percent (a zero component within 1e-9 of the largest
//! of the three means).
//! Run with `ORION_REAL_VECTORS_CASE=<case> cargo test -p post-processing --test real_vectors -- --ignored --nocapture`.

use post_processing::cut_plane::{Axis, CutPlane};
use post_processing::slice::slice;
use post_processing::vector_glyphs::vector_glyphs;
use post_processing::vtk_export::ExportMesh;
use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a real OpenFOAM case with results (ORION_REAL_VECTORS_CASE)"]
fn real_vectors_mean_and_max_u_match_the_independent_values() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_VECTORS_CASE").expect("set ORION_REAL_VECTORS_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let cells = loaded.poly_mesh.cell_centers.len();
    let u = loaded
        .fields
        .vector_values("U", cells)
        .expect("the case has a U field");
    let mesh = ExportMesh::load(&case).expect("the mesh loads");
    let s = slice(&mesh, CutPlane::axis(Axis::X, 0.1)).expect("the slice is made");
    let glyphs = vector_glyphs(&s, &u, usize::MAX);
    assert_eq!(glyphs.len(), s.cell_count());
    let (mut weighted, mut total, mut max_u) = ([0.0; 3], 0.0, 0.0_f64);
    for polygon in &s.polygons {
        let area = polygon.area();
        total += area;
        for (w, c) in weighted.iter_mut().zip(u[polygon.cell]) {
            *w += area * c;
        }
        let v = u[polygon.cell];
        max_u = max_u.max((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt());
    }
    let mean = weighted.map(|w| w / total);
    println!(
        "vectors x = 0.1: {} glyphs, area-weighted mean U = ({:.12e}, {:.12e}, {:.12e}), max |U| = {max_u:.12e}",
        glyphs.len(),
        mean[0],
        mean[1],
        mean[2]
    );
    if let Ok(expect) = std::env::var("ORION_REAL_VECTORS_EXPECT") {
        let v: Vec<f64> = expect
            .split(',')
            .map(|t| t.trim().parse().expect("a number"))
            .collect();
        assert_eq!(glyphs.len() as f64, v[0], "glyph count");
        let scale = mean.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
        for (name, got, want) in [
            ("mean Ux", mean[0], v[1]),
            ("mean Uy", mean[1], v[2]),
            ("mean Uz", mean[2], v[3]),
            ("max |U|", max_u, v[4]),
        ] {
            let ok = if want.abs() > 1e-9 * scale.max(1.0) {
                ((got - want) / want).abs() <= 1e-3
            } else {
                (got - want).abs() <= 1e-9 * scale.max(1.0)
            };
            assert!(ok, "{name}: {got} vs {want}");
        }
    }
}
