//! GEO-14, opt-in: moving the clip plane over a 5-million-triangle model costs less than one
//! frame at 60 frames per second (16.7 ms) for the section outline, after the index is built.
//!
//! The outline is the CPU part of a plane move; the cut itself is the viewport shader's, one
//! comparison per fragment, so it does not grow with the model.
//!
//! Run it in an optimised build:
//! `cargo test -p geometry --release --test geo_14_section_speed -- --ignored --nocapture`.

use geometry::section::SectionIndex;
use std::time::Instant;

#[test]
#[ignore = "builds a 5-million-triangle sphere; run in release"]
fn test_geo_14_section_outline_of_a_5_million_triangle_model_fits_a_60_fps_frame() {
    // 20 * 4^9 / 4 = 1,310,720 per level 8; level 9 is 5,242,880 triangles.
    let sphere = geometry::fixtures::icosphere(10.0, 9);
    assert!(
        sphere.triangles.len() >= 5_000_000,
        "{}",
        sphere.triangles.len()
    );

    let started = Instant::now();
    let index = SectionIndex::new(&sphere, 0);
    let build = started.elapsed();

    let mut slowest = std::time::Duration::ZERO;
    let mut total = std::time::Duration::ZERO;
    let moves = 200;
    for k in 0..moves {
        // The plane sweeps across the whole model, back and forth.
        let offset = -9.9 + 19.8 * (k as f32 / moves as f32);
        let t = Instant::now();
        let loops = index.section(&sphere, offset);
        let took = t.elapsed();
        total += took;
        slowest = slowest.max(took);
        assert_eq!(loops.len(), 1, "a plane through a sphere cuts one outline");
        assert!(loops[0].closed);
    }
    let mean = total / moves;
    eprintln!(
        "GEO-14: {} triangles; index {build:?}; section mean {mean:?}, slowest {slowest:?}",
        sphere.triangles.len()
    );
    assert!(
        slowest.as_secs_f64() < 1.0 / 60.0,
        "GEO-14.1: the slowest section took {slowest:?}, a 60 fps frame is 16.7 ms"
    );
}
