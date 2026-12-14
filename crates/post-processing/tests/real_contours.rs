//! PST-03 (contours), opt-in: on a real OpenFOAM case's latest time, with the plane x = 0.1 and
//! the field p (`ORION_REAL_CONTOURS_PLANE="z,0"` for another axis plane), prints the 10 even levels over the slice's point-value range and the total
//! contour length per level. With `ORION_REAL_CONTOURS_EXPECT` (a comma list of 10 lengths from
//! an independent ParaView/VTK calculation) each must agree within 0.1 percent. Note: VTK cuts
//! the case's polyhedra into triangles by its own internal decomposition, so on a plane that
//! cuts cells obliquely to their quad sections its lengths can differ from the polygon-wise
//! lengths (see the PST-03 contours notes); a plane along the extrusion (x = 0.1 on pitzDaily)
//! has no such freedom.
//! Run with `ORION_REAL_CONTOURS_CASE=<case> cargo test -p post-processing --test real_contours -- --ignored --nocapture`.

use post_processing::contours::{
    cell_to_point, contour_lines, even_levels, total_length, value_range,
};
use post_processing::cut_plane::{Axis, CutPlane};
use post_processing::slice::slice_point_values;
use post_processing::vtk_export::ExportMesh;
use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a real OpenFOAM case with results (ORION_REAL_CONTOURS_CASE)"]
fn real_contour_lengths_match_the_independent_values() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_CONTOURS_CASE").expect("set ORION_REAL_CONTOURS_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let cells = loaded.poly_mesh.cell_centers.len();
    let p = loaded
        .fields
        .scalar_values("p", cells)
        .expect("the case has a p field");
    let mesh = ExportMesh::load(&case).expect("the mesh loads");
    let point_values = cell_to_point(&mesh, &p);
    // Default x = 0.1; ORION_REAL_CONTOURS_PLANE="z,0" picks another axis plane.
    let plane = match std::env::var("ORION_REAL_CONTOURS_PLANE") {
        Ok(text) => {
            let (axis, value) = text.split_once(',').expect("axis,value");
            let axis = match axis.trim() {
                "x" => Axis::X,
                "y" => Axis::Y,
                _ => Axis::Z,
            };
            CutPlane::axis(axis, value.trim().parse().expect("a number"))
        }
        Err(_) => CutPlane::axis(Axis::X, 0.1),
    };
    let s = slice_point_values(&mesh, plane, &point_values).expect("the slice is made");
    let (lo, hi) = value_range(&s).expect("the slice has vertices");
    let levels = even_levels(lo, hi, 10);
    let lines = contour_lines(&s, &levels);
    let lengths: Vec<f64> = levels.iter().map(|&l| total_length(&lines, l)).collect();
    println!("contours p: range {lo:.12e} .. {hi:.12e}");
    for (l, len) in levels.iter().zip(&lengths) {
        println!("level {l:.12e} length {len:.12e}");
    }
    if let Ok(expect) = std::env::var("ORION_REAL_CONTOURS_EXPECT") {
        let want: Vec<f64> = expect
            .split(',')
            .map(|t| t.trim().parse().expect("a number"))
            .collect();
        assert_eq!(want.len(), lengths.len(), "level count");
        for (i, (got, want)) in lengths.iter().zip(&want).enumerate() {
            assert!(
                ((got - want) / want).abs() <= 1e-3,
                "level {i}: {got} vs {want}"
            );
        }
    }
}
