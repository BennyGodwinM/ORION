//! MSH-35, opt-in: a mesh ORION makes with the "Write the mesh for ParaView (foamToVTK)" switch
//! on (`MeshRunOptions::export_vtk`) gets a VTK file with exactly the mesh's cell count — on
//! real OpenFOAM v2406, for a snappyHexMesh mesh (split-hex polyhedra next to the surface) and
//! for the same mesh converted to polyhedral cells with polyDualMesh (MSH-04).
//!
//! The cell count is compared three ways: the `.vtu`'s `NumberOfCells` (`vtk_mesh::
//! vtu_cell_count`, what ParaView reports on opening it), the mesh ORION reads back
//! (`PolyTopology`), and checkMesh's `cells:` line (`vtk_mesh::checkmesh_cells`).
//!
//! Gate: `ORION_REAL_MSH35=1` (OpenFOAM at `ORION_REAL_MSH35_OPENFOAM`, default
//! `/usr/lib/openfoam/openfoam2406`). `ORION_REAL_MSH35_KEEP=1` keeps the cases (to open the
//! `.vtm` files in ParaView). On Linux a `wsl.exe` shim is put on PATH (see `common`).
//!
//! `ORION_REAL_MSH35=1 cargo test -p meshing --test real_msh35_vtk_export -- --nocapture`

use geometry::domain::DomainBox;
use meshing::case_writer::{write_case, LengthUnit};
use meshing::poly_topology::PolyTopology;
use meshing::resolution_defaults::default_settings;
use meshing::runner::{run_mesh_sequence_with_options, MeshRunOptions, MeshStage};
use meshing::vtk_mesh::{checkmesh_cells, find_files, vtu_cell_count};
use std::sync::atomic::AtomicBool;
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

mod common;
use common::{case_root, extrude, install_wsl_shim};

#[test]
fn real_msh_35_vtk_export_has_the_mesh_cell_count() {
    if std::env::var("ORION_REAL_MSH35").as_deref() != Ok("1") {
        eprintln!("skipped: set ORION_REAL_MSH35=1 (needs OpenFOAM v2406)");
        return;
    }
    let openfoam = std::env::var("ORION_REAL_MSH35_OPENFOAM")
        .unwrap_or_else(|_| "/usr/lib/openfoam/openfoam2406".to_string());
    let root = case_root("msh35");
    std::fs::create_dir_all(&root).unwrap();
    install_wsl_shim();
    let installation = OpenFoamInstallation::new("Ubuntu", openfoam, OpenFoamVersion::V2406);

    // A hexagonal prism with boundary layers.
    let ring: Vec<[f64; 2]> = (0..6)
        .map(|k| {
            let a = std::f64::consts::PI * k as f64 / 3.0;
            [0.5 * a.cos(), 0.5 * a.sin()]
        })
        .collect();
    let (surface, patches) = extrude(&ring, [0.0, 0.0], 0.3);
    let mut failures = Vec::new();
    for polyhedral in [false, true] {
        let name = if polyhedral { "polyhedral" } else { "snappy" };
        let mut settings = default_settings(&surface, &patches);
        settings.stages.add_layers = true;
        settings.polyhedral = polyhedral;
        settings.export_vtk = true;
        let case = root.join(name);
        let _ = std::fs::remove_dir_all(&case);
        let bbox = surface.bounding_box();
        write_case(
            &case,
            &surface,
            LengthUnit::Metre,
            &DomainBox {
                upstream_chords: 5.0,
                downstream_chords: 5.0,
                ..Default::default()
            },
            &[],
            &patches,
            [bbox.min[0] - 1.0, 0.0, 0.15],
            &settings,
        )
        .unwrap();
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let no = AtomicBool::new(false);
        let outcome = run_mesh_sequence_with_options(
            &mut bridge,
            &installation,
            &case,
            1,
            MeshRunOptions {
                polyhedral,
                export_vtk: true,
                ..Default::default()
            },
            &no,
            &no,
            &|_| {},
        );
        assert!(
            outcome.stage_failed.is_none(),
            "{name}: {:?}\n{}",
            outcome.stage_failed,
            outcome.log_text
        );
        // foamToVTK ran after checkMesh, and wrote the internal mesh.
        let ran_last = Some(
            outcome.log_text.find("=== foamToVTK ===") > outcome.log_text.find("=== checkMesh ===")
                && meshing::runner::stage_log(&outcome.log_text, MeshStage::FoamToVtk)
                    .contains("internal.vtu"),
        );
        let files = find_files(&case).expect("foamToVTK wrote the mesh");
        let vtk = vtu_cell_count(&files.internal).unwrap();
        let topology = PolyTopology::load(&case).unwrap().n_cells() as u64;
        let checkmesh = checkmesh_cells(meshing::runner::stage_log(
            &outcome.log_text,
            MeshStage::CheckMesh,
        ))
        .map(|n| n as u64);
        println!(
            "{name}: VTK {vtk} cells, ORION's mesh {topology}, checkMesh {checkmesh:?}, \
             .vtm present {}, foamToVTK last stage {ran_last:?}",
            files.multiblock.is_file()
        );
        if vtk != topology
            || checkmesh != Some(topology)
            || !files.multiblock.is_file()
            || ran_last != Some(true)
        {
            failures.push(name);
        }
        if std::env::var("ORION_REAL_MSH35_KEEP").is_ok() {
            copy_dir(&case.join("VTK"), &root.join(format!("{name}-VTK")));
        }
        // Meshing again clears the old export, so a stale file never stands for a new mesh.
        meshing::runner::clear_previous_mesh(&case).unwrap();
        assert!(find_files(&case).is_none(), "{name}: export cleared");
    }
    if std::env::var("ORION_REAL_MSH35_KEEP").is_err() {
        let _ = std::fs::remove_dir_all(&root);
    }
    assert!(failures.is_empty(), "{failures:?}");
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
