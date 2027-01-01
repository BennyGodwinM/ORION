//! UIX-15: keyboard-only use. (15.2) a focus audit over 100 or more screen states: on each, Tab
//! reaches every control and every control shows a focus mark; (15.1) the workflow from geometry to
//! a finished run is carried out with key events only.

use super::tooltip_audit::{frame_at, keyboard_walk, walk_screens};
use super::*;
use case_writer::wizard_state::SolverFamily;

/// The screen states of the hover audit plus every Case Setup step of every solver family (with
/// advanced options off and on) and each card of the tour. Calls `visit(name, dialog, ctx, app,
/// clock)` for each.
pub(super) fn walk_all_screens(
    visit: &mut dyn FnMut(&str, bool, &egui::Context, &mut OrionApp, &mut f64),
) {
    walk_screens(visit);
    let dir = unique_dir("keyboard-audit");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Keyboard Audit");
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    let mut clock = 1.0;
    frame_at(&ctx, &mut app, vec![], clock);
    app.active_tab = 2;
    for family in SolverFamily::ALL {
        for advanced in [false, true] {
            app.case_setup.start(
                family,
                &[MeshPatch {
                    name: "domain".to_string(),
                    patch_type: Some("patch".to_string()),
                }],
            );
            app.case_setup.options_view.show_advanced = advanced;
            for step in 0..4 {
                app.case_setup.step_index = step;
                visit(
                    &format!("{family:?} step {step} advanced {advanced}"),
                    false,
                    &ctx,
                    &mut app,
                    &mut clock,
                );
            }
        }
    }
    for card in 1..crate::tour::CARDS.len() {
        app.tour.show_card(card);
        visit(
            &format!("tour card {card}"),
            true,
            &ctx,
            &mut app,
            &mut clock,
        );
        app.tour.end();
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// UIX-15.2: 100 or more screen states: Tab reaches each control (no keyboard trap), each shows a
/// focus mark, and the order follows the layout.
#[test]
fn test_uix_15_focus_audit_of_100_screens() {
    let mut screens = 0;
    let mut controls = 0;
    let mut problems = Vec::new();
    walk_all_screens(&mut |name, dialog, ctx, app, clock| {
        let w = keyboard_walk(ctx, app, clock, dialog);
        screens += 1;
        controls += w.controls;
        if name != "Command palette" {
            problems.extend(
                w.unreached
                    .iter()
                    .map(|u| format!("{name}: not reached by Tab: {u}")),
            );
        }
        problems.extend(
            w.no_focus_mark
                .iter()
                .map(|u| format!("{name}: no focus mark: {u}")),
        );
        if w.order_jumps > 0 {
            problems.push(format!(
                "{name}: Tab went up the screen {} times",
                w.order_jumps
            ));
        }
    });
    assert!(screens >= 100, "only {screens} screens were audited");
    assert!(controls >= 1000, "only {controls} controls were walked");
    assert!(
        problems.is_empty(),
        "{} problems: {problems:#?}",
        problems.len()
    );
}

/// A user at the keyboard: every event it sends is a key press, a key release or typed text; it
/// never sends a pointer event, and counts what it sent.
struct Kbd<'a> {
    ctx: &'a egui::Context,
    app: &'a mut OrionApp,
    clock: f64,
    out: egui::FullOutput,
    key_events: usize,
    pointer_events: usize,
}

impl<'a> Kbd<'a> {
    fn new(ctx: &'a egui::Context, app: &'a mut OrionApp) -> Self {
        ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
        let mut k = Kbd {
            ctx,
            app,
            clock: 1.0,
            out: Default::default(),
            key_events: 0,
            pointer_events: 0,
        };
        k.frame(vec![], egui::Modifiers::NONE);
        k
    }

    /// One frame with `events` and `modifiers` held.
    fn frame(&mut self, events: Vec<egui::Event>, modifiers: egui::Modifiers) {
        for e in &events {
            match e {
                egui::Event::Key { .. } | egui::Event::Text(_) => self.key_events += 1,
                egui::Event::PointerMoved(_)
                | egui::Event::PointerButton { .. }
                | egui::Event::PointerGone
                | egui::Event::MouseWheel { .. }
                | egui::Event::Touch { .. } => self.pointer_events += 1,
                _ => {}
            }
        }
        self.clock += 0.1;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                WINDOW_SIZE.with(|s| s.get()),
            )),
            events,
            modifiers,
            time: Some(self.clock),
            ..Default::default()
        };
        eframe::App::raw_input_hook(self.app, self.ctx, &mut input);
        self.out = self.ctx.run(input, |ctx| self.app.ui_frame(ctx, None));
    }

    /// Frames with nothing pressed, so layout and any window opening settle.
    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(vec![], egui::Modifiers::NONE);
        }
    }

    /// Presses and releases `key` with `modifiers`, then settles.
    fn press(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        for pressed in [true, false] {
            self.frame(
                vec![egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
        }
        self.settle();
    }

    /// Types `text` into the focused field.
    fn type_text(&mut self, text: &str) {
        self.frame(
            vec![egui::Event::Text(text.to_string())],
            egui::Modifiers::NONE,
        );
        self.settle();
    }

    /// The control that has the keyboard focus.
    fn focused(&self) -> Option<super::tooltip_audit::Control> {
        let id = self.ctx.memory(|m| m.focused())?;
        super::tooltip_audit::controls(self.ctx)
            .into_iter()
            .find(|c| c.id == id)
    }

    /// Presses Tab until the focus is on a control for which `matches` is true. Panics, naming
    /// `what` and the controls visited, when 400 presses do not get there (a keyboard trap or a
    /// control that cannot be reached).
    fn tab_to(&mut self, what: &str, matches: impl Fn(&super::tooltip_audit::Control) -> bool) {
        let mut visited = Vec::new();
        for _ in 0..400 {
            if let Some(c) = self.focused() {
                if matches(&c) {
                    return;
                }
            }
            self.press(egui::Key::Tab, egui::Modifiers::NONE);
            if let Some(c) = self.focused() {
                visited.push(format!("{} '{}'", c.kind, c.label));
            }
        }
        panic!("Tab never reached {what}; visited {visited:#?}");
    }

    /// The painted text `text`'s rectangle on the last frame.
    fn rect_of(&self, text: &str) -> egui::Rect {
        texts(&self.out)
            .into_iter()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("{text:?} is not on screen"))
            .1
    }

    /// Tab to the control that holds the painted text `text` (a drop-down showing it, a field
    /// showing it) and leave the focus there.
    fn tab_to_showing(&mut self, text: &str) {
        let rect = self.rect_of(text);
        self.tab_to(text, |c| c.rect.contains(rect.center()));
    }
}

