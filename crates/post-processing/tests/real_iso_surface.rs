//! PST-03 (iso-surfaces), opt-in: on a real OpenFOAM case's latest time, prints the area of the
//! iso-surface of point-averaged p at 5 even levels inside its range, and the area-weighted
//! mean of the cell p over each. With `ORION_REAL_ISO_EXPECT` (a comma list of 5 areas from an
//! independent ParaView/VTK calculation: `vtkCellDataToPointData` then `vtkContourFilter` and
//! `vtkIntegrateAttributes`) each must agree within 0.1 percent.
//! Run with `ORION_REAL_ISO_CASE=<case> cargo test -p post-processing --test real_iso_surface -- --ignored --nocapture`.

use post_processing::contours::cell_to_point;
use post_processing::iso_surface::iso_surface;
use post_processing::vtk_export::ExportMesh;
use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a real OpenFOAM case with results (ORION_REAL_ISO_CASE)"]
fn real_iso_surface_areas_match_the_independent_values() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_ISO_CASE").expect("set ORION_REAL_ISO_CASE"),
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
    let lo = point_values.iter().cloned().fold(f64::INFINITY, f64::min);
    let hi = point_values
        .iter()
        .cloned()
        .fold(f64::NEG_INFINITY, f64::max);
    println!("iso p: point range {lo:.12e} .. {hi:.12e}");
    let mut areas = Vec::new();
    for i in 1..=5 {
        let level = lo + (hi - lo) * i as f64 / 6.0;
        let s = iso_surface(&mesh, &point_values, level).expect("the iso-surface is made");
        let area = s.area();
        println!(
            "level {level:.12e} triangles {} area {area:.12e} mean p {:.12e}",
            s.triangles.len(),
            s.area_weighted_mean(&p).unwrap_or(f64::NAN)
        );
        areas.push(area);
    }
    if let Ok(expect) = std::env::var("ORION_REAL_ISO_EXPECT") {
        let want: Vec<f64> = expect
            .split(',')
            .map(|t| t.trim().parse().expect("a number"))
            .collect();
        assert_eq!(want.len(), areas.len(), "level count");
        for (i, (got, want)) in areas.iter().zip(&want).enumerate() {
            let error = ((got - want) / want).abs();
            println!(
                "level {i}: ORION {got:.9e} independent {want:.9e} error {:.2e} percent",
                100.0 * error
            );
            assert!(error <= 1e-3, "level {i}: {got} vs {want}");
        }
    }
}
