//! Settings > OpenFOAM, Epic 5VCJdAl: finds the WSL2 distributions and the OpenFOAM
//! v2406 / OpenFOAM 11 installations in them, lets the user choose one (or add one from any
//! folder with "Browse…"), and keeps that choice — which meshing, solver runs, convergence
//! studies and headless runs all use.
//!
//! Detection and folder checks run on a background thread (each may boot a distribution); the
//! screen shows "Looking for…" meanwhile. The screen is a modal dialog over whichever tab is
//! open: focus moves into it, Tab stays inside it, Escape closes it, and focus returns to the
//! control that opened it.

use crate::widgets::error_banner::ErrorBanner;
use crate::widgets::modal::{self, ModalFocus};
use crate::widgets::tool_button::{self, Icon};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use wsl2_bridge::installation::{
    detect_all, wsl_unc_to_distro_path, Detection, FolderProbe, InstallationProbe, ProbeError,
};
use wsl2_bridge::OpenFoamInstallation;

/// The window title and the screen's one heading (UX Baseline "Navigation").
pub const SETTINGS_TITLE: ui_text::Text = ui_text::text!("openfoam_settings.settings_title");
pub const BROWSE_LABEL: ui_text::Text = ui_text::text!("openfoam_settings.browse_label");
pub const REFRESH_LABEL: ui_text::Text = ui_text::text!("openfoam_settings.refresh_label");
pub const SAVE_LABEL: ui_text::Text = ui_text::text!("openfoam_settings.save_label");
pub const CLOSE_LABEL: ui_text::Text = ui_text::text!("openfoam_settings.close_label");
/// S-07 loading state.
pub const LOADING_TEXT: ui_text::Text = ui_text::text!("openfoam_settings.loading_text");
/// TOR-04-AIcOrC3.
pub const NO_DISTRIBUTION_TEXT: ui_text::Text =
    ui_text::text!("openfoam_settings.no_distribution_text");
/// TOR-04-N2PnXRl.
pub const NO_BASHRC_TEXT: ui_text::Text = ui_text::text!("openfoam_settings.no_bashrc_text");
/// TOR-04-ADOwizv.
pub const NOT_IN_WSL_TEXT: ui_text::Text = ui_text::text!("openfoam_settings.not_in_wsl_text");

/// TOR-04-egM57yq.
pub fn no_installation_text(distribution: &str) -> String {
    ui_text::tr!(
        "openfoam_settings.no_openfoam_installation_was_found_in",
        distribution = distribution
    )
}

/// TOR-04-wjEjkTu.
pub fn missing_chosen_text(chosen: &OpenFoamInstallation) -> String {
    ui_text::tr!(
        "openfoam_settings.the_chosen_openfoam_installation_at_is",
        key = chosen.key(),
        path = chosen.path
    )
}

/// What Settings > OpenFOAM keeps across restarts, inside the app's own state file
/// (`app-state.json`, TOR-04-WjjeUwT) — read by the CLI too.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Eq, Debug)]
pub struct OpenFoamChoice {
    /// The installation meshing, runs, studies and headless runs use.
    #[serde(default)]
    pub chosen: Option<OpenFoamInstallation>,
    /// Installations added with "Browse…" (outside the standard locations).
    #[serde(default)]
    pub added: Vec<OpenFoamInstallation>,
}

/// One distribution as the screen lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedDistribution {
    pub name: String,
    /// Its installations (standard ones and ones added with Browse… that still exist), or why
    /// it could not be looked inside.
    pub installations: Result<Vec<OpenFoamInstallation>, String>,
}

/// What one detection pass found, with the added installations re-checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    pub distributions: Vec<ListedDistribution>,
}

impl Listing {
    pub fn installations(&self) -> Vec<OpenFoamInstallation> {
        self.distributions
            .iter()
            .filter_map(|d| d.installations.as_ref().ok())
            .flatten()
            .cloned()
            .collect()
    }

