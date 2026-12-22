//! UIX-35: a click on 10 known points of a solved case opens the query panel with coordinates
//! within 0.001 mm of the point and field values within 0.01 percent of the case file.

use super::*;
use crate::picking::{CellScene, PickMode, PickScene, Picked};

/// The number after `name = ` in a panel's "Field values" text.
fn field_number(text: &str, name: &str) -> f64 {
    let after = text
        .split(&format!("{name} = "))
        .nth(1)
        .unwrap_or_else(|| panic!("{name} is not in {text:?}"));
    after
        .trim_start_matches('(')
        .split([' ', ',', ')', ';'])
        .next()
        .unwrap()
        .parse()
        .unwrap_or_else(|_| panic!("{after:?}"))
}

/// The three numbers of "(x, y, z) unit" after `label: `.
fn triple(text: &str, label: &str) -> [f64; 3] {
    let line = text
        .lines()
        .find(|l| l.starts_with(&format!("{label}: ")))
        .unwrap_or_else(|| panic!("no {label} in {text}"));
    let inner = line.split('(').nth(1).unwrap().split(')').next().unwrap();
    let v: Vec<f64> = inner
        .split(',')
        .map(|n| n.trim().parse().unwrap())
        .collect();
    [v[0], v[1], v[2]]
}

#[test]
fn test_uix_35_ten_known_points_read_back_their_coordinates_and_the_case_files_values() {
    use crate::screens::post_processing::fixtures::{linear_p, linear_u};
    let (dir, case_dir, mut app, ctx) = s05_app("uix35-points");
    write_reference_case(&case_dir);
    record_run(
        &mut app,
        &case_dir,
        run_control::history::RunStatusRecord::Converged,
        Some(100),
    );
    app.run_monitoring.case_dir = case_dir.clone();
    open_s05(&ctx, &mut app, &[]);
    assert_eq!(
        app.post_processing.state,
        crate::screens::post_processing::ScreenState::Populated
    );
    app.mesh.case_dir = case_dir.clone();
    app.mesh.length_unit = Some(meshing::case_writer::LengthUnit::Metre);
    app.mesh.state = MeshScreenState::Populated;
    let topology = app.mesh.pick_topology().expect("the case's mesh loads");
    let scene = PickScene::new(
        geometry::mesh::TriangleMesh {
            vertices: Vec::new(),
            triangles: Vec::new(),
        },
        &[],
        Some(CellScene::new(topology)),
    );
    // The 5 x 2 x 1 grid of unit cells: cell (i, j) has its centre at (i + 0.5, j + 0.5, 0.5).
    // Ten points of the top face, dropped on from above, with fractions that are not round.
    let points: [(usize, usize, f64, f64); 10] = [
        (0, 0, 0.125, 0.0625),
        (1, 0, 1.375, 0.5),
        (2, 0, 2.8125, 0.9375),
        (3, 0, 3.0001, 0.3333),
        (4, 0, 4.9999, 0.6667),
        (0, 1, 0.5, 1.25),
        (1, 1, 1.0625, 1.875),
        (2, 1, 2.4375, 1.5),
        (3, 1, 3.7, 1.0001),
        (4, 1, 4.5, 1.9999),
    ];
    for (i, j, x, y) in points {
        let selection = scene
            .pick_ray(PickMode::Cell, [x as f32, y as f32, 9.0], [0.0, 0.0, -1.0])
            .unwrap_or_else(|e| panic!("({x}, {y}): {e}"));
        let cell = i + 5 * j;
        assert_eq!(selection.picked, Picked::Cell(cell), "({x}, {y})");
        let rows = app.query_rows(&selection);
        let text = crate::cell_query::rows_text(&rows);
        // The coordinates: within 0.001 mm = 1e-6 m of the clicked point (z = the top face).
        let got = triple(&text, "Coordinates");
        for (g, w) in got.iter().zip([x, y, 1.0]) {
            assert!(
                (g - w).abs() < 1e-6,
                "({x}, {y}): coordinates {got:?}\n{text}"
            );
        }
        // The field values: the case file holds the cell-centre values; the panel shows them to
        // within 0.01 percent.
        let centre = [i as f64 + 0.5, j as f64 + 0.5, 0.5];
        let want_p = linear_p(centre);
        let got_p = field_number(&text, "p");
        assert!(
            ((got_p - want_p) / want_p).abs() < 1e-4,
            "({x}, {y}): p {got_p} vs {want_p}\n{text}"
        );
        let want_u = linear_u(centre);
        let got_u = field_number(&text, "U");
        assert!(
            ((got_u - want_u[0]) / want_u[0]).abs() < 1e-4,
            "({x}, {y}): Ux {got_u} vs {}\n{text}",
            want_u[0]
        );
        assert_eq!(rows.len(), 6, "the six items");
    }
    let _ = std::fs::remove_dir_all(dir);
}
