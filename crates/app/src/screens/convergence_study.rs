//! The History & Trust screen's "Mesh Convergence / GCI Study" region and its
//! "New Convergence Study…" form (Epic KbcEj8T). Composes the S-06 wireframe's `Form` and
//! `Card` regions (`docs/product-vision-planning/ux/wireframes/S-06-history-trust.html`).
//! TOR-07-NFsnsuB / TOR-07-m4G4lEn / TOR-07-oj6yD5f.

use crate::screens::post_processing::format_significant;
use crate::widgets::a11y::ShowNamed;
use crate::widgets::error_banner::ErrorBanner;
use crate::widgets::modal::{self, ModalFocus};
use crate::widgets::tool_button::{self, Icon};
use numerical_trust::study::{
    planned_case_dirs, prepare_study_cancellable, run_study, CaseStatus, ConvergenceStudy,
    MeshLink, OutputQuantity, QuantityResult, RefinementRatio, StudyStore,
};
use numerical_trust::verdict::validate_tolerance;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use wsl2_bridge::Backend;

/// Makes the backend each study mesh and run is driven through, for the chosen installation.
pub type BackendFactory =
    Arc<dyn Fn(&wsl2_bridge::OpenFoamInstallation) -> Box<dyn Backend + Send> + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StudyPanelState {
    Loading,
    Empty,
    Error,
    Populated,
}

/// The Empty state's exact text.
pub const EMPTY_TEXT: ui_text::Text = ui_text::text!("convergence_study.empty_text");

/// The Loading state's text while the three case copies are being made.
pub const PREPARING_TEXT: ui_text::Text = ui_text::text!("convergence_study.preparing_text");

/// Starts the failure text of a study whose case copies could not be made.
const PREPARE_FAILURE_PREFIX: ui_text::Text =
    ui_text::text!("convergence_study.prepare_failure_prefix");

