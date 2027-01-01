//! A generic on-screen error banner: every instance names the problem AND the next user
//! action (CLAUDE.md Tool Hygiene "Error message standard"; TOR-01-zunCHHB).
use crate::widgets::tool_button::{self, Icon};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorBanner {
    pub problem: String,
    pub next_action: String,
    /// Label of the banner's one action button.
    pub action_label: String,
    /// Issue #98 review: an OpenFOAM-installation refusal (TOR-04-b66ezBU / oIYjuop / Dlcn7iN /
    /// RwbAli4 / GAvLFt0) — made only by `open_settings`, so a refusal is known by its kind,
    /// never by its button label.
    pub refusal: bool,
}

impl ErrorBanner {
    pub fn new(
        problem: impl Into<String>,
        next_action: impl Into<String>,
        action_label: impl Into<String>,
    ) -> Self {
        Self {
            problem: problem.into(),
            next_action: next_action.into(),
            action_label: action_label.into(),
            refusal: false,
        }
    }

    /// The WSL2-unreachable condition this epic demonstrates the banner with, driven by the
    /// stub backend's forced-failure mode (see `wsl2_bridge::Backend::Error::Unreachable`).
    pub fn wsl2_unreachable(distribution: &str) -> Self {
        Self::new(
            ui_text::tr!(
                "widgets.error_banner.wsl2_distribution_was_not_found",
                distribution = distribution
            ),
            ui_text::tr!("widgets.error_banner.open_settings_openfoam_to_choose_a"),
            ui_text::tr!("widgets.error_banner.open_settings_openfoam"),
        )
    }

    /// TOR-04-g5MAzhl: the exact wording Run & Monitoring shows when the solver process
    /// stops unexpectedly because its WSL2 distribution became unreachable.
    pub fn solver_stopped_unexpectedly() -> Self {
        Self::new(
            ui_text::tr!("widgets.error_banner.the_solver_process_stopped_unexpectedly"),
            ui_text::tr!("widgets.error_banner.open_settings_openfoam_to_check_the"),
            ui_text::tr!("widgets.error_banner.retry"),
        )
    }

    /// TOR-04-g5MAzhl: a solver that ran and exited non-zero (a crash, a divergence, a bad
    /// dictionary) is named as exactly that — never as a lost WSL2 distribution — and points
    /// at the run's own solver log for the reason.
    pub fn solver_crashed(program: &str, code: i32) -> Self {
        Self::new(
            ui_text::tr!(
                "widgets.error_banner.the_solver_process_stopped_unexpectedly_2",
                program = program,
                code = code
            ),
            ui_text::tr!("widgets.error_banner.click_this_run_s_row_in"),
            ui_text::tr!("widgets.error_banner.retry"),
        )
    }

    /// RUN-12: a solver that exited non-zero for a cause its log shows — the exit code, the
    /// cause in plain words, and the cause's suggested fix.
    pub fn solver_failed_with_cause(
        program: &str,
        code: i32,
        cause: &run_control::failure_cause::FailureCause,
    ) -> Self {
        Self::new(
            ui_text::tr!(
                "widgets.error_banner.the_solver_process_stopped_unexpectedly_3",
                program = program,
                code = code,
                cause = cause.cause()
            ),
            cause.fix(),
            ui_text::tr!("widgets.error_banner.retry"),
        )
    }

    /// The bridge found no OpenFOAM environment file: the chosen installation is gone — named as
    /// that, not as a solver crash whose log would explain nothing.
    pub fn openfoam_not_installed(distribution: &str, bashrc: &str) -> Self {
        Self::new(
            ui_text::tr!(
                "widgets.error_banner.could_not_start_the_solver_the",
                distribution = distribution,
                bashrc = bashrc
            ),
            ui_text::tr!("widgets.error_banner.open_settings_openfoam_to_choose_another"),
            ui_text::tr!("widgets.error_banner.retry"),
        )
    }

    /// The OpenFOAM environment loaded but `program` is not part of it: an incomplete install.
    pub fn openfoam_program_missing(distribution: &str, program: &str) -> Self {
        Self::new(
            ui_text::tr!(
                "widgets.error_banner.could_not_start_the_solver_was",
                program = program,
                distribution = distribution
            ),
            ui_text::tr!("widgets.error_banner.reinstall_that_openfoam_installation_in"),
            ui_text::tr!("widgets.error_banner.retry"),
        )
    }

