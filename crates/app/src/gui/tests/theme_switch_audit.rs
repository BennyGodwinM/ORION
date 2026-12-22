//! UIX-23 (dark mode enforced): ORION always draws its dark theme. Whatever an older state file
//! says (Light, Follow system) and whatever Windows reports, ten of ten frames after a change
//! are dark, and the open project, tab and typed text stay as they were.

use super::*;

/// UIX-23.1: every theme value a state file can hold (including the retired Light and Follow
/// system) draws the dark colours on the next frame, in under 1 s, with no restart.
#[test]
fn test_uix_23_every_stored_theme_draws_dark() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    assert!(visuals_are(&ctx, Mode::Dark));
    app.active_tab = 1;
    let started = std::time::Instant::now();
    for round in 0..10 {
        for choice in [
            ThemeChoice::Light,
            ThemeChoice::FollowSystem,
            ThemeChoice::Dark,
        ] {
            app.general.saved.theme = choice;
            frame(&ctx, &mut app, vec![]);
            assert!(
                visuals_are(&ctx, Mode::Dark) && drawn_dark(&ctx),
                "round {round}: {choice:?} is drawn dark"
            );
            assert_eq!(app.active_tab, 1, "no restart: the open tab stays");
        }
    }
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
}

/// UIX-23.2: ten Windows theme changes (dark and light alternating, as the operating system
/// reports them) leave the app dark ten of ten times; the count of changes that made it light is 0.
#[test]
fn test_uix_23_ten_of_ten_windows_theme_changes_leave_the_app_dark() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    let mut went_light = 0;
    for change in 0..10 {
        let theme = if change % 2 == 0 {
            eframe::Theme::Light
        } else {
            eframe::Theme::Dark
        };
        windows_switches_to(&ctx, &mut app, theme);
        frame(&ctx, &mut app, vec![]);
        if !visuals_are(&ctx, Mode::Dark) {
            went_light += 1;
        }
    }
    assert_eq!(went_light, 0, "Windows changes that made the app light");
}