/// The stable id scope of the "New Convergence Study…" button (Keyboard & focus baseline).
pub fn open_button_id() -> egui::Id {
    egui::Id::new("orion.convergence_study.open_button")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormField {
    Quantities,
    Tolerance,
}

/// The "New Convergence Study…" form's fields and per-field validation errors.
#[derive(Clone, Debug, PartialEq)]
pub struct StudyForm {
    pub ratio: RefinementRatio,
    /// Checked state of `OutputQuantity::ALL`, in order.
    pub quantities: [bool; 3],
    pub tolerance_text: String,
    pub quantities_error: Option<String>,
    pub tolerance_error: Option<String>,
    /// Set on a failed submission: the first invalid field takes focus on the next frame.
    pub pending_focus: Option<FormField>,
    needs_initial_focus: bool,
}

impl Default for StudyForm {
    fn default() -> Self {
        Self {
            ratio: RefinementRatio::Sqrt2,
            quantities: [true, false, false],
            tolerance_text: "3".to_string(),
            quantities_error: None,
            tolerance_error: None,
            pending_focus: None,
            needs_initial_focus: true,
        }
    }
}

impl StudyForm {
    /// Validates every field, sets the errors shown next to each, and returns the chosen
    /// quantities and tolerance only if all are valid (Forms baseline: focus moves to the
    /// first invalid field).
    pub fn validate(&mut self) -> Option<(Vec<OutputQuantity>, f64)> {
        let quantities: Vec<OutputQuantity> = OutputQuantity::ALL
            .into_iter()
            .zip(self.quantities)
            .filter_map(|(q, on)| on.then_some(q))
            .collect();
        self.quantities_error = quantities.is_empty().then(|| {
            ui_text::tr!("convergence_study.choose_at_least_one_output_quantity").to_string()
        });
        let tolerance = self
            .tolerance_text
            .trim()
            .parse::<f64>()
            .ok()
            .and_then(|t| validate_tolerance(t).ok());
        self.tolerance_error = tolerance.is_none().then(|| {
            ui_text::tr!("convergence_study.tolerance_must_be_a_number_greater").to_string()
        });
        self.pending_focus = if self.quantities_error.is_some() {
            Some(FormField::Quantities)
        } else if self.tolerance_error.is_some() {
            Some(FormField::Tolerance)
        } else {
            None
        };
        match (quantities.is_empty(), tolerance) {
            (false, Some(t)) => Some((quantities, t)),
            _ => None,
        }
    }
}

struct RunningStudy {
    rx: Receiver<ConvergenceStudy>,
    cancel: Arc<AtomicBool>,
}

pub struct ConvergenceStudyPanel {
    project_dir: PathBuf,
    project_name: String,
    base_case: PathBuf,
    store: StudyStore,
    pub load_error: Option<ErrorBanner>,
    /// A study that could not be started (e.g. the case has no `blockMeshDict`).
    pub start_error: Option<ErrorBanner>,
    pub form: Option<StudyForm>,
    /// The study shown in the card — the latest one for this case.
    pub current: Option<ConvergenceStudy>,
    /// MSH-44: whether each mesh of `current` on disk is still the one that made its result —
    /// checked when the project opens and when a study ends, never per frame (it reads the
    /// mesh files).
    pub mesh_links: Vec<MeshLink>,
    running: Option<RunningStudy>,
    /// `true` from "Start study" until the background thread reports the three case copies
    /// are ready — copying a large mesh can take a while, so it never runs on the UI thread.
    pub preparing: bool,
    /// The study file could not be written (at study start or end). Shown above the region in
    /// every state, since the study itself may still be running fine.
    pub save_error: Option<ErrorBanner>,
    /// The "New Convergence Study…" button's id, captured each frame; focus returns to it when
    /// the form closes.
    open_button: Option<egui::Id>,
    /// Keyboard & focus: Tab/Shift+Tab cycle inside the open form only (shared
    /// `widgets::modal` plumbing, as the History & Trust dialogs use).
    modal_focus: ModalFocus,
    pub backend_factory: BackendFactory,
    /// Epic 5VCJdAl / TOR-04-YpbpMsh: the installation the study uses — chosen in Settings >
    /// OpenFOAM and handed in by the app shell — or the refusal to show instead of starting.
    pub installation: Result<wsl2_bridge::OpenFoamInstallation, ErrorBanner>,
    /// The project's core count (the Mesh Workspace's "Parallel core count"), or `None` when
    /// it is unknown — a study is then refused with the fix, never run on a guessed count.
    pub num_cores: Option<u32>,
}

impl Default for ConvergenceStudyPanel {
    fn default() -> Self {
        Self {
            project_dir: std::env::temp_dir(),
            project_name: "untitled".to_string(),
            base_case: std::env::temp_dir().join("orion-case"),
            store: StudyStore::default(),
            load_error: None,
            start_error: None,
            form: None,
            current: None,
            mesh_links: Vec::new(),
            running: None,
            preparing: false,
            save_error: None,
            open_button: None,
            modal_focus: ModalFocus::default(),
            backend_factory: Arc::new(|installation| {
                Box::new(wsl2_bridge::Wsl2Bridge::for_installation(installation))
            }),
            installation: Err(crate::screens::openfoam_settings::Refusal::StillLooking.banner()),
            num_cores: wsl2_bridge::detected_default_core_count().ok(),
        }
    }
}

impl ConvergenceStudyPanel {
    /// Reads `<project>.convergence.json` and shows the latest study for `base_case`.
    pub fn open(&mut self, project_dir: &Path, project_name: &str, base_case: &Path) {
        self.project_dir = project_dir.to_path_buf();
        self.project_name = project_name.to_string();
        self.base_case = base_case.to_path_buf();
        self.start_error = None;
        match StudyStore::load(project_dir, project_name) {
            Ok(store) => {
                self.current = store
                    .studies
                    .iter()
                    .rev()
                    .find(|s| s.base_case == base_case)
                    .cloned();
                self.store = store;
                self.load_error = None;
                self.refresh_mesh_links();
            }
            Err(_) => {
                self.load_error = Some(ErrorBanner::new(
                    ui_text::tr!("convergence_study.could_not_load_the_convergence_studies"),
                    ui_text::tr!("convergence_study.open_the_project_folder_to_check"),
                    ui_text::tr!("convergence_study.retry"),
                ));
            }
        }
    }

    /// MSH-44: re-reads the version of every mesh of the shown study.
    pub fn refresh_mesh_links(&mut self) {
        self.mesh_links = self
            .current
            .as_ref()
            .filter(|s| !s.is_running())
            .map(|s| s.mesh_links())
            .unwrap_or_default();
    }

    /// MSH-44: the text shown above a reopened study's meshes when some of them are gone or
    /// were changed since the run, naming each and the next action; `None` when all match.
    pub fn mesh_warning(&self) -> Option<String> {
        let study = self.current.as_ref()?;
        let bad: Vec<String> = study
            .cases
            .iter()
            .zip(&self.mesh_links)
            .filter(|(_, link)| matches!(link, MeshLink::Missing | MeshLink::Changed))
            .map(|(case, link)| format!("{} ({})", case.name, link.label().to_lowercase()))
            .collect();
        if bad.is_empty() {
            return None;
        }
        Some(ui_text::tr!(
            "convergence_study.the_results_no_longer_match_their",
            bad = bad.join(", ")
        ))
    }

    pub fn store(&self) -> &StudyStore {
        &self.store
    }

    pub fn base_case(&self) -> &Path {
        &self.base_case
    }

    pub fn state(&self) -> StudyPanelState {
        if self.load_error.is_some() || self.start_error.is_some() {
            return StudyPanelState::Error;
        }
        match &self.current {
            None => StudyPanelState::Empty,
            Some(s) if s.failure.is_some() => StudyPanelState::Error,
            Some(s) if s.is_running() => StudyPanelState::Loading,
            Some(_) => StudyPanelState::Populated,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Keyboard & focus: the "New Convergence Study" form is modal.
    pub fn modal_open(&self) -> bool {
        self.form.is_some()
    }

    /// Call before the frame runs (`eframe::App::raw_input_hook`).
    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.modal_open() {
            self.modal_focus.filter_input(raw_input);
        }
    }

    /// Issue #40: the run a study started now covers — the latest run in the project's Run
    /// History that solved this case on its current mesh (`numerical_trust::study::
    /// covered_run`). Every reason no run qualifies — no history, no run of this case, a run
    /// that did not finish, a re-mesh since, an unreadable history — is a named error with the
    /// next action, and no study starts.
    fn covered_run(&self) -> Result<String, ErrorBanner> {
        let refused = |why: String, action: &str| {
            ErrorBanner::new(
                ui_text::tr!(
                    "convergence_study.cannot_start_the_convergence_study",
                    why = why
                ),
                action,
                ui_text::tr!("convergence_study.ok"),
            )
        };
        let path =
            run_control::history::history_file_for_project(&self.project_dir, &self.project_name);
        let runs = if path.exists() {
            run_control::history::RunHistory::load(&path).map_err(|e| {
                refused(
                    ui_text::tr!(
                        "convergence_study.the_project_s_run_history_could",
                        project_name = run_control::history::history_file_name(&self.project_name),
                        e = e
                    ),
                    ui_text::tr!("convergence_study.check_that_the_project_folder_is"),
                )
            })?
        } else {
            run_control::history::RunHistory::default()
        };
        numerical_trust::study::covered_run(&runs, &self.base_case)
            .map_err(|refusal| refused(refusal.to_string(), refusal.next_action()))
    }

    pub fn open_form(&mut self) {
        self.form = Some(StudyForm::default());
    }

    /// TOR-07-NFsnsuB: validates the form, queues all three runs, saves the study, and starts
    /// a background thread that generates the two refined case copies and then works through
    /// the queue. Returns `true` if a study started. The copy runs off the UI thread (it can be
    /// slow for a large mesh), so the region enters Loading at once and Cancel works during it.
    pub fn submit_form(&mut self) -> bool {
        let Some(form) = self.form.as_mut() else {
            return false;
        };
        let Some((quantities, tolerance)) = form.validate() else {
            return false;
        };
        let ratio = form.ratio;
        self.form = None;
        // Nothing starts without a usable installation (TOR-04-GAvLFt0 and its siblings).
        let installation = match &self.installation {
            Ok(installation) => installation.clone(),
            Err(refusal) => {
                self.start_error = Some(refusal.clone());
                return false;
            }
        };
        let Some(num_cores) = self.num_cores else {
            self.start_error = Some(ErrorBanner::new(
                ui_text::tr!("convergence_study.cannot_start_the_convergence_study_the"),
                ui_text::tr!("convergence_study.enter_a_core_count_from_1"),
                ui_text::tr!("convergence_study.ok"),
            ));
            return false;
        };
        // Issue #40: a study is always bound to the run whose case and mesh it verifies.
        let run_id = match self.covered_run() {
            Ok(run_id) => run_id,
            Err(banner) => {
                self.start_error = Some(banner);
                return false;
            }
        };

        // Issue #41: a 2D case (one cell thick, empty or wedge front and back) is studied with
        // d = 2 and refined in-plane only (`prepare_study` keeps the one-cell direction).
        let geometry = match numerical_trust::study::study_geometry(&self.base_case) {
            Ok(geometry) => geometry,
            Err(e) => {
                self.start_error = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "convergence_study.cannot_start_the_convergence_study_2",
                        e = e
                    ),
                    ui_text::tr!("convergence_study.generate_the_mesh_on_the_mesh"),
                    ui_text::tr!("convergence_study.ok"),
                ));
                return false;
            }
        };

        let id = self.store.next_id();
        let study_dir = self
            .base_case
            .parent()
            .unwrap_or(&self.base_case)
            .join(format!("convergence-study-{id}"));
        let mut study = ConvergenceStudy::new(
            id,
            &self.base_case,
            planned_case_dirs(&study_dir),
            ratio,
            quantities,
            tolerance,
        )
        .covering(Some(run_id));
        study.dimension = geometry.dimension;
        self.store.upsert(study.clone());
        self.save_store("started");
        self.current = Some(study.clone());
        self.start_error = None;
        self.preparing = true;

        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let thread_cancel = Arc::clone(&cancel);
        let factory = Arc::clone(&self.backend_factory);
        let base_case = self.base_case.clone();
        std::thread::spawn(move || {
            let mut study = study;
            if let Err(e) = prepare_study_cancellable(&base_case, &study_dir, ratio, &thread_cancel)
            {
                study.failure = Some(if e.kind() == std::io::ErrorKind::Interrupted {
                    e.to_string()
                } else {
                    format!("{PREPARE_FAILURE_PREFIX}: {e}")
                });
                let _ = tx.send(study);
                return;
            }
            // The copies are ready: tells the panel to leave "Preparing meshes…".
            let _ = tx.send(study.clone());
            let make_backend = || factory(&installation);
            run_study(
                &mut study,
                &installation,
                num_cores,
                &make_backend,
                &thread_cancel,
                &mut |s| {
                    let _ = tx.send(s.clone());
                },
            );
        });
        self.running = Some(RunningStudy { rx, cancel });
        true
    }

    /// Takes every progress update the study thread has sent; saves the study once it ends.
    pub fn poll(&mut self) {
        let Some(running) = &self.running else {
            return;
        };
        let mut finished = false;
        loop {
            match running.rx.try_recv() {
                Ok(study) => {
                    // Any message means preparation is over (copied, failed, or cancelled).
                    self.preparing = false;
                    finished = !study.is_running();
                    self.current = Some(study);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            self.running = None;
            self.preparing = false;
            self.refresh_mesh_links();
            if let Some(study) = self.current.clone() {
                self.store.upsert(study);
                self.save_store("finished");
            }
        }
    }

    /// Saves the study file; a failure is shown as a named banner, never ignored. `when` is
    /// "started" or "finished".
    fn save_store(&mut self, when: &str) {
        match self.store.save(&self.project_dir, &self.project_name) {
            Ok(()) => self.save_error = None,
            Err(e) => {
                self.save_error = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "convergence_study.the_convergence_study_but_could_not",
                        when = when,
                        e = e
                    ),
                    ui_text::tr!("convergence_study.check_the_project_folder_is_writable"),
                    ui_text::tr!("convergence_study.dismiss"),
                ));
            }
        }
    }

    /// The Loading state's text: preparation first, then per-mesh progress.
    pub fn loading_text(&self) -> String {
        if self.preparing {
            return PREPARING_TEXT.to_string();
        }
        self.current
            .as_ref()
            .map(Self::progress_text)
            .unwrap_or_else(|| PREPARING_TEXT.to_string())
    }

    /// Stops the running study at its next check (UX Baseline: an operation longer than 10 s
    /// can be cancelled).
    pub fn cancel(&mut self) {
        if let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The Loading state's progress text.
    pub fn progress_text(study: &ConvergenceStudy) -> String {
        let active = study
            .cases
            .iter()
            .position(|c| matches!(c.status, CaseStatus::Meshing | CaseStatus::Solving))
            .or_else(|| {
                study
                    .cases
                    .iter()
                    .position(|c| c.status == CaseStatus::Queued)
            });
        match active {
            Some(i) => ui_text::tr!(
                "convergence_study.running_convergence_study_mesh_of",
                i = i + 1,
                cases = study.cases.len(),
                label = study.cases[i].status.label().to_lowercase()
            ),
            None => ui_text::tr!("convergence_study.running_convergence_study_computing_the")
                .to_string(),
        }
    }

    /// TOR-07-m4G4lEn / TOR-07-oj6yD5f: one result line per chosen quantity, following the
    /// wireframe ("GCI = 1.8% · Asymptotic range: Pass · Verdict: Pass (tolerance 3%)").
    pub fn result_line(result: &QuantityResult) -> String {
        ui_text::tr!(
            "convergence_study.gci_p_asymptotic_range_ratio_band",
            label = result.quantity.label(),
            gci_percent = format!("{:.1}", result.verdict.gci_percent),
            p = format!("{:.2}", result.gci.p),
            tr = if result.asymptotic.pass {
                ui_text::tr!("convergence_study.pass")
            } else {
                ui_text::tr!("convergence_study.fail")
            },
            ratio = format!("{:.2}", result.asymptotic.ratio),
            band = format!("{:.0}", result.asymptotic.band * 100.0),
            tr2 = if result.verdict.pass {
                ui_text::tr!("convergence_study.pass")
            } else {
                ui_text::tr!("convergence_study.fail")
            },
            tolerance_percent = result.verdict.tolerance_percent
        )
    }

    pub fn populated_lines(&self) -> Vec<String> {
        self.current
            .iter()
            .flat_map(|s| s.results.iter().map(Self::result_line))
            .collect()
    }

    fn error_banner(&self) -> Option<ErrorBanner> {
        if let Some(b) = self.load_error.clone().or_else(|| self.start_error.clone()) {
            return Some(b);
        }
        let failure = self.current.as_ref()?.failure.clone()?;
        let next_action = if failure.starts_with(PREPARE_FAILURE_PREFIX.get()) {
            ui_text::tr!("convergence_study.generate_the_mesh_on_the_mesh_2")
        } else {
            ui_text::tr!("convergence_study.check_the_case_has_force_coefficients")
        };
        Some(ErrorBanner::new(
            ui_text::tr!(
                "convergence_study.convergence_study_failed",
                failure = failure
            ),
            next_action,
            ui_text::tr!("convergence_study.new_convergence_study"),
        ))
    }

    /// The region's header row ("New Convergence Study…") plus the card in its current state,
    /// and the form while it is open.
    pub fn render(&mut self, ui: &mut egui::Ui) {
        self.poll();
        let mut start_button = None;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(ui_text::tr!("convergence_study.mesh_convergence_gci_study"))
                    .strong(),
            );
            // Keyboard & focus baseline (TOR-01-21o2j3S pattern): the button carries a stable
            // id so focus returns to it when the form it opens is closed.
            let running = self.is_running();
            let start = ui
                .push_id(open_button_id(), |ui| {
                    tool_button::with_icon(
                        ui,
                        Icon::New,
                        ui_text::tr!("convergence_study.new_convergence_study"),
                        None,
                        |ui, text| {
                            crate::widgets::skippable::add_enabled_skippable(
                                ui,
                                !running,
                                egui::Button::new(text),
                            )
                        },
                    )
                    .on_hover_text(ui_text::tr!("convergence_study.run_the_case_on_finer_and"))
                })
                .inner;
            self.open_button = Some(start.id);
            start_button = Some(start.clone());
            if start.clicked() {
                self.open_form();
            }
        });

        if let Some(banner) = self.save_error.clone() {
            if banner.ui(ui).clicked() {
                self.save_error = None;
            }
        }

        match self.state() {
            StudyPanelState::Empty => {
                ui.label(EMPTY_TEXT);
            }
            StudyPanelState::Loading => {
                let text = self.loading_text();
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(text);
                });
                if let Some(study) = &self.current {
                    Self::render_case_table(ui, study, &[]);
                }
                let cancel = ui
                    .button(ui_text::tr!("convergence_study.cancel_study"))
                    .on_hover_text(ui_text::tr!(
                        "convergence_study.stop_the_mesh_convergence_study"
                    ));
                // The study button disabled itself when it was pressed: focus goes to Cancel, the
                // nearest control still enabled, not back to the menu bar.
                if let Some(start) = &start_button {
                    crate::widgets::skippable::hand_focus_to(start, &cancel);
                }
                if cancel.clicked() {
                    self.cancel();
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(200));
            }
            StudyPanelState::Error => {
                if let Some(banner) = self.error_banner() {
                    if banner.ui(ui).clicked() {
                        if self.load_error.is_some() {
                            let (dir, name, case) = (
                                self.project_dir.clone(),
                                self.project_name.clone(),
                                self.base_case.clone(),
                            );
                            self.open(&dir, &name, &case);
                        } else if self.start_error.take().is_none() {
                            self.open_form();
                        }
                    }
                }
            }
            StudyPanelState::Populated => {
                if let Some(study) = &self.current {
                    ui.label(ui_text::tr!(
                        "convergence_study.last_study_refinement_ratio_tolerance",
                        label = study.ratio.label(),
                        tolerance_percent = study.tolerance_percent
                    ));
                    for result in &study.results {
                        let line = Self::result_line(result);
                        let text = egui::RichText::new(line).strong();
                        if result.verdict.pass && result.asymptotic.pass {
                            ui.label(text);
                        } else {
                            ui.label(text.color(ui.visuals().error_fg_color));
                        }
                    }
                    if let Some(warning) = self.mesh_warning() {
                        ui.colored_label(ui.visuals().error_fg_color, warning);
                    }
                    Self::render_case_table(ui, study, &self.mesh_links);
                    // MSH-40: each quantity against cell size, with the extrapolated value
                    // at zero cell size and the GCI error bars.
                    for result in &study.results {
                        if let Some(plot) = numerical_trust::plot::quantity_plot(study, result) {
                            Self::render_plot(ui, result.quantity.label(), &plot);
                        }
                    }
                }
            }
        }

        if self.form.is_some() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.close_form(ui);
            } else {
                self.render_form(ui);
            }
        }
    }

    /// Closes the form and returns focus to the "New Convergence Study…" button that opened it
    /// (Keyboard & focus baseline).
    fn close_form(&mut self, ui: &egui::Ui) {
        self.form = None;
        if let Some(id) = self.open_button {
            ui.memory_mut(|m| m.request_focus(id));
        }
    }

    /// MSH-40: the heading of a quantity's convergence plot.
    pub fn plot_heading(label: &str) -> String {
        ui_text::tr!(
            "convergence_study.against_cell_size_extrapolated_to_zero",
            label = label
        )
    }

    /// MSH-40: one quantity's plot (mesh values, GCI error bars, extrapolated value at h = 0)
    /// and the same numbers as a table under it.
    fn render_plot(ui: &mut egui::Ui, label: &str, plot: &numerical_trust::plot::QuantityPlot) {
        let heading = Self::plot_heading(label);
        ui.label(egui::RichText::new(&heading).strong());
        let accent = ui.visuals().hyperlink_color;
        let extrapolated_color = ui.visuals().warn_fg_color;
        egui_plot::Plot::new(("convergence_plot", label))
            .height(180.0)
            .custom_x_axes(vec![crate::screens::plot_series::x_axis_hints(
                ui,
                ui_text::tr!("convergence_study.cell_size_h_n_1_d"),
            )])
            .y_axis_label(label)
            .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
            .allow_scroll(false)
            .allow_drag(false)
            .include_x(0.0)
            .show_named(
                ui,
                ui_text::tr!("convergence_study.convergence_study_plot"),
                |plot_ui| {
                    let values: Vec<[f64; 2]> =
                        plot.meshes.iter().map(|p| [p.h, p.value]).collect();
                    plot_ui.line(
                        egui_plot::Line::new(egui_plot::PlotPoints::from(values.clone()))
                            .color(accent)
                            .name(label),
                    );
                    plot_ui.points(
                        egui_plot::Points::new(egui_plot::PlotPoints::from(values))
                            .radius(4.0_f32)
                            .color(accent)
                            .name(label),
                    );
                    for point in &plot.meshes {
                        if let Some(e) = point.error {
                            plot_ui.line(
                                egui_plot::Line::new(egui_plot::PlotPoints::from(vec![
                                    [point.h, point.value - e],
                                    [point.h, point.value + e],
                                ]))
                                .color(accent)
                                .name(ui_text::tr!("convergence_study.gci_error_bar")),
                            );
                        }
                    }
                    if let Some(fine) = plot.meshes.last() {
                        plot_ui.line(
                            egui_plot::Line::new(egui_plot::PlotPoints::from(vec![
                                [fine.h, fine.value],
                                [plot.extrapolated.0, plot.extrapolated.1],
                            ]))
                            .color(extrapolated_color)
                            .style(egui_plot::LineStyle::dashed_dense())
                            .name(ui_text::tr!("convergence_study.extrapolated")),
                        );
                    }
                    plot_ui.points(
                        egui_plot::Points::new(egui_plot::PlotPoints::from(vec![[
                            plot.extrapolated.0,
                            plot.extrapolated.1,
                        ]]))
                        .radius(5.0_f32)
                        .shape(egui_plot::MarkerShape::Diamond)
                        .color(extrapolated_color)
                        .name(ui_text::tr!("convergence_study.extrapolated")),
                    );
                },
            );
        egui::Grid::new(("convergence_plot_table", label))
            .striped(true)
            .show(ui, |ui| {
                for header in [
                    ui_text::tr!("convergence_study.mesh"),
                    ui_text::tr!("convergence_study.cells"),
                    "h",
                    label,
                    ui_text::tr!("convergence_study.gci"),
                ] {
                    ui.label(header);
                }
                ui.end_row();
                for p in &plot.meshes {
                    ui.label(&p.name);
                    ui.label(p.cells.to_string());
                    ui.label(format_significant(p.h));
                    ui.label(format_significant(p.value));
                    ui.label(p.error.map_or("—".to_string(), format_significant));
                    ui.end_row();
                }
                ui.label(ui_text::tr!("convergence_study.extrapolated"));
                ui.label("—");
                ui.label("0");
                ui.label(format_significant(plot.extrapolated.1));
                ui.label("—");
                ui.end_row();
            });
    }

    fn render_case_table(ui: &mut egui::Ui, study: &ConvergenceStudy, links: &[MeshLink]) {
        egui::Grid::new("convergence_study_cases")
            .striped(true)
            .show(ui, |ui| {
                ui.label(ui_text::tr!("convergence_study.mesh"));
                ui.label(ui_text::tr!("convergence_study.cells"));
                ui.label(ui_text::tr!("convergence_study.status"));
                ui.label(ui_text::tr!("convergence_study.mesh_version"));
                ui.label(ui_text::tr!("convergence_study.mesh_on_disk"));
                ui.end_row();
                for (i, case) in study.cases.iter().enumerate() {
                    ui.label(
                        case.cell_count
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "—".to_string()),
                    );
                    ui.label(case.status.label());
                    ui.label(Self::mesh_version_text(case));
                    ui.label(links.get(i).map(|l| l.label()).unwrap_or("—"));
                    ui.end_row();
                }
            });
    }

    /// MSH-44: the first 12 digits of the mesh version a case's result is linked to.
    pub fn mesh_version_text(case: &numerical_trust::study::StudyCase) -> String {
        case.mesh_version
            .as_deref()
            .map(|v| v.chars().take(12).collect())
            .unwrap_or_else(|| "—".to_string())
    }

    /// The S-06 `Form`: every field labelled, each error shown next to its field, focus on
    /// the safe "Cancel" when it opens and on the first invalid field after a failed submit.
    fn render_form(&mut self, ui: &mut egui::Ui) {
        let mut submit = false;
        let mut cancel = false;
        let Some(form) = self.form.as_mut() else {
            return;
        };
        // The form's focusable controls in Tab order, for the modal focus cycle.
        let mut order: Vec<egui::Id> = Vec::new();
        modal::backdrop(ui.ctx(), "convergence_study_form_backdrop");
        modal::dialog_window(ui_text::tr!("convergence_study.new_convergence_study_2")).show(
            ui.ctx(),
            |ui| {
                let ratio_label = ui.label(ui_text::tr!("convergence_study.refinement_ratio"));
                ui.horizontal(|ui| {
                    for ratio in RefinementRatio::ALL {
                        let r = ui
                            .radio_value(&mut form.ratio, ratio, ratio.label())
                            .on_hover_text(crate::option_hints::refinement_ratio(ratio))
                            .labelled_by(ratio_label.id);
                        order.push(r.id);
                    }
                });

                let quantities_label =
                    ui.label(ui_text::tr!("convergence_study.output_quantities"));
                ui.horizontal(|ui| {
                    for (i, q) in OutputQuantity::ALL.into_iter().enumerate() {
                        let r = ui
                            .checkbox(&mut form.quantities[i], q.label())
                            .on_hover_text(ui_text::tr!(
                                "convergence_study.judge_convergence_on_this_quantity"
                            ))
                            .labelled_by(quantities_label.id);
                        order.push(r.id);
                        if i == 0 && form.pending_focus == Some(FormField::Quantities) {
                            r.request_focus();
                            form.pending_focus = None;
                        }
                    }
                });
                if let Some(err) = &form.quantities_error {
                    ui.colored_label(ui.visuals().error_fg_color, err);
                }

                let tolerance_label = ui.label(ui_text::tr!("convergence_study.gci_tolerance"));
                let tol = ui
                    .text_edit_singleline(&mut form.tolerance_text)
                    .on_hover_text(ui_text::tr!(
                        "convergence_study.the_largest_change_between_meshes_that"
                    ))
                    .labelled_by(tolerance_label.id);
                order.push(tol.id);
                if form.pending_focus == Some(FormField::Tolerance) {
                    tol.request_focus();
                    form.pending_focus = None;
                }
                if let Some(err) = &form.tolerance_error {
                    ui.colored_label(ui.visuals().error_fg_color, err);
                }

                ui.horizontal(|ui| {
                    let c = ui
                        .button(ui_text::tr!("convergence_study.cancel"))
                        .on_hover_text(ui_text::tr!(
                            "convergence_study.close_without_starting_a_study"
                        ));
                    order.push(c.id);
                    if form.needs_initial_focus {
                        c.request_focus();
                        form.needs_initial_focus = false;
                    }
                    if c.clicked() {
                        cancel = true;
                    }
                    let start = ui
                        .button(ui_text::tr!("convergence_study.start_study"))
                        .on_hover_text(ui_text::tr!("convergence_study.run_the_case_on_the_three"));
                    order.push(start.id);
                    if start.clicked() {
                        submit = true;
                    }
                });
            },
        );
        self.modal_focus.cycle(ui.ctx(), &order);
        if cancel {
            self.close_form(ui);
        } else if submit && self.submit_form() {
            if let Some(id) = self.open_button {
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use numerical_trust::gci::{compute_gci, GciInput, SAFETY_FACTOR_THREE_GRID};
    use numerical_trust::verdict::{asymptotic_range_check, verdict};
    use run_control::history::{RunHistory, RunRecord, RunSource, RunStatusRecord};
    use std::sync::atomic::AtomicU32;
    use stub_backend::StubBackend;

    pub fn unique_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "orion-convergence-panel-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn write_case(case_dir: &Path) {
        write_case_with_back(case_dir, "patch");
    }

    /// `write_case` with a `frontAndBack` patch of type `back_type` (`empty` makes the case 2D).
    /// The mesh is complete before the run is recorded, as in a real case: a mesh file written
    /// after the run's `started_at` (to the second) is a re-mesh, and the study refuses to bind
    /// to that run (issue #40) — rewriting `constant/polyMesh/boundary` after this helper made
    /// `test_issue_41_2d_case_starts_a_d2_study` fail whenever the clock crossed a second.
    fn write_case_with_back(case_dir: &Path, back_type: &str) {
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        std::fs::create_dir_all(case_dir.join("constant/polyMesh")).unwrap();
        std::fs::write(
            case_dir.join("system/blockMeshDict"),
            "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (20 20 20) simpleGrading (1 1 1)\n);\n",
        )
        .unwrap();
        // A real case always has one; stopping a solve (RunSession::cancel) rewrites its
        // startFrom so the run can be resumed.
        std::fs::write(case_dir.join("system/controlDict"), "endTime 1000;\n").unwrap();
        std::fs::write(case_dir.join("constant/polyMesh/owner"), "2\n(\n0\n1\n)\n").unwrap();
        write_boundary(case_dir, back_type);
        record_run(case_dir, "run-1", RunStatusRecord::Converged);
    }

    /// The case's `constant/polyMesh/boundary`, in OpenFOAM's format: `inlet`, `walls`, and a
    /// `frontAndBack` patch of type `back_type` (`empty` makes the case 2D).
    fn write_boundary(case_dir: &Path, back_type: &str) {
        let mut text = String::from(
            "FoamFile\n{\n    version     2.0;\n    format      ascii;\n    class       \
             polyBoundaryMesh;\n    object      boundary;\n}\n\n3\n(\n",
        );
        for (i, (name, kind)) in [
            ("inlet", "patch"),
            ("walls", "wall"),
            ("frontAndBack", back_type),
        ]
        .iter()
        .enumerate()
        {
            text.push_str(&format!(
                "    {name}\n    {{\n        type            {kind};\n        nFaces          \
                 1;\n        startFace       {i};\n    }}\n"
            ));
        }
        text.push_str(")\n");
        std::fs::write(case_dir.join("constant/polyMesh/boundary"), text).unwrap();
    }

    /// Issue #41: a study started from S-06 on a 2D case (an `empty` front and back, one cell
    /// thick along x3) is a d = 2 study, saved as such; a 3D case stays d = 3.
    #[test]
    fn test_issue_41_2d_case_starts_a_d2_study() {
        for (back, blocks, want) in [("empty", "(20 20 1)", 2), ("patch", "(20 20 20)", 3)] {
            let root = unique_dir(&format!("issue-41-{back}"));
            let base = root.join("case");
            write_case_with_back(&base, back);
            std::fs::write(
                base.join("system/blockMeshDict"),
                format!(
                    "blocks\n(\n    hex (0 1 2 3 4 5 6 7) {blocks} simpleGrading (1 1 1)\n);\n"
                ),
            )
            .unwrap();
            let mut panel = stalled_panel();
            panel.open(&root, "proj", &base);
            panel.open_form();
            assert!(panel.submit_form(), "{:?}", panel.start_error);
            assert_eq!(panel.current.as_ref().unwrap().dimension, want, "{back}");
            assert_eq!(
                StudyStore::load(&root, "proj").unwrap().studies[0].dimension,
                want
            );
            wait_until(|| {
                panel.poll();
                !panel.preparing
            });
            let mesh_2 = panel.current.as_ref().unwrap().cases[2].dir.clone();
            let refined = std::fs::read_to_string(mesh_2.join("system/blockMeshDict")).unwrap();
            // The default ratio is √2, so mesh-2 is refined by 2 in each refined direction.
            let want_blocks = if want == 2 { "(40 40 1)" } else { "(40 40 40)" };
            assert!(refined.contains(want_blocks), "{back}: {refined}");
            cancel_and_wait(&mut panel);
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// Issue #40: appends run `id` of `case_dir`, started now (after its mesh was written), to
    /// project "proj"'s Run History in the case's parent folder — the run a study binds to.
    pub fn record_run(case_dir: &Path, id: &str, status: RunStatusRecord) {
        let path = case_dir.parent().unwrap().join("proj.runs.json");
        let mut runs = if path.exists() {
            RunHistory::load(&path).unwrap()
        } else {
            RunHistory::default()
        };
        runs.records.push(RunRecord {
            inputs: None,
            id: id.to_string(),
            started_at: change_history::now_rfc3339(),
            status,
            source: RunSource::Interactive,
            log_path: None,
            locked: false,
            case_dir: Some(case_dir.to_path_buf()),
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        });
        runs.save(&path).unwrap();
    }

    /// A completed 2:1 study (64 000 / 8 000 / 1 000 cells) on the manufactured solution
    /// φ(h) = φ∞ + C·h², with the chosen quantities and a 3 % tolerance.
    pub fn completed_2_to_1_study(base: &Path, quantities: &[OutputQuantity]) -> ConvergenceStudy {
        let mut s = ConvergenceStudy::new(
            1,
            base,
            [base.join("m0"), base.join("m1"), base.join("m2")],
            RefinementRatio::Two,
            quantities.to_vec(),
            3.0,
        );
        let h2 = |n: f64| n.powf(-2.0 / 3.0);
        for (i, cells) in [1_000.0, 8_000.0, 64_000.0].into_iter().enumerate() {
            s.cases[i].cell_count = Some(cells as usize);
            s.cases[i].status = CaseStatus::Done;
            // The values the results below are computed from (Cd, Cl, Cm: c = 2, 3, 4).
            s.cases[i].final_values = Some(numerical_trust::study::ForceValues {
                cd: 0.5 + 2.0 * h2(cells),
                cl: 0.5 + 3.0 * h2(cells),
                cm: 0.5 + 4.0 * h2(cells),
            });
        }
        s.results = quantities
            .iter()
            .enumerate()
            .map(|(k, &q)| {
                let c = 2.0 + k as f64;
                let phi = |n: f64| 0.5 + c * h2(n);
                let gci = compute_gci(
                    &GciInput {
                        cell_counts: [64_000, 8_000, 1_000],
                        values: [phi(64_000.0), phi(8_000.0), phi(1_000.0)],
                        dimension: 3,
                    },
                    SAFETY_FACTOR_THREE_GRID,
                )
                .unwrap();
                QuantityResult {
                    quantity: q,
                    gci,
                    verdict: verdict(gci.gci_fine21, 3.0).unwrap(),
                    asymptotic: asymptotic_range_check(gci.asymptotic_ratio),
                }
            })
            .collect();
        s
    }

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, f: impl FnOnce(&mut egui::Ui)) {
        ctx.begin_frame(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            events,
            ..Default::default()
        });
        egui::CentralPanel::default().show(ctx, f);
        let _ = ctx.end_frame();
    }

    fn escape() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// TOR-07-NFsnsuB: Given a case and a chosen refinement ratio of √2, When the user clicks
    /// "New Convergence Study…" and confirms the ratio, Then two additional meshes are
    /// generated at that ratio And all three runs (original plus two) are queued.
    #[test]
    fn test_tor_07_nfsnsub_new_study_confirm_queues_three_runs() {
        let root = unique_dir("nfsnsub");
        let base = root.join("case");
        write_case(&base);
        let mut panel = ConvergenceStudyPanel {
            // A solver that never finishes, so the queue is observed before it advances.
            backend_factory: Arc::new(|_| Box::new(StubBackend::new().with_delay_polls(1_000_000))),
            installation: Ok(crate::screens::mesh_workspace::tests::test_install()),
            num_cores: Some(1),
            ..Default::default()
        };
        panel.open(&root, "proj", &base);
        assert_eq!(panel.state(), StudyPanelState::Empty);

        panel.open_form();
        assert_eq!(panel.form.as_ref().unwrap().ratio, RefinementRatio::Sqrt2);
        assert!(panel.submit_form());

        // The region is in Loading straight away — the copies are made on the study thread.
        assert_eq!(panel.state(), StudyPanelState::Loading);
        assert_eq!(panel.loading_text(), PREPARING_TEXT);
        let study = panel.current.clone().unwrap();
        assert_eq!(study.ratio, RefinementRatio::Sqrt2);
        assert_eq!(study.cases.len(), 3, "original plus two");
        assert!(study.cases.iter().all(|c| c.status == CaseStatus::Queued));

        wait_until(|| {
            panel.poll();
            !panel.preparing
        });
        let study = panel.current.clone().unwrap();
        let block = |i: usize| {
            std::fs::read_to_string(study.cases[i].dir.join("system/blockMeshDict")).unwrap()
        };
        assert!(block(0).contains("(20 20 20)"));
        assert!(block(1).contains("(28 28 28)"));
        assert!(block(2).contains("(40 40 40)"));
        assert_eq!(panel.state(), StudyPanelState::Loading);
        assert!(
            ConvergenceStudyPanel::progress_text(&study).starts_with("Running convergence study")
        );
        // The queued study is saved to the project's study file straight away.
        assert_eq!(StudyStore::load(&root, "proj").unwrap().studies.len(), 1);

        panel.cancel();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while panel.is_running() && std::time::Instant::now() < deadline {
            panel.poll();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!panel.is_running());
        assert_eq!(
            panel.current.as_ref().unwrap().failure.as_deref(),
            Some("the study was cancelled")
        );
        assert_eq!(panel.state(), StudyPanelState::Error);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Issue #40: a study started from S-06 records the run it covers — the latest run in the
    /// project's Run History that solved this case on its current mesh (not a later run of
    /// another case) — and saves it with the study.
    #[test]
    fn test_issue_40_new_study_records_the_run_it_covers() {
        let root = unique_dir("issue-40-start");
        let base = root.join("case");
        write_case(&base);
        record_run(&base, "run-2", RunStatusRecord::Converged);
        record_run(&root.join("other"), "run-3", RunStatusRecord::Converged);
        let mut panel = stalled_panel();
        panel.open(&root, "proj", &base);
        panel.open_form();
        assert!(panel.submit_form());
        let want = Some("run-2".to_string());
        assert_eq!(panel.current.as_ref().unwrap().run_id, want);
        assert_eq!(
            StudyStore::load(&root, "proj").unwrap().studies[0].run_id,
            want,
            "saved with the study"
        );
        cancel_and_wait(&mut panel);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// One refusal case: its label, the setup that causes it (given the project folder and the
    /// base case), and the problem and next-action text the start error must contain.
    type RefusalCase<'a> = (&'a str, &'a dyn Fn(&Path, &Path), &'a str, &'a str);

    /// Issue #40: a study that cannot be bound to a finished run on the case's current mesh is
    /// refused before anything starts — a named error next to Start with the next action — for
    /// no run of the case, a failed or stopped (e.g. diverged and stopped) latest run, a re-mesh
    /// after the latest run, and an unreadable Run History. No study is saved.
    #[test]
    fn test_issue_40_study_refused_without_a_finished_run_on_the_current_mesh() {
        let cases: [RefusalCase; 5] = [
            (
                "no-run",
                &|root, _| std::fs::remove_file(root.join("proj.runs.json")).unwrap(),
                "this case has not been run yet",
                "Run the base case on Run & Monitoring first",
            ),
            (
                "failed",
                &|_, base| record_run(base, "run-2", RunStatusRecord::Failed),
                "the latest run of this case (run-2) did not finish successfully (Failed)",
                "Run the base case again on Run & Monitoring",
            ),
            (
                "stopped",
                &|_, base| record_run(base, "run-2", RunStatusRecord::Stopped),
                "(run-2) did not finish successfully (Stopped)",
                "Run the base case again on Run & Monitoring",
            ),
            (
                "re-meshed",
                &|_, base| {
                    // The case's only run started before its current mesh was written.
                    let path = base.parent().unwrap().join("proj.runs.json");
                    let mut runs = RunHistory::load(&path).unwrap();
                    runs.records[0].started_at = "2020-01-01T00:00:00Z".to_string();
                    runs.save(&path).unwrap();
                },
                "this case was re-meshed after its latest run (run-1)",
                "Run the base case again on Run & Monitoring",
            ),
            (
                "unreadable-history",
                &|root, _| std::fs::write(root.join("proj.runs.json"), "not json").unwrap(),
                "the project's run history (proj.runs.json) could not be read",
                "Check that the project folder is readable",
            ),
        ];
        for (label, setup, problem, action) in cases {
            let root = unique_dir(&format!("issue-40-refused-{label}"));
            let base = root.join("case");
            write_case(&base);
            setup(&root, &base);
            let mut panel = stalled_panel();
            panel.open(&root, "proj", &base);
            panel.open_form();
            assert!(!panel.submit_form(), "{label}: refused");
            let banner = panel.start_error.as_ref().expect("a named start error");
            assert!(
                banner
                    .problem
                    .starts_with("Cannot start the convergence study: ")
                    && banner.problem.contains(problem),
                "{label}: {}",
                banner.problem
            );
            assert!(
                banner.next_action.contains(action),
                "{label}: {}",
                banner.next_action
            );
            assert!(panel.current.is_none() && !panel.is_running(), "{label}");
            assert!(
                StudyStore::load(&root, "proj").unwrap().studies.is_empty(),
                "{label}: nothing saved"
            );
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// A panel whose solver never finishes, so a started study stays observable.
    fn stalled_panel() -> ConvergenceStudyPanel {
        ConvergenceStudyPanel {
            backend_factory: Arc::new(|_| Box::new(StubBackend::new().with_delay_polls(1_000_000))),
            installation: Ok(crate::screens::mesh_workspace::tests::test_install()),
            num_cores: Some(1),
            ..Default::default()
        }
    }

    fn cancel_and_wait(panel: &mut ConvergenceStudyPanel) {
        panel.cancel();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while panel.is_running() && std::time::Instant::now() < deadline {
            panel.poll();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// TOR-07-m4G4lEn: Given three completed runs at three mesh refinements in a 2:1 ratio
    /// sequence, When the convergence study completes, Then a GCI value is displayed for each
    /// chosen output quantity.
    #[test]
    fn test_tor_07_m4g4len_completed_study_displays_gci_per_chosen_quantity() {
        let root = unique_dir("m4g4len");
        let mut panel = ConvergenceStudyPanel {
            current: Some(completed_2_to_1_study(
                &root,
                &[OutputQuantity::Cd, OutputQuantity::Cl],
            )),
            ..Default::default()
        };
        assert_eq!(panel.state(), StudyPanelState::Populated);
        let lines = panel.populated_lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("Cd: GCI = "), "{}", lines[0]);
        assert!(lines[1].starts_with("Cl: GCI = "), "{}", lines[1]);
        assert!(lines[0].contains("p = 2.00"), "{}", lines[0]);
        // And it renders without the Empty/Loading text.
        let ctx = egui::Context::default();
        frame(&ctx, vec![], |ui| panel.render(ui));
    }

    /// MSH-44: Given a project saved with a completed study, When it is reopened, Then the
    /// study shows with all three meshes (each with its mesh version and "Matches"), and all
    /// its results; And when a mesh is gone a named warning says which and what to do.
    #[test]
    fn test_msh_44_reopened_project_shows_the_study_with_every_mesh_and_result() {
        let root = unique_dir("msh44");
        let mut study = completed_2_to_1_study(&root, &[OutputQuantity::Cd, OutputQuantity::Cl]);
        for (i, case) in study.cases.iter_mut().enumerate() {
            let mesh = case.dir.join("constant").join("polyMesh");
            std::fs::create_dir_all(&mesh).unwrap();
            std::fs::write(mesh.join("owner"), format!("mesh {i}")).unwrap();
            case.mesh_version = Some(numerical_trust::study::mesh_version(&case.dir).unwrap());
        }
        let mut store = StudyStore::default();
        store.upsert(study.clone());
        store.save(&root, "proj").unwrap();

        let mut panel = ConvergenceStudyPanel::default();
        panel.open(&root, "proj", &root);
        assert_eq!(panel.state(), StudyPanelState::Populated);
        assert_eq!(panel.current.as_ref().unwrap(), &study);
        assert_eq!(panel.populated_lines().len(), 2);
        assert_eq!(panel.mesh_links, vec![MeshLink::Matches; 3]);
        assert_eq!(panel.mesh_warning(), None);
        assert_eq!(panel.current.as_ref().unwrap().missing_items(), 0);
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        for _ in 0..2 {
            ctx.begin_frame(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1024.0, 1400.0),
                )),
                ..Default::default()
            });
            egui::CentralPanel::default().show(&ctx, |ui| panel.render(ui));
            let output = ctx.end_frame();
            texts = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        for case in &study.cases {
            assert!(texts.contains(&case.name), "{texts:?}");
            assert!(
                texts.contains(&ConvergenceStudyPanel::mesh_version_text(case)),
                "{texts:?}"
            );
        }
        assert_eq!(texts.iter().filter(|t| *t == "Matches").count(), 3);

        // A mesh folder deleted since: the reopened study says which mesh and the next action.
        std::fs::remove_dir_all(study.cases[1].dir.join("constant")).unwrap();
        panel.open(&root, "proj", &root);
        let warning = panel.mesh_warning().expect("a warning");
        assert!(warning.contains("mesh-1 (missing)"), "{warning}");
        assert!(
            warning.contains("Start a new convergence study"),
            "{warning}"
        );
        assert_eq!(panel.current.as_ref().unwrap().missing_items(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MSH-40: a completed study shows each quantity's plot against cell size, with the
    /// extrapolated value at zero cell size in the table under it.
    #[test]
    fn test_msh_40_completed_study_shows_the_plot_and_its_table() {
        let root = unique_dir("msh40");
        let mut panel = ConvergenceStudyPanel {
            current: Some(completed_2_to_1_study(&root, &[OutputQuantity::Cd])),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        for _ in 0..2 {
            ctx.begin_frame(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1024.0, 1400.0),
                )),
                ..Default::default()
            });
            egui::CentralPanel::default().show(&ctx, |ui| panel.render(ui));
            let output = ctx.end_frame();
            texts = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        let heading = ConvergenceStudyPanel::plot_heading("Cd");
        assert!(texts.contains(&heading), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Extrapolated"), "{texts:?}");
        // The table's extrapolated value is the computed one (0.5 for this exact series).
        assert!(texts.iter().any(|t| t == "0.5"), "{texts:?}");
    }

    /// TOR-07-oj6yD5f: Given a completed study and a stated GCI tolerance of 3 %, When the
    /// results are displayed, Then a Pass or Fail verdict is shown against that 3 % tolerance
    /// And the asymptotic-range check result is shown alongside it.
    #[test]
    fn test_tor_07_oj6yd5f_results_show_verdict_against_3_percent_and_asymptotic_check() {
        let root = unique_dir("oj6yd5f");
        let panel = ConvergenceStudyPanel {
            current: Some(completed_2_to_1_study(&root, &[OutputQuantity::Cd])),
            ..Default::default()
        };
        let line = &panel.populated_lines()[0];
        let result = &panel.current.as_ref().unwrap().results[0];
        let expected_verdict = if result.verdict.gci_percent <= 3.0 {
            "Pass"
        } else {
            "Fail"
        };
        assert!(
            line.contains(&format!("Verdict: {expected_verdict} (tolerance 3%)")),
            "{line}"
        );
        assert!(line.contains("Asymptotic range: Pass (ratio"), "{line}");
        assert!(line.contains("band ±10%"), "{line}");

        // A GCI above the tolerance shows Fail against the same 3 %.
        let mut failing = result.clone();
        failing.verdict = verdict(0.034, 3.0).unwrap();
        assert!(
            ConvergenceStudyPanel::result_line(&failing).contains("Verdict: Fail (tolerance 3%)")
        );
    }

    /// Forms baseline: each invalid field gets its own error text, focus goes to the first
    /// invalid field, and nothing starts.
    #[test]
    fn test_form_validation_names_each_field_and_focuses_first_invalid() {
        let root = unique_dir("form");
        let base = root.join("case");
        write_case(&base);
        let mut panel = ConvergenceStudyPanel::default();
        panel.open(&root, "proj", &base);
        panel.open_form();
        {
            let form = panel.form.as_mut().unwrap();
            form.quantities = [false, false, false];
            form.tolerance_text = "abc".to_string();
        }
        assert!(!panel.submit_form());
        let form = panel.form.as_ref().unwrap();
        assert_eq!(
            form.quantities_error.as_deref(),
            Some("Choose at least one output quantity.")
        );
        assert_eq!(
            form.tolerance_error.as_deref(),
            Some("Tolerance must be a number greater than 0 and at most 100.")
        );
        assert_eq!(form.pending_focus, Some(FormField::Quantities));
        assert!(panel.current.is_none());

        let form = panel.form.as_mut().unwrap();
        form.quantities = [true, false, false];
        assert!(form.validate().is_none());
        assert_eq!(form.pending_focus, Some(FormField::Tolerance));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// UX Baseline "Keyboard & focus": the "New Convergence Study" form is modal — Tab, taken
    /// out of the raw input by `filter_modal_input` (as `gui.rs`'s `raw_input_hook` does),
    /// cycles through the form's own controls and never reaches the region's
    /// "New Convergence Study…" button behind it.
    #[test]
    fn test_form_is_modal_and_traps_tab() {
        let mut panel = ConvergenceStudyPanel::default();
        let ctx = egui::Context::default();
        frame(&ctx, vec![], |ui| panel.render(ui));
        panel.open_form();
        assert!(panel.modal_open());
        frame(&ctx, vec![], |ui| panel.render(ui));
        let behind = panel.open_button;
        assert!(behind.is_some());
        for _ in 0..20 {
            let mut raw = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            };
            panel.filter_modal_input(&mut raw);
            assert!(
                raw.events.is_empty(),
                "Tab must not reach egui's own traversal"
            );
            frame(&ctx, raw.events, |ui| panel.render(ui));
            let focused = ctx.memory(|m| m.focused());
            assert!(focused.is_some());
            assert_ne!(focused, behind, "focus left the modal form");
        }
        assert!(panel.form.is_some());
    }

    /// cWg5k62 core-count rule: with no project core count (detection failed and none
    /// entered), a study is refused with the problem and the fix — never run on a guessed count.
    #[test]
    fn test_study_without_core_count_is_refused_with_the_fix() {
        let root = unique_dir("no-cores");
        let base = root.join("case");
        write_case(&base);
        let mut panel = ConvergenceStudyPanel {
            num_cores: None,
            installation: Ok(crate::screens::mesh_workspace::tests::test_install()),
            ..Default::default()
        };
        panel.open(&root, "proj", &base);
        panel.open_form();
        assert!(!panel.submit_form());
        assert!(!panel.is_running() && !panel.preparing);
        assert!(panel.current.is_none());
        let banner = panel.start_error.clone().expect("a named error");
        assert!(
            banner.problem.contains("no core count"),
            "{}",
            banner.problem
        );
        assert_eq!(panel.state(), StudyPanelState::Error);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Destructive actions / keyboard baseline: the form opens with focus on the safe
    /// "Cancel", and Escape closes it without starting anything.
    #[test]
    fn test_form_escape_cancels_without_starting() {
        let mut panel = ConvergenceStudyPanel::default();
        panel.open_form();
        let ctx = egui::Context::default();
        frame(&ctx, vec![], |ui| panel.render(ui));
        assert!(panel.form.is_some());
        frame(&ctx, vec![escape()], |ui| panel.render(ui));
        assert!(panel.form.is_none());
        assert!(panel.current.is_none());
    }

    #[test]
    fn test_unreadable_study_file_enters_error_with_named_problem() {
        let root = unique_dir("load-error");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(StudyStore::path(&root, "proj"), "not json").unwrap();
        let mut panel = ConvergenceStudyPanel::default();
        panel.open(&root, "proj", &root.join("case"));
        assert_eq!(panel.state(), StudyPanelState::Error);
        assert!(panel
            .error_banner()
            .unwrap()
            .problem
            .contains("Could not load the convergence studies"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_case_without_block_mesh_dict_shows_start_error() {
        let root = unique_dir("start-error");
        // A meshed (snappyHexMesh-style) case that was run, but has no blockMeshDict to refine.
        write_case(&root.join("case"));
        std::fs::remove_file(root.join("case/system/blockMeshDict")).unwrap();
        let mut panel = ConvergenceStudyPanel {
            installation: Ok(crate::screens::mesh_workspace::tests::test_install()),
            ..Default::default()
        };
        panel.open(&root, "proj", &root.join("case"));
        panel.open_form();
        assert!(panel.submit_form());
        wait_until(|| {
            panel.poll();
            !panel.is_running()
        });
        assert_eq!(panel.state(), StudyPanelState::Error);
        let banner = panel.error_banner().unwrap();
        assert!(
            banner.problem.contains("could not prepare the meshes")
                && banner.problem.contains("system/blockMeshDict"),
            "{}",
            banner.problem
        );
        assert_eq!(
            banner.next_action,
            "Generate the mesh on the Mesh tab first, then start a new study."
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Polls `done` every 10 ms for up to 10 s.
    fn wait_until(mut done: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !done() {
            assert!(std::time::Instant::now() < deadline, "timed out");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Progress feedback baseline: Cancel works while the case is still being copied — the
    /// study ends as cancelled, never left running.
    #[test]
    fn test_cancel_during_preparation_ends_study_as_cancelled() {
        let root = unique_dir("prep-cancel");
        let base = root.join("case");
        write_case(&base);
        let mut panel = ConvergenceStudyPanel {
            backend_factory: Arc::new(|_| Box::new(StubBackend::new().with_delay_polls(1_000_000))),
            installation: Ok(crate::screens::mesh_workspace::tests::test_install()),
            num_cores: Some(1),
            ..Default::default()
        };
        panel.open(&root, "proj", &base);
        panel.open_form();
        assert!(panel.submit_form());
        assert!(panel.preparing);
        panel.cancel();
        wait_until(|| {
            panel.poll();
            !panel.is_running()
        });
        assert!(!panel.preparing);
        assert_eq!(
            panel.current.as_ref().unwrap().failure.as_deref(),
            Some("the study was cancelled")
        );
        assert_eq!(panel.state(), StudyPanelState::Error);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A study file that cannot be written is reported as a named banner (problem plus next
    /// action), never ignored — and the study itself still starts.
    #[test]
    fn test_save_failure_at_study_start_shows_named_banner() {
        let root = unique_dir("save-fail");
        let base = root.join("case");
        write_case(&base);
        let mut panel = ConvergenceStudyPanel {
            backend_factory: Arc::new(|_| Box::new(StubBackend::new().with_delay_polls(1_000_000))),
            installation: Ok(crate::screens::mesh_workspace::tests::test_install()),
            num_cores: Some(1),
            ..Default::default()
        };
        panel.open(&root, "proj", &base);
        // The study file's place is taken by a folder, so it cannot be written (the project's
        // Run History, next to it, still reads).
        std::fs::create_dir_all(StudyStore::path(&root, "proj")).unwrap();
        panel.open_form();
        assert!(panel.submit_form());
        let banner = panel.save_error.clone().expect("a save-failure banner");
        assert!(
            banner
                .problem
                .starts_with("The convergence study started but could not be saved"),
            "{}",
            banner.problem
        );
        assert!(banner.next_action.contains("project folder is writable"));
        assert_eq!(panel.state(), StudyPanelState::Loading);
        panel.cancel();
        wait_until(|| {
            panel.poll();
            !panel.is_running()
        });
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Keyboard & focus baseline (TOR-01-21o2j3S pattern): a keyboard user tabs to "New
    /// Convergence Study…" and presses Enter; focus moves into the form; on Escape the form
    /// closes and focus returns to the button that opened it.
    #[test]
    fn test_form_close_returns_focus_to_new_study_button() {
        let key = |k| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut panel = ConvergenceStudyPanel::default();
        let ctx = egui::Context::default();
        frame(&ctx, vec![], |ui| panel.render(ui));
        frame(&ctx, vec![key(egui::Key::Tab)], |ui| panel.render(ui));
        let invoker = ctx.memory(|m| m.focused());
        assert!(
            invoker.is_some(),
            "Tab reaches the New Convergence Study… button"
        );
        frame(&ctx, vec![key(egui::Key::Enter)], |ui| panel.render(ui));
        frame(&ctx, vec![], |ui| panel.render(ui));
        assert!(panel.form.is_some(), "Enter opens the form");
        assert_ne!(
            ctx.memory(|m| m.focused()),
            invoker,
            "focus moves into the form"
        );

        frame(&ctx, vec![escape()], |ui| panel.render(ui));
        frame(&ctx, vec![], |ui| panel.render(ui));
        assert!(panel.form.is_none());
        assert_eq!(
            ctx.memory(|m| m.focused()),
            invoker,
            "focus returns to the New Convergence Study… button"
        );
    }
}