    pub fn contains(&self, installation: &OpenFoamInstallation) -> bool {
        self.installations()
            .iter()
            .any(|i| i.same_place(installation) && i.version == installation.version)
    }
}

/// The background detection's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetectionState {
    /// Not started yet (the first frame starts it).
    NotStarted,
    Detecting,
    /// Done; `Err` names why nothing could be looked for at all.
    Done(Result<Listing, String>),
}

/// Why Mesh / Run must not start (TOR-04-b66ezBU / oIYjuop / Dlcn7iN / RwbAli4 / GAvLFt0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Several installations, none chosen.
    NoneChosen,
    /// No installation in any distribution.
    NoneFound,
    /// The chosen one no longer exists.
    ChosenMissing(OpenFoamInstallation),
    /// Detection has not finished and nothing is chosen yet.
    StillLooking,
}

impl Refusal {
    /// The banner, with the exact TOR text and an "Open Settings" action.
    pub fn banner(&self) -> ErrorBanner {
        match self {
            Refusal::NoneChosen => ErrorBanner::open_settings(
                ui_text::tr!("openfoam_settings.no_openfoam_installation_is_chosen"),
                ui_text::tr!("openfoam_settings.open_settings_openfoam_to_choose_one"),
            ),
            Refusal::NoneFound => ErrorBanner::open_settings(
                ui_text::tr!("openfoam_settings.no_openfoam_installation_was_found_in_2"),
                ui_text::tr!("openfoam_settings.open_settings_openfoam_to_add_one"),
            ),
            Refusal::ChosenMissing(chosen) => ErrorBanner::open_settings(
                ui_text::tr!(
                    "openfoam_settings.the_chosen_openfoam_installation_is",
                    key = chosen.key()
                ),
                ui_text::tr!("openfoam_settings.open_settings_openfoam_to_choose_another"),
            ),
            Refusal::StillLooking => ErrorBanner::open_settings(
                ui_text::tr!("openfoam_settings.orion_is_still_looking_for_openfoam"),
                ui_text::tr!("openfoam_settings.try_again_in_a_moment_or"),
            ),
        }
    }
}

enum WorkerResult {
    Listing(Result<Listing, ProbeError>),
    Folder {
        distribution: String,
        result: Result<FolderProbe, ProbeError>,
    },
}

/// Asks where an installation folder is (the native folder dialog in the app).
pub type FolderPicker = Box<dyn FnMut() -> Option<PathBuf>>;

/// The native folder dialog, opened at the WSL2 distributions' share.
pub fn native_folder_picker() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(ui_text::tr!(
            "openfoam_settings.choose_the_openfoam_installation_folder"
        ))
        .set_directory(r"\\wsl.localhost")
        .pick_folder()
}

/// What the screen did this frame that the app shell acts on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettingsAction {
    /// The chosen installation changed (Save, or the automatic choice) — persist it.
    pub choice_changed: bool,
}

pub struct OpenFoamSettings {
    /// The persisted choice.
    pub choice: OpenFoamChoice,
    probe: Arc<dyn InstallationProbe>,
    pub detection: DetectionState,
    worker: Option<Receiver<WorkerResult>>,
    /// Whether a folder check is running (Browse…).
    pub checking_folder: bool,
    /// Whether the screen is open.
    pub open: bool,
    /// INT-21: the open project's name; the page says the choice is kept with it.
    pub project_name: Option<String>,
    /// The selection on screen, committed by Save.
    pub pending: Option<OpenFoamInstallation>,
    /// The added list on screen, committed by Save.
    pub pending_added: Vec<OpenFoamInstallation>,
    /// A Browse… refusal or a folder-check failure, shown until the next action.
    pub notice: Option<String>,
    /// Installations a folder check (Browse…) found this session. They count as present even
    /// when listing the distributions failed (review fix), and are listed then.
    pub verified: Vec<OpenFoamInstallation>,
    pub folder_picker: FolderPicker,
    return_focus: Option<egui::Id>,
    needs_initial_focus: bool,
    modal_focus: ModalFocus,
    /// Called when a background result arrives, so an idle window wakes up to show it.
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl OpenFoamSettings {
    pub fn new(probe: Arc<dyn InstallationProbe>, choice: OpenFoamChoice) -> Self {
        Self {
            pending: choice.chosen.clone(),
            pending_added: choice.added.clone(),
            choice,
            probe,
            detection: DetectionState::NotStarted,
            worker: None,
            checking_folder: false,
            open: false,
            project_name: None,
            notice: None,
            verified: Vec::new(),
            folder_picker: Box::new(native_folder_picker),
            return_focus: None,
            needs_initial_focus: false,
            modal_focus: ModalFocus::default(),
            wake: None,
        }
    }

    /// Replaces the probe (tests drive the screen with `stub_backend::FixtureProbe`).
    pub fn set_probe(&mut self, probe: Arc<dyn InstallationProbe>) {
        self.probe = probe;
    }

    pub fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.wake = Some(wake);
    }

