//! REL-04: autosave runs on a background thread and never freezes the UI. The UI frame time
//! stays under 50 ms while a 500 MB project is autosaved.
//!
//! Ignored by default: it builds a surface of 13 million triangles and writes a 500 MB file.
//! Run it in a release build, where frame times mean something:
//! `cargo test -p app --release --lib -- --ignored test_rel_04`.

use super::*;

/// A flat grid surface of `n` x `n` vertices (two triangles per square).
fn grid_surface(n: u32) -> geometry::mesh::TriangleMesh {
    let mut vertices = Vec::with_capacity((n * n) as usize);
    for j in 0..n {
        for i in 0..n {
            let (x, y) = (i as f32 * 0.001_37, j as f32 * 0.001_73);
            vertices.push([x, y, (x * 7.3).sin() * (y * 3.1).cos() * 0.137]);
        }
    }
    let mut triangles = Vec::with_capacity((2 * (n - 1) * (n - 1)) as usize);
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = j * n + i;
            triangles.push([a, a + 1, a + n]);
            triangles.push([a + 1, a + n + 1, a + n]);
        }
    }
    geometry::mesh::TriangleMesh {
        vertices,
        triangles,
    }
}

#[test]
#[ignore = "builds a 500 MB project; run in release (see the module comment)"]
fn test_rel_04_frames_stay_under_50_ms_while_a_500_mb_project_autosaves() {
    let dir = unique_dir("rel04-big-autosave");
    let name = "Big Project";
    let mut app = test_app();
    open_test_project(&mut app, &dir, name);
    let ctx = egui::Context::default();
    // Case Setup: a screen that does not draw the surface, so the frames time the app's own
    // work, not a software rasteriser drawing 13 million triangles.
    app.active_tab = 2;
    frame(&ctx, &mut app, vec![]);

    // An unsaved edit that makes the project about 500 MB as a file.
    let surface = grid_surface(2_600);
    app.with_undo_snapshot(|app| {
        app.geometry.imported_mesh = Some(surface);
        app.geometry.mesh_revision += 1;
    });
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    let segments = project_store::autosave::all_segment_paths(&dir, name);
    assert!(segments.iter().all(|s| !s.exists()));

    // The autosave interval passes; frames keep running while the writer works.
    app.last_autosave = Instant::now()
        .checked_sub(app.general.saved.autosave_interval())
        .unwrap();
    let mut frame_times = Vec::new();
    let started = Instant::now();
    let written = loop {
        let t = Instant::now();
        frame(&ctx, &mut app, vec![]);
        frame_times.push(t.elapsed());
        if let Some(done) = segments.iter().find(|s| s.exists()) {
            break done.clone();
        }
        assert!(
            started.elapsed() < Duration::from_secs(600),
            "the autosave never finished"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    let size = std::fs::metadata(&written).unwrap().len();
    let slowest = frame_times.iter().max().copied().unwrap_or_default();
    eprintln!(
        "REL-04: {} MB autosaved in {:.1} s over {} frames; slowest frame {:?}",
        size / 1_000_000,
        started.elapsed().as_secs_f64(),
        frame_times.len(),
        slowest
    );
    assert!(size >= 500_000_000, "the project is only {size} bytes");
    assert!(frame_times.len() > 10, "frames ran while the writer worked");
    assert!(
        slowest < Duration::from_millis(50),
        "a frame took {slowest:?} during the autosave"
    );
    let (saved, _) = project_store::autosave::load_stamped::<ProjectState>(&written).unwrap();
    assert_eq!(
        saved.geometry.imported_mesh.map(|m| m.triangles.len()),
        Some(2 * 2_599 * 2_599)
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
