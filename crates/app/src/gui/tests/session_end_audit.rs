//! REL-06: Windows ending the session.

use super::*;

/// REL-06: Windows ending the session writes the recovery copy at once — far inside the autosave
/// interval — holding the unsaved edits, never touches the project file, and leaves the
/// project's lock in place so the next launch finds the unclean end and offers the copy.
#[test]
fn test_rel_06_session_end_writes_the_recovery_copy_now_and_leaves_the_lock() {
    let dir = unique_dir("rel06");
    let name = "Shutdown Study";
    let mut app = test_app();
    open_test_project(&mut app, &dir, name);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    app.with_undo_snapshot(|app| app.geometry.domain.upstream_chords = 13.5);
    // The interval has not elapsed: an ordinary frame writes nothing.
    app.last_autosave = Instant::now();
    frame(&ctx, &mut app, vec![]);
    app.writer.flush();
    let segment =
        project_store::autosave::segment_path(&dir, name, project_store::autosave::Generation::A);
    assert!(!segment.exists());
    let project_file_before = std::fs::read(dir.join(format!("{name}.orion.json"))).ok();

    crate::session_end::request();
    frame(&ctx, &mut app, vec![]);

    let (saved, _) = project_store::autosave::load_stamped::<ProjectState>(&segment)
        .expect("the recovery copy was written before the frame returned");
    assert_eq!(saved.geometry.domain.upstream_chords, 13.5);
    assert_eq!(
        std::fs::read(dir.join(format!("{name}.orion.json"))).ok(),
        project_file_before,
        "the project file is only written by Save"
    );
    assert!(!crate::session_end::take(), "the request was consumed");
    assert!(
        app.project_lock.is_some(),
        "the lock stays, as after a forced stop"
    );
}
