//! Settings > General (S-08), issue #73 (BAS-12, UIX-23, REL-01): the theme (Dark, Light, or
//! Follow system), the default length unit for new projects, and the autosave interval. Each is
//! kept in the app's own state file and so survives a restart (TOR-01-6l9iSS9, TOR-01-9BmPO3r,
//! TOR-08-UzI6Vgm); an invalid autosave interval is refused next to its field
//! (TOR-08-etZNIuv).
//!
//! The screen is a modal dialog beside Settings > OpenFOAM (S-07), with the same keyboard rules:
//! focus moves into it, Tab stays inside it, Escape closes it.

use crate::project::Units;
use crate::theme::Mode;
use crate::widgets::modal::{self, ModalFocus};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The window title and the screen's one heading (UX Baseline "Navigation").
pub const GENERAL_TITLE: &str = "Settings > General";
pub const THEME_LABEL: &str = "Theme";
pub const DEFAULT_UNIT_LABEL: &str = "Default unit for new projects";
/// RUN-16: whether the notification a run raises when it ends also plays a sound.
pub const NOTIFICATION_SOUND_LABEL: &str = "Play a sound with run notifications";
pub const AUTOSAVE_LABEL: &str = "Autosave interval (seconds)";
pub const SAVE_LABEL: &str = "Save";
pub const CLOSE_LABEL: &str = "Close";
/// Switches to Settings > OpenFOAM (S-07).
pub const OPENFOAM_PAGE_LABEL: &str = "OpenFOAM settings…";
/// Switches from Settings > OpenFOAM (S-07) to this page.
/// Opens Settings > Shortcuts (UIX-27).
pub const SHORTCUTS_PAGE_LABEL: &str = "Keyboard shortcuts…";
/// Opens Settings > All settings (UIX-27).
pub const ALL_SETTINGS_PAGE_LABEL: &str = "All settings…";
pub const THEME_PAGE_LABEL: &str = "Theme file…";
pub const GENERAL_PAGE_LABEL: &str = "General settings…";

/// The autosave interval's allowed range, in seconds: REL-01 promises a crash loses at most the
/// last 60 seconds of edits (TOR-08-jXiRL4l).
pub const AUTOSAVE_MIN_SECONDS: u32 = 1;
pub const AUTOSAVE_MAX_SECONDS: u32 = 60;
/// What the interval is until the user sets one: REL-01 sets the default at 60 seconds.
pub const AUTOSAVE_DEFAULT_SECONDS: u32 = 60;

/// The problem and the fix, shown next to the field (UX Baseline "Forms").
pub const AUTOSAVE_ERROR: &str =
    "The autosave interval must be a whole number of seconds from 1 to 60. Enter a number from 1 \
     to 60.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeChoice {
    Dark,
    Light,
    #[default]
    FollowSystem,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 3] = [
        ThemeChoice::Dark,
        ThemeChoice::Light,
        ThemeChoice::FollowSystem,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::Dark => "Dark",
            ThemeChoice::Light => "Light",
            ThemeChoice::FollowSystem => "Follow system",
        }
    }

    /// The colours to draw with: the user's choice, or — following the system — what Windows
    /// is set to now (`system`).
    pub fn mode(self, system: Mode) -> Mode {
        match self {
            ThemeChoice::Dark => Mode::Dark,
            ThemeChoice::Light => Mode::Light,
            ThemeChoice::FollowSystem => system,
        }
    }
}

/// The settings S-08 keeps (BAS-12). `autosave_seconds` is always in 1..=60. A stored block that
/// lacks a field (an older file, a hand edit) keeps the default for that field, so the others
/// still load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    pub theme: ThemeChoice,
    pub default_unit: Units,
    pub autosave_seconds: u32,
    /// RUN-16: a sound with the run notifications (off until the user turns it on).
    pub notification_sound: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::default(),
            default_unit: Units::Millimeters,
            autosave_seconds: AUTOSAVE_DEFAULT_SECONDS,
            notification_sound: false,
        }
    }
}

