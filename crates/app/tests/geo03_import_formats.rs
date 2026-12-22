//! GEO-03: OBJ and PLY files load through the Geometry Workspace with the right bounding box,
//! and a bad file of either format gives a banner that names the problem and the fix. (IGES
//! needs the OpenCASCADE helper; `step_import_real.rs` and the `step-import` crate's real tests
//! cover it.)

use app::screens::geometry_workspace::{GeometryWorkspace, ScreenState};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-geo03-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// A closed 2 x 3 x 4 box with quad faces.
const BOX_OBJ: &str = "v 0 0 0\nv 2 0 0\nv 2 3 0\nv 0 3 0\nv 0 0 4\nv 2 0 4\nv 2 3 4\nv 0 3 4\n\
    f 1 4 3 2\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n";

const BOX_PLY: &str = "ply\nformat ascii 1.0\nelement vertex 8\nproperty float x\n\
    property float y\nproperty float z\nelement face 6\nproperty list uchar int vertex_indices\n\
    end_header\n0 0 0\n2 0 0\n2 3 0\n0 3 0\n0 0 4\n2 0 4\n2 3 4\n0 3 4\n\
    4 0 3 2 1\n4 4 5 6 7\n4 0 1 5 4\n4 1 2 6 5\n4 2 3 7 6\n4 3 0 4 7\n";

fn assert_box(screen: &GeometryWorkspace) {
    assert_eq!(screen.state, ScreenState::Populated);
    let mesh = screen.imported_mesh.as_ref().expect("a mesh");
    assert_eq!(mesh.triangles.len(), 12);
    let b = mesh.bounding_box();
    // GEO-03: within 0.001 % of the file's extents (after the workspace's own unit handling,
    // which must not distort the shape: compare ratios between axes).
    let ex = [b.extent(0) as f64, b.extent(1) as f64, b.extent(2) as f64];
    assert!((ex[1] / ex[0] - 1.5).abs() < 1.0e-5, "{ex:?}");
    assert!((ex[2] / ex[0] - 2.0).abs() < 1.0e-5, "{ex:?}");
}

#[test]
fn test_geo_03_obj_reference_loads() {
    let path = scratch("box.obj");
    std::fs::write(&path, BOX_OBJ).unwrap();
    let mut screen = GeometryWorkspace::default();
    screen.import_from_path(&path);
    assert_box(&screen);
    // The OBJ's own coordinates are kept (no unit declared, none chosen): exact extents.
    let b = screen.imported_mesh.as_ref().unwrap().bounding_box();
    for (axis, want) in [2.0_f64, 3.0, 4.0].into_iter().enumerate() {
        assert!(
            (b.extent(axis) as f64 - want).abs() <= want * 1.0e-5,
            "{b:?}"
        );
    }
}

#[test]
fn test_geo_03_ply_reference_loads() {
    let path = scratch("box.PLY");
    std::fs::write(&path, BOX_PLY).unwrap();
    let mut screen = GeometryWorkspace::default();
    screen.import_from_path(&path);
    assert_box(&screen);
}

#[test]
fn test_geo_03_bad_obj_and_ply_name_problem_and_fix() {
    for (name, text, format) in [
        ("bad.obj", "v 0 0 0\nf 1 2 3\n", "OBJ"),
        (
            "bad.ply",
            "ply\nformat ascii 1.0\nelement vertex 3\n",
            "PLY",
        ),
    ] {
        let path = scratch(name);
        std::fs::write(&path, text).unwrap();
        let mut screen = GeometryWorkspace::default();
        screen.import_from_path(&path);
        assert_eq!(screen.state, ScreenState::Error, "{name}");
        assert!(screen.imported_mesh.is_none());
        let shown = screen.error.expect("a banner").display_text();
        assert!(
            shown.starts_with(&format!("Could not import this {format} file:")),
            "{shown}"
        );
        assert!(
            shown.contains(&format!("{format} file, or as STL")),
            "{shown}"
        );
        assert!(
            !shown.contains(path.parent().unwrap().to_str().unwrap()),
            "{shown}"
        );
    }
}
