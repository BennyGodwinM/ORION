//! INT-09 on the real tools: a mesh makes a round trip through each format and keeps its cell
//! count and its patch names. Every route runs OpenFOAM v2406's own converters:
//!
//! - OpenFOAM: the `constant/polyMesh` folder copied to a new case;
//! - Gmsh: ORION's own writer (`mesh_formats::gmsh_text`), read back by `gmshToFoam`;
//! - Fluent: `foamMeshToFluent`, read back by `fluentMeshToFoam`.
//!
//! The mesh is the pitzDaily tutorial's blockMesh hexahedra (12225 cells); with
//! `ORION_REAL_GMSH_PYTHON` (a Python with the `gmsh` module) the Gmsh route is repeated on the
//! tetrahedral and prismatic cylinder meshes of the MSH-01 test, so that every Gmsh shape the
//! writer handles is covered.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_int_09_mesh_round_trip -- --ignored --nocapture`.

use meshing::mesh_formats::{gmsh_text, MeshSummary};
use std::path::{Path, PathBuf};
use std::process::Command;

const GMSH_SCRIPT: &str = include_str!("fixtures/msh01_gmsh.py");

fn run(app: &str, args: &[&str], case: &Path) -> String {
    let out = Command::new(app)
        .args(args)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap_or_else(|e| panic!("{app} did not start: {e}. Source OpenFOAM v2406 first."));
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{app} failed:\n{log}");
    log
}

fn write_control_dict(case: &Path) {
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object \
         controlDict;\n}\napplication simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt \
         endTime;\nendTime 1;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 1;\n",
    )
    .unwrap();
    // checkMesh reads these two even though it solves nothing.
    for (name, body) in [
        ("fvSchemes", "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\ndivSchemes { default none; }\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n"),
        ("fvSolution", "solvers { }\n"),
    ] {
        std::fs::write(
            case.join("system").join(name),
            format!("FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object {name};\n}}\n{body}"),
        )
        .unwrap();
    }
}

fn pitz_daily(base: &Path) -> PathBuf {
    let tutorials = std::env::var("FOAM_TUTORIALS").expect("source OpenFOAM v2406 first");
    let case = base.join("pitz");
    run_plain(
        "cp",
        &[
            "-r",
            &format!("{tutorials}/incompressible/simpleFoam/pitzDaily"),
            case.to_str().unwrap(),
        ],
    );
    run("blockMesh", &[], &case);
    case
}

fn run_plain(app: &str, args: &[&str]) {
    let status = Command::new(app).args(args).status().unwrap();
    assert!(status.success(), "{app} failed");
}

/// `checkMesh`'s total cell volume of a case, which no negative or flipped cell can leave
/// unchanged. (`checkMesh` itself may fail a case read from Gmsh on the determinant check of a
/// 2D mesh, because Gmsh carries no `empty` patch type: that is a property of the format, not
/// of the cells.)
fn total_volume(case: &Path) -> f64 {
    let out = Command::new("checkMesh")
        .arg("-allGeometry")
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .output()
        .expect("checkMesh starts");
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        !log.contains("negative") && !log.contains("Zero or negative"),
        "a cell has a negative volume:\n{log}"
    );
    log.split("Total volume = ")
        .nth(1)
        .and_then(|r| r.split_whitespace().next())
        .and_then(|v| v.trim_end_matches('.').parse().ok())
        .unwrap_or_else(|| panic!("no total volume in:\n{log}"))
}

fn assert_round_trip(label: &str, original: &MeshSummary, back: &Path) {
    let after = MeshSummary::of_case(back).unwrap();
    println!(
        "{label}: {} cells, {} patches -> {} cells, {} patches",
        original.cells,
        original.patches.len(),
        after.cells,
        after.patches.len()
    );
    if let Some(d) = original.difference(&after) {
        panic!("{label}: the round trip changed the mesh: {d}");
    }
}

fn gmsh_round_trip(label: &str, source: &Path, base: &Path) -> MeshSummary {
    let original = MeshSummary::of_case(source).unwrap();
    let text = gmsh_text(source).unwrap_or_else(|e| panic!("{label}: {e}"));
    let msh = base.join(format!("{label}.msh"));
    std::fs::write(&msh, text).unwrap();
    let back = base.join(format!("{label}-back"));
    write_control_dict(&back);
    run("gmshToFoam", &[msh.to_str().unwrap()], &back);
    assert_round_trip(label, &original, &back);
    original
}