    pub fn is_busy(&self) -> bool {
        self.worker.is_some()
    }

    /// TOR-04-pSBKRkN / TOR-04-YAONFMQ: starts a detection pass on a background thread — the
    /// standard locations of every distribution, plus every added and chosen installation
    /// checked again where it is.
    pub fn start_detection(&mut self) {
        if self.worker.is_some() {
            return;
        }
        let probe = Arc::clone(&self.probe);
        let mut extra: Vec<OpenFoamInstallation> = self.pending_added.clone();
        extra.extend(self.choice.added.iter().cloned());
        extra.extend(self.choice.chosen.iter().cloned());
        let (tx, rx) = mpsc::channel();
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let result = scan(&*probe, &extra);
            let _ = tx.send(WorkerResult::Listing(result));
            if let Some(wake) = wake {
                wake();
            }
        });
        self.worker = Some(rx);
        self.detection = DetectionState::Detecting;
    }

    /// Takes a finished background result, if any. Returns whether the choice changed (the
    /// automatic choice, TOR-04-bUeOlDv).
    pub fn poll(&mut self) -> SettingsAction {
        let Some(rx) = &self.worker else {
            return SettingsAction::default();
        };
        let Ok(result) = rx.try_recv() else {
            return SettingsAction::default();
        };
        self.worker = None;
        match result {
            WorkerResult::Listing(result) => {
                // A detection that listed the distributions re-checked every added installation
                // itself; what Browse… verified before is superseded by it.
                if result.is_ok() {
                    self.verified.clear();
                }
                self.detection = DetectionState::Done(result.map_err(|e| {
                    match e {
                        ProbeError::WslMissing => {
                            ui_text::tr!("openfoam_settings.wsl_is_not_installed_on_this")
                                .to_string()
                        }
                        // Only a single distribution can lack a shell; listing them never does.
                        ProbeError::NoShell => {
                            ui_text::tr!("openfoam_settings.the_wsl2_distributions_could_not_be")
                                .to_string()
                        }
                        ProbeError::Failed(message) => ui_text::tr!(
                            "openfoam_settings.the_wsl2_distributions_could_not_be_2",
                            message = message
                        ),
                    }
                }));
                SettingsAction {
                    choice_changed: self.choose_single_installation(),
                }
            }
            WorkerResult::Folder {
                distribution,
                result,
            } => {
                self.checking_folder = false;
                self.apply_folder_result(&distribution, result);
                SettingsAction::default()
            }
        }
    }

    /// TOR-04-bUeOlDv: with nothing chosen and exactly one installation found, that one is
    /// chosen — so meshing and runs work without opening this screen.
    fn choose_single_installation(&mut self) -> bool {
        if self.choice.chosen.is_some() {
            return false;
        }
        let DetectionState::Done(Ok(listing)) = &self.detection else {
            return false;
        };
        let all = listing.installations();
        let [only] = all.as_slice() else {
            return false;
        };
        tracing::info!("one OpenFOAM installation found; choosing it automatically");
        self.choice.chosen = Some(only.clone());
        self.pending = Some(only.clone());
        true
    }

    /// The listing, once detection finished.
    pub fn listing(&self) -> Option<&Listing> {
        match &self.detection {
            DetectionState::Done(Ok(listing)) => Some(listing),
            _ => None,
        }
    }

    /// TOR-04-wjEjkTu / TOR-04-GAvLFt0: the chosen installation, when detection finished and
    /// did not find it.
    pub fn chosen_missing(&self) -> Option<&OpenFoamInstallation> {
        let chosen = self.choice.chosen.as_ref()?;
        if self
            .verified
            .iter()
            .any(|v| v.same_place(chosen) && v.version == chosen.version)
        {
            return None;
        }
        match &self.detection {
            DetectionState::Done(Ok(listing)) if !listing.contains(chosen) => Some(chosen),
            DetectionState::Done(Err(_)) => Some(chosen),
            _ => None,
        }
    }

    /// The installation meshing and runs use now, or why there is none
    /// (TOR-04-b66ezBU / oIYjuop / Dlcn7iN / RwbAli4 / GAvLFt0).
    pub fn usable(&self) -> Result<OpenFoamInstallation, Refusal> {
        if let Some(missing) = self.chosen_missing() {
            return Err(Refusal::ChosenMissing(missing.clone()));
        }
        if let Some(chosen) = &self.choice.chosen {
            // Still detecting: the saved choice is used; a missing one is then named by the
            // bridge's own exit (the environment file is checked before anything runs).
            return Ok(chosen.clone());
        }
        match &self.detection {
            DetectionState::NotStarted | DetectionState::Detecting => Err(Refusal::StillLooking),
            DetectionState::Done(Ok(listing)) if !listing.installations().is_empty() => {
                Err(Refusal::NoneChosen)
            }
            DetectionState::Done(_) => Err(Refusal::NoneFound),
        }
    }

    /// Closes the page for a switch to another Settings page, and returns the control that
    /// opened Settings so the next page hands focus back to it when it closes.
    pub fn hand_over(&mut self) -> Option<egui::Id> {
        self.open = false;
        self.return_focus.take()
    }

    /// Opens the screen; `invoker` gets focus back when it closes. A fresh detection runs
    /// unless one is running.
    pub fn open_screen(&mut self, invoker: Option<egui::Id>) {
        self.open = true;
        self.return_focus = invoker;
        self.needs_initial_focus = true;
        self.pending = self.choice.chosen.clone();
        self.pending_added = self.choice.added.clone();
        self.notice = None;
        if !matches!(self.detection, DetectionState::Detecting) {
            self.start_detection();
        }
    }

    /// Issue #98 review: the control that opened this screen is gone (a refusal's "Open
    /// Settings" cleared while the screen was open), so closing it returns focus nowhere; the
    /// caller gives focus to the control that replaced it.
    pub fn forget_return_focus(&mut self) {
        self.return_focus = None;
    }

    pub fn close_screen(&mut self, ctx: &egui::Context) {
        self.open = false;
        if let Some(id) = self.return_focus.take() {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    /// TOR-04-WjjeUwT: commits the selection and the added installations.
    pub fn save(&mut self) -> bool {
        let new_choice = OpenFoamChoice {
            chosen: self.pending.clone().or_else(|| self.choice.chosen.clone()),
            added: self.pending_added.clone(),
        };
        let changed = new_choice != self.choice;
        self.choice = new_choice;
        changed
    }

    /// TOR-04-Vu65wfm / TOR-04-N2PnXRl / TOR-04-ADOwizv: the folder chosen with Browse… — a
    /// folder outside WSL2 is refused at once; one inside is checked on the background thread.
    pub fn browse_folder(&mut self, folder: &std::path::Path) {
        self.notice = None;
        let Ok((distribution, linux_path)) = wsl_unc_to_distro_path(folder) else {
            self.notice = Some(NOT_IN_WSL_TEXT.to_string());
            return;
        };
        let probe = Arc::clone(&self.probe);
        let (tx, rx) = mpsc::channel();
        let wake = self.wake.clone();
        let d = distribution.clone();
        std::thread::spawn(move || {
            let result = probe.probe_folder(&d, &linux_path);
            let _ = tx.send(WorkerResult::Folder {
                distribution: d,
                result,
            });
            if let Some(wake) = wake {
                wake();
            }
        });
        self.worker = Some(rx);
        self.checking_folder = true;
    }

    fn apply_folder_result(&mut self, distribution: &str, result: Result<FolderProbe, ProbeError>) {
        match result {
            Ok(FolderProbe::NoBashrc) => self.notice = Some(NO_BASHRC_TEXT.to_string()),
            Ok(FolderProbe::Found(found)) => match found.supported(distribution) {
                Some(installation) => {
                    self.notice = None;
                    if !self
                        .listed_installations()
                        .iter()
                        .any(|i| i.same_place(&installation))
                    {
                        self.pending_added.push(installation.clone());
                        self.add_to_listing(&installation);
                    }
                    self.pending = Some(installation);
                }
                None => {
                    let version = if found.project_version.is_empty() {
                        ui_text::tr!("openfoam_settings.an_unknown_version").to_string()
                    } else {
                        ui_text::tr!(
                            "openfoam_settings.openfoam",
                            project_version = found.project_version
                        )
                    };
                    self.notice = Some(ui_text::tr!(
                        "openfoam_settings.that_folder_holds_which_orion_does",
                        version = version
                    ));
                }
            },
            Err(e) => {
                self.notice = Some(ui_text::tr!(
                    "openfoam_settings.that_folder_could_not_be_checked",
                    distribution = distribution,
                    e = e
                ))
            }
        }
    }

    /// Every installation the screen lists — each one a probe has seen.
    pub fn listed_installations(&self) -> Vec<OpenFoamInstallation> {
        self.listed_distributions()
            .into_iter()
            .filter_map(|d| d.installations.ok())
            .flatten()
            .collect()
    }

    /// Review fix (Epic 5VCJdAl): an installation the folder check just found is part of what is
    /// installed — added to the listing itself, so once saved it is chosen and present (never
    /// "missing") without waiting for the next Refresh.
    fn add_to_listing(&mut self, installation: &OpenFoamInstallation) {
        if !self.verified.iter().any(|v| v.same_place(installation)) {
            self.verified.push(installation.clone());
        }
        let DetectionState::Done(Ok(listing)) = &mut self.detection else {
            return;
        };
        match listing
            .distributions
            .iter_mut()
            .find(|d| d.name == installation.distribution)
        {
            Some(d) => match &mut d.installations {
                Ok(list) => list.push(installation.clone()),
                Err(_) => d.installations = Ok(vec![installation.clone()]),
            },
            None => listing.distributions.push(ListedDistribution {
                name: installation.distribution.clone(),
                installations: Ok(vec![installation.clone()]),
            }),
        }
    }

    /// The distributions as listed on screen: only installations a probe has seen — detected at
    /// a standard location, re-checked where they were added, or just found with Browse….
    pub fn listed_distributions(&self) -> Vec<ListedDistribution> {
        if let Some(listing) = self.listing() {
            return listing.distributions.clone();
        }
        // Listing the distributions failed: what Browse… found is still listed.
        let mut distributions: Vec<ListedDistribution> = Vec::new();
        for installation in &self.verified {
            match distributions
                .iter_mut()
                .find(|d| d.name == installation.distribution)
            {
                Some(ListedDistribution {
                    installations: Ok(list),
                    ..
                }) => list.push(installation.clone()),
                Some(_) => {}
                None => distributions.push(ListedDistribution {
                    name: installation.distribution.clone(),
                    installations: Ok(vec![installation.clone()]),
                }),
            }
        }
        distributions
    }

    /// Call before the frame runs (`eframe::App::raw_input_hook`) while the screen is open.
    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.open {
            self.modal_focus.filter_input(raw_input);
        }
    }

    /// Draws the screen (when open) as a modal dialog. Returns what the shell must act on.
    pub fn render(&mut self, ctx: &egui::Context) -> SettingsAction {
        let mut action = self.poll();
        if !self.open {
            return action;
        }
        if self.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut order: Vec<egui::Id> = Vec::new();
        let mut browse = false;
        let mut refresh = false;
        let mut save = false;
        let mut close_id = None;
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        modal::backdrop(ctx, "openfoam_settings_backdrop");
        modal::dialog_window(SETTINGS_TITLE.get()).show(ctx, |ui| {
            ui.set_max_width(720.0);
            ui.heading(SETTINGS_TITLE);
            crate::widgets::settings_nav::show(
                ui,
                crate::widgets::settings_nav::SettingsPage::OpenFoam,
                &mut order,
            );
            ui.label(ui_text::tr!(
                "openfoam_settings.choose_the_openfoam_installation_that"
            ));
            if let Some(project) = &self.project_name {
                ui.label(crate::project_openfoam::settings_note(project));
            }
            ui.add_space(6.0);
            self.render_states(ui, &mut order);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let busy = self.is_busy();
                let b = crate::widgets::skippable::add_enabled_skippable(
                    ui,
                    !busy,
                    egui::Button::new(BROWSE_LABEL),
                )
                .on_hover_text(ui_text::tr!(
                    "openfoam_settings.pick_the_openfoam_folder_to_use"
                ));
                let r = crate::widgets::skippable::add_enabled_skippable(
                    ui,
                    !busy,
                    egui::Button::new(REFRESH_LABEL),
                )
                .on_hover_text(ui_text::tr!(
                    "openfoam_settings.look_for_openfoam_installations_again"
                ));
                let s =
                    tool_button::with_icon(ui, Icon::Save, SAVE_LABEL.get(), None, |ui, text| {
                        crate::widgets::skippable::add_enabled_skippable(
                            ui,
                            !busy,
                            egui::Button::new(text),
                        )
                    })
                    .on_hover_text(ui_text::tr!(
                        "openfoam_settings.keep_the_chosen_installation"
                    ));
                let c = ui
                    .button(CLOSE_LABEL)
                    .on_hover_text(ui_text::tr!("openfoam_settings.close_this_page_escape"));
                eprintln!(
                    // not-ui-text: developer trace on stderr
                    "BR {:?} c={} h={} en={} {:?}",
                    b.rect,
                    b.clicked(),
                    b.hovered(),
                    b.enabled(),
                    ui.input(|i| (i.time, i.pointer.latest_pos(), i.pointer.any_down()))
                );
                // A button that went busy when pressed hands its focus to Close, the nearest
                // control still enabled (and the safe one), not to nothing.
                for busy_button in [&b, &r, &s] {
                    crate::widgets::skippable::hand_focus_to(busy_button, &c);
                }
                order.extend([b.id, r.id, s.id, c.id]);
                close_id = Some(c.id);
                if self.needs_initial_focus {
                    // The safe control first: closing changes nothing. Asked again until it
                    // holds (a new window's first frame only sizes itself).
                    if c.has_focus() {
                        self.needs_initial_focus = false;
                    } else {
                        c.request_focus();
                    }
                }
                browse |= b.clicked();
                refresh |= r.clicked();
                save |= s.clicked();
                close |= c.clicked();
            });
        });
        self.modal_focus.cycle(ctx, &order);
        // Focus never leaves the dialog empty-handed: a re-layout (the list growing once
        // detection finishes) can drop it, so it goes back to the safe control.
        if let Some(close_id) = close_id {
            if ctx.memory(|m| m.focused()).is_none() {
                ctx.memory_mut(|m| m.request_focus(close_id));
            }
        }
        if browse {
            if let Some(folder) = (self.folder_picker)() {
                self.browse_folder(&folder);
            }
        }
        if refresh {
            self.notice = None;
            self.start_detection();
        }
        if save && self.save() {
            action.choice_changed = true;
        }
        if close {
            self.close_screen(ctx);
        }
        action
    }

    /// The loading / empty / error / populated states.
    fn render_states(&mut self, ui: &mut egui::Ui, order: &mut Vec<egui::Id>) {
        let error = ui.visuals().error_fg_color;
        if let Some(notice) = &self.notice {
            ui.colored_label(error, notice);
        }
        if self.checking_folder {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(ui_text::tr!("openfoam_settings.checking_the_folder"));
            });
        }
        match &self.detection {
            DetectionState::NotStarted | DetectionState::Detecting => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(LOADING_TEXT);
                });
                return;
            }
            DetectionState::Done(Err(problem)) => {
                ui.colored_label(error, problem.clone());
            }
            DetectionState::Done(Ok(_)) => {}
        }
        if let Some(missing) = self.chosen_missing() {
            ui.colored_label(error, missing_chosen_text(missing));
        }
        let distributions = self.listed_distributions();
        if distributions.is_empty() && matches!(self.detection, DetectionState::Done(Ok(_))) {
            ui.label(NO_DISTRIBUTION_TEXT);
            return;
        }
        let chosen = self.choice.chosen.clone();
        let chosen_present = self.chosen_missing().is_none();
        for distribution in distributions {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(&distribution.name).strong());
            match &distribution.installations {
                Err(problem) => {
                    ui.colored_label(
                        error,
                        ui_text::tr!(
                            "openfoam_settings.could_not_look_inside_wsl2_distribution",
                            distribution = distribution.name,
                            problem = problem
                        ),
                    );
                }
                Ok(list) if list.is_empty() => {
                    ui.label(no_installation_text(&distribution.name));
                }
                Ok(list) => {
                    for installation in list {
                        let selected = self
                            .pending
                            .as_ref()
                            .is_some_and(|p| p.same_place(installation));
                        let is_chosen = chosen_present
                            && chosen.as_ref().is_some_and(|c| c.same_place(installation));
                        let text = format!(
                            "{}   {}{}",
                            installation.version.display_name(),
                            installation.path,
                            if is_chosen {
                                ui_text::tr!("openfoam_settings.chosen")
                            } else {
                                ""
                            }
                        );
                        let row = ui
                            .indent(("install", installation.key(), &installation.path), |ui| {
                                crate::widgets::selectable::selectable_label(ui, selected, text)
                                    .on_hover_text(ui_text::tr!(
                                        "openfoam_settings.use_this_openfoam_installation_for_runs"
                                    ))
                            })
                            .inner;
                        order.push(row.id);
                        if row.clicked() {
                            self.pending = Some(installation.clone());
                        }
                    }
                }
            }
        }
    }
}

