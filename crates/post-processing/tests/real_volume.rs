//! PST-03 (volume rendering), opt-in: builds the voxel grid of a real OpenFOAM case's p field,
//! prints how much of the mesh's bounding box the grid fills, and, with
//! `ORION_REAL_VOLUME_EXPECT=<mesh volume>` (an independent value, e.g. the sum of VTK cell
//! volumes), checks that the filled voxels' volume agrees within 5 percent. With
//! `ORION_REAL_VOLUME_PPM=<file>` the rendered picture is written as a PPM for a look.
//! PST-03.1: `ORION_REAL_VOLUME_CENTRES` / `ORION_REAL_VOLUME_VALUES` compare every voxel value
//! with an independent VTK probe (see `compare_voxels`).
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
            compare_voxels(&grid, &p);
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

/// PST-03.1 for volume rendering: the data the view draws is the voxel grid. With
/// `ORION_REAL_VOLUME_CENTRES=<file>` the 96-voxel grid's voxel centres are written there (one
/// `x y z` line per voxel, x fastest); with `ORION_REAL_VOLUME_VALUES=<file>` (one value per line
/// in the same order, `nan` where no cell holds the centre: an independent ParaView/VTK
/// `vtkProbeFilter` of the cell field at those centres, with its tolerance set to 1e-12 and
/// not computed: the default tolerance lets a centre a hair outside a cell take that cell's
/// value) the voxels whose value or filled state
/// differ must be at most 0.1 percent of the voxels either fills. Values count as equal within
/// 1e-6 of the field's range (VTK's OpenFOAM reader holds them in single precision).
fn compare_voxels(grid: &post_processing::volume_render::VolumeGrid, cell_values: &[f64]) {
    let voxel = [0, 1, 2].map(|a| grid.size[a] / grid.dims[a] as f64);
    let centre = |slot: usize| {
        let i = slot % grid.dims[0];
        let j = (slot / grid.dims[0]) % grid.dims[1];
        let k = slot / (grid.dims[0] * grid.dims[1]);
        [i, j, k]
            .iter()
            .enumerate()
            .map(|(a, &n)| grid.origin[a] + (n as f64 + 0.5) * voxel[a])
            .collect::<Vec<_>>()
    };
    if let Ok(path) = std::env::var("ORION_REAL_VOLUME_CENTRES") {
        let text: String = (0..grid.values.len())
            .map(|slot| {
                let c = centre(slot);
                format!("{:.17e} {:.17e} {:.17e}\n", c[0], c[1], c[2])
            })
            .collect();
        std::fs::write(path, text).expect("centres written");
    }
    let Ok(path) = std::env::var("ORION_REAL_VOLUME_VALUES") else {
        return;
    };
    let want: Vec<f64> = std::fs::read_to_string(path)
        .expect("values file")
        .lines()
        .map(|l| l.trim().parse().expect("a number or nan"))
        .collect();
    assert_eq!(want.len(), grid.values.len(), "one value per voxel");
    let (lo, hi) = cell_values
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        });
    let tolerance = 1e-6 * (hi - lo);
    let (mut either, mut differ) = (0usize, 0usize);
    for (ours, theirs) in grid.values.iter().zip(&want) {
        match (ours.is_finite(), theirs.is_finite()) {
            (false, false) => {}
            (true, true) => {
                either += 1;
                if (ours - theirs).abs() > tolerance {
                    differ += 1;
                }
            }
            _ => {
                either += 1;
                differ += 1;
            }
        }
    }
    let share = differ as f64 / either as f64;
    println!(
        "PST-03 volume: {differ} of {either} filled voxels differ from the independent probe \
         ({:.3} percent)",
        100.0 * share
    );
    assert!(share <= 1e-3, "{differ} of {either} voxels differ");
}
