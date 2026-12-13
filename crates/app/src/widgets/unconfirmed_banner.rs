//! Issue #101 review: the way back from an unconfirmed stopped process. A solver or mesher that
//! was stopped and could not be confirmed ended leaves `wsl2_bridge::UNCONFIRMED_MARKER` in its
//! case folder, which refuses every start in it. This banner is derived from that file — not from
//! any session in memory — so it is offered after a restart, after a reopen, and wherever the
//! mesher (no S-04 session) set the mark; the button removes the file.

use std::path::Path;

/// The one action: the user confirms the process is gone.
pub const PROCESS_GONE_BUTTON: &str = "Solver is gone";

/// The warning shown with the button.
pub const UNCONFIRMED_WARNING: &str = "A solver or mesher that was stopped in this case could not \
     be confirmed ended, so running, resuming and meshing are off. End it with 'wsl --shutdown' in a \
     terminal first: clicking 'Solver is gone' while it is still alive can corrupt the case.";

/// Issue #101 review: the warning when the case folder could not be marked, so nothing on disk
/// refuses a new run; held in memory with the same acknowledgement.
pub const UNMARKED_WARNING: &str = "A solver that was stopped in this case could not be confirmed \n     ended, and the case folder could not be marked, so nothing stops a new run in it. End the \n     solver with 'wsl --shutdown' in a terminal first: clicking 'Solver is gone' while it is \n     still alive can corrupt the case.";

/// The in-memory variant of `show` for a failed mark; `true` on the frame it was acknowledged.
pub fn show_unmarked(ui: &mut egui::Ui) -> bool {
    ui.colored_label(ui.visuals().error_fg_color, UNMARKED_WARNING);
    ui.button(PROCESS_GONE_BUTTON).clicked()
}

/// Draws the banner when `case_dir` has an unconfirmed process. Returns `true` on the frame the
/// user cleared it (the caller then also clears any in-memory flag).
pub fn show(ui: &mut egui::Ui, case_dir: &Path) -> bool {
    if wsl2_bridge::unconfirmed_refusal(case_dir).is_none() {
        return false;
    }
    ui.colored_label(ui.visuals().error_fg_color, UNCONFIRMED_WARNING);
    if !ui.button(PROCESS_GONE_BUTTON).clicked() {
        return false;
    }
    match wsl2_bridge::clear_unconfirmed(case_dir) {
        Ok(()) => true,
        Err(e) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!(
                    "The mark could not be removed ({e}). Delete the file {} in the case \
                     folder yourself, then try again.",
                    wsl2_bridge::UNCONFIRMED_MARKER
                ),
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_frame(ctx: &egui::Context, case_dir: &Path, clicks: bool) -> (Vec<String>, bool) {
        let mut cleared = false;
        let mut events = Vec::new();
        if clicks {
            let pos = egui::pos2(20.0, 40.0);
            events.push(egui::Event::PointerMoved(pos));
            events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let output = ctx.run(
            egui::RawInput {
                events,
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    cleared |= show(ui, case_dir);
                });
            },
        );
        let texts = output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        (texts, cleared)
    }

    /// Issue #101 review: with no session at all (a restart, a reopened project, a mark set by
    /// the mesher) the banner is still drawn from the marker file, and its button clears it.
    #[test]
    fn test_the_banner_comes_from_the_marker_file_and_its_button_clears_it() {
        let dir = std::env::temp_dir().join(format!("orion-banner-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let (texts, cleared) = run_frame(&ctx, &dir, false);
        assert!(texts.is_empty() && !cleared, "nothing to show: {texts:?}");

        wsl2_bridge::mark_unconfirmed(&dir).unwrap();
        let (texts, _) = run_frame(&ctx, &dir, false);
        assert!(texts.iter().any(|t| t == PROCESS_GONE_BUTTON), "{texts:?}");
        assert!(
            texts.iter().any(|t| t.contains("can corrupt the case")),
            "{texts:?}"
        );
        // A frame later the button has a position; click it.
        let mut cleared = false;
        for _ in 0..4 {
            let (_, c) = run_frame(&ctx, &dir, true);
            cleared |= c;
            if cleared {
                break;
            }
        }
        assert!(cleared, "the click cleared it");
        assert_eq!(wsl2_bridge::unconfirmed_refusal(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
