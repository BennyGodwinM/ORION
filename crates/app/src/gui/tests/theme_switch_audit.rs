//! UIX-23: the theme switches between dark and light in under 1 s with no restart (23.1), and in
//! follow-system mode the application follows 10 of 10 operating-system theme changes (23.2).

use super::*;
use std::time::{Duration, Instant};

/// UIX-23.1: ten switches each way (from the Settings screen's choice, the route a user takes,
/// and from the command palette's commands) each show the other theme's colours on the next
/// frame, and each takes under 1 s from the choice to the frame that draws it. The project, the
/// open tab and the typed text stay as they were: nothing restarts.
#[test]
fn test_uix_23_dark_light_dark_switches_take_under_a_second() {
    let mut app = test_app();
    app.general.saved.theme = ThemeChoice::Dark;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    assert!(visuals_are(&ctx, Mode::Dark));
    app.active_tab = 1;
    let mut slowest = Duration::ZERO;
    for round in 0..10 {
        for (choice, mode) in [
            (ThemeChoice::Light, Mode::Light),
            (ThemeChoice::Dark, Mode::Dark),
        ] {
            let started = Instant::now();
            if round % 2 == 0 {
                app.set_theme_choice(choice);
            } else {
                // The same through the command palette's commands.
                let command = match choice {
                    ThemeChoice::Light => crate::command_palette::CommandId::UseLightTheme,
                    _ => crate::command_palette::CommandId::UseDarkTheme,
                };
                app.run_palette_command(command, &ctx);
            }
            frame(&ctx, &mut app, vec![]);
            let took = started.elapsed();
            slowest = slowest.max(took);
            assert!(
                visuals_are(&ctx, mode),
                "round {round}: {choice:?} is drawn on the next frame"
            );
            assert_eq!(drawn_dark(&ctx), mode == Mode::Dark);
            assert!(
                took < Duration::from_secs(1),
                "round {round}: the switch to {choice:?} took {took:?}"
            );
            assert_eq!(app.active_tab, 1, "no restart: the open tab stays");
        }
    }
    eprintln!("UIX-23.1: slowest of 20 switches {slowest:?}");
}

/// UIX-23.2: in follow-system mode, ten Windows theme changes (dark and light alternating, as
/// the operating system reports them) are followed ten of ten times, each within the next frame;
/// a count of the changes not followed is 0.
#[test]
fn test_uix_23_ten_of_ten_windows_theme_changes_are_followed() {
    let mut app = test_app();
    assert_eq!(app.general.saved.theme, ThemeChoice::FollowSystem);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    let mut not_followed = 0;
    for change in 0..10 {
        let (theme, mode) = if change % 2 == 0 {
            (eframe::Theme::Light, Mode::Light)
        } else {
            (eframe::Theme::Dark, Mode::Dark)
        };
        let started = Instant::now();
        windows_switches_to(&ctx, &mut app, theme);
        frame(&ctx, &mut app, vec![]);
        if !visuals_are(&ctx, mode) || started.elapsed() >= Duration::from_secs(1) {
            not_followed += 1;
        }
    }
    assert_eq!(not_followed, 0, "Windows changes the app did not follow");
}
