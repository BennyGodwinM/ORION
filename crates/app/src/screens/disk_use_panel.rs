//! INT-18: the "Disk use" section of the Run settings. It tells how much of the case's stored
//! time folders can be compressed, compresses them after an explicit confirmation (the first and
//! latest times stay as they are), and expands them again. The work is `run_control::compression`
//! on its own thread; nothing is changed until a button is pressed.

use run_control::compression;
use run_control::storage::gb_text;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

pub const COMPRESS_LABEL: ui_text::Text = ui_text::text!("disk_use_panel.compress_label");
pub const EXPAND_LABEL: ui_text::Text = ui_text::text!("disk_use_panel.expand_label");
pub const CHECK_LABEL: ui_text::Text = ui_text::text!("disk_use_panel.check_label");
pub const CONFIRM_LABEL: ui_text::Text = ui_text::text!("disk_use_panel.confirm_label");
pub const KEEP_LABEL: ui_text::Text = ui_text::text!("disk_use_panel.keep_label");

/// What the section knows about the case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub plain_files: usize,
    pub plain_bytes: u64,
    pub times: Vec<String>,
    pub compressed_files: usize,
    pub compressed_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum DiskState {
    /// Not looked at yet.
    #[default]
    Empty,
    /// A look or a change is in progress.
    Working(String),
    Ready(Summary),
    /// A change ended: what it did, or the problem and the fix.
    Done(Result<String, String>),
}

enum Job {
    Check,
    Compress,
    Expand,
}

pub struct DiskUsePanel {
    pub state: DiskState,
    /// The compress button was pressed and the answer is awaited.
    pub confirming: bool,
    confirm_focus: bool,
    summary: Option<Summary>,
    rx: Option<Receiver<DiskState>>,
}

impl Default for DiskUsePanel {
    fn default() -> Self {
        DiskUsePanel {
            state: DiskState::Empty,
            confirming: false,
            confirm_focus: false,
            summary: None,
            rx: None,
        }
    }
}

pub fn summarise(case: &std::path::Path) -> Summary {
    let plan = compression::plan(case);
    let compressed = compression::compressed_files(case);
    Summary {
        plain_files: plan.files.len(),
        plain_bytes: plan.plain_bytes(),
        times: plan.times.clone(),
        compressed_files: compressed.len(),
        compressed_bytes: compressed.iter().map(|f| f.bytes).sum(),
    }
}

/// The lines the Ready state shows.
pub fn summary_lines(s: &Summary) -> Vec<String> {
    let mut lines = Vec::new();
    if s.plain_files == 0 {
        lines.push(ui_text::tr!("disk_use_panel.nothing_to_compress_the_first_and").to_string());
    } else {
        lines.push(ui_text::tr!(
            "disk_use_panel.file_s_in_time_folder_s",
            plain_files = s.plain_files,
            times = s.times.len(),
            plain_bytes = gb_text(s.plain_bytes)
        ));
    }
    if s.compressed_files > 0 {
        lines.push(ui_text::tr!(
            "disk_use_panel.compressed_file_s_take_on_disk",
            compressed_files = s.compressed_files,
            compressed_bytes = gb_text(s.compressed_bytes)
        ));
    }
    lines
}

impl DiskUsePanel {
    pub fn is_working(&self) -> bool {
        self.rx.is_some()
    }

    pub fn check(&mut self, case: PathBuf) {
        self.start(case, Job::Check);
    }

    pub fn compress(&mut self, case: PathBuf) {
        self.start(case, Job::Compress);
    }

    pub fn expand(&mut self, case: PathBuf) {
        self.start(case, Job::Expand);
    }

