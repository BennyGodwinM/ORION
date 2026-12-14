//! PST-13, opt-in: on a real OpenFOAM case, the exported `.vtu` holds exactly the mesh's cell
//! count (the figure ParaView shows on opening it). Run with
//! `ORION_REAL_VTK_CASE=<case> cargo test -p post-processing --test real_vtk_export -- --ignored`.
//! Set `ORION_DUMP_VTK=<file.vtu>` to keep the export for a ParaView/vtk check.

use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a real OpenFOAM case with results (ORION_REAL_VTK_CASE)"]
fn real_pst_13_exported_vtu_has_the_cases_cell_count() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_VTK_CASE").expect("set ORION_REAL_VTK_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let cells = loaded.poly_mesh.cell_centers.len();
    let out = std::env::var("ORION_DUMP_VTK")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("orion-real-pst13.vtu"));
    let written = post_processing::vtk_export::export_vtk(&case, &loaded.fields, &out)
        .expect("the export writes");
    assert_eq!(written, cells);
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains(&format!("NumberOfCells=\"{cells}\"")));
    if std::env::var("ORION_DUMP_VTK").is_err() {
        let _ = std::fs::remove_file(&out);
    }
}