/// Detects the standard installations, then re-checks `extra` (added and chosen ones) where
/// they are, merging the ones that still exist into their distribution.
pub fn scan(
    probe: &dyn InstallationProbe,
    extra: &[OpenFoamInstallation],
) -> Result<Listing, ProbeError> {
    let Detection { distributions } = detect_all(probe)?;
    let mut listed: Vec<ListedDistribution> = distributions
        .into_iter()
        .map(|d| ListedDistribution {
            name: d.name,
            installations: d.installations,
        })
        .collect();
    let mut checked: Vec<&OpenFoamInstallation> = Vec::new();
    for installation in extra {
        if checked.iter().any(|c| c.same_place(installation)) {
            continue;
        }
        checked.push(installation);
        let Some(d) = listed
            .iter_mut()
            .find(|d| d.name == installation.distribution)
        else {
            continue; // its distribution is gone: the installation is missing
        };
        let Ok(list) = &mut d.installations else {
            continue;
        };
        if list.iter().any(|i| i.same_place(installation)) {
            continue;
        }
        if let Ok(FolderProbe::Found(found)) =
            probe.probe_folder(&installation.distribution, &installation.path)
        {
            if let Some(present) = found.supported(&installation.distribution) {
                list.push(present);
            }
        }
    }
    Ok(Listing {
        distributions: listed,
    })
}

#[cfg(test)]
mod tests;