/// INT-09 — Given the pitzDaily hexahedral mesh, When it is exported to Gmsh and read back,
/// to Fluent and read back, and copied as an OpenFOAM mesh, Then the cell count and the patch
/// names are the same each time.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_int_09_mesh_round_trips_through_openfoam_gmsh_and_fluent() {
    let base = std::env::temp_dir().join(format!("orion-int09-{}", std::process::id()));
    std::fs::remove_dir_all(&base).ok();
    std::fs::create_dir_all(&base).unwrap();
    let case = pitz_daily(&base);
    let original = MeshSummary::of_case(&case).unwrap();
    assert_eq!(original.cells, 12225);

    // OpenFOAM.
    let copy = base.join("openfoam-copy");
    std::fs::create_dir_all(copy.join("constant")).unwrap();
    run_plain(
        "cp",
        &[
            "-r",
            case.join("constant/polyMesh").to_str().unwrap(),
            copy.join("constant/polyMesh").to_str().unwrap(),
        ],
    );
    assert_round_trip("openfoam", &original, &copy);

    // Gmsh (hexahedra).
    gmsh_round_trip("gmsh-hex", &case, &base);
    let (before, after) = (
        total_volume(&case),
        total_volume(&base.join("gmsh-hex-back")),
    );
    println!("gmsh-hex: total volume {before:e} -> {after:e}");
    assert!(
        (before - after).abs() <= 1e-9 * before,
        "volume {before} against {after}"
    );

    // Fluent.
    run("foamMeshToFluent", &[], &case);
    let fluent = std::fs::read_dir(case.join("fluentInterface"))
        .expect("foamMeshToFluent wrote fluentInterface")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "msh"))
        .expect("a .msh file");
    let back = base.join("fluent-back");
    write_control_dict(&back);
    run("fluentMeshToFoam", &[fluent.to_str().unwrap()], &back);
    assert_round_trip("fluent", &original, &back);

    // Gmsh, tetrahedra and prisms, when a Python with gmsh is given.
    if let Ok(python) = std::env::var("ORION_REAL_GMSH_PYTHON") {
        let script = base.join("msh01_gmsh.py");
        std::fs::write(&script, GMSH_SCRIPT).unwrap();
        for kind in ["tet", "prism"] {
            let msh = base.join(format!("{kind}.msh"));
            let status = Command::new(&python)
                .arg("-I")
                .arg(&script)
                .arg(kind)
                .arg(&msh)
                .status()
                .expect("python with gmsh");
            assert!(status.success(), "gmsh {kind} failed");
            let first = base.join(format!("{kind}-case"));
            write_control_dict(&first);
            run("gmshToFoam", &[msh.to_str().unwrap()], &first);
            gmsh_round_trip(&format!("gmsh-{kind}"), &first, &base);
            let (before, after) = (
                total_volume(&first),
                total_volume(&base.join(format!("gmsh-{kind}-back"))),
            );
            println!("gmsh-{kind}: total volume {before:e} -> {after:e}");
            assert!(
                (before - after).abs() <= 1e-9 * before,
                "volume {before} against {after}"
            );
        }
    } else {
        println!(
            "ORION_REAL_GMSH_PYTHON is not set: the tetrahedral and prismatic routes were not run"
        );
    }
    if std::env::var_os("ORION_KEEP_CASE").is_none() {
        std::fs::remove_dir_all(&base).ok();
    }
}