    /// TOR-04-b66ezBU / TOR-04-oIYjuop / TOR-04-Dlcn7iN / TOR-04-RwbAli4 / TOR-04-GAvLFt0: a
    /// refusal whose one action opens Settings > OpenFOAM.
    pub fn open_settings(problem: impl Into<String>, next_action: impl Into<String>) -> Self {
        Self {
            refusal: true,
            ..Self::new(problem, next_action, OPEN_SETTINGS_LABEL)
        }
    }

    /// The single-sentence form shown on screen: problem, then the next action.
    pub fn display_text(&self) -> String {
        format!("{} {}", self.problem, self.next_action)
    }

    /// TOR-04-WPrADCJ: whether this error names Settings > OpenFOAM — every such banner offers
    /// the "Open Settings" action.
    pub fn names_openfoam_settings(&self) -> bool {
        self.display_text().contains(SETTINGS_SCREEN_NAME.get())
    }

    /// Whether the banner's own action is "Open Settings" — callers then skip their own action
    /// (Retry, Re-mesh) for it: the click already asked for the screen.
    pub fn opens_settings(&self) -> bool {
        self.action_label == OPEN_SETTINGS_LABEL
    }

    /// Whether this is an OpenFOAM-installation refusal (see `refusal`).
    pub fn is_refusal(&self) -> bool {
        self.refusal
    }

    /// Renders the banner; returns the action button's response so the caller decides what
    /// the action does. TOR-04-WPrADCJ: a banner that names Settings > OpenFOAM also shows an
    /// "Open Settings" button (or has it as its own action); clicking it records a request the
    /// app shell turns into opening S-07 this frame (`take_open_settings_request`).
    pub fn ui(&self, ui: &mut egui::Ui) -> egui::Response {
        ui.colored_label(ui.visuals().error_fg_color, &self.problem);
        ui.label(&self.next_action);
        let action = match tool_button::action_icon(&self.action_label) {
            Some(icon) => tool_button::action_button(ui, icon, &self.action_label),
            None => ui.button(&self.action_label),
        }
        .on_hover_text(&self.next_action);
        if self.opens_settings() {
            if action.clicked() {
                request_open_settings(ui.ctx(), action.id);
            }
        } else if self.names_openfoam_settings() {
            let open = tool_button::action_button(ui, Icon::Settings, OPEN_SETTINGS_LABEL.get())
                .on_hover_text(ui_text::tr!(
                    "widgets.error_banner.open_settings_openfoam_to_choose_the"
                ));
            if open.clicked() {
                request_open_settings(ui.ctx(), open.id);
            }
        }
        action
    }
}

/// The screen every OpenFOAM-installation error points at.
pub const SETTINGS_SCREEN_NAME: ui_text::Text =
    ui_text::text!("widgets.error_banner.settings_screen_name");
/// TOR-04-WPrADCJ: the action that opens it.
pub const OPEN_SETTINGS_LABEL: ui_text::Text =
    ui_text::text!("widgets.error_banner.open_settings_label");

fn open_settings_request_id() -> egui::Id {
    egui::Id::new("orion_open_openfoam_settings_request")
}

/// Asks the app shell to open Settings > OpenFOAM; `invoker` gets focus back when it closes.
pub fn request_open_settings(ctx: &egui::Context, invoker: egui::Id) {
    ctx.data_mut(|d| d.insert_temp(open_settings_request_id(), invoker));
}

/// The pending "Open Settings" request, if a banner made one — the control that asked.
pub fn take_open_settings_request(ctx: &egui::Context) -> Option<egui::Id> {
    ctx.data_mut(|d| {
        let id = d.get_temp::<egui::Id>(open_settings_request_id());
        d.remove::<egui::Id>(open_settings_request_id());
        id
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-01-zunCHHB: user-facing error messages on screen name the problem AND the next
    /// user action.
    #[test]
    fn test_named_error_and_next_action() {
        let banner = ErrorBanner::wsl2_unreachable("Ubuntu");
        let text = banner.display_text();
        assert!(
            text.contains("WSL2 distribution 'Ubuntu' was not found."),
            "missing problem: {text}"
        );
        assert!(
            text.contains("Open Settings > OpenFOAM to choose a distribution."),
            "missing next action: {text}"
        );
    }

    /// TOR-04-g5MAzhl: the exact text named by the TOR and the S-04 wireframe.
    #[test]
    fn test_solver_stopped_unexpectedly_exact_text() {
        let banner = ErrorBanner::solver_stopped_unexpectedly();
        assert_eq!(
            banner.display_text(),
            "The solver process stopped unexpectedly: WSL2 distribution became unreachable. \
             Open Settings > OpenFOAM to check the distribution."
        );
        assert_eq!(banner.action_label, "Retry");
    }
}
