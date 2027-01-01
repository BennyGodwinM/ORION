//! VER-14: a forced crash writes a pending report and shows the consent prompt; nothing leaves
//! the app-data folder without consent. Its own test binary, because it sets the panic hook.

use app::crash_report::{install_hook, pending_report};
use app::screens::crash_prompt::{CrashPrompt, LATER_LABEL, SAVE_LABEL};

fn texts(ctx: &egui::Context, prompt: &mut CrashPrompt, events: Vec<egui::Event>) -> String {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1024.0, 768.0),
        )),
        events,
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| {
        prompt.render(ctx);
    });
    fn collect(shape: &egui::Shape, out: &mut String) {
        match shape {
            egui::Shape::Text(t) => {
                out.push_str(t.galley.text());
                out.push('\n');
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }
    let mut all = String::new();
    out.shapes.iter().for_each(|s| collect(&s.shape, &mut all));
    all
}

#[test]
fn a_forced_crash_asks_before_anything_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    let state = dir.path().join("app-state.json");
    std::fs::write(&state, "{}").unwrap();
    install_hook(app_dir.clone(), state);
    let crashed = std::thread::spawn(|| panic!("forced crash for VER-14")).join();
    assert!(crashed.is_err());
    let report = std::fs::read_to_string(pending_report(&app_dir)).unwrap();
    assert!(report.contains("forced crash for VER-14"), "{report}");

    // The next start: the prompt shows; "later" (Escape) saves nothing anywhere else.
    let ctx = egui::Context::default();
    let mut prompt = CrashPrompt::default();
    prompt.check(&app_dir);
    texts(&ctx, &mut prompt, vec![]);
    let shown = texts(&ctx, &mut prompt, vec![]);
    for part in ["ORION crashed earlier", SAVE_LABEL.get(), LATER_LABEL.get()] {
        assert!(shown.contains(part), "{shown}");
    }
    let escape = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    texts(&ctx, &mut prompt, vec![escape]);
    assert!(!prompt.open);
    assert!(pending_report(&app_dir).is_file(), "kept for next time");
    let mut files: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    files.sort();
    assert_eq!(files, ["app", "app-state.json"]);

    // The user's choice: a copy where they say.
    prompt.check(&app_dir);
    let dest = dir.path().join("support.txt");
    prompt.save_to(&dest);
    assert_eq!(std::fs::read_to_string(dest).unwrap(), report);
    assert!(!pending_report(&app_dir).exists());
    let mut again = CrashPrompt::default();
    again.check(&app_dir);
    assert!(!again.open, "answered once, not asked again");
}
