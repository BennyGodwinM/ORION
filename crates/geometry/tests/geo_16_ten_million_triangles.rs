//! GEO-16, opt-in: a binary STL of 10 million triangles loads in under 20 s and the process stays
//! under 3 GB while it loads (GEO-16.1 and GEO-16.2). The frame-rate part (GEO-16.3) is
//! `app`'s `test_geo_16_3_*`.
//!
//! Ignored by default: it writes a 500 MB file and needs about 2 GB of memory. Run it in an
//! optimised build, on Linux (the memory reading comes from `/proc/self/status`):
//! `cargo test -p geometry --release --test geo_16_ten_million_triangles -- --ignored --nocapture`.

use std::io::Write;
use std::time::Instant;

/// A gently curved sheet of `n x n` quads (two triangles each) written as a binary STL, streamed
/// so the test's own memory stays small.
fn write_sheet_stl(path: &std::path::Path, n: u32) -> u32 {
    let triangles = n * n * 2;
    let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(path).unwrap());
    out.write_all(&[0u8; 80]).unwrap();
    out.write_all(&triangles.to_le_bytes()).unwrap();
    let p = |i: u32, j: u32| {
        let (x, y) = (i as f32, j as f32);
        [x, y, (x * 0.01).sin() + (y * 0.013).cos()]
    };
    let mut record = [0u8; 50];
    let mut write = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
        let floats = [
            0.0, 0.0, 1.0, a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2],
        ];
        for (k, f) in floats.iter().enumerate() {
            record[k * 4..k * 4 + 4].copy_from_slice(&f32::to_le_bytes(*f));
        }
        out.write_all(&record).unwrap();
    };
    for i in 0..n {
        for j in 0..n {
            write(p(i, j), p(i + 1, j), p(i + 1, j + 1));
            write(p(i, j), p(i + 1, j + 1), p(i, j + 1));
        }
    }
    out.flush().unwrap();
    triangles
}

/// The process's peak resident memory in bytes (`VmHWM`), Linux only.
fn peak_memory_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

#[test]
#[ignore = "writes a 500 MB file and needs about 3 GB; run in release"]
fn test_geo_16_ten_million_triangle_stl_loads_in_under_20_s_and_3_gb() {
    let dir = std::env::temp_dir().join(format!("orion-geo16-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ten_million.stl");
    let header_count = write_sheet_stl(&path, 2237); // 2237 * 2237 * 2 = 10,008,338 triangles
    assert!(header_count >= 10_000_000);

    // What the app's import does in the background: read the file, then run the watertight
    // report (open-edge loops, non-manifold edges, self-intersections).
    let started = Instant::now();
    let mesh = geometry::stl::parse(&path).expect("the file loads");
    let read_seconds = started.elapsed().as_secs_f64();
    let report = geometry::watertight::watertight_report(&mesh);
    let seconds = started.elapsed().as_secs_f64();
    let peak = peak_memory_bytes();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(mesh.triangles.len() as u32, header_count);
    assert_eq!(report.open_edge_loops, 1, "a sheet has one boundary loop");
    assert_eq!(report.non_manifold_edges, 0);
    assert_eq!(report.self_intersections, 0);
    eprintln!(
        "GEO-16: {header_count} triangles, read {read_seconds:.1} s, read plus checks {seconds:.1} s, peak {:?} MB, {} vertices",
        peak.map(|b| b / 1_000_000),
        mesh.vertices.len()
    );
    assert!(
        seconds < 20.0,
        "GEO-16.1: loaded in {seconds:.1} s, limit 20 s"
    );
    if let Some(peak) = peak {
        assert!(
            peak < 3_000_000_000,
            "GEO-16.2: peak memory {} MB, limit 3000 MB",
            peak / 1_000_000
        );
    }
}
