//! Issue #53: what feeds the GUI's Log panel, with the real (global) subscriber the app
//! installs at startup. A test binary of its own, with one test, so no other test's tracing
//! state can interfere.

use app::screens::geometry_workspace::GeometryWorkspace;

/// Issue #53 — Given the app's logging is initialised as at startup, When a geometry is
/// imported and repaired on S-01, Then the lines the Log panel shows include the startup line,
/// the import (file name, triangle count, open-edge loops) and the repair, in that order.
#[test]
fn test_issue_53_import_and_repair_reach_the_log_panel() {
    app::logging::init();
    let dir = std::env::temp_dir().join(format!("orion-log-panel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let stl = dir.join("two_parts.stl");
    std::fs::write(
        &stl,
        geometry::fixtures::two_overlapping_parts_with_gaps_stl(),
    )
    .unwrap();

    let mut screen = GeometryWorkspace::default();
    screen.import_from_path(&stl);
    let loops = screen.watertight_loop_count;
    assert!(loops > 0, "the fixture has open-edge loops to repair");
    screen.begin_repair();
    while !screen.poll_repair() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let lines = app::logging::recent_lines();
    let position = |prefix: &str| {
        lines
            .iter()
            .position(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("no line starting {prefix:?} in {lines:#?}"))
    };
    let started = position(&format!(
        "INFO ORION v{} starting",
        env!("CARGO_PKG_VERSION")
    ));
    let imported = position("INFO geometry: imported two_parts.stl (");
    let repaired = position("INFO geometry: repaired ");
    assert!(started < imported && imported < repaired, "{lines:#?}");
    assert!(
        lines[imported].ends_with(&format!(
            "{})",
            app::screens::geometry_workspace::open_edge_loops_text(loops)
        )),
        "{}",
        lines[imported]
    );
    let _ = std::fs::remove_dir_all(dir);
}
