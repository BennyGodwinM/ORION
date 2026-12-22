//! UIX-09: each zone type shows in the 3D view with the correct size and position. Every kind of
//! zone the user can set (box, sphere, cylinder, closed surface, surface-offset shells and the
//! rotating zone; the base grid has its MSH-08 test) is typed on the Mesh Workspace; after a real frame the lines the
//! 3D view holds are measured: their extent (size) and their centre (position) match what was
//! typed within 0.01 percent.

use super::*;
use crate::screens::mesh_resolution::ZoneKind;

/// The extent and the centre of everything the 3D view is drawing as zone outlines.
fn drawn(app: &OrionApp) -> Option<([f64; 3], [f64; 3])> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for (points, _) in app.viewport.outlines() {
        for p in points {
            for k in 0..3 {
                min[k] = min[k].min(f64::from(p[k]));
                max[k] = max[k].max(f64::from(p[k]));
            }
        }
    }
    (min[0].is_finite()).then(|| {
        (
            [0, 1, 2].map(|k| max[k] - min[k]),
            [0, 1, 2].map(|k| (max[k] + min[k]) / 2.0),
        )
    })
}

/// 0.01 percent of the larger size, the tolerance for both the size and the position.
fn within(got: [f64; 3], want: [f64; 3], scale: f64) -> bool {
    got.iter()
        .zip(want)
        .all(|(g, w)| (g - w).abs() <= scale * 1e-4)
}

fn text(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

/// A Mesh Workspace app with the unit cube imported (metres), settled on the Mesh tab.
fn mesh_app(label: &str) -> (PathBuf, OrionApp, egui::Context) {
    let dir = unique_dir(label);
    let mut app = test_app();
    project_in(&mut app, &dir, "Zone Study", crate::project::Units::Meters);
    let stl = dir.join("cube.stl");
    std::fs::write(&stl, closed_cube_stl()).unwrap();
    app.geometry.import_from_path(&stl);
    app.active_tab = 1;
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![]);
    }
    (dir, app, ctx)
}

fn settle(ctx: &egui::Context, app: &mut OrionApp) {
    for _ in 0..3 {
        frame(ctx, app, vec![]);
    }
}

#[test]
fn test_uix_09_each_zone_type_shows_at_its_size_and_position() {
    let (dir, mut app, ctx) = mesh_app("uix09-zones");
    assert!(
        drawn(&app).is_none(),
        "nothing is drawn before a zone is set"
    );

    // A box: 4 x 2 x 1 m with its centre at (3, -1, 0.5).
    app.mesh.resolution.add_zone(ZoneKind::Box);
    app.mesh.resolution.zones[0].coordinates = text(&["1", "-2", "0", "5", "0", "1"]);
    settle(&ctx, &mut app);
    let (size, centre) = drawn(&app).expect("the box is drawn");
    assert!(within(size, [4.0, 2.0, 1.0], 4.0), "box size {size:?}");
    assert!(within(centre, [3.0, -1.0, 0.5], 4.0), "box at {centre:?}");

    // A sphere: radius 1.5 m at (-2, 1, 3).
    app.mesh.resolution.zones.clear();
    app.mesh.resolution.add_zone(ZoneKind::Sphere);
    app.mesh.resolution.zones[0].coordinates = text(&["-2", "1", "3"]);
    app.mesh.resolution.zones[0].radius = "1.5".into();
    settle(&ctx, &mut app);
    let (size, centre) = drawn(&app).expect("the sphere is drawn");
    assert!(within(size, [3.0, 3.0, 3.0], 3.0), "sphere size {size:?}");
    assert!(
        within(centre, [-2.0, 1.0, 3.0], 3.0),
        "sphere at {centre:?}"
    );

    // A cylinder along y: from (0, 1, 0) to (0, 5, 0), radius 0.5 m.
    app.mesh.resolution.zones.clear();
    app.mesh.resolution.add_zone(ZoneKind::Cylinder);
    app.mesh.resolution.zones[0].coordinates = text(&["0", "1", "0", "0", "5", "0"]);
    app.mesh.resolution.zones[0].radius = "0.5".into();
    settle(&ctx, &mut app);
    let (size, centre) = drawn(&app).expect("the cylinder is drawn");
    assert!(within(size, [1.0, 4.0, 1.0], 4.0), "cylinder size {size:?}");
    assert!(
        within(centre, [0.0, 3.0, 0.0], 4.0),
        "cylinder at {centre:?}"
    );

    // A closed surface: the file's own bounds (here the unit cube moved to nothing: the same
    // cube file as the geometry), drawn at the surface's position.
    app.mesh.resolution.zones.clear();
    app.mesh.resolution.add_zone(ZoneKind::ClosedSurface);
    let zone_stl = dir.join("zone.stl");
    std::fs::write(&zone_stl, closed_cube_stl()).unwrap();
    app.mesh.resolution.set_zone_source(0, zone_stl);
    settle(&ctx, &mut app);
    let (size, centre) = drawn(&app).expect("the closed surface is drawn");
    assert!(within(size, [1.0, 1.0, 1.0], 1.0), "surface size {size:?}");
    assert!(
        within(centre, [0.5, 0.5, 0.5], 1.0),
        "surface at {centre:?}"
    );

    // The rotating zone: axis z through (1, 2, 3), 2 m long, radius 0.75 m.
    app.mesh.resolution.zones.clear();
    app.mesh.rotor_enabled = true;
    let fields = &mut app.mesh.rotor_fields.text;
    for (i, v) in ["rotor", "1", "2", "3", "0", "0", "1", "0.75", "2", "300"]
        .iter()
        .enumerate()
    {
        fields[i] = v.to_string();
    }
    settle(&ctx, &mut app);
    let (size, centre) = drawn(&app).expect("the rotating zone is drawn");
    assert!(within(size, [1.5, 1.5, 2.0], 2.0), "rotor size {size:?}");
    assert!(within(centre, [1.0, 2.0, 3.0], 2.0), "rotor at {centre:?}");

    // A rotating zone along x, its axis not along z: the cylinder follows the axis.
    let fields = &mut app.mesh.rotor_fields.text;
    for (i, v) in ["4", "5", "6", "1", "0", "0"].iter().enumerate() {
        fields[i + 1] = v.to_string();
    }
    settle(&ctx, &mut app);
    let (size, centre) = drawn(&app).expect("the x-axis rotor is drawn");
    assert!(within(size, [2.0, 1.5, 1.5], 2.0), "rotor size {size:?}");
    assert!(within(centre, [4.0, 5.0, 6.0], 6.0), "rotor at {centre:?}");

    // Switched off, the zone is not drawn.
    app.mesh.rotor_enabled = false;
    settle(&ctx, &mut app);
    assert!(drawn(&app).is_none());
    let _ = std::fs::remove_dir_all(dir);
}

/// UIX-09: the surface-offset shells show at the body's bounds grown by their distance.
#[test]
fn test_uix_09_shells_show_at_their_size_and_position() {
    let (dir, mut app, ctx) = mesh_app("uix09-shells");
    let res = &mut app.mesh.resolution;
    res.shells_on = true;
    res.shell_inner = "0.25".into();
    res.shell_ratio = "2".into();
    res.shell_count = "1".into();
    settle(&ctx, &mut app);
    // The unit cube with a 0.25 m shell: 1.5 m each way, centred on the cube's centre.
    let (size, centre) = drawn(&app).expect("the shell is drawn");
    assert!(within(size, [1.5; 3], 1.5), "shell size {size:?}");
    assert!(within(centre, [0.5; 3], 1.5), "shell at {centre:?}");
    let _ = std::fs::remove_dir_all(dir);
}
