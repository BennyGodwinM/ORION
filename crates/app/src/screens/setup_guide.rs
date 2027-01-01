//! BAS-16: the first-start check. The installation detection the app starts on its first frame
//! (TOR-04-pSBKRkN) looks for WSL2 and OpenFOAM; when it settles with no OpenFOAM installation
//! (no WSL2, no distribution, or a distribution without OpenFOAM), this guide opens over the
//! window and walks the user through installing what is missing. With a project already open (or
//! waiting to be recovered) it does not open by itself, because it would take the keyboard: it waits for the first try to
//! mesh or solve, and Help > Set Up OpenFOAM opens it at any time. "Check again" runs the
//! detection again; the guide closes by itself once an installation is found. Nothing is
//! downloaded or installed by the app (INT-22: no network use the user did not start); the
//! guide names the commands and the official pages.

use crate::screens::openfoam_settings::{DetectionState, Listing};
use crate::widgets::modal::{self, ModalFocus};
use crate::widgets::tool_button::{self, Icon};

pub const SETUP_GUIDE_TITLE: ui_text::Text = ui_text::text!("setup_guide.setup_guide_title");
pub const CHECK_AGAIN_LABEL: ui_text::Text = ui_text::text!("setup_guide.check_again_label");
pub const OPEN_SETTINGS_LABEL: ui_text::Text = ui_text::text!("setup_guide.open_settings_label");
pub const NOT_NOW_LABEL: ui_text::Text = ui_text::text!("setup_guide.not_now_label");
pub const CHECKING_TEXT: ui_text::Text = ui_text::text!("setup_guide.checking_text");

/// What the first-start check found missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    /// WSL itself, or any distribution to run OpenFOAM in.
    Wsl2,
    /// WSL2 works, but no distribution has OpenFOAM v2406 or OpenFOAM 11.
    OpenFoam,
}

/// What a finished detection means for the guide: `None` when an installation was found.
pub fn missing(detection: &DetectionState) -> Option<Missing> {
    match detection {
        DetectionState::Done(Err(_)) => Some(Missing::Wsl2),
        DetectionState::Done(Ok(listing)) => missing_from(listing),
        DetectionState::NotStarted | DetectionState::Detecting => None,
    }
}

fn missing_from(listing: &Listing) -> Option<Missing> {
    if listing.distributions.is_empty() {
        Some(Missing::Wsl2)
    } else if listing.installations().is_empty() {
        Some(Missing::OpenFoam)
    } else {
        None
    }
}

/// The steps shown for what is missing (WSL2 also needs the OpenFOAM step after it).
pub fn steps(missing: &Missing) -> Vec<String> {
    let mut steps = Vec::new();
    if *missing == Missing::Wsl2 {
        steps.push(ui_text::tr!("setup_guide.n_1_install_wsl2_with_ubuntu_open").to_string());
    }
    let n = steps.len() + 1;
    steps.push(ui_text::tr!(
        "setup_guide.install_openfoam_inside_ubuntu_either",
        n = n
    ));
    steps.push(ui_text::tr!(
        "setup_guide.choose_an_installation_in_another_folder",
        n = n + 1,
        CHECK_AGAIN_LABEL = CHECK_AGAIN_LABEL
    ));
    steps
}

/// What the shell must do after the guide was drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GuideAction {
    pub check_again: bool,
    pub open_settings: bool,
}

#[derive(Default)]
pub struct SetupGuide {
    /// The startup detection is running; its result decides whether the guide opens.
    pub watching: bool,
    pub open: bool,
    /// What the last finished check found missing.
    pub missing: Option<Missing>,
    needs_focus: bool,
    /// Something is missing but a project was open, so the guide waits for a mesh or solver run.
    deferred: bool,
    /// What had the focus when the guide opened; it gets it back on closing.
    return_focus: Option<egui::Id>,
    focus: ModalFocus,
    /// (Check again, Choose a folder, Not now) as last drawn.
    pub button_ids: Vec<egui::Id>,
}

impl SetupGuide {
    /// Call every frame with the detection state: opens the guide when the watched detection
    /// finds nothing and no project is open, closes it once one finds an installation.
    pub fn update(&mut self, detection: &DetectionState, project_open: bool) {
        if !self.watching {
            return;
        }
        if matches!(
            detection,
            DetectionState::NotStarted | DetectionState::Detecting
        ) {
            return;
        }
        self.watching = false;
        self.missing = missing(detection);
        match &self.missing {
            Some(what) => {
                let lacking = match what {
                    Missing::Wsl2 => "WSL2",
                    Missing::OpenFoam => "OpenFOAM",
                };
                if project_open && !self.open {
                    tracing::warn!(
                        "first-start check: {lacking} not found; the setup guide waits for a mesh \
                         or solver run"
                    );
                    self.deferred = true;
                } else if !self.open {
                    tracing::warn!(
                        "first-start check: {lacking} not found; showing the setup guide"
                    );
                    self.open_now();
                }
            }
            None => {
                if self.open {
                    tracing::info!("first-start check: OpenFOAM found; setup guide closed");
                }
                self.open = false;
                self.deferred = false;
            }
        }
    }

