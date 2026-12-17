//! PST-03 (volume rendering), opt-in: builds the voxel grid of a real OpenFOAM case's p field,
//! prints how much of the mesh's bounding box the grid fills, and, with
//! `ORION_REAL_VOLUME_EXPECT=<mesh volume>` (an independent value, e.g. the sum of VTK cell
//! volumes), checks that the filled voxels' volume agrees within 5 percent. With
//! `ORION_REAL_VOLUME_PPM=<file>` the rendered picture is written as a PPM for a look.
//! Run with `ORION_REAL_VOLUME_CASE=<case> cargo test -p post-processing --test real_volume -- --ignored --nocapture`.

use post_processing::volume_render::{build_grid, render, OpacityMode, Transfer};
use post_processing::vtk_export::ExportMesh;
use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a real OpenFOAM case with results (ORION_REAL_VOLUME_CASE)"]
fn real_volume_grid_fills_the_mesh_volume() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_VOLUME_CASE").expect("set ORION_REAL_VOLUME_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let cells = loaded.poly_mesh.cell_centers.len();
    let p = loaded.fields.scalar_values("p", cells).expect("p exists");
    let mesh = ExportMesh::load(&case).expect("the mesh loads");
    for resolution in [48, 96] {
        let started = std::time::Instant::now();
        let grid = build_grid(&mesh, &p, resolution).expect("the grid is built");
        let voxel = grid.size[0] / grid.dims[0] as f64
            * (grid.size[1] / grid.dims[1] as f64)
            * (grid.size[2] / grid.dims[2] as f64);
        let volume = grid.filled() as f64 * voxel;
        println!(
            "{resolution} voxels: dims {:?}, filled {} of {}, filled volume {volume:.6e}, range {:?}, {:?}",
            grid.dims,
            grid.filled(),
            grid.values.len(),
            grid.range(),
            started.elapsed()
        );
        if resolution == 96 {
            if let Ok(expect) = std::env::var("ORION_REAL_VOLUME_EXPECT") {
                let want: f64 = expect.parse().expect("a number");
                let rel = ((volume - want) / want).abs();
                assert!(
                    rel <= 0.05,
                    "volume {volume} vs {want} ({:.2} %)",
                    rel * 100.0
                );
            }
        }
        if resolution == 48 {
            if let Ok(path) = std::env::var("ORION_REAL_VOLUME_PPM") {
                let (lo, hi) = grid.range().unwrap();
                let colour = |t: f32| [t, 0.2 + 0.6 * (1.0 - (2.0 * t - 1.0).abs()), 1.0 - t];
                let transfer = Transfer {
                    low: lo,
                    high: hi,
                    mode: OpacityMode::MiddleOpaque,
                    strength: 3.0,
                    colour: &colour,
                };
                let (w, h) = (600usize, 300usize);
                // Look straight down z at the box.
                let ray = |x: usize, y: usize| {
                    (
                        [
                            grid.origin[0] + grid.size[0] * (x as f64 + 0.5) / w as f64,
                            grid.origin[1] + grid.size[1] * (1.0 - (y as f64 + 0.5) / h as f64),
                            grid.origin[2] + grid.size[2] + 1.0,
                        ],
                        [0.0, 0.0, -1.0],
                    )
                };
                let image = render(&grid, &transfer, w, h, &ray);
                let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
                for px in &image.pixels {
                    // Over a white background.
                    let a = u32::from(px[3]);
                    for &channel in &px[..3] {
                        out.push((u32::from(channel) + (255 - a)).min(255) as u8);
                    }
                }
                std::fs::write(path, out).unwrap();
            }
        }
    }
}