impl Kbd<'_> {
    /// Tab to the text field beside (to the right of, or just below) the painted label `label`
    /// and type `text` over what it holds.
    fn fill_field(&mut self, label: &str, text: &str) {
        let at = self.rect_of(label);
        self.tab_to(label, |c| {
            c.kind == "TextEdit"
                && ((c.rect.center().y - at.center().y).abs() < 12.0
                    && c.rect.min.x > at.max.x - 1.0
                    || (c.rect.min.y > at.max.y - 1.0
                        && c.rect.min.y < at.max.y + 40.0
                        && c.rect.min.x < at.min.x + 40.0))
        });
        // Select the old value and type over it.
        self.press(egui::Key::A, egui::Modifiers::COMMAND);
        self.type_text(text);
    }

    /// Tab to the button `label` (a Button, not a tab of the same name) and press Enter.
    fn press_button(&mut self, label: &str) {
        self.tab_to(label, |c| c.kind == "Button" && c.label == label);
        self.press(egui::Key::Enter, egui::Modifiers::NONE);
    }

    /// Frames until `done` is true.
    fn wait_for(&mut self, what: &str, done: impl Fn(&OrionApp) -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        while !done(self.app) {
            self.frame(vec![], egui::Modifiers::NONE);
            assert!(
                std::time::Instant::now() < deadline,
                "{what} never happened"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        self.settle();
    }
}

/// UIX-15.1: the workflow from a project with an imported surface to a finished run and its
/// result, carried out with key events only (Tab, Enter, typed text, shortcuts): the faces are
/// picked in the face list and named in the naming dialog, Mesh and Solve are pressed with Enter,
/// the solver family is chosen in its drop-down, values are typed, the run starts with F5, and
/// Ctrl+1 to Ctrl+5 move between the steps. The run is the stub backend's; no pointer event is
/// ever sent. (Choosing the surface file in the operating system's own file dialog is the one
/// action outside the application: the test imports the file as the dialog would hand it over.)
#[test]
fn test_uix_15_the_workflow_from_geometry_to_result_needs_no_pointer() {
    let dir = unique_dir("kbd-workflow");
    let case_dir = dir.join("case");
    let mut app = test_app();
    project_in(
        &mut app,
        &dir,
        "Keyboard Run",
        crate::project::Units::Meters,
    );
    let stl = dir.join("cube.stl");
    std::fs::write(&stl, closed_cube_stl()).unwrap();
    app.geometry.import_from_path(&stl);
    assert_eq!(app.geometry.patches.patches.len(), 0);
    app.geometry.material_point = [-2.0, 0.5, 0.5];
    app.mesh.case_dir = case_dir.clone();
    app.mesh.cores.set(1);
    let slot = Mutex::new(Some(
        StubBackend::new()
            .with_simulated_decomposition(1, "constant/polyMesh")
            .with_golden_snappy_log(),
    ));
    app.mesh_backend = Box::new(move |_| Box::new(slot.lock().unwrap().take().unwrap()));
    WINDOW_SIZE.with(|s| s.set(TALL_WINDOW));
    let ctx = egui::Context::default();
    let mut k = Kbd::new(&ctx, &mut app);
    let ctrl = egui::Modifiers::COMMAND;
    let said = |k: &Kbd, part: &str| {
        assert!(
            painted_containing(&k.out, part),
            "the Next line does not say {part:?}: {:?}",
            texts(&k.out)
                .into_iter()
                .map(|t| t.0)
                .filter(|t| t.starts_with("Next:"))
                .collect::<Vec<_>>()
        )
    };
    k.settle();
    said(&k, "Next: name the boundary patches");

    // Geometry: pick faces 0 to 5 with Ctrl+Enter on their rows, name them "wing"; then the rest.
    k.press(egui::Key::Num1, ctrl);
    assert_eq!(k.app.active_tab, 0);
    for (name, faces) in [("wing", 0..6), ("fuselage", 6..12)] {
        for face in faces.clone() {
            let label = format!("face {face}");
            if face == faces.start {
                k.tab_to(&label, |c| c.label == label);
                k.press(egui::Key::Enter, egui::Modifiers::NONE);
            } else {
                // Down walks the list (the rows out of view are not drawn); Ctrl+Enter adds the row.
                k.press(egui::Key::ArrowDown, egui::Modifiers::NONE);
                assert_eq!(
                    k.focused().map(|c| c.label),
                    Some(label.clone()),
                    "Down moves to {label}"
                );
                k.press(egui::Key::Enter, egui::Modifiers::COMMAND);
            }
        }
        assert_eq!(
            k.app.geometry.selected_faces.len(),
            6,
            "{name}: six faces picked"
        );
        k.press_button("Name as patch…");
        k.tab_to("the patch name field", |c| {
            c.kind == "TextEdit" && c.label.is_empty()
        });
        k.type_text(name);
        k.press_button("Create");
        assert!(
            k.app
                .geometry
                .patches
                .patches
                .iter()
                .any(|p| p.name == name),
            "{name} was created: {:?}",
            k.app
                .geometry
                .patches
                .patches
                .iter()
                .map(|p| &p.name)
                .collect::<Vec<_>>()
        );
    }

    said(&k, "Next: press Mesh on the Mesh tab");
    // Mesh: Ctrl+2, then the Mesh button.
    k.press(egui::Key::Num2, ctrl);
    assert_eq!(k.app.active_tab, 1);
    k.press_button("Mesh");
    k.wait_for("the mesh run finishing", |a| {
        a.mesh.state != MeshState::Loading
    });
    assert_eq!(
        k.app.mesh.state,
        MeshState::Populated,
        "{:?}",
        k.app.mesh.error
    );
    // The golden snappy log's patch names fail the "Named patches" check, which these tests take as
    // passed (they are about the keys, not the mesh gate).
    k.app.mesh.override_recorded = true;
    if let Some(outcome) = k.app.mesh.last_outcome.as_mut() {
        for check in &mut outcome.checks {
            check.passed = true;
        }
    }

    k.settle();
    said(&k, "Next: choose the solver family");
    // Case Setup: Ctrl+3; the solver family from its drop-down; values typed; Next to the review;
    // Solve.
    k.press(egui::Key::Num3, ctrl);
    assert_eq!(k.app.active_tab, 2);
    k.tab_to_showing("Select a solver family");
    k.press(egui::Key::Enter, egui::Modifiers::NONE);
    k.tab_to("the family choice", |c| {
        c.label == "Steady incompressible RANS (simpleFoam)"
    });
    k.press(egui::Key::Enter, egui::Modifiers::NONE);
    k.press_button("Next"); // the patch roles keep the roles ORION proposed
    k.fill_field("Inlet velocity (m/s)", "25");
    k.fill_field("Turbulence intensity (%)", "5");
    k.press_button("Next");
    k.press_button("Next");
    k.press_button("Write case");
    assert!(
        k.app.case_setup.solved,
        "Solve through the keyboard: {:?}",
        k.app.case_setup.error_messages
    );
    assert!(k.app.tab_enabled(3));
    said(&k, "Next: press Run (F5)");

    // Run & Monitor: Ctrl+4, F5, wait for the run to end.
    let backend = StubBackend::new()
        .with_output_per_poll(vec![
            iteration_lines(1, 0.5, 0.5),
            iteration_lines(2, 0.01, 0.05),
            iteration_lines(3, 0.000005, 0.00005),
        ])
        .with_exit_code(0);
    let taken = queue_stub_backends(&mut *k.app, vec![backend]);
    k.press(egui::Key::Num4, ctrl);
    assert_eq!(k.app.active_tab, 3);
    k.press(egui::Key::F5, egui::Modifiers::NONE);
    assert_eq!(taken.load(Ordering::SeqCst), 1, "F5 started the solver");
    k.wait_for("the run finishing", |a| !a.run_monitoring.is_running());

    // The app opens the result tab itself when the run ends. The stub backend writes no
    // result time directory, so there the bar carries the step's own warning instead of
    // "Next: look at the result" (that sentence is unit-tested in `workflow_state`).
    k.settle();
    assert!(
        painted_containing(
            &k.out,
            "Next: look at the result on the Post-Processing tab"
        ) || painted_containing(&k.out, "Post-Processing has errors"),
        "the Next line after the run: {:?}",
        texts(&k.out).into_iter().map(|t| t.0).collect::<Vec<_>>()
    );
    // Post-Processing: Ctrl+5, and Ctrl+S saves the project.
    k.press(egui::Key::Num5, ctrl);
    assert_eq!(k.app.active_tab, 4);
    k.press(egui::Key::S, ctrl);
    assert!(
        k.app.project_banner.is_none(),
        "saving: {:?}",
        k.app.project_banner
    );
    assert_eq!(k.pointer_events, 0, "no pointer event was sent");
    assert!(k.key_events > 100, "{} key events", k.key_events);
    drop(k);
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// UIX-16: at 200 percent text on the 1920 x 1080 default window, no text of any of the 100 or more
/// screen states (every Case Setup step of every solver family, advanced options on and off,
/// the tour, the dialogs, a running and a converged run, and the result screens) is cut at a side
/// or shortened, and no two texts of one panel overlap.
#[test]
fn test_uix_16_text_at_200_percent_on_100_screens() {
    let (screens, problems) =
        super::tooltip_audit::scan_scaled_with(&walk_all_screens, 2.0, egui::vec2(1920.0, 1080.0));
    assert!(screens >= 100, "only {screens} screens were scanned");
    assert!(
        problems.is_empty(),
        "{} problems: {problems:#?}",
        problems.len()
    );
}

/// UIX-41.2: the same 100 or more screen states in the test language, whose text is 40 percent
/// longer than English: nothing is cut, shortened or overlapping.
#[test]
fn test_uix_41_the_longer_language_on_100_screens() {
    let (screens, problems) = ui_text::with_language(ui_text::longer_language(), || {
        super::tooltip_audit::scan_scaled_with(&walk_all_screens, 1.0, egui::vec2(1920.0, 1080.0))
    });
    assert!(screens >= 100, "only {screens} screens were scanned");
    assert!(
        problems.is_empty(),
        "{} problems: {problems:#?}",
        problems.len()
    );
}

/// Case Setup shows the four steps and one closed group for the optional tools: the Study panel
/// and the add-ons are not on screen until the user opens it, and the group says what is inside.
#[test]
fn test_case_setup_optional_tools_start_closed() {
    let dir = unique_dir("addon-group");
    let mut app = OrionApp::from_persisted(PersistedState::default(), Mode::Dark, false, None);
    open_test_project(&mut app, &dir, "Addon Group");
    app.active_tab = 2;
    let ctx = egui::Context::default();
    let mut k = Kbd::new(&ctx, &mut app);
    k.settle();
    let heading = "Studies and add-on tools (optional)";
    assert!(painted(&k.out, heading), "the group is there");
    for hidden in [
        "Study results",
        "Droplet tracking",
        "Pipe flow",
        "Add a parameter",
    ] {
        assert!(
            !painted(&k.out, hidden),
            "{hidden} is inside the closed group"
        );
    }
    // Keyboard: Tab to the group header and open it with Enter.
    k.tab_to(heading, |c| c.label.starts_with("Studies and add-on tools"));
    k.press(egui::Key::Enter, egui::Modifiers::NONE);
    for shown in [
        "Study results",
        "Droplet tracking",
        "Pipe flow",
        "Advanced physics templates",
    ] {
        assert!(
            painted(&k.out, shown),
            "{shown} shows once the group is open"
        );
    }
    drop(k);
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}
