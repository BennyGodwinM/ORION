//! GEO-01: a binary STL of one million triangles loads in under 3 s, and the triangle count
//! equals the one in the file header. The timing bound is asserted in optimised builds (the
//! shipped build); a debug build checks the count only, since unoptimised code is not what the
//! requirement describes.

use std::time::Instant;

/// A gently curved sheet of `n x n` quads, two triangles each, as a binary STL: every triangle is
/// distinct and neighbours share their edge vertices.
fn write_sheet_stl(path: &std::path::Path, n: u32) -> u32 {
    let height = |i: u32, j: u32| ((i as f32) * 0.01).sin() + ((j as f32) * 0.013).cos();
    let triangles = n * n * 2;
    let mut bytes = Vec::with_capacity(84 + triangles as usize * 50);
    bytes.extend_from_slice(&[0u8; 80]);
    bytes.extend_from_slice(&triangles.to_le_bytes());
    let mut triangle = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
        for v in [[0.0f32, 0.0, 1.0], a, b, c] {
            for x in v {
                bytes.extend_from_slice(&x.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0u8; 2]);
    };
    let p = |i: u32, j: u32| [i as f32, j as f32, height(i, j)];
    for i in 0..n {
        for j in 0..n {
            triangle(p(i, j), p(i + 1, j), p(i + 1, j + 1));
            triangle(p(i, j), p(i + 1, j + 1), p(i, j + 1));
        }
    }
    std::fs::write(path, bytes).unwrap();
    triangles
}

#[test]
fn test_geo_01_one_million_triangle_binary_stl_loads_in_under_3_seconds_with_exact_count() {
    let dir = std::env::temp_dir().join(format!("orion-geo01-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("million.stl");
    let header_count = write_sheet_stl(&path, 708); // 708 * 708 * 2 = 1,002,528 triangles
    assert!(header_count >= 1_000_000);

    let started = Instant::now();
    let mesh = geometry::stl::parse(&path).expect("the file loads");
    let seconds = started.elapsed().as_secs_f64();
    let _ = std::fs::remove_dir_all(&dir);

    // GEO-01.2: no triangle lost or gained.
    assert_eq!(mesh.triangles.len() as u32, header_count);
    eprintln!("GEO-01.1: {header_count} triangles loaded in {seconds:.2} s");
    if !cfg!(debug_assertions) {
        assert!(
            seconds < 3.0,
            "GEO-01.1: loaded in {seconds:.2} s, limit 3 s"
        );
    }
}