impl GeneralSettings {
    pub fn autosave_interval(&self) -> Duration {
        Duration::from_secs(u64::from(self.autosave_seconds))
    }

    /// Settings read from the state file: an interval outside 1..=60 (a hand-edited file) is
    /// not used; the default stands, and the log says so.
    pub fn checked(mut self) -> Self {
        if !(AUTOSAVE_MIN_SECONDS..=AUTOSAVE_MAX_SECONDS).contains(&self.autosave_seconds) {
            tracing::warn!(
                "the saved autosave interval ({} s) is outside 1 to 60 seconds; using {} s",
                self.autosave_seconds,
                AUTOSAVE_DEFAULT_SECONDS
            );
            self.autosave_seconds = AUTOSAVE_DEFAULT_SECONDS;
        }
        self
    }
}

/// The autosave interval typed in the field: a whole number of seconds from 1 to 60.
pub fn parse_autosave_seconds(text: &str) -> Result<u32, String> {
    match text.trim().parse::<u32>() {
        Ok(n) if (AUTOSAVE_MIN_SECONDS..=AUTOSAVE_MAX_SECONDS).contains(&n) => Ok(n),
        _ => Err(AUTOSAVE_ERROR.to_string()),
    }
}

/// What the screen did this frame that the app shell acts on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeneralAction {
    /// "Save" stored new settings — apply and persist them.
    pub saved: bool,
    /// "OpenFOAM settings…" was pressed: the shell closes this screen and opens S-07, handing it
    /// `invoker`.
    pub open_openfoam: bool,
    /// "Keyboard shortcuts…" was pressed: the shell opens Settings > Shortcuts (UIX-27).
    pub open_shortcuts: bool,
    /// "All settings…" was pressed: the shell opens Settings > All settings (UIX-27).
    pub open_all_settings: bool,
    /// "Theme file…" was pressed: the shell opens Settings > Theme (UIX-25).
    pub open_theme: bool,
    /// The control that opened the pages, passed on to S-07 so closing it returns focus there
    /// (UX Baseline "Keyboard & focus").
    pub invoker: Option<egui::Id>,
}

pub struct GeneralSettingsScreen {
    pub open: bool,
    /// The stored settings.
    pub saved: GeneralSettings,
    pending_theme: ThemeChoice,
    pending_unit: Units,
    pending_sound: bool,
    interval_text: String,
    pub interval_error: Option<String>,
    focus_interval: bool,
    needs_initial_focus: bool,
    modal_focus: ModalFocus,
    /// The control that opened the settings pages: focus goes back to it when they close.
    return_focus: Option<egui::Id>,
}

impl GeneralSettingsScreen {
    pub fn new(saved: GeneralSettings) -> Self {
        let saved = saved.checked();
        Self {
            open: false,
            saved,
            pending_theme: saved.theme,
            pending_unit: saved.default_unit,
            pending_sound: saved.notification_sound,
            interval_text: saved.autosave_seconds.to_string(),
            interval_error: None,
            focus_interval: false,
            needs_initial_focus: false,
            modal_focus: ModalFocus::default(),
            return_focus: None,
        }
    }

    /// The id of the interval field (tests and the focus on a refused value).
    pub fn interval_field_id() -> egui::Id {
        egui::Id::new("general_settings_autosave_interval")
    }

    /// Opens the screen on the stored values; `invoker` (the control that opened the settings
    /// pages, if an egui control did) gets focus back when they close.
    pub fn open_screen(&mut self, invoker: Option<egui::Id>) {
        self.open = true;
        self.return_focus = invoker;
        self.pending_theme = self.saved.theme;
        self.pending_unit = self.saved.default_unit;
        self.pending_sound = self.saved.notification_sound;
        self.interval_text = self.saved.autosave_seconds.to_string();
        self.interval_error = None;
        self.focus_interval = false;
        self.needs_initial_focus = true;
    }

