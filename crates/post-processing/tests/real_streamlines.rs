//! PST-03 (streamlines), opt-in: on a real OpenFOAM case's latest time, traces forward
//! streamlines of U from a seed line and prints each line's length and end point. Defaults fit
//! pitzDaily (seeds across the inlet at x = -0.02, z = 0); `ORION_REAL_STREAM_SEEDS=
//! "ax,ay,az,bx,by,bz,n"` sets the seed line. Each line is compared where it crosses the planes
//! x = 0, 0.1, 0.2 and 0.28 (pitzDaily runs along x to its outlet at 0.29): with
//! `ORION_REAL_STREAM_EXPECT` (a comma list of the crossing y values, line by line, from an
//! independent ParaView/VTK calculation: `vtkCellDataToPointData` then `vtkStreamTracer`,
//! forward, Runge-Kutta 4-5, maximum error 1e-9) each must agree within 0.1 percent of the
//! mesh's extent along y. The crossings are compared, not the line lengths, because VTK ends a
//! line at its last point inside the mesh (up to one step short of the boundary) while ORION
//! ends it on the boundary.
//! Run with `ORION_REAL_STREAM_CASE=<case> cargo test -p post-processing --test real_streamlines -- --ignored --nocapture`.

use post_processing::streamlines::{seed_line, streamlines, Direction, StreamlineOptions};
use post_processing::vtk_export::ExportMesh;
use std::sync::atomic::AtomicBool;

/// Planes x = const where each line's crossing point is compared.
const STATIONS: [f64; 4] = [0.0, 0.1, 0.2, 0.28];

/// Where the polyline first crosses the plane x = `x`, linearly interpolated.
fn crossing(points: &[[f64; 3]], x: f64) -> Option<[f64; 3]> {
    points.windows(2).find_map(|w| {
        let (a, b) = (w[0], w[1]);
        if (a[0] - x) * (b[0] - x) <= 0.0 && a[0] != b[0] {
            let t = (x - a[0]) / (b[0] - a[0]);
            Some([0, 1, 2].map(|i| a[i] + t * (b[i] - a[i])))
        } else {
            None
        }
    })
}

#[test]
#[ignore = "needs a real OpenFOAM case with results (ORION_REAL_STREAM_CASE)"]
fn real_streamline_lengths_match_the_independent_values() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_STREAM_CASE").expect("set ORION_REAL_STREAM_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let cells = loaded.poly_mesh.cell_centers.len();
    let u = loaded
        .fields
        .vector_values("U", cells)
        .expect("the case has a U field");
    let mesh = ExportMesh::load(&case).expect("the mesh loads");
    let spec: Vec<f64> = std::env::var("ORION_REAL_STREAM_SEEDS")
        .unwrap_or_else(|_| "-0.02,0.002,0,-0.02,0.024,0,10".into())
        .split(',')
        .map(|t| t.trim().parse().expect("a number"))
        .collect();
    let seeds = seed_line(
        [spec[0], spec[1], spec[2]],
        [spec[3], spec[4], spec[5]],
        spec[6] as usize,
    );
    let opts = StreamlineOptions {
        max_steps: 20_000,
        direction: Direction::Forward,
    };
    let lines = streamlines(&mesh, &u, &seeds, &opts).expect("streamlines");
    let mut got = Vec::new();
    for l in &lines {
        let end = l.points.last().copied().unwrap_or([f64::NAN; 3]);
        println!(
            "seed {:?} points {} length {:.12e} end ({:.9e}, {:.9e}, {:.9e}) stop {:?}",
            l.seed,
            l.points.len(),
            l.length(),
            end[0],
            end[1],
            end[2],
            l.stop
        );
        let ys: Vec<f64> = STATIONS
            .iter()
            .map(|&x| crossing(&l.points, x).map_or(f64::NAN, |p| p[1]))
            .collect();
        println!("  y at x = {STATIONS:?}: {ys:?}");
        got.extend(ys);
    }
    if let Ok(expect) = std::env::var("ORION_REAL_STREAM_EXPECT") {
        let want: Vec<f64> = expect
            .split(',')
            .map(|t| t.trim().parse().expect("a number"))
            .collect();
        assert_eq!(want.len(), got.len(), "lines x stations");
        let (lo, hi) = mesh
            .points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[1]), hi.max(p[1]))
            });
        let extent = hi - lo;
        let mut worst = 0.0_f64;
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            let error = (g - w).abs() / extent;
            worst = worst.max(error);
            assert!(
                error <= 1e-3,
                "line {} at x = {}: ORION y {g} vs independent {w} ({:.3} percent of the {extent} m extent)",
                i / STATIONS.len(),
                STATIONS[i % STATIONS.len()],
                100.0 * error
            );
        }
        println!(
            "PST-03 streamlines: {} crossings, largest difference {:.2e} percent of the {extent:.4} m extent along y",
            got.len(),
            100.0 * worst
        );
    }
}