    fn open_now(&mut self) {
        self.open = true;
        self.needs_focus = true;
        self.deferred = false;
    }

    /// The user tried to mesh or solve without OpenFOAM: a guide that was held back opens.
    pub fn show_deferred(&mut self) {
        if self.deferred {
            self.open_now();
        }
    }

    /// Help > Set Up OpenFOAM.
    pub fn show(&mut self, missing: Missing) {
        self.missing = Some(missing);
        self.open_now();
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.open = false;
        if let Some(id) = self.return_focus.take() {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.open {
            self.focus.filter_input(raw_input);
        }
    }

    /// Draws the guide (when open) as a modal dialog. "Not now" is the safe default: it takes
    /// focus and Escape triggers it.
    pub fn render(&mut self, ctx: &egui::Context) -> GuideAction {
        let mut action = GuideAction::default();
        if !self.open {
            return action;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close(ctx);
            return action;
        }
        let missing = self.missing.clone().unwrap_or(Missing::OpenFoam);
        let checking = self.watching;
        let mut buttons = None;
        modal::backdrop(ctx, "setup_guide_backdrop");
        modal::dialog_window(SETUP_GUIDE_TITLE.get()).show(ctx, |ui| {
            ui.set_max_width(640.0);
            ui.heading(SETUP_GUIDE_TITLE);
            ui.label(match missing {
                Missing::Wsl2 => {
                    ui_text::tr!("setup_guide.orion_runs_openfoam_in_wsl2_and")
                }
                Missing::OpenFoam => {
                    ui_text::tr!("setup_guide.wsl2_is_installed_but_no_openfoam")
                }
            });
            for step in steps(&missing) {
                ui.label(step);
            }
            if checking {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(CHECKING_TEXT);
                });
            }
            ui.horizontal(|ui| {
                let check = crate::widgets::skippable::add_enabled_skippable(
                    ui,
                    !checking,
                    egui::Button::new(CHECK_AGAIN_LABEL),
                )
                .on_hover_text(ui_text::tr!("setup_guide.look_for_openfoam_again"));
                let settings =
                    tool_button::action_button(ui, Icon::Settings, OPEN_SETTINGS_LABEL.get())
                        .on_hover_text(ui_text::tr!(
                            "setup_guide.choose_the_openfoam_installation_yourself"
                        ));
                let not_now = ui
                    .button(NOT_NOW_LABEL)
                    .on_hover_text(ui_text::tr!("setup_guide.close_this_guide_and_set_up"));
                buttons = Some((check, settings, not_now));
            });
        });
        let Some((check, settings, not_now)) = buttons else {
            return action;
        };
        if self.needs_focus {
            self.return_focus = ctx.memory(|m| m.focused());
            not_now.request_focus();
            self.needs_focus = false;
        }
        self.button_ids = vec![check.id, settings.id, not_now.id];
        self.focus.cycle(ctx, &self.button_ids);
        if check.clicked() {
            self.watching = true;
            action.check_again = true;
        } else if settings.clicked() {
            self.open = false;
            action.open_settings = true;
        } else if not_now.clicked() {
            self.close(ctx);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::openfoam_settings::ListedDistribution;

    fn done(listing: Listing) -> DetectionState {
        DetectionState::Done(Ok(listing))
    }

    #[test]
    fn test_bas_16_missing_names_what_to_install() {
        assert_eq!(
            missing(&DetectionState::Done(Err("WSL is not installed".into()))),
            Some(Missing::Wsl2)
        );
        assert_eq!(
            missing(&done(Listing {
                distributions: vec![]
            })),
            Some(Missing::Wsl2)
        );
        assert_eq!(
            missing(&done(Listing {
                distributions: vec![ListedDistribution {
                    name: "Ubuntu".into(),
                    installations: Ok(vec![]),
                }]
            })),
            Some(Missing::OpenFoam)
        );
        let found = wsl2_bridge::OpenFoamInstallation::new(
            "Ubuntu",
            "/usr/lib/openfoam/openfoam2406",
            wsl2_bridge::OpenFoamVersion::V2406,
        );
        assert_eq!(
            missing(&done(Listing {
                distributions: vec![ListedDistribution {
                    name: "Ubuntu".into(),
                    installations: Ok(vec![found]),
                }]
            })),
            None
        );
        assert_eq!(missing(&DetectionState::Detecting), None);
        assert!(steps(&Missing::Wsl2)[0].contains("wsl --install"));
        assert_eq!(steps(&Missing::Wsl2).len(), 3);
        assert!(steps(&Missing::OpenFoam)[0].starts_with("1. Install OpenFOAM"));
    }
}
