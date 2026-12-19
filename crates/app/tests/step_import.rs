//! GEO-02: STEP import through the Geometry Workspace, without the OpenCASCADE helper. The
//! helper's absence and a file that is not STEP each give an error that names the fix.
//! (`step_import_real.rs` runs the real helper.)

use app::screens::geometry_workspace::{GeometryWorkspace, ScreenState};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-step-app-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

const MINIMAL_STEP: &str = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\n\
    ENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";

/// TOR-01-Hq4vS8e: with no STEP reader installed beside ORION, a STEP import says so and names
/// the fix (reinstall, or import STL), instead of failing silently or as "unsupported".
#[test]
fn test_geo_02_missing_helper_names_the_fix() {
    // This test binary runs alone in its process, so the variable reaches no other test.
    std::env::set_var(step_import::HELPER_ENV, scratch("no-such-helper"));
    let path = scratch("part.step");
    std::fs::write(&path, MINIMAL_STEP).unwrap();
    let mut screen = GeometryWorkspace::default();
    screen.import_from_path(&path);
    assert_eq!(screen.state, ScreenState::Error);
    let text = screen.error.expect("an error banner").display_text();
    assert!(
        text.starts_with("Could not import this STEP file: the STEP reader"),
        "{text}"
    );
    assert!(text.contains("Reinstall ORION"), "{text}");
    assert!(text.contains("STL"), "{text}");
}

/// TOR-01-Hq4vS8e: a `.step` file that is not STEP data is refused before the CAD kernel runs.
#[test]
fn test_geo_02_a_file_that_is_not_step_names_the_fix() {
    let path = scratch("fake.stp");
    std::fs::write(&path, "solid fake\nendsolid fake\n").unwrap();
    let mut screen = GeometryWorkspace::default();
    screen.import_from_path(&path);
    assert_eq!(screen.state, ScreenState::Error);
    let text = screen.error.expect("an error banner").display_text();
    assert!(
        text.starts_with("Could not import this STEP file: the file is not STEP data"),
        "{text}"
    );
    assert!(text.contains("AP203, AP214 or AP242"), "{text}");
}

/// TOR-01-Hq4vS8e: the STEP tolerance field is labelled, starts at 0.1 mm, and is drawn on the
/// Empty state through the same function `gui.rs` calls.
#[test]
fn test_geo_02_tolerance_field_is_labelled_with_a_default() {
    let mut screen = GeometryWorkspace::default();
    assert_eq!(screen.step_tolerance_mm, step_import::DEFAULT_TOLERANCE_MM);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| screen.render_step_tolerance(ui));
    });
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| screen.render_step_tolerance(ui));
    });
    let update = out
        .platform_output
        .accesskit_update
        .expect("an accessibility tree");
    let labelled = update.nodes.iter().any(|(_, node)| {
        node.labelled_by().iter().any(|id| {
            update
                .nodes
                .iter()
                .any(|(nid, n)| nid == id && n.name() == Some("STEP tolerance"))
        })
    });
    assert!(
        labelled,
        "the tolerance field is labelled \"STEP tolerance\""
    );
}
