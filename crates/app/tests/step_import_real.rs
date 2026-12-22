//! GEO-02: a real STEP import through the Geometry Workspace and the `orion-step` helper
//! (OpenCASCADE). Opt-in: set `ORION_STEP_HELPER` to a built helper
//! (`cargo build --release -p step-import --features occt --bin orion-step`); without it the
//! test says so and returns, because the helper is not part of the default workspace build.

use app::project::{Project, Units};
use app::screens::geometry_workspace::{GeometryWorkspace, ScreenState};
use std::path::PathBuf;
use std::process::Command;

fn helper() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os(step_import::HELPER_ENV)?);
    p.is_file().then_some(p)
}

/// TOR-01-Hq4vS8e: a reference STEP assembly (AP242, written in metres) imports into a project
/// in metres with every CAD face, a closed surface, the deviation within the set tolerance, and
/// the report line on the panel.
#[test]
fn test_geo_02_real_step_assembly_imports_through_the_workspace() {
    let Some(helper) = helper() else {
        eprintln!("skipped: set ORION_STEP_HELPER to a built orion-step to run this check");
        return;
    };
    let dir = std::env::temp_dir().join(format!("orion-step-real-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("assembly.step");
    let out = Command::new(&helper)
        .arg("write-reference")
        .arg(&path)
        .args(["--schema", "AP242", "--unit", "M"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let written: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let source_faces = written["faces"].as_u64().unwrap();

    let mut screen = GeometryWorkspace {
        project: Some(Project {
            name: "step".into(),
            units: Units::Meters,
        }),
        ..GeometryWorkspace::default()
    };
    // A "File unit" choice is for unitless STL; it must not rescale a STEP file.
    screen.import_unit = Some(Units::Inches);
    screen.step_tolerance_mm = 0.05;
    screen.import_from_path(&path);
    assert_eq!(
        screen.state,
        ScreenState::Populated,
        "{:?}",
        screen.error.as_ref().map(|e| e.display_text())
    );
    let summary = screen.step_summary.clone().expect("a STEP summary");
    assert_eq!(u64::from(summary.report.faces), source_faces);
    assert!(summary.report.within_tolerance(), "{summary:?}");
    assert_eq!(summary.report.tolerance_mm, 0.05);
    let text = summary.text();
    assert!(
        text.starts_with("STEP AP242 · 16 CAD faces · 4 solids"),
        "{text}"
    );
    assert!(text.contains("within tolerance"), "{text}");
    assert_eq!(screen.watertight_loop_count, 0);

    // Read in millimetres by the reader, converted to the project's metres: the sphere starts
    // at x = -0.125 m and the cylinder ends at x = 0.21 m.
    let bb = screen.imported_mesh.as_ref().unwrap().bounding_box();
    assert!((bb.min[0] - -0.125).abs() < 1e-3, "{bb:?}");
    assert!((bb.max[0] - 0.21).abs() < 1e-3, "{bb:?}");
}

/// ORN-C-003: a STEP file whose solids carry component names (as an OpenVSP export of an
/// AVIDES model does: ACD_Wing, ACD_Fuselage, ...) imports with one wall patch per solid, named
/// as the file names it and covering exactly that solid's triangles. The reference assembly is
/// written by OpenCASCADE and its three solid definitions are given names (the box is placed
/// twice, so its two instances become ACD_Wing and ACD_Wing_2).
#[test]
fn test_orn_c_003_named_step_solids_become_one_patch_each() {
    let Some(helper) = helper() else {
        eprintln!("skipped: set ORION_STEP_HELPER to a built orion-step to run this check");
        return;
    };
    let dir = std::env::temp_dir().join(format!("orion-step-bodies-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("model.stp");
    let out = Command::new(&helper)
        .arg("write-reference")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut text = std::fs::read_to_string(&path).unwrap();
    for name in ["ACD_Wing", "ACD_Fuselage", "ACD_HTail"] {
        assert!(text.contains("MANIFOLD_SOLID_BREP(''"), "{name}");
        text = text.replacen(
            "MANIFOLD_SOLID_BREP(''",
            &format!("MANIFOLD_SOLID_BREP('{name}'"),
            1,
        );
    }
    std::fs::write(&path, text).unwrap();

    let mut screen = GeometryWorkspace {
        project: Some(Project {
            name: "step".into(),
            units: Units::Millimeters,
        }),
        step_tolerance_mm: 0.5,
        ..GeometryWorkspace::default()
    };
    screen.import_from_path(&path);
    assert_eq!(screen.state, ScreenState::Populated);
    let mesh = screen.imported_mesh.as_ref().unwrap();
    let names: Vec<&str> = screen
        .patches
        .patches
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["ACD_Wing", "ACD_Wing_2", "ACD_Fuselage", "ACD_HTail"]
    );
    // Every triangle is in exactly one patch.
    let mut covered: Vec<u32> = screen
        .patches
        .patches
        .iter()
        .flat_map(|p| p.face_indices.iter().copied())
        .collect();
    covered.sort_unstable();
    assert_eq!(
        covered,
        (0..mesh.triangles.len() as u32).collect::<Vec<_>>()
    );
    // Each patch is one body: the box instances are 100 x 50 x 20 mm boxes 120 mm apart in y,
    // the fuselage (cylinder) lies at x 190..210, the tail (sphere) at x -125..-75.
    let span = |name: &str, axis: usize| {
        let p = screen
            .patches
            .patches
            .iter()
            .find(|p| p.name == name)
            .unwrap();
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for &f in &p.face_indices {
            for &v in &mesh.triangles[f as usize] {
                let c = mesh.vertices[v as usize][axis];
                lo = lo.min(c);
                hi = hi.max(c);
            }
        }
        (lo, hi)
    };
    let close = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.6 && (a.1 - b.1).abs() < 0.6;
    assert!(
        close(span("ACD_Wing", 1), (0.0, 50.0)),
        "{:?}",
        span("ACD_Wing", 1)
    );
    assert!(
        close(span("ACD_Wing_2", 1), (120.0, 170.0)),
        "{:?}",
        span("ACD_Wing_2", 1)
    );
    assert!(
        close(span("ACD_Fuselage", 0), (190.0, 210.0)),
        "{:?}",
        span("ACD_Fuselage", 0)
    );
    assert!(
        close(span("ACD_HTail", 0), (-125.0, -75.0)),
        "{:?}",
        span("ACD_HTail", 0)
    );
}

/// GEO-03: a reference IGES file (two 100 x 50 x 20 mm boxes, the second 120 mm along y) imports
/// through the Geometry Workspace and the helper, in a project in millimetres, with its bounding
/// box within 0.001 % and the panel line naming IGES.
#[test]
fn test_geo_03_real_iges_file_imports_through_the_workspace() {
    let Some(helper) = helper() else {
        eprintln!("skipped: set ORION_STEP_HELPER to a built orion-step to run this check");
        return;
    };
    let dir = std::env::temp_dir().join(format!("orion-iges-real-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("boxes.igs");
    let out = Command::new(&helper)
        .arg("write-reference")
        .arg(&path)
        .args(["--schema", "IGES"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut screen = GeometryWorkspace {
        project: Some(Project {
            name: "iges".into(),
            units: Units::Millimeters,
        }),
        ..GeometryWorkspace::default()
    };
    screen.import_unit = Some(Units::Inches);
    screen.import_from_path(&path);
    assert_eq!(
        screen.state,
        ScreenState::Populated,
        "{:?}",
        screen.error.as_ref().map(|e| e.display_text())
    );
    let summary = screen.step_summary.clone().expect("a CAD summary");
    assert!(summary.iges);
    assert!(
        summary.text().starts_with("IGES · 12 CAD faces"),
        "{}",
        summary.text()
    );
    let bb = screen.imported_mesh.as_ref().unwrap().bounding_box();
    for (a, (lo, hi)) in [(0.0, 100.0), (0.0, 170.0), (0.0, 20.0)]
        .into_iter()
        .enumerate()
    {
        let tol = (hi - lo) * 1.0e-5;
        assert!((bb.min[a] as f64 - lo).abs() <= tol, "{bb:?}");
        assert!((bb.max[a] as f64 - hi).abs() <= tol, "{bb:?}");
    }
}