    /// Stores the values on screen — all of them or, when the interval is refused, none: the
    /// problem shows next to the field, focus goes to it, and the stored settings stay as they
    /// were. Returns whether the stored settings changed.
    pub fn save(&mut self) -> bool {
        let seconds = match parse_autosave_seconds(&self.interval_text) {
            Ok(n) => n,
            Err(problem) => {
                self.interval_error = Some(problem);
                self.focus_interval = true;
                return false;
            }
        };
        self.interval_error = None;
        let new = GeneralSettings {
            theme: self.pending_theme,
            default_unit: self.pending_unit,
            autosave_seconds: seconds,
            notification_sound: self.pending_sound,
        };
        let changed = new != self.saved;
        self.saved = new;
        changed
    }

    /// Call before the frame runs (`eframe::App::raw_input_hook`) while the screen is open.
    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.open {
            self.modal_focus.filter_input(raw_input);
        }
    }

    /// Draws the screen (when open) as a modal dialog. Returns what the shell must act on.
    pub fn render(&mut self, ctx: &egui::Context) -> GeneralAction {
        let mut action = GeneralAction::default();
        if !self.open {
            return action;
        }
        let mut order: Vec<egui::Id> = Vec::new();
        let mut shortcuts = false;
        let mut all_settings = false;
        let mut theme_page = false;
        let (mut save, mut close, mut openfoam) = (
            false,
            ctx.input(|i| i.key_pressed(egui::Key::Escape)),
            false,
        );
        modal::backdrop(ctx, "general_settings_backdrop");
        modal::dialog_window(GENERAL_TITLE).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.heading(GENERAL_TITLE);
            ui.add_space(6.0);

            ui.label(egui::RichText::new(THEME_LABEL).strong());
            ui.horizontal(|ui| {
                for choice in ThemeChoice::ALL {
                    let row = crate::widgets::selectable::selectable_label(
                        ui,
                        self.pending_theme == choice,
                        choice.label(),
                    );
                    order.push(row.id);
                    if row.clicked() {
                        self.pending_theme = choice;
                    }
                }
            });
            ui.add_space(6.0);

            ui.label(egui::RichText::new(DEFAULT_UNIT_LABEL).strong());
            ui.horizontal(|ui| {
                for unit in Units::ALL {
                    let row = crate::widgets::selectable::selectable_label(
                        ui,
                        self.pending_unit == unit,
                        unit.to_string(),
                    );
                    order.push(row.id);
                    if row.clicked() {
                        self.pending_unit = unit;
                    }
                }
            });
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                let label = ui.label(AUTOSAVE_LABEL);
                let field = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.interval_text)
                            .id(Self::interval_field_id())
                            .desired_width(56.0),
                    )
                    .labelled_by(label.id);
                order.push(field.id);
                if self.focus_interval {
                    field.request_focus();
                    self.focus_interval = false;
                    self.needs_initial_focus = false;
                }
            });
            if let Some(problem) = &self.interval_error {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(problem).color(ui.visuals().error_fg_color),
                    )
                    .wrap(),
                );
            }
            ui.add_space(6.0);
            let sound = ui.checkbox(&mut self.pending_sound, NOTIFICATION_SOUND_LABEL);
            order.push(sound.id);
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                let s = ui.button(SAVE_LABEL);
                let c = ui.button(CLOSE_LABEL);
                let o = ui.button(OPENFOAM_PAGE_LABEL);
                let k = ui.button(SHORTCUTS_PAGE_LABEL);
                let a = ui.button(ALL_SETTINGS_PAGE_LABEL);
                let t = ui.button(THEME_PAGE_LABEL);
                order.extend([s.id, c.id, o.id, k.id, a.id, t.id]);
                if self.needs_initial_focus {
                    // The safe control first: closing changes nothing.
                    if c.has_focus() {
                        self.needs_initial_focus = false;
                    } else {
                        c.request_focus();
                    }
                }
                save |= s.clicked();
                close |= c.clicked();
                openfoam |= o.clicked();
                shortcuts |= k.clicked();
                all_settings |= a.clicked();
                theme_page |= t.clicked();
            });
        });
        self.modal_focus.cycle(ctx, &order);
        if save && self.save() {
            action.saved = true;
        }
        if theme_page {
            action.open_theme = true;
            action.invoker = self.return_focus.take();
            self.open = false;
        } else if all_settings {
            action.open_all_settings = true;
            action.invoker = self.return_focus.take();
            self.open = false;
        } else if shortcuts {
            action.open_shortcuts = true;
            action.invoker = self.return_focus.take();
            self.open = false;
        } else if openfoam {
            // Hands the invoker over to Settings > OpenFOAM, which gives it focus when closed.
            action.open_openfoam = true;
            action.invoker = self.return_focus.take();
            self.open = false;
        } else if close {
            self.open = false;
            if let Some(id) = self.return_focus.take() {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_interval_is_a_whole_number_of_seconds_from_1_to_60() {
        for good in ["1", "30", "60", " 45 "] {
            assert!(parse_autosave_seconds(good).is_ok(), "{good:?}");
        }
        assert_eq!(parse_autosave_seconds("45"), Ok(45));
        for bad in ["", "0", "61", "-5", "2.5", "abc", "1e1", "99999999999"] {
            assert_eq!(
                parse_autosave_seconds(bad),
                Err(AUTOSAVE_ERROR.to_string()),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn test_save_refuses_a_bad_interval_and_keeps_every_stored_setting() {
        let mut screen = GeneralSettingsScreen::new(GeneralSettings::default());
        screen.open_screen(None);
        screen.pending_theme = ThemeChoice::Light;
        screen.pending_unit = Units::Inches;
        screen.interval_text = "0".into();
        assert!(!screen.save());
        assert_eq!(screen.saved, GeneralSettings::default());
        assert_eq!(screen.interval_error.as_deref(), Some(AUTOSAVE_ERROR));
        screen.interval_text = "20".into();
        assert!(screen.save());
        assert_eq!(
            screen.saved,
            GeneralSettings {
                theme: ThemeChoice::Light,
                default_unit: Units::Inches,
                autosave_seconds: 20,
                notification_sound: false
            }
        );
        assert!(screen.interval_error.is_none());
    }

    /// RUN-16: the sound is off until turned on, is saved with the other settings, and a
    /// stored block from before the setting existed loads with it off.
    #[test]
    fn test_the_notification_sound_is_off_by_default_and_saved() {
        assert!(!GeneralSettings::default().notification_sound);
        let old: GeneralSettings = serde_json::from_str(r#"{"autosave_seconds":30}"#).unwrap();
        assert!(!old.notification_sound);
        let mut screen = GeneralSettingsScreen::new(GeneralSettings::default());
        screen.open_screen(None);
        screen.pending_sound = true;
        assert!(screen.save());
        assert!(screen.saved.notification_sound);
        let json = serde_json::to_string(&screen.saved).unwrap();
        let back: GeneralSettings = serde_json::from_str(&json).unwrap();
        assert!(back.notification_sound);
    }

    #[test]
    fn test_a_stored_interval_out_of_range_is_not_used() {
        let hand_edited = GeneralSettings {
            autosave_seconds: 0,
            ..GeneralSettings::default()
        };
        assert_eq!(
            GeneralSettingsScreen::new(hand_edited)
                .saved
                .autosave_seconds,
            AUTOSAVE_DEFAULT_SECONDS
        );
    }

    #[test]
    fn test_the_theme_choice_picks_the_colours() {
        assert_eq!(ThemeChoice::Dark.mode(Mode::Light), Mode::Dark);
        assert_eq!(ThemeChoice::Light.mode(Mode::Dark), Mode::Light);
        assert_eq!(ThemeChoice::FollowSystem.mode(Mode::Light), Mode::Light);
        assert_eq!(ThemeChoice::FollowSystem.mode(Mode::Dark), Mode::Dark);
    }
}
