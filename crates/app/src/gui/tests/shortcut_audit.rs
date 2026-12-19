//! BAS-05: the standard Windows shortcuts. Each of Ctrl+S, Ctrl+Z, Ctrl+Y, Ctrl+O, Ctrl+N,
//! Delete, and Esc is pressed as a real keyboard frame through `update()`'s own input path, and
//! each causes its action.

use super::*;

/// One frame in which `k` (with `m`) is pressed.
fn press(
    ctx: &egui::Context,
    app: &mut OrionApp,
    k: egui::Key,
    m: egui::Modifiers,
) -> egui::FullOutput {
    let size = WINDOW_SIZE.with(|s| s.get());
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        events: vec![key(k, m)],
        modifiers: m,
        ..Default::default()
    };
    eframe::App::raw_input_hook(app, ctx, &mut input);
    ctx.run(input, |ctx| app.ui_frame(ctx, None))
}

const CTRL: egui::Modifiers = egui::Modifiers::COMMAND;

#[test]
fn test_bas_05_each_standard_shortcut_causes_its_action() {
    let dir = unique_dir("bas05-shortcuts");
    let name = "Shortcut Study";
    let mut app = test_app();
    open_test_project(&mut app, &dir, name);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);

    // Ctrl+Z undoes an edit; Ctrl+Y redoes it; Ctrl+Shift+Z also redoes.
    app.with_undo_snapshot(|app| {
        app.geometry.patches.name_patch(&[0], "inlet");
    });
    frame(&ctx, &mut app, vec![]);
    assert_eq!(app.geometry.patches.patches.len(), 1);
    press(&ctx, &mut app, egui::Key::Z, CTRL);
    assert_eq!(app.geometry.patches.patches.len(), 0, "Ctrl+Z undoes");
    press(&ctx, &mut app, egui::Key::Y, CTRL);
    assert_eq!(app.geometry.patches.patches.len(), 1, "Ctrl+Y redoes");
    press(&ctx, &mut app, egui::Key::Z, CTRL);
    assert_eq!(app.geometry.patches.patches.len(), 0);
    press(&ctx, &mut app, egui::Key::Z, CTRL | egui::Modifiers::SHIFT);
    assert_eq!(
        app.geometry.patches.patches.len(),
        1,
        "Ctrl+Shift+Z still redoes"
    );

    // Ctrl+S saves: the edit is in the project file and nothing is left unsaved.
    frame(&ctx, &mut app, vec![]);
    assert!(
        app.has_unsaved_changes(),
        "the redone edit is not saved yet"
    );
    let file = project_file_path(&dir, name);
    let before = std::fs::read(&file).unwrap();
    press(&ctx, &mut app, egui::Key::S, CTRL);
    frame(&ctx, &mut app, vec![]);
    assert!(!app.has_unsaved_changes(), "Ctrl+S saved the project");
    assert_ne!(
        std::fs::read(&file).unwrap(),
        before,
        "the file was written"
    );

    // Ctrl+N opens the New Project dialog; Esc closes it without creating anything.
    press(&ctx, &mut app, egui::Key::N, CTRL);
    assert!(
        app.geometry.new_project_dialog_open,
        "Ctrl+N opens New Project"
    );
    frames_until_visible(&ctx, &mut app, &["New Project"]);
    press(&ctx, &mut app, egui::Key::Escape, egui::Modifiers::NONE);
    frame(&ctx, &mut app, vec![]);
    assert!(
        !app.geometry.new_project_dialog_open,
        "Esc closes the dialog"
    );
    assert_eq!(app.open_project_name.as_deref(), Some(name));

    // Ctrl+O opens a project file (the native dialog's choice stands in for the user's pick).
    let other_dir = unique_dir("bas05-other");
    let other = "Other Study";
    {
        let mut maker = test_app();
        open_test_project(&mut maker, &other_dir, other);
    }
    crate::gui::TEST_OPEN_PICK
        .with(|p| *p.borrow_mut() = Some(project_file_path(&other_dir, other)));
    press(&ctx, &mut app, egui::Key::O, CTRL);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(
        app.open_project_name.as_deref(),
        Some(other),
        "Ctrl+O opened the picked project"
    );

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&other_dir);

    // Delete on a focused Run History row asks "Delete run?"; Esc cancels; nothing deleted.
    let dir = unique_dir("bas05-runs");
    let (mut app, ctx, _) = run_screen_with_one_run(&dir, name);
    let output = frames_until_visible(&ctx, &mut app, &["run-1", "Delete"]);
    press(&ctx, &mut app, egui::Key::Delete, egui::Modifiers::NONE);
    assert!(
        !app.run_monitoring.modal_open(),
        "with no run focused, Delete does nothing"
    );
    focus_text(&ctx, &mut app, &output, "Re-run");
    press(&ctx, &mut app, egui::Key::Delete, egui::Modifiers::NONE);
    assert!(
        app.run_monitoring.modal_open(),
        "Delete asks to delete the focused run"
    );
    frames_until_visible(&ctx, &mut app, &["Delete run?"]);
    press(&ctx, &mut app, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(!app.run_monitoring.modal_open(), "Esc cancels");
    assert_eq!(app.run_monitoring.history.records.len(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

/// Gives keyboard focus to the button showing `label`, as Tab would, without clicking it.
fn focus_text(ctx: &egui::Context, app: &mut OrionApp, output: &egui::FullOutput, label: &str) {
    let at = rect_of(output, label).center();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    frame(ctx, app, vec![]);
    let id = super::tooltip_audit::controls(ctx)
        .into_iter()
        .find(|c| c.label == label && c.rect.contains(at))
        .unwrap_or_else(|| panic!("no control {label:?}"))
        .id;
    ctx.style_mut(|s| s.debug.show_interactive_widgets = false);
    ctx.memory_mut(|m| m.request_focus(id));
    frame(ctx, app, vec![]);
    assert!(ctx.memory(|m| m.has_focus(id)), "{label:?} has focus");
}

/// Ctrl+Y and Ctrl+N are the defaults the menus and the palette show.
#[test]
fn test_bas_05_defaults_include_ctrl_y_and_ctrl_n() {
    let map = crate::keymap::Keymap::default();
    let shown = |id| map.display_of(crate::keymap::Bound::Command(id));
    use crate::command_palette::CommandId as C;
    assert_eq!(shown(C::Redo).as_deref(), Some("Ctrl+Y"));
    assert_eq!(shown(C::NewProject).as_deref(), Some("Ctrl+N"));
    assert_eq!(shown(C::Undo).as_deref(), Some("Ctrl+Z"));
    assert_eq!(shown(C::Save).as_deref(), Some("Ctrl+S"));
    assert_eq!(shown(C::OpenProject).as_deref(), Some("Ctrl+O"));
}