/// The cell count a VTK reader (the library ParaView reads files with) finds in a legacy or XML
/// unstructured-grid file.
fn vtk_cell_count(python: &str, base: &Path, file: &Path) -> usize {
    let script = base.join("count_cells.py");
    std::fs::write(
        &script,
        "import sys, vtk\nf = sys.argv[1]\nr = vtk.vtkXMLUnstructuredGridReader() if f.endswith('.vtu') else vtk.vtkUnstructuredGridReader()\nr.SetFileName(f)\nr.Update()\nprint(r.GetOutput().GetNumberOfCells())\n",
    )
    .unwrap();
    let out = Command::new(python)
        .arg("-I")
        .arg(&script)
        .arg(file)
        .output()
        .expect("python with vtk");
    assert!(
        out.status.success(),
        "vtk reader failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("a cell count")
}

/// INT-10 (VTK half) — Given the pitzDaily mesh with its first result, When ORION's own VTK
/// export and `foamToVTK` write it, Then a VTK reader (the library ParaView uses) finds the
/// same 12225 cells in each file.
///
/// Needs `ORION_REAL_VTK_PYTHON`: a Python with the `vtk` module.
#[test]
#[ignore = "needs OpenFOAM v2406 and ORION_REAL_VTK_PYTHON"]
fn real_int_10_vtk_files_hold_the_same_cell_count_in_a_vtk_reader() {
    let python = std::env::var("ORION_REAL_VTK_PYTHON").expect("set ORION_REAL_VTK_PYTHON");
    let base = std::env::temp_dir().join(format!("orion-int10-{}", std::process::id()));
    std::fs::remove_dir_all(&base).ok();
    std::fs::create_dir_all(&base).unwrap();
    let case = pitz_daily(&base);
    let cells = MeshSummary::of_case(&case).unwrap().cells;
    // ORION's own export.
    let fields = post_processing::field_reader::read_result_fields(&case.join("0")).unwrap();
    let vtu = base.join("orion.vtu");
    let written = post_processing::vtk_export::export_vtk(&case, &fields, &vtu).unwrap();
    assert_eq!(written, cells);
    let orion = vtk_cell_count(&python, &base, &vtu);
    // foamToVTK.
    run("foamToVTK", &["-ascii", "-time", "0"], &case);
    let internal = std::fs::read_dir(case.join("VTK"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .flat_map(|d| std::fs::read_dir(d).unwrap().filter_map(|e| e.ok()))
        .map(|e| e.path())
        .find(|p| p.file_name().is_some_and(|n| n == "internal.vtu"))
        .expect("foamToVTK wrote the internal mesh");
    let foam = vtk_cell_count(&python, &base, &internal);
    println!("cells: mesh {cells}, ORION export {orion}, foamToVTK {foam}");
    assert_eq!(orion, cells);
    assert_eq!(foam, cells);
    if std::env::var_os("ORION_KEEP_CASE").is_none() {
        std::fs::remove_dir_all(&base).ok();
    }
}

/// INT-09 (VTK) — Given the pitzDaily mesh (2D, with its `empty` patch) and the TJunction mesh
/// (3D), When ORION writes the VTK folder and reads it back, and `foamToVTK -ascii` writes the
/// TJunction mesh and ORION reads that, Then the cell count, the patch names and the total volume
/// (so no cell is flipped) are the same each time; `checkMesh` passes on the imported mesh.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_int_09_mesh_round_trips_through_vtk_with_patch_names() {
    use meshing::vtk_exchange::{export_vtk_folder, import_vtk};
    let base = std::env::temp_dir().join(format!("orion-int09-vtk-{}", std::process::id()));
    std::fs::remove_dir_all(&base).ok();
    std::fs::create_dir_all(&base).unwrap();
    let pitz = pitz_daily(&base);
    let original = MeshSummary::of_case(&pitz).unwrap();
    let folder = base.join("pitz-vtk");
    export_vtk_folder(&pitz, &folder).unwrap();
    let back = base.join("pitz-vtk-back");
    write_control_dict(&back);
    import_vtk(&folder, &back).unwrap();
    assert_round_trip("vtk-pitzDaily", &original, &back);
    let (before, after) = (total_volume(&pitz), total_volume(&back));
    println!("vtk-pitzDaily: total volume {before:e} -> {after:e}");
    assert!((before - after).abs() <= 1e-9 * before);

    // A 3D mesh through foamToVTK -ascii.
    let tutorials = std::env::var("FOAM_TUTORIALS").expect("source OpenFOAM v2406 first");
    let tj = base.join("tjunction");
    run_plain(
        "cp",
        &[
            "-r",
            &format!("{tutorials}/incompressible/pimpleFoam/RAS/TJunction"),
            tj.to_str().unwrap(),
        ],
    );
    run("blockMesh", &[], &tj);
    let original = MeshSummary::of_case(&tj).unwrap();
    run(
        "foamToVTK",
        &["-time", "constant", "-no-fields", "-ascii"],
        &tj,
    );
    let vtk_dir = std::fs::read_dir(tj.join("VTK"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.join("internal.vtu").is_file())
        .expect("foamToVTK wrote a folder with internal.vtu");
    let back = base.join("tjunction-back");
    write_control_dict(&back);
    import_vtk(&vtk_dir, &back).unwrap();
    assert_round_trip("foamToVTK-tjunction", &original, &back);
    let (before, after) = (total_volume(&tj), total_volume(&back));
    println!("foamToVTK-tjunction: total volume {before:e} -> {after:e}");
    assert!((before - after).abs() <= 1e-6 * before, "{before} {after}");
    // ORION's own folder of the 3D mesh too.
    let own = base.join("tj-own");
    export_vtk_folder(&tj, &own).unwrap();
    let back = base.join("tj-own-back");
    write_control_dict(&back);
    import_vtk(&own, &back).unwrap();
    assert_round_trip("vtk-tjunction", &original, &back);
    if std::env::var_os("ORION_KEEP_CASE").is_none() {
        std::fs::remove_dir_all(&base).ok();
    }
}

/// The cell count a CGNS reader (the one ParaView uses, `vtkCGNSReader` on the CGNS library) finds
/// in the file.
fn cgns_cell_count(python: &str, base: &Path, file: &Path) -> usize {
    let script = base.join("count_cgns_cells.py");
    std::fs::write(
        &script,
        "import sys, vtk\nr = vtk.vtkCGNSReader()\nr.SetFileName(sys.argv[1])\nr.UpdateInformation()\nr.EnableAllCellArrays()\nr.Update()\ndef count(b):\n    if b.IsA('vtkMultiBlockDataSet'):\n        return sum(count(b.GetBlock(i)) for i in range(b.GetNumberOfBlocks()) if b.GetBlock(i))\n    return b.GetNumberOfCells()\nprint(count(r.GetOutput()))\n",
    )
    .unwrap();
    let out = Command::new(python)
        .arg("-I")
        .arg(&script)
        .arg(file)
        .output()
        .expect("python with vtk");
    assert!(
        out.status.success(),
        "vtk reader failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("a cell count")
}

/// INT-09 / INT-10 (CGNS) — Given the pitzDaily mesh (2D, with its `empty` patch) and the TJunction
/// mesh (3D), When ORION writes each as CGNS and reads it back, Then the cell count, the patch
/// names and the total volume are the same, and `checkMesh` passes on the imported mesh. With
/// `ORION_REAL_VTK_PYTHON` (a Python with the `vtk` module) the CGNS reader that ParaView uses
/// finds the same cell count in the file, with and without results.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_int_09_mesh_round_trips_through_cgns_with_patch_names() {
    use meshing::cgns::{export_cgns, import_cgns};
    let base = std::env::temp_dir().join(format!("orion-int09-cgns-{}", std::process::id()));
    std::fs::remove_dir_all(&base).ok();
    std::fs::create_dir_all(&base).unwrap();
    let python = std::env::var("ORION_REAL_VTK_PYTHON").ok();
    let pitz = pitz_daily(&base);
    let tutorials = std::env::var("FOAM_TUTORIALS").expect("source OpenFOAM v2406 first");
    let tj = base.join("tjunction");
    run_plain(
        "cp",
        &[
            "-r",
            &format!("{tutorials}/incompressible/pimpleFoam/RAS/TJunction"),
            tj.to_str().unwrap(),
        ],
    );
    run("blockMesh", &[], &tj);
    for (label, case) in [("pitzDaily", &pitz), ("tjunction", &tj)] {
        let original = MeshSummary::of_case(case).unwrap();
        let file = base.join(format!("{label}.cgns"));
        export_cgns(case, None, &file).unwrap();
        let back = base.join(format!("{label}-cgns-back"));
        write_control_dict(&back);
        import_cgns(&file, &back).unwrap();
        assert_round_trip(&format!("cgns-{label}"), &original, &back);
        let (before, after) = (total_volume(case), total_volume(&back));
        println!("cgns-{label}: total volume {before:e} -> {after:e}");
        assert!((before - after).abs() <= 1e-9 * before);
        if let Some(python) = &python {
            let count = cgns_cell_count(python, &base, &file);
            println!("cgns-{label}: the CGNS reader finds {count} cells");
            assert_eq!(count, original.cells);
        }
    }
    if let Some(python) = &python {
        // Results: the pitzDaily case with a written field set.
        let time = base.join("pitz/0");
        let fields = post_processing::field_reader::read_result_fields(&time).ok();
        if let Some(fields) = fields {
            let file = base.join("pitz-results.cgns");
            export_cgns(&pitz, Some(&fields), &file).unwrap();
            assert_eq!(
                cgns_cell_count(python, &base, &file),
                MeshSummary::of_case(&pitz).unwrap().cells
            );
        }
    }
    if std::env::var_os("ORION_KEEP_CASE").is_none() {
        std::fs::remove_dir_all(&base).ok();
    }
}