    fn start(&mut self, case: PathBuf, job: Job) {
        if self.is_working() {
            return;
        }
        self.confirming = false;
        self.state = DiskState::Working(
            match job {
                Job::Check => ui_text::tr!("disk_use_panel.checking_the_time_folders"),
                Job::Compress => ui_text::tr!("disk_use_panel.compressing_the_stored_times"),
                Job::Expand => ui_text::tr!("disk_use_panel.expanding_the_compressed_files"),
            }
            .to_string(),
        );
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let result = match job {
                Job::Check => DiskState::Ready(summarise(&case)),
                Job::Compress => {
                    let plan = compression::plan(&case);
                    DiskState::Done(compression::compress(&case, &plan).map(|o| {
                        ui_text::tr!(
                            "disk_use_panel.compressed_file_s_down_to",
                            files = o.files,
                            bytes_before = gb_text(o.bytes_before),
                            bytes_after = gb_text(o.bytes_after)
                        )
                    }))
                }
                Job::Expand => DiskState::Done(compression::restore(&case).map(|o| {
                    ui_text::tr!(
                        "disk_use_panel.expanded_file_s_up_to",
                        files = o.files,
                        bytes_before = gb_text(o.bytes_before),
                        bytes_after = gb_text(o.bytes_after)
                    )
                })),
            };
            let _ = tx.send(result);
        });
    }

    /// Takes the thread's result. After a change the case is looked at again.
    pub fn poll(&mut self, case: &std::path::Path) {
        let Some(rx) = &self.rx else {
            return;
        };
        match rx.try_recv() {
            Ok(state) => {
                self.rx = None;
                if let DiskState::Ready(s) = &state {
                    self.summary = Some(s.clone());
                }
                let changed = matches!(state, DiskState::Done(_));
                self.state = state;
                if changed {
                    self.summary = Some(summarise(case));
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                self.state = DiskState::Done(Err(ui_text::tr!(
                    "disk_use_panel.the_disk_check_stopped_without_a"
                )
                .to_string()));
            }
        }
    }

    /// The section. `case` is the case folder, or None when there is none.
    pub fn render(&mut self, ui: &mut egui::Ui, case: Option<&std::path::Path>) {
        use crate::widgets::skippable::add_enabled_skippable;
        let case = case.filter(|c| c.join("system").is_dir());
        if let Some(case) = case {
            self.poll(case);
        } else {
            ui.label(ui_text::tr!("disk_use_panel.no_case_to_check_open_or"));
        }
        let have_case = case.is_some();
        let case_path = case.map(std::path::Path::to_path_buf).unwrap_or_default();
        let working = self.is_working();
        if self.confirming && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.confirming = false;
        }
        ui.horizontal(|ui| {
            if add_enabled_skippable(ui, have_case && !working, egui::Button::new(CHECK_LABEL))
                .on_hover_text(ui_text::tr!(
                    "disk_use_panel.reads_the_time_folders_and_tells"
                ))
                .on_disabled_hover_text(ui_text::tr!("disk_use_panel.needs_a_case_with_no_other"))
                .clicked()
                && !working
                && have_case
            {
                self.start(case_path.clone(), Job::Check);
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.disk_check");
        });
        let summary = self.summary.clone();
        let can_compress = summary.as_ref().is_some_and(|s| s.plain_files > 0);
        let can_expand = summary.as_ref().is_some_and(|s| s.compressed_files > 0);
        ui.horizontal(|ui| {
            if add_enabled_skippable(
                ui,
                have_case && !working && can_compress,
                egui::Button::new(COMPRESS_LABEL),
            )
            .on_hover_text(ui_text::tr!(
                "disk_use_panel.compresses_the_stored_times_with_gzip"
            ))
            .on_disabled_hover_text(ui_text::tr!(
                "disk_use_panel.check_disk_use_first_some_files"
            ))
            .clicked()
                && !working
                && can_compress
            {
                self.confirming = true;
                self.confirm_focus = true;
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.disk_compress");
        });
        if self.confirming {
            if let Some(s) = &summary {
                ui.label(ui_text::tr!(
                    "disk_use_panel.compress_file_s_in_time_folder",
                    plain_files = s.plain_files,
                    times = s.times.len(),
                    plain_bytes = gb_text(s.plain_bytes)
                ));
            }
            ui.horizontal(|ui| {
                let keep = ui
                    .button(KEEP_LABEL)
                    .on_hover_text(ui_text::tr!("disk_use_panel.leave_the_files_as_they_are"));
                if self.confirm_focus {
                    keep.request_focus();
                    if keep.has_focus() {
                        self.confirm_focus = false;
                    }
                }
                let go = ui
                    .button(CONFIRM_LABEL)
                    .on_hover_text(ui_text::tr!("disk_use_panel.compress_the_listed_files_now"));
                if keep.clicked() {
                    self.confirming = false;
                } else if go.clicked() {
                    self.start(case_path.clone(), Job::Compress);
                }
            });
        }
        ui.horizontal(|ui| {
            if add_enabled_skippable(
                ui,
                have_case && !working && can_expand,
                egui::Button::new(EXPAND_LABEL),
            )
            .on_hover_text(ui_text::tr!(
                "disk_use_panel.expands_every_compressed_time_folder_file"
            ))
            .on_disabled_hover_text(ui_text::tr!(
                "disk_use_panel.check_disk_use_first_some_files_2"
            ))
            .clicked()
                && !working
                && can_expand
            {
                self.start(case_path.clone(), Job::Expand);
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.disk_expand");
        });
        match self.state.clone() {
            DiskState::Empty => {
                ui.label(ui_text::tr!(
                    "disk_use_panel.disk_use_not_checked_yet_click"
                ));
            }
            DiskState::Working(text) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(text);
                });
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(200));
            }
            DiskState::Ready(s) => {
                for line in summary_lines(&s) {
                    ui.label(line);
                }
            }
            DiskState::Done(Ok(text)) => {
                ui.label(ui_text::tr!("disk_use_panel.disk_use", text = text));
                if let Some(s) = &self.summary {
                    for line in summary_lines(s) {
                        ui.label(line);
                    }
                }
            }
            DiskState::Done(Err(text)) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    ui_text::tr!(
                        "disk_use_panel.could_not_change_the_files_free",
                        text = text
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn settle(panel: &mut DiskUsePanel, case: &std::path::Path) {
        let start = Instant::now();
        while panel.is_working() {
            panel.poll(case);
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn draw(panel: &mut DiskUsePanel, case: &std::path::Path) {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.render(ui, Some(case)));
        });
    }

    /// Check, compress and expand through the section's own state machine: the plain files
    /// come back byte for byte, the first and latest times are never touched.
    #[test]
    fn check_compress_and_expand_a_case() {
        let case = std::env::temp_dir().join(format!("orion-disk-panel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&case);
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::write(case.join("system/controlDict"), "application icoFoam;\n").unwrap();
        let body = "(1.5 2.5 3.5)\n".repeat(2000);
        for t in ["0", "0.1", "0.2", "0.3"] {
            std::fs::create_dir_all(case.join(t)).unwrap();
            std::fs::write(
                case.join(t).join("U"),
                format!("FoamFile {{}}\n{t}\n{body}// *** //\n"),
            )
            .unwrap();
        }
        let original = std::fs::read(case.join("0.1/U")).unwrap();
        let mut panel = DiskUsePanel::default();
        draw(&mut panel, &case);
        assert_eq!(panel.state, DiskState::Empty);

        panel.check(case.clone());
        settle(&mut panel, &case);
        let DiskState::Ready(summary) = panel.state.clone() else {
            panic!("{:?}", panel.state)
        };
        assert_eq!(
            summary.plain_files, 2,
            "0.1 and 0.2 (0 and the latest 0.3 stay)"
        );
        assert_eq!(summary.compressed_files, 0);
        draw(&mut panel, &case);

        panel.compress(case.clone());
        settle(&mut panel, &case);
        match &panel.state {
            DiskState::Done(Ok(text)) => assert!(text.contains("compressed 2 file(s)"), "{text}"),
            other => panic!("{other:?}"),
        }
        assert!(case.join("0.1/U.gz").is_file() && !case.join("0.1/U").exists());
        assert!(case.join("0/U").is_file() && case.join("0.3/U").is_file());
        draw(&mut panel, &case);
        let after = panel.summary.clone().unwrap();
        assert_eq!((after.plain_files, after.compressed_files), (0, 2));

        panel.expand(case.clone());
        settle(&mut panel, &case);
        match &panel.state {
            DiskState::Done(Ok(text)) => assert!(text.contains("expanded 2 file(s)"), "{text}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(std::fs::read(case.join("0.1/U")).unwrap(), original);
        assert!(!case.join("0.1/U.gz").exists());
        let _ = std::fs::remove_dir_all(&case);
    }

    /// The confirmation puts the keyboard focus on the safe answer, Keep files, and Escape
    /// chooses it.
    #[test]
    fn the_confirmation_starts_on_the_safe_answer_and_escape_keeps_the_files() {
        let case = std::env::temp_dir().join(format!("orion-disk-confirm-{}", std::process::id()));
        std::fs::create_dir_all(case.join("system")).unwrap();
        let mut panel = DiskUsePanel {
            summary: Some(Summary {
                plain_files: 2,
                plain_bytes: 90_000,
                times: vec!["0.1".into(), "0.2".into()],
                ..Default::default()
            }),
            confirming: true,
            confirm_focus: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let frame = |panel: &mut DiskUsePanel, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.render(ui, Some(&case)));
            });
        };
        frame(&mut panel, vec![]);
        frame(&mut panel, vec![]);
        assert!(!panel.confirm_focus, "Keep files took the focus");
        assert!(panel.confirming);
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut panel, vec![escape]);
        assert!(!panel.confirming, "Escape kept the files");
        let _ = std::fs::remove_dir_all(&case);
    }

    #[test]
    fn a_folder_that_is_no_case_says_so() {
        let mut panel = DiskUsePanel::default();
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.render(ui, None));
        });
        assert_eq!(panel.state, DiskState::Empty);
    }
}
