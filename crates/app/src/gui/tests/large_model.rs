//! GEO-16, opt-in: the whole import path of a 10-million-triangle STL (read, weld, open-edge
//! check, undo snapshot) finishes in under 20 s and under 3 GB, and the Geometry screen then
//! runs frames at 30 per second or better (GEO-16.1 to GEO-16.3).
//!
//! Frame times here are the app's own work per frame (layout, preview sampling, shape building).
//! This test has no GPU: the GPU's share of a frame is a reading on the reference hardware
//! (Windows, wgpu), not something this test measures.
//!
//! Ignored by default: it writes a 500 MB file and needs about 3 GB. Run it in a release build
//! on Linux (the memory reading is from `/proc/self/status`):
//! `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo test -p app --release --lib -- --ignored test_geo_16`.

use super::*;

/// A curved sheet of `n` x `n` quads as a binary STL, streamed to disk.
fn write_sheet_stl(path: &Path, n: u32) -> u32 {
    use std::io::Write;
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
        let f = [
            0.0, 0.0, 1.0, a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2],
        ];
        for (k, v) in f.iter().enumerate() {
            record[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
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
#[ignore = "writes a 500 MB file and needs about 3 GB; run in release (see the module comment)"]
fn test_geo_16_ten_million_triangles_import_within_limits_and_frames_stay_at_30_fps() {
    let dir = unique_dir("geo16-ten-million");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Big Surface");
    let stl = dir.join("ten_million.stl");
    let count = write_sheet_stl(&stl, 2237);
    assert!(count >= 10_000_000);
    app.active_tab = 0;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);

    let started = Instant::now();
    app.with_undo_snapshot(|app| app.geometry.import_from_path(&stl));
    let seconds = started.elapsed().as_secs_f64();
    assert_eq!(
        app.geometry
            .imported_mesh
            .as_ref()
            .map(|m| m.triangles.len()),
        Some(count as usize)
    );

    // Frames while the 3D view is prepared on a background thread: none may freeze the UI.
    let mut waiting = Vec::new();
    let wait_started = Instant::now();
    while app.geometry.pending_pick_scene.is_some() || app.geometry.pick_scene_key.is_none() {
        let t = Instant::now();
        frame(&ctx, &mut app, vec![]);
        waiting.push(t.elapsed());
        assert!(
            wait_started.elapsed() < Duration::from_secs(120),
            "the 3D view was never prepared"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let prepared_after = wait_started.elapsed().as_secs_f64();
    // The peak again, now that the 3D view's picking data exists too.
    let peak = peak_memory_bytes();
    let slowest_wait = waiting.iter().max().copied().unwrap_or_default();

    let mut frame_times = Vec::new();
    for _ in 0..60 {
        let t = Instant::now();
        frame(&ctx, &mut app, vec![]);
        frame_times.push(t.elapsed());
    }
    frame_times.sort();
    let median = frame_times[frame_times.len() / 2];
    let slowest = *frame_times.last().unwrap();
    eprintln!(
        "GEO-16: import {seconds:.1} s, peak {:?} MB; 3D view ready {prepared_after:.1} s later (slowest frame meanwhile {slowest_wait:?}); steady frames median {median:?}, slowest {slowest:?}; viewport draws {} triangles",
        peak.map(|b| b / 1_000_000),
        app.geometry.view.triangle_count()
    );
    assert!(
        seconds < 20.0,
        "GEO-16.1: imported in {seconds:.1} s, limit 20 s"
    );
    if let Some(peak) = peak {
        assert!(
            peak < 3_000_000_000,
            "GEO-16.2: peak {} MB, limit 3000 MB",
            peak / 1_000_000
        );
    }
    // BAS-08.1: no frame over 50 ms.
    assert!(
        slowest_wait < Duration::from_millis(50),
        "the UI froze for {slowest_wait:?} while the 3D view was prepared"
    );
    // 30 frames per second is 33.3 ms a frame; the median frame is the sustained rate.
    assert!(
        median < Duration::from_millis(33),
        "GEO-16.3: median frame {median:?}, limit 33 ms"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
