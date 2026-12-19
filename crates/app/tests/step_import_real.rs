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
