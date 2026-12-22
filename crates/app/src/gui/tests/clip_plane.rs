//! GEO-14: the clip plane in the Geometry screen's 3D view. A plane through the centre of a
//! sphere shows a circle; the plane's panel is reachable; the viewport's shader, which cuts the
//! model away on one side, is valid WGSL.

use super::*;
use crate::viewport::ClipPlane;

fn sphere_app(label: &str) -> (PathBuf, OrionApp, egui::Context) {
    let dir = unique_dir(label);
    let mut app = test_app();
    project_in(
        &mut app,
        &dir,
        "Clip Sphere",
        crate::project::Units::Millimeters,
    );
    let stl = dir.join("sphere.stl");
    geometry::stl::write(&geometry::fixtures::icosphere(5.0, 4), &stl).unwrap();
    app.with_undo_snapshot(|app| app.geometry.import_from_path(&stl));
    app.active_tab = 0;
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![]);
    }
    (dir, app, ctx)
}

/// GEO-14: with the plane on and through the middle of a sphere, the 3D view cuts the high side
/// away and outlines the cut with one closed circle of the sphere's radius.
#[test]
fn test_geo_14_clip_plane_through_a_sphere_shows_a_circle() {
    let (dir, mut app, ctx) = sphere_app("geo14-circle");
    // Off: nothing cut, nothing outlined.
    assert_eq!(app.geometry.view.clip_plane(), None);
    assert!(app.geometry.view.outlines().is_empty());

    app.geometry.clip_enabled = true;
    app.geometry.clip_axis = 2;
    app.geometry.clip_fraction = 0.5;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    let plane = app.geometry.view.clip_plane().expect("the plane is on");
    assert_eq!(plane.axis, 2);
    assert!(
        plane.offset.abs() < 1e-3,
        "the middle of the sphere: {}",
        plane.offset
    );
    // The shader's own test, on the sphere's poles: the high side goes, the low side stays.
    assert!(ClipPlane::cuts(Some(plane), [0.0, 0.0, 5.0]));
    assert!(!ClipPlane::cuts(Some(plane), [0.0, 0.0, -5.0]));

    let outlines = app.geometry.view.outlines();
    assert_eq!(outlines.len(), 1, "one outline");
    let points = &outlines[0].0;
    assert!(points.len() > 30);
    assert_eq!(points.first(), points.last(), "the circle is closed");
    for p in points {
        assert!(p[2].abs() < 1e-3, "in the plane");
        let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
        assert!((r - 5.0).abs() < 0.05, "radius {r}");
    }

    // The other side.
    app.geometry.clip_flip = true;
    frame(&ctx, &mut app, vec![]);
    let plane = app.geometry.view.clip_plane().unwrap();
    assert!(!ClipPlane::cuts(Some(plane), [0.0, 0.0, 5.0]));
    assert!(ClipPlane::cuts(Some(plane), [0.0, 0.0, -5.0]));

    // Off again.
    app.geometry.clip_enabled = false;
    frame(&ctx, &mut app, vec![]);
    assert_eq!(app.geometry.view.clip_plane(), None);
    assert!(app.geometry.view.outlines().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// GEO-14: the panel's controls are on screen, and the section line says what was cut.
#[test]
fn test_geo_14_clip_panel_names_its_controls_and_the_section() {
    WINDOW_SIZE.with(|s| s.set(TALL_WINDOW));
    let (dir, mut app, ctx) = sphere_app("geo14-panel");
    app.geometry.clip_enabled = true;
    let output = frames_until_visible(&ctx, &mut app, &["Show clip plane", "Plane normal"]);
    let texts = text_list(&output);
    for wanted in [
        "Show clip plane",
        "Plane normal",
        "Position",
        "Cut the other side",
    ] {
        assert!(texts.iter().any(|t| t == wanted), "{wanted}: {texts:?}");
    }
    assert!(
        texts.iter().any(|t| t == "Section outline: 1 loop"),
        "{texts:?}"
    );
    // The plane at the far end of the model is where it touches the model's last point.
    app.geometry.clip_axis = 0;
    app.geometry.clip_fraction = 1.0;
    let offset = app.geometry.clip_offset().unwrap();
    assert!((offset - 5.0).abs() < 1e-3, "{offset}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// GEO-14: moving the plane changes the outline's radius as a sphere's section does.
#[test]
fn test_geo_14_moving_the_plane_shrinks_the_circle() {
    let (dir, mut app, ctx) = sphere_app("geo14-move");
    app.geometry.clip_enabled = true;
    app.geometry.clip_axis = 0;
    let mut previous = f32::MAX;
    for fraction in [0.5f32, 0.65, 0.8, 0.9] {
        app.geometry.clip_fraction = fraction;
        frame(&ctx, &mut app, vec![]);
        let offset = app.geometry.clip_offset().unwrap();
        let outlines = app.geometry.view.outlines();
        assert_eq!(outlines.len(), 1, "fraction {fraction}");
        let expected = (25.0 - offset * offset).sqrt();
        for p in &outlines[0].0 {
            let r = (p[1] * p[1] + p[2] * p[2]).sqrt();
            assert!(
                (r - expected).abs() < 0.1,
                "fraction {fraction}: {r} vs {expected}"
            );
        }
        assert!(
            expected < previous,
            "the circle shrinks as the plane moves out"
        );
        previous = expected;
    }
    let _ = std::fs::remove_dir_all(&dir);
}
