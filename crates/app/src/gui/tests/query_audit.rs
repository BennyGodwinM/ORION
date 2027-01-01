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

/// The values of cell `cell` in a binary `volScalarField` or `volVectorField` file, read here
/// from the bytes so the check does not lean on ORION's own reader.
fn binary_cell_value(path: &std::path::Path, cell: usize, components: usize) -> Vec<f64> {
    let bytes = std::fs::read(path).unwrap();
    let find = |from: usize, what: &[u8]| {
        from + bytes[from..]
            .windows(what.len())
            .position(|w| w == what)
            .unwrap_or_else(|| panic!("{} not found", String::from_utf8_lossy(what)))
    };
    let field = find(0, b"internalField");
    let open = find(field, b"(");
    let start = open + 1 + cell * components * 8;
    (0..components)
        .map(|c| f64::from_le_bytes(bytes[start + 8 * c..start + 8 * c + 8].try_into().unwrap()))
        .collect()
}

/// UIX-35 on a real result (opt-in, `ORION_UIX35_CASE=<case>`): the motorBike tunnel meshed to
/// 10 million cells or more, solved with OpenFOAM and written in binary. Ten points on the
/// tunnel's inlet, sides and top are clicked; each query shows the point within 0.001 mm and
/// that cell's p and Ux within 0.01 percent of the case file, in under 200 ms a click.
#[test]
#[ignore = "needs ORION_UIX35_CASE (a solved binary case of 10 million cells or more)"]
fn test_uix_35_ten_points_on_a_ten_million_cell_motorbike() {
    let case_dir =
        std::path::PathBuf::from(std::env::var("ORION_UIX35_CASE").expect("set ORION_UIX35_CASE"));
    let latest = std::fs::read_dir(&case_dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .max()
        .expect("a result time");
    let (dir, _, mut app, ctx) = s05_app("uix35-real");
    record_run(
        &mut app,
        &case_dir,
        run_control::history::RunStatusRecord::Converged,
        Some(latest),
    );
    app.run_monitoring.case_dir = case_dir.clone();
    // The Results screen shows the Mesh screen's case.
    app.mesh.case_dir = case_dir.clone();
    let opened = std::time::Instant::now();
    // Not `open_s05`: it gives the loader 30 seconds, and this one reads 10 million cells.
    let output = settled_with(&ctx, &mut app, TALL_WINDOW, &[S05_TAB]);
    click_text_at(&ctx, &mut app, TALL_WINDOW, &output, S05_TAB);
    assert_eq!(app.active_tab, 4, "the Results tab did not open");
    while app.post_processing.state != crate::screens::post_processing::ScreenState::Populated {
        use crate::screens::post_processing::ScreenState;
        let state = app.post_processing.state;
        assert!(
            state != ScreenState::Error && opened.elapsed().as_secs() < 900,
            "the result did not open: {state:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(200));
        frame(&ctx, &mut app, vec![]);
    }
    // PST-16, on the application's own open path: under 30 seconds and under 4 GB, measured
    // here before the mesh is loaded for clicking (that is the query's own memory).
    let took_to_open = opened.elapsed();
    let peak = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            let line = status.lines().find_map(|l| l.strip_prefix("VmHWM:"))?;
            line.trim()
                .trim_end_matches("kB")
                .trim()
                .parse::<u64>()
                .ok()
        })
        .map(|kb| kb / 1024);
    println!("result opened in {took_to_open:?}; peak memory {peak:?} MB");
    assert!(
        took_to_open.as_secs() < 30,
        "the open took {took_to_open:?}"
    );
    assert!(
        peak.is_none_or(|mb| mb < 4096),
        "opening the result used {peak:?} MB"
    );
    app.mesh.case_dir = case_dir.clone();
    app.mesh.length_unit = Some(meshing::case_writer::LengthUnit::Metre);
    app.mesh.state = MeshScreenState::Populated;
    let topology = app.mesh.pick_topology().expect("the case's mesh loads");
    let cells = topology.n_cells();
    assert!(cells >= 10_000_000, "only {cells} cells");
    println!("{cells} cells");
    let scene = PickScene::new(
        geometry::mesh::TriangleMesh {
            vertices: Vec::new(),
            triangles: Vec::new(),
        },
        &[],
        Some(CellScene::new(topology)),
    );
    // (the point on the tunnel's boundary, the direction of the click). The tunnel is
    // x -5..15, y -4..4, z 0..8 m; the numbers are exact in binary.
    let points: [([f32; 3], [f32; 3]); 10] = [
        ([-3.125, -2.0625, 8.0], [0.0, 0.0, -1.0]),
        ([0.375, 0.5625, 8.0], [0.0, 0.0, -1.0]),
        ([4.8125, 1.9375, 8.0], [0.0, 0.0, -1.0]),
        ([12.6875, -3.3125, 8.0], [0.0, 0.0, -1.0]),
        ([-1.5625, 4.0, 1.4375], [0.0, -1.0, 0.0]),
        ([2.1875, 4.0, 5.0625], [0.0, -1.0, 0.0]),
        ([7.3125, -4.0, 0.8125], [0.0, 1.0, 0.0]),
        ([-5.0, -0.4375, 0.9375], [1.0, 0.0, 0.0]),
        ([-5.0, 2.6875, 3.5625], [1.0, 0.0, 0.0]),
        ([15.0, 0.1875, 0.6875], [-1.0, 0.0, 0.0]),
    ];
    let time_dir = case_dir.join(latest.to_string());
    for (point, direction) in points {
        let from = [0, 1, 2].map(|a| point[a] - 3.0 * direction[a]);
        let started = std::time::Instant::now();
        let selection = scene
            .pick_ray(PickMode::Cell, from, direction)
            .unwrap_or_else(|e| panic!("{point:?}: {e}"));
        let Picked::Cell(cell) = selection.picked else {
            panic!("{point:?}: {:?}", selection.picked);
        };
        let rows = app.query_rows(&selection);
        let took = started.elapsed();
        let text = crate::cell_query::rows_text(&rows);
        assert_eq!(rows.len(), 6, "the six items\n{text}");
        let got = triple(&text, "Coordinates");
        let off = (0..3)
            .map(|a| (got[a] - f64::from(point[a])).abs())
            .fold(0.0, f64::max);
        assert!(off < 1e-6, "{point:?}: coordinates {got:?}\n{text}");
        let want_p = binary_cell_value(&time_dir.join("p"), cell, 1)[0];
        let want_ux = binary_cell_value(&time_dir.join("U"), cell, 3)[0];
        let (got_p, got_ux) = (field_number(&text, "p"), field_number(&text, "U"));
        let percent = |got: f64, want: f64| ((got - want) / want).abs() * 100.0;
        println!(
            "cell {cell} at {point:?}: off {off:.1e} m, p {got_p} ({:.4}%), Ux {got_ux} ({:.4}%), {took:?}",
            percent(got_p, want_p),
            percent(got_ux, want_ux)
        );
        assert!(took.as_millis() < 200, "the query took {took:?}");
        assert!(
            percent(got_p, want_p) < 0.01,
            "p {got_p} vs {want_p}\n{text}"
        );
        assert!(
            percent(got_ux, want_ux) < 0.01,
            "Ux {got_ux} vs {want_ux}\n{text}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}
